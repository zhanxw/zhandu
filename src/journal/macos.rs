//! Conservative FSEvents replay for the local APFS Data volume.
use super::{Proof, Token};
use crate::scan::Progress;
use std::{
    collections::HashSet,
    ffi::{CStr, CString, OsStr, c_char, c_void},
    fs, io,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    ptr,
    sync::{
        Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[repr(C)]
struct Context {
    version: isize,
    info: *mut c_void,
    retain: *const c_void,
    release: *const c_void,
    description: *const c_void,
}
#[repr(C)]
struct Uuid([u8; 16]);
type Callback = extern "C" fn(*mut c_void, *mut c_void, usize, *mut c_void, *const u32, *const u64);
#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    static kCFTypeArrayCallBacks: c_void;
    fn CFStringCreateWithFileSystemRepresentation(
        a: *const c_void,
        s: *const c_char,
    ) -> *const c_void;
    fn CFArrayCreate(
        a: *const c_void,
        v: *const *const c_void,
        n: isize,
        c: *const c_void,
    ) -> *const c_void;
    fn CFRelease(v: *const c_void);
    fn CFArrayGetValueAtIndex(v: *const c_void, i: isize) -> *const c_void;
    fn CFDictionaryGetValue(v: *const c_void, k: *const c_void) -> *const c_void;
    fn CFStringGetFileSystemRepresentation(v: *const c_void, b: *mut c_char, n: isize) -> u8;
    fn CFNumberGetValue(v: *const c_void, t: isize, b: *mut c_void) -> u8;
    fn CFUUIDGetUUIDBytes(v: *const c_void) -> Uuid;
    fn FSEventsCopyUUIDForDevice(dev: i32) -> *const c_void;
    fn FSEventsGetLastEventIdForDeviceBeforeTime(dev: i32, time: f64) -> u64;
    fn FSEventStreamCreateRelativeToDevice(
        a: *const c_void,
        cb: Callback,
        c: *const Context,
        dev: i32,
        p: *const c_void,
        since: u64,
        latency: f64,
        flags: u32,
    ) -> *mut c_void;
    fn FSEventStreamSetDispatchQueue(s: *mut c_void, q: *mut c_void);
    fn FSEventStreamStart(s: *mut c_void) -> u8;
    fn FSEventStreamFlushSync(s: *mut c_void);
    fn FSEventStreamStop(s: *mut c_void);
    fn FSEventStreamInvalidate(s: *mut c_void);
    fn FSEventStreamRelease(s: *mut c_void);
    fn dispatch_queue_create(s: *const c_char, a: *const c_void) -> *mut c_void;
    fn dispatch_sync_f(q: *mut c_void, c: *mut c_void, f: extern "C" fn(*mut c_void));
    fn dispatch_release(q: *mut c_void);
}
fn err(s: &str) -> io::Error {
    io::Error::other(s)
}
fn cpath(p: &Path) -> io::Result<CString> {
    CString::new(p.as_os_str().as_bytes()).map_err(|_| err("NUL in path"))
}
pub(super) fn proof(path: &Path) -> io::Result<Proof> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_dir() {
        return Err(err("directory replaced"));
    }
    // Opening/enumerating also checks macOS privacy/ACL restrictions that a
    // mode-bit or access() check alone may not expose.
    fs::read_dir(path)?.next().transpose()?;
    let path = cpath(path)?;
    // SAFETY: terminated path; access does not retain it.
    if unsafe { libc::access(path.as_ptr(), libc::R_OK | libc::X_OK) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Proof {
        identity: (m.dev(), m.ino()),
        uid: m.uid(),
        gid: m.gid(),
        mode: m.mode(),
        modified: (m.mtime(), m.mtime_nsec()),
        changed: (m.ctime(), m.ctime_nsec()),
    })
}
pub(super) fn token(root: &Path) -> io::Result<Token> {
    let root = root.canonicalize()?;
    let m = fs::symlink_metadata(&root)?;
    let data = Path::new("/System/Volumes/Data");
    if !m.is_dir() || m.dev() != fs::metadata(data)?.dev() {
        return Err(err("journal requires the system APFS Data volume"));
    }
    let relative = root
        .strip_prefix(data)
        .or_else(|_| root.strip_prefix("/"))
        .map_err(|_| err("unrecognized volume path"))?;
    let physical = fs::metadata(data.join(relative))?;
    if (physical.dev(), physical.ino()) != (m.dev(), m.ino()) {
        return Err(err("ambiguous volume-relative path"));
    }
    let path = cpath(&root)?;
    // SAFETY: output structs/buffers are sized and initialized; no pointer escapes.
    unsafe {
        let mut stat: libc::statfs = std::mem::zeroed();
        if libc::statfs(path.as_ptr(), &mut stat) != 0 {
            return Err(io::Error::last_os_error());
        }
        if CStr::from_ptr(stat.f_fstypename.as_ptr()).to_bytes() != b"apfs"
            || stat.f_flags & libc::MNT_LOCAL as u32 == 0
        {
            return Err(err("journal requires local APFS"));
        }
        let mut boot = [0u8; 128];
        let mut size = boot.len();
        if libc::sysctlbyname(
            c"kern.bootsessionuuid".as_ptr(),
            boot.as_mut_ptr().cast(),
            &mut size,
            ptr::null_mut(),
            0,
        ) != 0
            || size == 0
            || size > boot.len()
        {
            return Err(err("boot identity unavailable"));
        }
        let boot =
            String::from_utf8(boot[..size].to_vec()).map_err(|_| err("invalid boot identity"))?;
        let uuid = FSEventsCopyUUIDForDevice(m.dev() as i32);
        if uuid.is_null() {
            return Err(err("volume journal unavailable"));
        }
        let bytes = CFUUIDGetUUIDBytes(uuid).0;
        CFRelease(uuid);
        let ng = libc::getgroups(0, ptr::null_mut());
        if ng < 0 {
            return Err(io::Error::last_os_error());
        }
        let mut groups = vec![0u32; ng as usize];
        if libc::getgroups(ng, groups.as_mut_ptr()) != ng {
            return Err(err("credentials changed"));
        }
        groups.sort_unstable();
        let mut credentials = vec![
            libc::getuid(),
            libc::geteuid(),
            libc::getgid(),
            libc::getegid(),
        ];
        credentials.extend(groups);
        let count = libc::getfsstat(ptr::null_mut(), 0, libc::MNT_NOWAIT);
        if count < 0 {
            return Err(io::Error::last_os_error());
        }
        let mut mounts: Vec<libc::statfs> = vec![std::mem::zeroed(); count as usize + 8];
        let n = libc::getfsstat(
            mounts.as_mut_ptr(),
            (mounts.len() * std::mem::size_of::<libc::statfs>()) as i32,
            libc::MNT_NOWAIT,
        );
        if n < 0 || n as usize >= mounts.len() {
            return Err(err("mount table changed"));
        }
        let mut mounts: Vec<_> = mounts[..n as usize]
            .iter()
            .map(|m| {
                (
                    CStr::from_ptr(m.f_mntonname.as_ptr()).to_bytes().to_vec(),
                    CStr::from_ptr(m.f_mntfromname.as_ptr()).to_bytes().to_vec(),
                    m.f_flags,
                )
            })
            .collect();
        mounts.sort();
        // Replay is device-relative: use Apple's conservative device cursor,
        // not the newest system-wide ID, which can lead the device history.
        // This API explicitly takes POSIX seconds (not CF's 2001 epoch).
        let before = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| err("system clock precedes Unix epoch"))?
            .as_secs() as f64;
        let cursor = FSEventsGetLastEventIdForDeviceBeforeTime(m.dev() as i32, before);
        if cursor == 0 {
            return Err(err("device journal cursor unavailable"));
        }
        Ok(Token {
            version: 2,
            device: m.dev(),
            root_identity: (m.dev(), m.ino()),
            boot,
            uuid: bytes,
            credentials,
            mounts,
            relative_root: relative.as_os_str().as_bytes().to_vec(),
            cursor,
        })
    }
}
#[derive(Default)]
struct Collected {
    history: bool,
    invalid: bool,
    paths: Vec<PathBuf>,
}
struct Collector {
    root: PathBuf,
    relative: PathBuf,
    inodes: HashSet<u64>,
    path_key: usize,
    inode_key: usize,
    state: Mutex<Collected>,
    history_ready: Condvar,
}
extern "C" fn callback(
    _: *mut c_void,
    info: *mut c_void,
    n: usize,
    paths: *mut c_void,
    flags: *const u32,
    _ids: *const u64,
) {
    // SAFETY: context remains boxed until stream stopped and dispatch queue drained.
    // Native flags and the CFArray contain n entries. Extended-data entries
    // are CFDictionary objects with the documented CFString/CFNumber values.
    unsafe {
        let collector = &*(info as *const Collector);
        let Ok(mut state) = collector.state.lock() else {
            return;
        };
        if paths.is_null() || flags.is_null() {
            state.invalid = true;
            return;
        }
        for i in 0..n {
            let flag = *flags.add(i);
            if flag & (0x01 | 0x02 | 0x04 | 0x08 | 0x20 | 0x40 | 0x80) != 0
                || flag & !0x007fffff != 0
            {
                state.invalid = true;
            }
            if flag & 0x10 != 0 {
                state.history = true;
                collector.history_ready.notify_all();
                continue;
            }
            let dict = CFArrayGetValueAtIndex(paths, i as isize);
            let p = CFDictionaryGetValue(dict, collector.path_key as *const c_void);
            let inode = CFDictionaryGetValue(dict, collector.inode_key as *const c_void);
            let mut value = 0u64;
            if inode.is_null() || CFNumberGetValue(inode, 4, (&mut value as *mut u64).cast()) == 0 {
                state.invalid = true;
                continue;
            }
            if flag & (0x00100000 | 0x00200000) != 0 && collector.inodes.contains(&value) {
                state.invalid = true;
            }
            let mut bytes = [0i8; 4096];
            if p.is_null()
                || CFStringGetFileSystemRepresentation(p, bytes.as_mut_ptr(), bytes.len() as isize)
                    == 0
            {
                state.invalid = true;
                continue;
            }
            let path = Path::new(OsStr::from_bytes(CStr::from_ptr(bytes.as_ptr()).to_bytes()));
            if path.is_absolute()
                || path
                    .components()
                    .any(|c| !matches!(c, std::path::Component::Normal(_)))
            {
                state.invalid = true;
                continue;
            }
            if let Ok(tail) = path.strip_prefix(&collector.relative) {
                if state.paths.len() >= 100_000 {
                    state.invalid = true;
                } else {
                    state.paths.push(collector.root.join(tail));
                }
            } else if collector.inodes.contains(&value) {
                // Flags are hints. An event through any outside alias of a
                // cached inode invalidates reuse even without a hardlink flag.
                state.invalid = true;
            }
        }
    }
}
extern "C" fn noop(_: *mut c_void) {}
struct Stream {
    stream: *mut c_void,
    queue: *mut c_void,
}
impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: exclusively owned stream, queue, and live collector; drain before free.
        unsafe {
            FSEventStreamStop(self.stream);
            FSEventStreamInvalidate(self.stream);
            FSEventStreamRelease(self.stream);
            dispatch_sync_f(self.queue, ptr::null_mut(), noop);
            dispatch_release(self.queue);
        }
    }
}
fn replay(root: PathBuf, token: Token, inodes: HashSet<u64>) -> io::Result<Vec<PathBuf>> {
    struct Key(*const c_void);
    impl Drop for Key {
        fn drop(&mut self) {
            unsafe {
                if !self.0.is_null() {
                    CFRelease(self.0);
                }
            }
        }
    }
    let path_key =
        Key(unsafe { CFStringCreateWithFileSystemRepresentation(ptr::null(), c"path".as_ptr()) });
    let inode_key =
        Key(unsafe { CFStringCreateWithFileSystemRepresentation(ptr::null(), c"fileID".as_ptr()) });
    if path_key.0.is_null() || inode_key.0.is_null() {
        return Err(err("cannot create event keys"));
    }
    let collector = Box::new(Collector {
        root,
        relative: PathBuf::from(OsStr::from_bytes(&token.relative_root)),
        inodes,
        path_key: path_key.0 as usize,
        inode_key: inode_key.0 as usize,
        state: Mutex::default(),
        history_ready: Condvar::new(),
    });
    // SAFETY: CoreFoundation objects follow Create/Copy ownership. The context is
    // borrowed until Stream is dropped, before collector is inspected or freed.
    unsafe {
        let string = CFStringCreateWithFileSystemRepresentation(ptr::null(), c"".as_ptr());
        if string.is_null() {
            return Err(err("cannot create journal path"));
        }
        let paths = CFArrayCreate(ptr::null(), &string, 1, &kCFTypeArrayCallBacks);
        CFRelease(string);
        if paths.is_null() {
            return Err(err("cannot create journal paths"));
        }
        let context = Context {
            version: 0,
            info: (&*collector as *const Collector).cast_mut().cast(),
            retain: ptr::null(),
            release: ptr::null(),
            description: ptr::null(),
        };
        // FullHistory is required: ordinary replay can omit records around sinceWhen.
        // Watch the whole device to detect hardlinks made outside the scan root.
        let stream = FSEventStreamCreateRelativeToDevice(
            ptr::null(),
            callback,
            &context,
            token.device as i32,
            paths,
            token.cursor,
            0.0,
            0x80 | 0x10 | 0x04 | 0x02 | 0x40 | 0x01,
        );
        CFRelease(paths);
        if stream.is_null() {
            return Err(err("cannot create journal stream"));
        }
        let queue = dispatch_queue_create(c"zhandu.journal".as_ptr(), ptr::null());
        if queue.is_null() {
            FSEventStreamInvalidate(stream);
            FSEventStreamRelease(stream);
            return Err(err("cannot create journal queue"));
        }
        let stream = Stream { stream, queue };
        FSEventStreamSetDispatchQueue(stream.stream, queue);
        if FSEventStreamStart(stream.stream) == 0 {
            return Err(err("cannot start journal replay"));
        }
        // Start is asynchronous. Wait for the history barrier before flushing
        // live events; flushing immediately after Start can race registration
        // on fast hosted machines and return only HistoryDone, missing edits.
        let state = collector
            .state
            .lock()
            .map_err(|_| err("journal callback failed"))?;
        let (state, _) = collector
            .history_ready
            .wait_timeout_while(state, Duration::from_secs(1), |state| {
                !state.history && !state.invalid
            })
            .map_err(|_| err("journal callback failed"))?;
        if !state.history || state.invalid {
            return Err(err("journal history barrier unavailable"));
        }
        drop(state);
        // Apple documents that this delivers all events already occurred before
        // returning. A separate worker bounds the caller's wait if the daemon hangs.
        FSEventStreamFlushSync(stream.stream);
        drop(stream);
    }
    let state = collector
        .state
        .into_inner()
        .map_err(|_| err("journal callback failed"))?;
    if !state.history || state.invalid {
        return Err(err("journal history incomplete or ambiguous"));
    }
    Ok(state.paths)
}
static ACTIVE: AtomicBool = AtomicBool::new(false);
pub(super) fn changes(
    root: &Path,
    token: &Token,
    inodes: HashSet<u64>,
    progress: &Progress,
) -> io::Result<Vec<PathBuf>> {
    if ACTIVE.swap(true, Ordering::AcqRel) {
        return Err(err("journal replay already pending"));
    }
    let root = root.to_owned();
    let token = token.clone();
    let (tx, rx) = mpsc::channel();
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            ACTIVE.store(false, Ordering::Release);
        }
    }
    if let Err(e) = std::thread::Builder::new()
        .name("journal replay".into())
        .spawn(move || {
            let _guard = Guard;
            let result = replay(root, token, inodes);
            let _ = tx.send(result);
        })
    {
        ACTIVE.store(false, Ordering::Release);
        return Err(e);
    }
    wait_for_replay(rx, progress, Duration::from_secs(2))
}
fn wait_for_replay(
    rx: mpsc::Receiver<io::Result<Vec<PathBuf>>>,
    progress: &Progress,
    timeout: Duration,
) -> io::Result<Vec<PathBuf>> {
    let start = Instant::now();
    loop {
        if progress.is_cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        if start.elapsed() > timeout {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "journal replay timed out",
            ));
        }
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(result) => return result,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return Err(err("journal worker failed")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unavailable_or_stalled_replay_is_an_error_not_an_empty_change_set() {
        let p = Progress::default();
        let (_tx, rx) = mpsc::channel();
        assert_eq!(
            wait_for_replay(rx, &p, Duration::ZERO).unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
        let (tx, rx) = mpsc::channel();
        drop(tx);
        assert!(wait_for_replay(rx, &p, Duration::from_secs(1)).is_err());
        let (_tx, rx) = mpsc::channel();
        p.cancel();
        assert_eq!(
            wait_for_replay(rx, &p, Duration::from_secs(1))
                .unwrap_err()
                .kind(),
            io::ErrorKind::Interrupted
        );
    }
    #[test]
    #[ignore = "requires native FSEvents daemon access; run serially"]
    fn native_replay_catches_immediate_changes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let file = root.join("data");
        fs::write(&file, b"old").unwrap();
        for i in 0..20 {
            let before = token(&root).unwrap();
            fs::write(&file, vec![b'x'; i + 1]).unwrap();
            let events = changes(
                &root,
                &before,
                HashSet::from([fs::metadata(&file).unwrap().ino()]),
                &Progress::default(),
            )
            .unwrap();
            assert!(
                events.contains(&file),
                "immediate change {i} missing: {events:?}"
            );
        }
    }
}
