#[cfg(target_os = "windows")]
pub fn restart() -> Result<(), String> {
    use std::{fs, os::windows::{ffi::OsStrExt, fs::MetadataExt}, path::PathBuf, ptr};
    use windows_sys::Win32::{Storage::FileSystem::{GetDriveTypeW, FILE_ATTRIBUTE_REPARSE_POINT}, UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL}};

    // The caller never supplies a path or arguments. Only this running app can be restarted.
    let current = std::env::current_exe().map_err(|_| "无法确定当前程序的位置。".to_string())?;
    let executable = dunce::canonicalize(&current).map_err(|_| "无法验证当前程序的位置。".to_string())?;
    let parent = executable.parent().ok_or("无法验证程序目录。")?;
    let roots = executable.ancestors().last().ok_or("无法验证启动卷。")?;
    let wide = |p: &std::path::Path| p.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let root_string = roots.as_os_str().to_string_lossy();
    let bytes = root_string.as_bytes();
    if bytes.len() != 3 || !bytes[0].is_ascii_alphabetic() || &bytes[1..] != b":\\" {
        return Err("只能从本机固定磁盘重新启动。".into());
    }
    const DRIVE_FIXED: u32 = 3;
    if unsafe { GetDriveTypeW(wide(roots).as_ptr()) } != DRIVE_FIXED {
        return Err("只能从本机固定磁盘重新启动。".into());
    }
    let info = fs::symlink_metadata(&executable).map_err(|_| "找不到当前程序文件。".to_string())?;
    if !info.is_file() || info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || !executable.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        return Err("当前程序路径不支持管理员重启。".into());
    }
    let verb: Vec<_> = "runas\0".encode_utf16().collect();
    let path = wide(&executable);
    let directory = wide(&PathBuf::from(parent));
    // The system owns the UAC prompt. No automatic consent, arguments, or settings changes.
    let code = unsafe {
        ShellExecuteW(ptr::null_mut(), verb.as_ptr(), path.as_ptr(), ptr::null(), directory.as_ptr(), SW_SHOWNORMAL)
    } as isize;
    if code <= 32 {
        return Err("未重新启动。你可以继续使用普通扫描；如需极速模式，请在 Windows 提示中确认。".into());
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn restart() -> Result<(), String> {
    Err("管理员极速模式仅支持 Windows。".into())
}
