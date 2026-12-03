//! Bulk directory metadata on macOS. The kernel returns ownership as well as
//! sizes, so ordinary files need no individual stat. Other kinds and incomplete
//! records use descriptor-relative stat; any enumeration/parse failure causes
//! the caller to retry the directory with the portable reader, before publishing
//! any results. No journal or cached metadata is trusted by this backend.
use super::{EntryMetadata, metadata_at};
use crate::{model::Usage, scan::Progress};
use std::{
    cell::RefCell,
    ffi::OsString,
    fs::File,
    io,
    os::{fd::AsRawFd, unix::ffi::OsStringExt},
    path::Path,
};

const ERROR: u32 = 0x2000_0000; // ATTR_CMN_ERROR (not exposed by libc)
const COMMON: u32 = libc::ATTR_CMN_RETURNED_ATTRS
    | ERROR
    | libc::ATTR_CMN_NAME
    | libc::ATTR_CMN_DEVID
    | libc::ATTR_CMN_OBJTYPE
    | libc::ATTR_CMN_OWNERID
    | libc::ATTR_CMN_GRPID
    | libc::ATTR_CMN_FILEID;
const FILE: u32 =
    libc::ATTR_FILE_LINKCOUNT | libc::ATTR_FILE_ALLOCSIZE | libc::ATTR_FILE_DATALENGTH;
thread_local! { static BUFFER: RefCell<Vec<u8>> = RefCell::new(vec![0; 128 * 1024]); }
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid bulk metadata record")
}

// Packed attributes are only 4-byte aligned. Decode bytes instead of casting
// pointers to structs, checking every offset before accessing kernel output.
fn take<const N: usize>(record: &[u8], offset: &mut usize) -> io::Result<[u8; N]> {
    let end = offset.checked_add(N).ok_or_else(invalid)?;
    let result = record
        .get(*offset..end)
        .ok_or_else(invalid)?
        .try_into()
        .map_err(|_| invalid())?;
    *offset = end;
    Ok(result)
}
fn word(record: &[u8], offset: &mut usize) -> io::Result<u32> {
    Ok(u32::from_ne_bytes(take(record, offset)?))
}
fn parse(record: &[u8]) -> io::Result<(OsString, Option<EntryMetadata>)> {
    let mut offset = 4;
    let common = word(record, &mut offset)?;
    let volume = word(record, &mut offset)?;
    let directory = word(record, &mut offset)?;
    let file = word(record, &mut offset)?;
    let fork = word(record, &mut offset)?;
    if common & !COMMON != 0
        || file & !FILE != 0
        || volume | directory | fork != 0
        || common & libc::ATTR_CMN_NAME == 0
    {
        return Err(invalid());
    }
    let error = if common & ERROR != 0 {
        word(record, &mut offset)?
    } else {
        0
    };
    let reference = offset;
    let displacement = i32::from_ne_bytes(take(record, &mut offset)?);
    let length = word(record, &mut offset)? as usize;
    let start = reference
        .checked_add_signed(displacement as isize)
        .ok_or_else(invalid)?;
    let end = start.checked_add(length).ok_or_else(invalid)?;
    let name = record
        .get(start..end)
        .and_then(|s| s.strip_suffix(&[0]))
        .ok_or_else(invalid)?;
    if name.is_empty() || name.contains(&0) || name.contains(&b'/') {
        return Err(invalid());
    }
    let name = OsString::from_vec(name.to_vec());
    let mut field = |bit| -> io::Result<Option<u32>> {
        if common & bit != 0 {
            Ok(Some(word(record, &mut offset)?))
        } else {
            Ok(None)
        }
    };
    let dev = field(libc::ATTR_CMN_DEVID)?;
    let kind = field(libc::ATTR_CMN_OBJTYPE)?;
    let uid = field(libc::ATTR_CMN_OWNERID)?;
    let gid = field(libc::ATTR_CMN_GRPID)?;
    let ino = if common & libc::ATTR_CMN_FILEID != 0 {
        Some(u64::from_ne_bytes(take(record, &mut offset)?))
    } else {
        None
    };
    let nlink = if file & libc::ATTR_FILE_LINKCOUNT != 0 {
        Some(word(record, &mut offset)?)
    } else {
        None
    };
    let allocated = if file & libc::ATTR_FILE_ALLOCSIZE != 0 {
        Some(i64::from_ne_bytes(take(record, &mut offset)?))
    } else {
        None
    };
    let apparent = if file & libc::ATTR_FILE_DATALENGTH != 0 {
        Some(i64::from_ne_bytes(take(record, &mut offset)?))
    } else {
        None
    };
    // Directories must be stat'ed: a bulk mount-point record describes the
    // covered directory, not the mounted root. Stat also handles special files.
    let metadata = match (error, kind, dev, uid, gid, ino, nlink, allocated, apparent) {
        (
            0,
            Some(1),
            Some(dev),
            Some(uid),
            Some(gid),
            Some(ino),
            Some(nlink),
            Some(allocated),
            Some(apparent),
        ) if allocated >= 0 && apparent >= 0 => Some(EntryMetadata {
            dev: dev as i32 as i64 as u64,
            ino,
            uid,
            gid,
            nlink: nlink.into(),
            is_dir: false,
            is_symlink: false,
            usage: Usage {
                allocated: (allocated as u64).div_ceil(512).saturating_mul(512),
                apparent: apparent as u64,
                inodes: 1,
            },
        }),
        _ => None,
    };
    Ok((name, metadata))
}

