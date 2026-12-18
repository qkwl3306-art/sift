//! Raw Windows NTFS access is read-only and restricted to a verified volume.
use super::{check, index::Source, layout::Record, raw::Mft, ResultMft, Stop};
use std::{
    fs::File,
    sync::atomic::AtomicBool,
    mem::{offset_of, size_of, size_of_val},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{
        GetLastError, GENERIC_READ, HANDLE,
        INVALID_HANDLE_VALUE, LUID,
    },
    Security::{
        GetTokenInformation, LookupPrivilegeValueW, TokenElevation, TokenPrivileges,
        LUID_AND_ATTRIBUTES, SE_BACKUP_NAME, SE_PRIVILEGE_ENABLED, SE_RESTORE_NAME,
        TOKEN_ELEVATION, TOKEN_PRIVILEGES, TOKEN_QUERY,
    },
    Storage::FileSystem::{
        CreateFileW, GetDriveTypeW, GetFileInformationByHandle, GetVolumeInformationW,
        GetVolumeNameForVolumeMountPointW, QueryDosDeviceW,
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_NO_RECALL, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    },
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

fn token() -> Option<OwnedHandle> {
    let mut raw = null_mut();
    // SAFETY: process pseudo-handle; TOKEN_QUERY only. On success ownership
    // of the real token handle transfers to OwnedHandle exactly once.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) == 0 {
            return None;
        }
        Some(OwnedHandle::from_raw_handle(raw))
    }
}

pub(super) fn elevated() -> Option<bool> {
    let t = token()?;
    let mut level = TOKEN_ELEVATION::default();
    let mut bytes = 0;
    // SAFETY: output points to a valid TOKEN_ELEVATION for the specified size.
    let ok = unsafe {
        GetTokenInformation(
            t.as_raw_handle(),
            TokenElevation,
            (&mut level as *mut TOKEN_ELEVATION).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut bytes,
        )
    };
    (ok != 0 && bytes as usize == size_of::<TOKEN_ELEVATION>())
        .then_some(level.TokenIsElevated != 0)
}

// FILE_FLAG_BACKUP_SEMANTICS is required to open directories, but can also
// grant extra access when backup/restore privileges are enabled. Never enable
// those privileges; decline this provider if they are already active.
pub(super) fn ordinary_acl_checks() -> Option<()> {
    let t = token()?;
    let mut storage = [0u64; 512];
    let mut len = 0;
    // SAFETY: aligned 4096-byte buffer, returned size and array bounds checked.
    if unsafe {
        GetTokenInformation(
            t.as_raw_handle(),
            TokenPrivileges,
            storage.as_mut_ptr().cast(),
            size_of_val(&storage) as u32,
            &mut len,
        )
    } == 0
    {
        return None;
    }
    let offset = offset_of!(TOKEN_PRIVILEGES, Privileges);
    if (len as usize) < offset || len as usize > size_of_val(&storage) {
        return None;
    }
    let count = storage[0] as u32 as usize;
    if count > (len as usize - offset) / size_of::<LUID_AND_ATTRIBUTES>() {
        return None;
    }
    for name in [SE_BACKUP_NAME, SE_RESTORE_NAME] {
        let mut key = LUID::default();
        // SAFETY: constant NUL-terminated privilege name and a valid LUID.
        if unsafe { LookupPrivilegeValueW(null(), name, &mut key) } == 0 {
            return None;
        }
        for i in 0..count {
            // SAFETY: checked variable-length payload; never borrow padding.
            let entry = unsafe {
                storage
                    .as_ptr()
                    .cast::<u8>()
                    .add(offset)
                    .cast::<LUID_AND_ATTRIBUTES>()
                    .add(i)
                    .read_unaligned()
            };
            if entry.Luid.LowPart == key.LowPart
                && entry.Luid.HighPart == key.HighPart
                && entry.Attributes & SE_PRIVILEGE_ENABLED != 0
            {
                return None;
            }
        }
    }
    Some(())
}

pub(super) fn letter(path: &Path) -> Option<u8> {
    match path.as_os_str().as_encoded_bytes() {
        [drive, b':', b'\\'] if drive.is_ascii_alphabetic() => Some(drive.to_ascii_uppercase()),
        _ => None,
    }
}

#[derive(PartialEq, Eq)]
pub(super) struct Identity {
    serial: u32,
    root: [u16; 4],
    guid: Vec<u16>,
}

