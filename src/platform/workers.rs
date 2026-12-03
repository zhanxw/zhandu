//! Conservative automatic concurrency. Explicit --threads always wins.
use std::path::Path;

pub fn recommended(path: &Path) -> usize {
    let available = std::thread::available_parallelism().map_or(1, usize::from);
    let cpu_budget = performance_cores().unwrap_or(available).min(available);
    choose(cpu_budget, storage_limit(path))
}
fn choose(cpus: usize, storage: Option<usize>) -> usize {
    cpus.clamp(1, 8).min(storage.unwrap_or(8).max(1))
}

#[cfg(target_os = "macos")]
fn performance_cores() -> Option<usize> {
    let mut cores = 0u32;
    let mut length = std::mem::size_of_val(&cores);
    // SAFETY: constant NUL-terminated sysctl name and a correctly sized output.
    let result = unsafe {
        libc::sysctlbyname(
            c"hw.perflevel0.physicalcpu".as_ptr(),
            (&mut cores as *mut u32).cast(),
            &mut length,
            std::ptr::null_mut(),
            0,
        )
    };
    (result == 0 && length == 4 && cores > 0).then_some(cores as usize)
}
#[cfg(not(target_os = "macos"))]
fn performance_cores() -> Option<usize> {
    None
}

#[cfg(target_os = "linux")]
fn storage_limit(path: &Path) -> Option<usize> {
    use std::os::unix::fs::MetadataExt;
    let metadata = std::fs::metadata(path).ok()?;
    let device = format!(
        "{}:{}",
        libc::major(metadata.dev()),
        libc::minor(metadata.dev())
    );
    let device = std::fs::canonicalize(Path::new("/sys/dev/block").join(device)).ok()?;
    // Partitions inherit their parent's queue. Stacked devices often expose a
    // conservative rotational flag themselves; unavailable information leaves
    // the existing CPU-based default intact.
    for ancestor in device.ancestors() {
        if let Ok(value) = std::fs::read_to_string(ancestor.join("queue/rotational")) {
            return match value.trim() {
                "1" => Some(2),
                "0" => None,
                _ => None,
            };
        }
    }
    None
}
#[cfg(target_os = "macos")]
fn storage_limit(path: &Path) -> Option<usize> {
    let file = std::fs::File::open(path).ok()?;
    let stat = rustix::fs::fstatfs(&file).ok()?;
    // Reduce metadata pressure on remote mounts; this is a conservative default,
    // not a claim that every network filesystem is fastest with two workers.
    (stat.f_flags & libc::MNT_LOCAL as u32 == 0).then_some(2)
}
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn storage_limit(_: &Path) -> Option<usize> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concurrency_respects_cpu_and_storage_limits() {
        assert_eq!(choose(32, None), 8);
        assert_eq!(choose(6, None), 6);
        assert_eq!(choose(8, Some(2)), 2);
        assert_eq!(choose(1, Some(2)), 1);
        assert_eq!(choose(0, None), 1);
        assert!((1..=8).contains(&recommended(Path::new("."))));
    }
}