pub(crate) fn read_directory(
    path: &Path,
    progress: &Progress,
) -> io::Result<Vec<(OsString, EntryMetadata)>> {
    let directory = File::open(path)?;
    BUFFER.with(|buffer| {
        let mut buffer = buffer.borrow_mut();
        let mut entries = Vec::new();
        loop {
            if progress.is_cancelled() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let mut attrs = libc::attrlist {
                bitmapcount: 5,
                reserved: 0,
                commonattr: COMMON,
                volattr: 0,
                dirattr: 0,
                fileattr: FILE,
                forkattr: 0,
            };
            // SAFETY: valid directory descriptor, initialized attrlist and writable
            // buffer of the supplied length. No pointer escapes this synchronous call.
            let count = unsafe {
                libc::getattrlistbulk(
                    directory.as_raw_fd(),
                    (&mut attrs as *mut libc::attrlist).cast(),
                    buffer.as_mut_ptr().cast(),
                    buffer.len(),
                    0,
                )
            };
            if count < 0 {
                return Err(io::Error::last_os_error());
            }
            if count == 0 {
                return Ok(entries);
            }
            let mut pos = 0;
            for _ in 0..count {
                let mut cursor = pos;
                let length = word(&buffer, &mut cursor)? as usize;
                if length < 24 {
                    return Err(invalid());
                }
                let end = pos.checked_add(length).ok_or_else(invalid)?;
                let (name, metadata) = parse(buffer.get(pos..end).ok_or_else(invalid)?)?;
                pos = end;
                if name == "." || name == ".." {
                    continue;
                }
                let metadata = match metadata {
                    Some(metadata) => metadata,
                    None => metadata_at(&directory, &name)?,
                };
                entries.push((name, metadata));
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::{ffi::OsStrExt, fs::symlink};
    #[test]
    fn bulk_matches_stat_including_ownership_sparse_links_and_special_names() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("data"), [1; 4096]).unwrap();
        // Allocation includes the resource fork, not just the data fork.
        std::fs::write(dir.path().join("data/..namedfork/rsrc"), [2; 8192]).unwrap();
        File::create(dir.path().join("sparse"))
            .unwrap()
            .set_len(1 << 30)
            .unwrap();
        std::fs::hard_link(dir.path().join("data"), dir.path().join("hard")).unwrap();
        symlink("data", dir.path().join("link")).unwrap();
        std::fs::create_dir(dir.path().join("nested")).unwrap();
        std::fs::write(dir.path().join(OsString::from("unicode-研究\n")), []).unwrap();
        for i in 0..2200 {
            File::create(dir.path().join(format!("file-{i}"))).unwrap();
        }
        let entries = read_directory(dir.path(), &Progress::default()).unwrap();
        assert_eq!(entries.len(), 2206);
        for (name, actual) in entries {
            let expected = super::super::read_metadata(&dir.path().join(&name)).unwrap();
            assert_eq!(actual, expected, "{:?}", name.as_bytes());
        }
    }
    #[test]
    fn rejects_truncated_records_and_invalid_name_references() {
        for size in 0..32 {
            assert!(parse(&vec![0; size]).is_err());
        }
        let mut record = vec![0u8; 40];
        record[4..8]
            .copy_from_slice(&(libc::ATTR_CMN_RETURNED_ATTRS | libc::ATTR_CMN_NAME).to_ne_bytes());
        record[24..28].copy_from_slice(&i32::MAX.to_ne_bytes());
        record[28..32].copy_from_slice(&10u32.to_ne_bytes());
        assert!(parse(&record).is_err());
    }
}
