use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Volume {
    pub id: String,
    pub name: String,
    pub mount: String,
    pub filesystem: String,
    pub total: u64,
    pub available: u64,
    pub removable: bool,
    pub read_only: bool,
}

#[cfg(windows)]
fn drive_type(path: &Path) -> u32 {
    use std::os::windows::ffi::OsStrExt;
    let Some(root) = path.ancestors().last() else {
        return 0;
    };
    let s = root.as_os_str().encode_wide().collect::<Vec<_>>();
    if s.len() != 3 || s[1] != b':' as u16 || s[2] != b'\\' as u16 {
        return 0;
    }
    let mut nul = s;
    nul.push(0);
    // SAFETY: exactly an owned NUL-terminated UTF-16 volume root.
    unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(nul.as_ptr()) }
}

pub fn local(path: &Path) -> bool {
    #[cfg(windows)]
    {
        matches!(drive_type(path), 2 | 3 | 5 | 6)
    }
    #[cfg(not(windows))]
    {
        path.is_absolute()
    }
}

pub fn recycles(path: &Path) -> bool {
    // Refuse removable media and network mounts. No custom trash fallback on other systems.
    #[cfg(windows)]
    {
        use std::{os::windows::ffi::OsStrExt, ptr::null_mut};
        use windows_sys::Win32::Storage::FileSystem::GetVolumeInformationW;
        // ReFS may expose 128-bit file IDs, FAT/exFAT are not covered by the identity checks.
        // A Windows volume must be local, fixed, writable and NTFS, not merely letter-mounted.
        if drive_type(path) != 3 {
            return false;
        }
        let Some(root) = path.ancestors().last() else {
            return false;
        };
        let root = root
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>();
        let mut fs = [0u16; 32];
        let mut flags = 0u32;
        // SAFETY: the NUL-terminated root and two output buffers live for the call.
        let ok = unsafe {
            GetVolumeInformationW(
                root.as_ptr(),
                null_mut(),
                0,
                null_mut(),
                null_mut(),
                &mut flags,
                fs.as_mut_ptr(),
                fs.len() as u32,
            )
        };
        ok != 0 && flags & 0x0008_0000 == 0 && fs.starts_with(&[78, 84, 70, 83, 0])
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

pub fn enumerate() -> Vec<(PathBuf, Volume)> {
    let mut volumes = vec![];
    for disk in &sysinfo::Disks::new_with_refreshed_list() {
        let root = disk.mount_point().to_path_buf();
        if disk.total_space() == 0 || !local(&root) {
            continue;
        }
        let name = disk.name().to_string_lossy().trim().to_owned();
        let mount = root.to_string_lossy().into_owned();
        let id = uuid::Uuid::new_v4().to_string();
        let name = if name.is_empty() || name == mount {
            "本地磁盘".to_string()
        } else {
            name
        };
        let total = disk.total_space();
        let available = disk.available_space().min(total);
        let fs = disk.file_system().to_string_lossy().into_owned();
        let removable = disk.is_removable();
        let read_only = removable || !recycles(&root);
        volumes.push((
            root,
            Volume {
                id,
                name,
                mount,
                filesystem: fs,
                total,
                available,
                removable,
                read_only,
            },
        ));
    }
    volumes.sort_by(|a, b| a.0.cmp(&b.0));
    volumes.dedup_by(|a, b| a.0 == b.0);
    volumes
}
