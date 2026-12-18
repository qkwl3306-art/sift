
use crate::scanner::Res;
use serde::Serialize;

#[derive(Serialize)]
pub(crate) struct Stats {
    pub items: u64,
    pub bytes: u64,
    pub readonly: bool,
}
fn checked_stats(items: i64, bytes: i64, readonly: bool) -> Res<Stats> {
    Ok(Stats {
        items: u64::try_from(items).map_err(|_| "回收站返回了无效项数。")?,
        bytes: u64::try_from(bytes).map_err(|_| "回收站返回了无效大小。")?,
        readonly,
    })
}

#[cfg(windows)]
pub(crate) fn stats() -> Res<Stats> {
    use windows_sys::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};
    let mut info = SHQUERYRBINFO {
        cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    // An empty root queries the current user's Recycle Bin across drives.
    let result = unsafe { SHQueryRecycleBinW([0u16].as_ptr(), &mut info) };
    if result != 0 {
        return Err(format!("无法读取回收站统计 (HRESULT 0x{:08X})。", result as u32));
    }
    checked_stats(info.i64NumItems, info.i64Size, !crate::mft::can_modify())
}

#[cfg(windows)]
pub(crate) fn open(owner: isize) -> Res<()> {
    use std::ptr::null;
    use windows_sys::Win32::{UI::Shell::ShellExecuteW, UI::WindowsAndMessaging::SW_SHOWNORMAL};
    let verb: Vec<u16> = "open".encode_utf16().chain([0]).collect();
    let location: Vec<u16> = "shell:RecycleBinFolder".encode_utf16().chain([0]).collect();
    let result = unsafe {
        ShellExecuteW(owner as _, verb.as_ptr(), location.as_ptr(), null(), null(), SW_SHOWNORMAL)
    } as isize;
    if result <= 32 { Err("无法打开系统回收站。".into()) } else { Ok(()) }
}

#[cfg(windows)]
pub(crate) fn empty_with_system_prompt(owner: isize) -> Res<Stats> {
    use windows_sys::Win32::{UI::Shell::SHEmptyRecycleBinW, UI::WindowsAndMessaging::IsWindow};
    if !crate::mft::can_modify() || owner == 0 || unsafe { IsWindow(owner as _) } == 0 {
        return Err("无法核验 Windows 权限或窗口身份，不能清空回收站。".into());
    }
    let before = stats()?;
    if before.items == 0 { return Ok(before); }
    // Default flags: no SHERB_NOCONFIRMATION. Windows owns the independent,
    // permanent-delete confirmation, and no application path bypasses it.
    let result = unsafe { SHEmptyRecycleBinW(owner as _, [0u16].as_ptr(), 0) };
    if result != 0 {
        return Err(format!("清空未完成或已取消 (HRESULT 0x{:08X})。", result as u32));
    }
    stats()
}

#[cfg(not(windows))]
pub(crate) fn stats() -> Res<Stats> { Err("回收站统计仅支持 Windows。".into()) }
#[cfg(not(windows))]
pub(crate) fn open(_: isize) -> Res<()> { Err("回收站仅支持 Windows。".into()) }
#[cfg(not(windows))]
pub(crate) fn empty_with_system_prompt(_: isize) -> Res<Stats> {
    Err("回收站仅支持 Windows。".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stats_never_turn_invalid_values_into_zero_and_preserve_readonly() {
        assert!(checked_stats(-1, 25, false).is_err());
        assert!(checked_stats(3, -1, false).is_err());
        let s = checked_stats(3, 2147483648, true).unwrap();
        assert_eq!((s.items, s.bytes, s.readonly), (3, 2147483648, true));
    }
}
