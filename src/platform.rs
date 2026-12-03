//! Platform-specific metadata and account identities.
use crate::model::{Usage, display_name};
use std::{io, path::Path};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EntryMetadata {
    pub dev: u64,
    pub ino: u64,
    pub nlink: u64,
    pub uid: u32,
    pub gid: u32,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub usage: Usage,
}

#[cfg(unix)]
pub(crate) fn read_metadata(path: &Path) -> io::Result<EntryMetadata> {
    use std::os::unix::fs::MetadataExt;
    let metadata = std::fs::symlink_metadata(path)?;
    Ok(EntryMetadata {
        dev: metadata.dev(),
        ino: metadata.ino(),
        nlink: metadata.nlink(),
        uid: metadata.uid(),
        gid: metadata.gid(),
        is_dir: metadata.is_dir(),
        is_symlink: metadata.file_type().is_symlink(),
        usage: Usage {
            allocated: metadata.blocks().saturating_mul(512),
            apparent: metadata.size(),
            inodes: 1,
        },
    })
}

#[cfg(unix)]
pub fn resolve_owner(value: &str, group: bool) -> Result<u32, String> {
    if let Ok(id) = value.parse() {
        return Ok(id);
    }
    if group {
        uzers::get_group_by_name(value).map(|g| g.gid())
    } else {
        uzers::get_user_by_name(value).map(|u| u.uid())
    }
    .ok_or_else(|| format!("unknown {}: {value}", if group { "group" } else { "user" }))
}

#[cfg(unix)]
pub fn owner_name(id: u32, group: bool) -> Option<String> {
    if group {
        uzers::get_group_by_gid(id).map(|g| display_name(g.name()))
    } else {
        uzers::get_user_by_uid(id).map(|u| display_name(u.name()))
    }
}

#[cfg(unix)]
pub fn owner_identifier(_: u32) -> Option<String> {
    None
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::{metadata_from_file, read_metadata};
#[cfg(windows)]
pub use windows::{owner_identifier, owner_name, resolve_owner};

#[cfg(target_os = "macos")]
pub(crate) mod macos;

/// Resolve child metadata relative to an open parent, avoiding repeated ancestor
/// path lookups (especially expensive in deep trees and on network filesystems).
#[cfg(unix)]
pub(crate) fn metadata_at(
    parent: &std::fs::File,
    name: &std::ffi::OsStr,
) -> io::Result<EntryMetadata> {
    use rustix::fs::{AtFlags, FileType, statat};
    let st = statat(parent, name, AtFlags::SYMLINK_NOFOLLOW)?;
    // Stat field widths differ between Linux, macOS and other Unix targets.
    #[allow(clippy::unnecessary_cast)]
    Ok(EntryMetadata {
        dev: st.st_dev as u64,
        ino: st.st_ino as u64,
        nlink: st.st_nlink as u64,
        uid: st.st_uid,
        gid: st.st_gid,
        is_dir: FileType::from_raw_mode(st.st_mode) == FileType::Directory,
        is_symlink: FileType::from_raw_mode(st.st_mode) == FileType::Symlink,
        usage: Usage {
            allocated: (st.st_blocks as u64).saturating_mul(512),
            apparent: st.st_size as u64,
            inodes: 1,
        },
    })
}

mod workers;
pub use workers::recommended as recommended_threads;