pub(super) fn identity(path: &Path) -> Option<Identity> {
    let drive = letter(path)? as u16;
    let root = [drive, 58, 92, 0];
    let device = [drive, 58, 0];
    let mut target = [0u16; 512];
    let mut fs = [0u16; 32];
    let mut serial = 0;
    let mut mount = [0u16; 64];
    // SAFETY: NUL-terminated strings; all response capacities in WCHAR units.
    unsafe {
        if GetDriveTypeW(root.as_ptr())!=3 // DRIVE_FIXED
            || QueryDosDeviceW(device.as_ptr(),target.as_mut_ptr(),target.len() as u32)==0
            || GetVolumeInformationW(root.as_ptr(),null_mut(),0,&mut serial,null_mut(),null_mut(),
                fs.as_mut_ptr(),fs.len() as u32)==0
            || GetVolumeNameForVolumeMountPointW(root.as_ptr(),mount.as_mut_ptr(),mount.len() as u32)==0
        {
            return None;
        }
    }
    if !fs.starts_with(&[78, 84, 70, 83, 0]) {
        return None;
    } // NTFS
    let target = String::from_utf16(&target[..target.iter().position(|c| *c == 0)?]).ok()?;
    let suffix = target.strip_prefix("\\Device\\HarddiskVolume")?;
    if suffix.is_empty() || !suffix.bytes().all(|x| x.is_ascii_digit()) {
        return None;
    } // no SUBST
    let mount = String::from_utf16(&mount[..mount.iter().position(|c| *c == 0)?]).ok()?;
    let guid = mount.strip_suffix('\\')?;
    let body = guid.strip_prefix("\\\\?\\Volume{")?.strip_suffix('}')?;
    if body.len() != 36
        || !body.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
    {
        return None;
    }
    Some(Identity {
        serial,
        root,
        guid: guid.encode_utf16().chain([0]).collect(),
    })
}

const LIST: u32 = FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES;
const SHARING: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
const DIR_FLAGS: u32 =
    FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL;

fn owned(raw: HANDLE, op: &str) -> ResultMft<OwnedHandle> {
    if raw == INVALID_HANDLE_VALUE || raw.is_null() {
        return Err(Stop::Reason(format!("{op} (Win32 {})", unsafe { GetLastError() })));
    }
    // SAFETY: only successful CreateFileW results are passed.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

fn info(handle: &OwnedHandle) -> ResultMft<(u64, u32, u32)> {
    let mut data = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: handle lifetime and sized output buffer are valid.
    if unsafe { GetFileInformationByHandle(handle.as_raw_handle(), &mut data) } == 0 {
        return Err(Stop::Reason(format!("无法核验 NTFS 根目录身份 (Win32 {})", unsafe { GetLastError() })));
    }
    Ok((
        (u64::from(data.nFileIndexHigh) << 32) | u64::from(data.nFileIndexLow),
        data.dwVolumeSerialNumber,
        data.dwFileAttributes,
    ))
}

pub(super) struct Volume {
    mft: Mft<File>,
    _root: OwnedHandle,
    identity: Identity,
    frn: u64,

}

impl Volume {
    pub(super) fn open(path: &Path, cancel: &AtomicBool) -> ResultMft<Self> {
        ordinary_acl_checks().ok_or_else(|| super::Stop::Reason("无法验证备份/恢复权限状态".into()))?;
        let volume_id = identity(path).ok_or_else(|| super::Stop::Reason("目标不是固定本地 NTFS 卷根目录，或无法验证卷身份".into()))?;
        // SAFETY: use a checked, fixed root and the associated GUID (without
        // trailing slash) only. OPEN_EXISTING and no write or delete rights.
        let root = owned(unsafe {
            CreateFileW(
                volume_id.root.as_ptr(),
                LIST,
                SHARING,
                null(),
                OPEN_EXISTING,
                DIR_FLAGS,
                null_mut(),
            )
        }, "打开 NTFS 根目录失败")?;
        let (frn, serial, attrs) = info(&root)?;
        if serial != volume_id.serial
            || frn & 0x0000_ffff_ffff_ffff != 5
            || attrs & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)
                != FILE_ATTRIBUTE_DIRECTORY
        {
            return Err(Stop::Reason("NTFS 根目录或卷身份不匹配".into()));
        }
        // GENERIC_READ only: ordinary sharing, no lock, no write permissions.
        let volume = owned(unsafe {
            CreateFileW(
                volume_id.guid.as_ptr(),
                GENERIC_READ,
                SHARING,
                null(),
                OPEN_EXISTING,
                0,
                null_mut(),
            )
        }, "只读打开 NTFS 卷失败")?;
        if identity(path).as_ref() != Some(&volume_id) {
            return Err(Stop::Reason("NTFS 根目录或卷身份不匹配".into()));
        }
        check(cancel)?;
        let mft = Mft::open(File::from(volume), frn, cancel)?;
        Ok(Self {
            mft,
            _root: root,
            identity: volume_id,
            frn,

        })
    }
}

impl Source for Volume {
    fn volume_serial(&self) -> Option<u32> { Some(self.identity.serial) }
    fn root_id(&self) -> u64 {
        self.frn
    }
    fn unchanged(&self, path: &Path) -> bool {
        identity(path).as_ref() == Some(&self.identity)
    }

    fn next(&mut self, buf: &mut [u8], cancel: &AtomicBool, visit: &mut dyn FnMut(Record) -> ResultMft<()>) -> ResultMft<Option<u64>> {
        self.mft.next(buf, cancel, visit)
    }
}
