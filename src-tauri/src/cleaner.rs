use crate::{
    disks,
    scanner::{inspect, is_link, Res, Tree},
};
#[cfg(not(windows))]
use std::process::Command;
use std::{
    env, fs,
    path::{Path, PathBuf},
};

const PROTECTED: &str = "系统或应用数据受保护";
const INCOMPLETE: &str = "含有跳过项，无法完整核对";
fn attr_reason(flags: u32, descendant: bool) -> Option<&'static str> {
    if flags & 0x4 != 0 {
        Some(if descendant { "含 SYSTEM 系统文件或目录" } else { "SYSTEM 系统文件或目录受保护" })
    } else if flags & 0x400 != 0 {
        Some(if descendant { "含符号链接、目录联接或其他重解析点" } else { "符号链接、目录联接或其他重解析点受保护" })
    } else if flags & (0x1000 | 0x0004_0000 | 0x0040_0000) != 0 {
        Some(if descendant { "含离线文件或云端占位项目" } else { "离线文件或云端占位项目受保护" })
    } else if flags != 0 {
        Some(if descendant { "有子项缺少可核验的元数据" } else { "缺少可核验的元数据" })
    } else {
        None
    }
}
const CHANGED: &str = "内容或路径已变化，请重新扫描后再试。";
const UNSUPPORTED: &str = "仅可写的本地固定 NTFS 磁盘允许回收";

fn key(path: &Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}
fn inside(child: &str, scope: &str) -> bool {
    child == scope
        || child
            .strip_prefix(scope)
            .is_some_and(|tail| tail.starts_with('\\'))
}


fn protected_home(path: &Path) -> String {
    let canonical = dunce::canonicalize(path).ok().filter(|p|p.is_absolute());
    key(canonical.as_deref().unwrap_or(path))
}

#[cfg(windows)]
fn known_profile() -> Option<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr::null_mut};
    use windows_sys::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_Profile, SHGetKnownFolderPath},
    };
    let mut raw = null_mut();
    // SAFETY: the shell provides a NUL-terminated, CoTaskMem-allocated buffer.
    let hr = unsafe { SHGetKnownFolderPath(&FOLDERID_Profile, 0, null_mut(), &mut raw) };
    if hr < 0 || raw.is_null() { return None; }
    let mut len=0;
    while len<32768 && unsafe{*raw.add(len)}!=0 { len+=1; }
    let path=(len!=0&&len<32768).then(|| PathBuf::from(OsString::from_wide(
        unsafe{std::slice::from_raw_parts(raw,len)})));
    unsafe{CoTaskMemFree(raw.cast())};
    path.filter(|p|p.is_absolute())
}
#[cfg(not(windows))]
fn known_profile() -> Option<PathBuf> { None }

#[derive(Debug)]
pub struct Guards {
    scopes: Vec<String>,
    home: Option<String>,
    fixed: bool,
}
impl Guards {
    pub fn new(root: &Path) -> Self {
        let mut scopes = vec![];
        for var in [
            "SystemRoot",
            "WINDIR",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramW6432",
            "ProgramData",
            "APPDATA",
            "LOCALAPPDATA",
            "CommonProgramFiles",
            "PUBLIC",
            "OneDrive",
            "OneDriveConsumer",
            "OneDriveCommercial",
        ] {
            if let Some(s) = env::var_os(var) {
                let p = PathBuf::from(s);
                if p.is_absolute() {
                    scopes.push(key(&p));
                    if let Ok(c) = dunce::canonicalize(&p) {
                        scopes.push(key(&c))
                    }
                }
            }
        }
        if let Ok(bin) = env::current_exe() {
            scopes.push(key(&bin))
        }
        let home = known_profile().or_else(|| env::var_os("USERPROFILE").map(PathBuf::from))
            .filter(|p|p.is_absolute()).map(|p|protected_home(&p));
        Self {
            scopes,
            home,
            fixed: disks::recycles(root),
        }
    }
    pub(crate) fn protect_path(&self, path: &Path) -> Option<&'static str> {
        if path.parent().is_none() {
            return Some("根目录不可移入回收站");
        }
        if !self.fixed {
            return Some(UNSUPPORTED);
        }
        if path.to_str().is_none() {
            return Some("路径无法安全显示");
        }
        let k = key(path);
        if path.components().any(|part| {
            match part {
                std::path::Component::Normal(name) => !name.to_str().is_some_and(ordinary_component),
                std::path::Component::ParentDir | std::path::Component::CurDir => true,
                _ => false,
            }
        }) {
            return Some("文件名存在不可见控制字符");
        }
        if self.scopes.iter().any(|p| inside(&k, p) || inside(p, &k)) {
            return Some(PROTECTED);
        }
        if self.home.as_deref().is_some_and(|p| inside(p, &k)) {
            return Some(PROTECTED);
        }
        let parts = k.strip_prefix(r"\\?\").unwrap_or(&k).split('\\').collect::<Vec<_>>();
        // A volume's Windows tree is protected, as are any relocated OS
        // paths above. Games may legitimately include a Windows platform
        // subdirectory (e.g. Engine/Binaries/ThirdParty/Windows).
        if parts.get(1) == Some(&"windows") {
            return Some(PROTECTED);
        }
        if parts.iter().any(|p| {
            p.ends_with([' ', '.'])
                || matches!(
                    *p,
                    "appdata"
                        | "application data"
                        | "system volume information"
                        | "$recycle.bin"
                        | "recycler"
                        | "recycled"
                        | "windows.old"
                        | "program files"
                        | "program files (x86)"
                        | "programdata"
                        | "recovery"
                        | "boot"
                        | "efi"
                        | "system32"
                        | "syswow64"
                        | "winsxs"
                        | "perflogs"
                        | "documents and settings"
                        | "pagefile.sys"
                        | "hiberfil.sys"
                        | "swapfile.sys"
                        | "bootmgr"
                        | "ntldr"
                        | "boot.ini"
                        | "ntuser.dat"
                        | "desktop.ini"
                        | ".ssh"
                        | ".gnupg"
                        | ".aws"
                        | ".kube"
                        | ".azure"
                        | ".codex"
                        | ".rustup"
                        | ".cargo"
                )
        }) {
            return Some(PROTECTED);
        }
        if parts.len() >= 2 && parts[1] == "users" && parts.len() <= 3 {
            return Some(PROTECTED);
        }
        if parts.len() == 2 && parts[1].starts_with('$') {
            return Some(PROTECTED);
        }
        None
    }
    pub fn reason(&self, tree: &Tree, id: usize, path: &Path) -> Option<&'static str> {
        let Some(node) = tree.nodes.get(id).filter(|n| !n.gone) else {
            return Some(CHANGED);
        };
        if node.parent.is_none() {
            return Some("扫描根目录不可移入回收站");
        }
        if tree.mft && tree.mft_volume.is_none() { return Some(CHANGED); }
        self.protect_path(path)
            .or_else(|| attr_reason(node.protection_flags(tree.mft), false))
            .or_else(|| attr_reason(node.unsafe_child, true))
            .or((node.skipped > 0).then_some(INCOMPLETE))
    }
}

fn verify_chain(tree: &Tree, id: usize) -> Res<PathBuf> {
    let path = tree.path(id)?;
    if !path.starts_with(&tree.root) || !disks::local(&path) {
        return Err(CHANGED.into());
    }
    for part in path.ancestors() {
        let m = fs::symlink_metadata(part).map_err(|_| CHANGED)?;
        if is_link(&m) {
            return Err(CHANGED.into());
        }
    }
    let canonical = dunce::canonicalize(&path).map_err(|_| CHANGED)?;
    if canonical != path || inspect(&path).map_err(|_| CHANGED)? != tree.nodes[id].stamp {
        return Err(CHANGED.into());
    }
    Ok(path)
}

#[cfg(windows)]
fn identity(path: &Path) -> Res<(u32, u64)> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::*;
    let file = fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| CHANGED)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: live file handle and an initialized, writable output structure.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
        || info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
    {
        return Err(CHANGED.into());
    }
    let index = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
    if index == 0 {
        return Err("无法确认文件身份。".into());
    }
    Ok((info.dwVolumeSerialNumber, index))
}

#[cfg(unix)]
fn identity(path: &Path) -> Res<(u64, u64)> {
    Ok(inspect(path).map_err(|_| CHANGED)?.inode)
}

// On a folder, check its children are exactly those the user was shown.
// This reads only the selected subtree, never a second disk-wide scan.
fn check_contents(tree: &Tree, id: usize, path: &Path, guards: &Guards) -> Res<()> {
    let mut todo = vec![(id, path.to_owned())];
    while let Some((id, path)) = todo.pop() {
        let node = &tree.nodes[id];
        if let Some(why) = guards.reason(tree, id, &path) {
            return Err(why.into());
        }
        if inspect(&path).map_err(|_| CHANGED)? != node.stamp {
            return Err(CHANGED.into());
        }
        if !node.stamp.dir {
            continue;
        }
        let mut children = std::collections::HashMap::with_capacity(node.children.len());
        for &child in &node.children {
            children.insert(tree.nodes[child].name.clone(), child);
        }
        for entry in fs::read_dir(&path).map_err(|_| CHANGED)? {
            let entry = entry.map_err(|_| CHANGED)?;
            let n = children.remove(&entry.file_name()).ok_or(CHANGED)?;
            todo.push((n, entry.path()));
        }
        if !children.is_empty() {
            return Err(CHANGED.into());
        }
    }
    Ok(())
}

#[cfg(windows)]
fn shell_item(path: &Path, select: bool) -> Res<()> {
    use std::{
        os::windows::ffi::OsStrExt,
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::{
        System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED},
        UI::Shell::{SHOpenFolderAndSelectItems, SHParseDisplayName},
    };
    let name = path
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect::<Vec<_>>();
    // A dedicated STA avoids conflicting with the async runtime's COM apartment.
    std::thread::Builder::new()
        .name("sift-explorer".into())
        .spawn(move || -> Res<()> {
            // SAFETY: 'name' is owned, UTF-16 and NUL terminated. COM initialization and
            // release occur on this thread. The Shell owns the PIDL until parse succeeds.
            unsafe {
                if CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) < 0 {
                    return Err("无法初始化文件资源管理器。".into());
                }
                let mut pidl = null_mut();
                let parsed =
                    SHParseDisplayName(name.as_ptr(), null_mut(), &mut pidl, 0, null_mut());
                let success = if parsed >= 0 && !pidl.is_null() {
                    // With zero children, Windows selects the fully qualified PIDL itself.
                    let ok = !select || SHOpenFolderAndSelectItems(pidl, 0, null(), 0) >= 0;
                    CoTaskMemFree(pidl.cast());
                    ok
                } else {
                    false
                };
                CoUninitialize();
                if success {
                    Ok(())
                } else {
                    Err("无法在资源管理器中定位该项目。".into())
                }
            }
        })
        .map_err(|_| "无法启动定位线程。")?
        .join()
        .map_err(|_| "定位线程意外结束。")?
}

// Explorer uses read-only checks; recycle additionally freezes the selected subtree.
#[cfg(windows)]
fn inspect_locator(tree: &Tree, id: usize) -> Res<PathBuf> {
    let mut at = id;
    while at != 0 {
        let n = tree.nodes.get(at).filter(|n| !n.gone).ok_or(CHANGED)?;
        let name = n.name.to_str().ok_or(CHANGED)?;
        if name.is_empty()
            || name.ends_with([' ', '.'])
            || name.chars().any(|c| {
                c.is_control()
                    || r#"\/:*?"<>|"#.contains(c)
                    || ('\u{202a}'..='\u{202e}').contains(&c)
                    || ('\u{2066}'..='\u{2069}').contains(&c)
            })
        {
            return Err(CHANGED.into());
        }
        at = n.parent.filter(|p| *p < at).ok_or(CHANGED)?;
    }
    if id == 0 {
        return Err(CHANGED.into());
    }
    let path = tree.path(id)?;
    if !path.starts_with(&tree.root) || !disks::local(&path) {
        return Err(CHANGED.into());
    }
    for parent in path.ancestors().skip(1) {
        if !inspect(parent).map_err(|_| CHANGED)?.dir {
            return Err(CHANGED.into());
        }
    }
    let current = inspect(&path).map_err(|_| CHANGED)?;
    let node = &tree.nodes[id];
    let saved = &node.stamp;
    if current.dir != saved.dir
        || (node.mft_size_known && current.len != saved.len)
        || current.attrs != saved.attrs
        || current.attrs & (0x1000 | 0x00040000 | 0x00400000) != 0
        || dunce::canonicalize(&path).map_err(|_| CHANGED)? != path
    {
        return Err(CHANGED.into());
    }
    Ok(path)
}

pub fn reveal(tree: &Tree, id: usize) -> Res<()> {
    #[cfg(windows)]
    let path = if tree.mft {
        if !crate::mft::is_elevated() || !crate::mft::eligible_root(&tree.root) {
            return Err(CHANGED.into());
        }
        let root_id = identity(&tree.root)?;
        let target = inspect_locator(tree, id)?;
        if tree.mft_volume != Some(root_id.0) || tree.nodes[0].mft_id != root_id.1 ||
            identity(&target)? != (root_id.0, tree.nodes[id].mft_id) { return Err(CHANGED.into()); }
        if identity(&target)?.0 != root_id.0 || identity(&tree.root)? != root_id {
            return Err(CHANGED.into());
        }
        target
    } else {
        verify_chain(tree, id)?
    };
    #[cfg(not(windows))]
    let path = verify_chain(tree, id)?;
    #[cfg(windows)]
    shell_item(&path, true)?;
    #[cfg(target_os = "macos")]
    {
        Command::new("/usr/bin/open")
            .arg("-R")
            .arg(&path)
            .spawn()
            .map_err(|_| "无法定位。")?;
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(path.parent().unwrap_or(&path))
            .spawn()
            .map_err(|_| "无法定位。")?;
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) fn confirmed(owner: isize, message: &str) -> bool {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let owner = owner as HWND;
    let body = message.encode_utf16().chain([0]).collect::<Vec<_>>();
    let title = "Sift · 确认回收"
        .encode_utf16()
        .chain([0])
        .collect::<Vec<_>>();
    // The native modal belongs to the main window. Enter defaults to No.
    // SAFETY: both strings live through the synchronous call; a stale owner fails closed.
    unsafe {
        !owner.is_null()
            && IsWindow(owner) != 0
            && MessageBoxW(
                owner,
                body.as_ptr(),
                title.as_ptr(),
                MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
            ) == IDYES
    }
}
#[cfg(not(windows))]
pub(crate) fn confirmed(_: isize, _: &str) -> bool {
    false
}

#[cfg(windows)]
const UNSAFE_LIVE: u32 = crate::scanner::PROTECTED_FILE_ATTRS;
#[cfg(windows)]
const MAX_VALIDATE_NODES: usize = 120_000;

fn ordinary_component(name: &str) -> bool {
    if name.is_empty() || name.ends_with([' ','.']) || name.chars().any(|c|
        c.is_control() || r#"\/:*?"<>|"#.contains(c)
        || ('\u{202a}'..='\u{202e}').contains(&c) || ('\u{2066}'..='\u{2069}').contains(&c)) {
        return false;
    }
    let base = name.split('.').next().unwrap_or("").trim_end_matches(' ').to_ascii_uppercase();
    !matches!(base.as_str(), "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$" | "CLOCK$")
        && !base.strip_prefix("COM").or_else(|| base.strip_prefix("LPT")).is_some_and(|v|
            v.chars().count() == 1 && v.chars().all(|c| c.is_ascii_digit() || matches!(c,'¹'|'²'|'³')))
}

#[cfg(windows)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Live {
    volume: u32,
    frn: u64,
    attrs: u32,
    links: u32,
    bytes: u64,
    created: i64,
    written: i64,
    changed: i64,
}
#[cfg(windows)]
impl Live {
    fn directory(self) -> bool { self.attrs & 0x10 != 0 }
    fn identity(self) -> (u32, u64) { (self.volume, self.frn) }
}

#[cfg(windows)]
fn open_live(path: &Path, pin: bool) -> Res<(fs::File, Live)> {
    use std::{mem::size_of, os::windows::{fs::OpenOptionsExt, io::AsRawHandle}};
    use windows_sys::Win32::Storage::FileSystem::*;
    let file = fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | if pin { 0 } else { FILE_SHARE_DELETE })
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL)
        .open(path).map_err(|_| CHANGED)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    let mut basic = FILE_BASIC_INFO::default();
    // SAFETY: only live metadata handles and initialized, sized output structs.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
        || unsafe { GetFileInformationByHandleEx(file.as_raw_handle(), FileBasicInfo,
            (&mut basic as *mut FILE_BASIC_INFO).cast(), size_of::<FILE_BASIC_INFO>() as u32) } == 0
        || info.dwFileAttributes != basic.FileAttributes
        || info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(CHANGED.into());
    }
    let join = |a:u32,b:u32| (u64::from(a) << 32)|u64::from(b);
    let live = Live {
        volume: info.dwVolumeSerialNumber, frn: join(info.nFileIndexHigh, info.nFileIndexLow),
        attrs: info.dwFileAttributes, links: info.nNumberOfLinks,
        bytes: join(info.nFileSizeHigh, info.nFileSizeLow),
        created: basic.CreationTime, written: basic.LastWriteTime, changed: basic.ChangeTime,
    };
    if live.frn == 0 || live.created <= 0 || live.written <= 0 || live.changed <= 0 {
        return Err(CHANGED.into());
    }
    Ok((file, live))
}

#[cfg(windows)]
fn action_path(tree: &Tree, id:usize) -> Res<PathBuf> {
    use std::path::{Component, Prefix};
    let mut cur = id;
    let mut count = 0;
    while let Some(parent) = tree.nodes.get(cur).filter(|n|!n.gone).ok_or(CHANGED)?.parent {
        let node=&tree.nodes[cur];
        if parent >= cur || !node.name.to_str().is_some_and(ordinary_component) || count > 1024 {
            return Err(CHANGED.into());
        }
        count+=1;
        cur=parent;
    }
    if cur != 0 || id == 0 { return Err(CHANGED.into()); }
    let path = tree.path(id)?;
    let mut c = path.components();
    if !matches!(c.next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
        || c.next()!=Some(Component::RootDir)
        || !c.all(|x| matches!(x, Component::Normal(s) if s.to_str().is_some_and(ordinary_component)))
        || !path.starts_with(&tree.root) || !disks::recycles(&path) {
        return Err(CHANGED.into());
    }
    Ok(path)
}

#[cfg(windows)]
fn confirm_protection(tree:&Tree, id:usize, path:&Path, guards:&Guards, live:Live, file:&fs::File, volume:u32) -> Res<()> {
    let expected=tree.nodes.get(id).ok_or(CHANGED)?;
    if let Some(why)=guards.reason(tree,id,path) {return Err(why.into());}
    if let Some(reason) = attr_reason(live.attrs & UNSAFE_LIVE, false) {
        return Err(reason.into());
    }
    if live.volume!=volume || (!live.directory() && live.links!=1) {
        return Err(PROTECTED.into());
    }
    if tree.mft {
        // The complete sequence-bearing FRN and recorded NTFS volume identity
        // also catch substitution by a same-size file after the scan.
        if tree.mft_volume!=Some(volume) || expected.mft_id!=live.frn
            || expected.stamp.dir!=live.directory()
            || (!live.directory() && expected.mft_size_known && expected.stamp.len!=live.bytes)
            || (expected.stamp.attrs & !0x80)!=(live.attrs & !0x80) {
            return Err(CHANGED.into());
        }
    } else if crate::scanner::Stamp::read(&file.metadata().map_err(|_|CHANGED)?)!=expected.stamp {
        return Err(CHANGED.into());
    }
    Ok(())
}

#[cfg(windows)]
type Pinned = Vec<(fs::File,(u32,u64))>;
#[cfg(windows)]
fn pin_ancestors(tree:&Tree,id:usize,path:&Path)->Res<Pinned>{
    use std::collections::HashMap;
    let mut wanted=HashMap::new();
    let mut path_of_node=path.to_owned();
    let mut cur=tree.nodes[id].parent.ok_or(CHANGED)?;
    while path_of_node.pop() {
        wanted.insert(path_of_node.clone(),tree.nodes[cur].mft_id);
        match tree.nodes[cur].parent {
            Some(parent) if parent<cur=>cur=parent,
            None=>break,
            _=>return Err(CHANGED.into()),
        }
    }
    let parent=path.parent().ok_or(CHANGED)?;
    let mut chain:Vec<_>=parent.ancestors().filter(|p|p.is_absolute()).collect();
    chain.reverse();
    let mut held=Vec::new();
    let mut volume=None;
    for ancestor in chain {
        let (file,live)=open_live(ancestor,true)?;
        let is_volume_root=ancestor.parent().is_none();
        let disallowed=if is_volume_root {UNSAFE_LIVE & !0x4} else {UNSAFE_LIVE};
        if !live.directory() || live.attrs&disallowed!=0 || volume.is_some_and(|v|v!=live.volume) {
            return Err(CHANGED.into());
        }
        if tree.mft {
            if tree.mft_volume!=Some(live.volume) {return Err(CHANGED.into());}
            if let Some(&expected)=wanted.get(ancestor) {
                if expected!=live.frn {return Err(CHANGED.into());}
            }
        }
        volume=Some(live.volume);
        held.push((file,live.identity()));
    }
    if held.is_empty() || dunce::canonicalize(path).map_err(|_|CHANGED)?!=path {
        return Err(CHANGED.into());
    }
    Ok(held)
}

#[cfg(windows)]
fn snapshot(tree:&Tree,id:usize,path:&Path,guards:&Guards,volume:u32)->Res<std::collections::HashMap<usize, Live>>{
    use std::{collections::HashMap, rc::Rc};
    struct Anchor { _file:fs::File, _parent:Option<Rc<Anchor>> }
    let mut remaining=vec![(id,path.to_owned(),None)];
    let mut saved=HashMap::new();
    while let Some((at,p,anchor))=remaining.pop() {
        if saved.len()>=MAX_VALIDATE_NODES {return Err("文件夹过大，不能完整安全核对。请尝试更小的范围。".into());}
        let expected=tree.nodes.get(at).filter(|n|!n.gone).ok_or(CHANGED)?;
        let (file,live)=open_live(&p,expected.stamp.dir)?;
        confirm_protection(tree,at,&p,guards,live,&file,volume)?;
        if saved.insert(at,live).is_some(){return Err(CHANGED.into());}
        if !live.directory(){continue;}
        let anchored=Rc::new(Anchor{_file:file,_parent:anchor});
        let mut children=HashMap::new();
        if expected.children.len().saturating_add(remaining.len()).saturating_add(saved.len())>MAX_VALIDATE_NODES {
            return Err("文件夹过大，不能完整安全核对。请尝试更小的范围。".into());
        }
        for &child in &expected.children {
            let n=tree.nodes.get(child).filter(|n|!n.gone && n.parent==Some(at) && child>at).ok_or(CHANGED)?;
            if !n.name.to_str().is_some_and(ordinary_component) || children.insert(n.name.clone(),child).is_some() {
                return Err(CHANGED.into());
            }
        }
        for disk_child in fs::read_dir(&p).map_err(|_|INCOMPLETE)? {
            use std::os::windows::fs::MetadataExt;
            let entry=disk_child.map_err(|_|INCOMPLETE)?;
            // Windows DirEntry metadata comes from the directory enumeration.
            // Unlike raw NTFS EA flags, a recall flag reported here is unsafe.
            let attrs=entry.metadata().map_err(|_|INCOMPLETE)?.file_attributes();
            if let Some(reason)=attr_reason(attrs & UNSAFE_LIVE, true) {
                return Err(reason.into());
            }
            let child=children.remove(&entry.file_name()).ok_or(CHANGED)?;
            remaining.push((child,entry.path(),Some(anchored.clone())));
        }
        if !children.is_empty() {return Err(CHANGED.into());}
    }
    Ok(saved)
}

#[cfg(windows)]
fn validate_listed_attrs(path: &Path) -> Res<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::{Foundation::INVALID_HANDLE_VALUE, Storage::FileSystem::{
        FindClose, FindFirstFileW, WIN32_FIND_DATAW,
    }};
    // Exact path, no wildcard and no file-data open. RECALL_ON_OPEN is
    // reported by enumeration, so check it before resolving/opening a target.
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut data = WIN32_FIND_DATAW::default();
    let handle = unsafe { FindFirstFileW(wide.as_ptr(), &mut data) };
    if handle == INVALID_HANDLE_VALUE { return Err(CHANGED.into()); }
    unsafe { FindClose(handle); }
    if let Some(reason) = attr_reason(data.dwFileAttributes & UNSAFE_LIVE, false) {
        return Err(reason.into());
    }
    Ok(())
}

#[cfg(all(windows, test))]
pub(crate) fn verify_preflight_readonly(tree: &Tree, id: usize) -> Res<usize> {
    let path = action_path(tree,id).map_err(|e| format!("action path: {e}"))?;
    let guards = Guards::new(&tree.root);
    if let Some(why) = guards.reason(tree,id,&path) { return Err(why.into()); }
    validate_listed_attrs(&path)?;
    let pinned = pin_ancestors(tree,id,&path).map_err(|e| format!("pin ancestors: {e}"))?;
    let volume = pinned.first().ok_or(CHANGED)?.1.0;
    Ok(snapshot(tree,id,&path,&guards,volume)?.len())
}

#[cfg(windows)]
fn recycle_checked(
    tree:&mut Tree,id:usize,
    confirm:impl FnOnce(&str)->bool,
    move_to_bin:impl FnOnce(&Path)->Res<()>,
)->Res<bool>{
    let path=action_path(tree,id)?;
    let guards=Guards::new(&tree.root);
    if let Some(why)=guards.reason(tree,id,&path){return Err(why.into());}
    validate_listed_attrs(&path)?;
    let before=pin_ancestors(tree,id,&path)?;
    let volume=before.first().ok_or(CHANGED)?.1.0;
    let first=snapshot(tree,id,&path,&guards,volume)?;
    // Some NTFS files keep the unnamed stream in an extension record.
    // Never report their unindexed size as zero in the confirmation.
    let (files, bytes) = first.values().filter(|entry| !entry.directory())
        .fold((0u64, 0u64), |(n, bytes), entry| (n+1, bytes.saturating_add(entry.bytes)));
    let message=format!("移入回收站？\n\n{}\n\n共 {} 个文件 · {} 字节（逻辑大小）\n回收站仍占用磁盘空间。不会自动清空或永久删除。",path.display(),files,bytes);
    if !confirm(&message){return Ok(false);}
    validate_listed_attrs(&path)?;
    let second=pin_ancestors(tree,id,&path)?;
    if before.iter().map(|(_,id)|id).ne(second.iter().map(|(_,id)|id))
        || first!=snapshot(tree,id,&path,&guards,volume)? || !disks::recycles(&path) {
        return Err(CHANGED.into());
    }
    let (_,last)=open_live(&path,false)?;
    if Some(&last)!=first.get(&id) {return Err(CHANGED.into());}
    // Native Shell accepts a path, not a pre-opened file. Keep ancestors pinned
    // through the operation, but let Shell obtain delete sharing on the item.
    let result=apply_move(tree,id,&path,move_to_bin);
    drop((before,second));
    result
}

pub fn recycle(tree: &mut Tree, id: usize, owner: isize) -> Res<bool> {
    if !crate::mft::can_modify() {return Err(PROTECTED.into());}
    #[cfg(windows)]
    {
        if tree.mft && (!crate::mft::is_elevated() || !crate::mft::eligible_root(&tree.root)) {
            return Err(CHANGED.into());
        }
        // Pinned trash uses ITransferSource::RecycleItem. No permanent fallback.
        recycle_checked(tree,id,|message|confirmed(owner,message), |target|
            trash::delete(target).map_err(|_|"系统未能将该项目放入回收站，未尝试永久删除。".into()))
    }
    #[cfg(not(windows))]
    { let _=(tree,id,owner); Err(UNSUPPORTED.into()) }
}

fn apply_move(
    tree: &mut Tree,
    id: usize,
    path: &Path,
    move_to_bin: impl FnOnce(&Path) -> Res<()>,
) -> Res<bool> {
    move_to_bin(path)?;
    if !matches!(fs::symlink_metadata(path),Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
        return Err("回收后未能确认原路径已消失，请重新扫描。".into());
    }
    let parent = tree.nodes[id].parent;
    tree.remove(id)?;
    // A recycle changes the parent directory timestamp, not its identity. Update only that
    // field; later folder moves still re-enumerate and validate every remaining entry.
    if let (Some(parent), Some(dir)) = (parent, path.parent()) {
        if let Ok(now) = inspect(dir) {
            let mut prior = tree.nodes[parent].stamp.clone();
            prior.modified = now.modified;
            if prior == now {
                tree.nodes[parent].stamp = prior
            }
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::scan;
    use std::sync::atomic::AtomicBool;
    fn guards() -> Guards {
        Guards {
            scopes: vec!["d:\\prod\\sysdir".into()],
            home: Some("c:\\users\\demo".into()),
            fixed: true,
        }
    }
    #[test]
    #[cfg(windows)]
    fn known_paths_and_ancestors_are_blocked() {
        let g = guards();
        for path in [
            r"C:\",
            r"C:\wINdows\Fonts",
            r"C:\Program Files\X",
            r"D:\$RECYCLE.BIN\123",
            r"C:\Users",
            r"C:\Users\demo",
            r"C:\Users\demo\AppData\Local",
            r"D:\prod",
            r"D:\prod\sysdir\app",
        ] {
            assert!(g.protect_path(Path::new(path)).is_some(), "{path}");
        }
        assert_eq!(
            g.protect_path(Path::new(r"C:\Users\demo\Downloads\Windows notes.pdf")),
            None
        );
        assert_eq!(g.protect_path(Path::new(r"D:\prod\sysdir_more")), None);
        assert_eq!(g.protect_path(Path::new(r"C:\Riot Games\PBE\Engine\ThirdParty\Windows\lib.dll")), None);
        assert!(g.protect_path(Path::new(r"D:\WINDOWS\lib.dll")).is_some());
        assert!(g.protect_path(Path::new(r"\\?\C:\Windows\lib.dll")).is_some());
        let mut nonfixed = guards();
        nonfixed.fixed = false;
        assert_eq!(
            nonfixed.protect_path(Path::new(r"E:\file.txt")),
            Some(UNSUPPORTED)
        );
    }
    #[test]
    fn rejects_changed_folder_and_unknown_ids_without_recycling() {
        // Avoid the AppData denylist: the guard should accept this subtree before mutation.
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        fs::create_dir_all(&target).unwrap();
        let dir = tempfile::tempdir_in(target).unwrap();
        let p = dir.path().join("test");
        fs::create_dir(&p).unwrap();
        fs::write(p.join("a"), b"old").unwrap();
        let mut t = scan(dir.path(), "test", &AtomicBool::new(false), &|_| {}).unwrap();
        assert!(verify_chain(&t, usize::MAX).is_err());
        let id = t.nodes[0].children[0];
        assert!(guards().reason(&t, 0, &t.root).is_some());
        check_contents(&t, id, &p, &guards()).expect("unchanged synthetic folder");
        fs::write(p.join("new"), b"new").unwrap();
        // Even if the root timestamp matched, the unexpected child still blocks the operation.
        t.nodes[id].stamp = inspect(&p).unwrap();
        assert_eq!(check_contents(&t, id, &p, &guards()).unwrap_err(), CHANGED);
        assert!(p.join("new").exists());
    }
    #[test]
    #[cfg(windows)]
    fn file_and_folder_ids_and_shell_parsing_are_stable() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("中文 空格,测试参考.txt");
        fs::write(&file, b"fixture").unwrap();
        let tree = scan(d.path(), "ids", &AtomicBool::new(false), &|_| {}).unwrap();
        let item = verify_chain(&tree, tree.nodes[0].children[0]).unwrap();
        let id = identity(&item).unwrap();
        assert_eq!(id, identity(&item).unwrap());
        assert_ne!(id, identity(d.path()).unwrap());
        shell_item(&item, false).unwrap();
        shell_item(d.path(), false).unwrap();
        fs::write(&file, b"changed size").unwrap();
        assert!(verify_chain(&tree, tree.nodes[0].children[0]).is_err());
    }

    #[test]
    #[cfg(windows)]
    #[ignore = "Explicit opt-in: recycle exactly one new marker created inside this project's target directory"]
    fn recycle_only_the_generated_marker_and_commit_snapshot() {
        use std::io::Write;
        assert_eq!(
            std::env::var("FANGCUN_QA_RECYCLE_NEW_MARKER").as_deref(),
            Ok("yes")
        );
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        let target = crate::scanner::checked_root(&target).expect("ordinary local project target");
        assert!(
            disks::recycles(&target),
            "a writable fixed NTFS test volume is required"
        );
        let uuid = uuid::Uuid::new_v4().to_string();
        let dir = target.join(format!("fangcun-proof-{uuid}"));
        fs::create_dir(&dir).expect("exclusive new test directory");
        assert_eq!(crate::scanner::checked_root(&dir).unwrap(), dir);
        let file = dir.join(format!("Fangcun-test-only-{uuid}.dat"));
        let content = [0x6au8; 1777];
        {
            let mut marker = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&file)
                .unwrap();
            marker.write_all(&content).unwrap();
            marker.sync_all().unwrap();
        }
        let original = identity(&file).unwrap();
        let mut tree = scan(&dir, "local-proof", &AtomicBool::new(false), &|_| {}).unwrap();
        assert_eq!((tree.nodes[0].files, tree.nodes[0].bytes), (1, 1777));
        assert_eq!(tree.nodes[0].children.len(), 1);
        let id = tree.nodes[0].children[0];
        let guards = Guards::new(&tree.root);
        assert_eq!(guards.reason(&tree, id, &file), None);
        assert_eq!(verify_chain(&tree, id).unwrap(), file);
        check_contents(&tree, id, &file, &guards).unwrap();
        // Exercise the real recycle-only / postcondition / tree-commit path, not the UI dialog.
        // No test-supplied path, neither a fallback nor any access to other Recycle Bin items.
        let committed = apply_move(&mut tree, id, &file, |candidate| {
            assert_eq!(candidate, file.as_path());
            assert_eq!(candidate.parent(), Some(dir.as_path()));
            assert_eq!(fs::read(candidate).unwrap(), content);
            assert_eq!(identity(candidate).unwrap(), original);
            assert!(disks::recycles(candidate));
            trash::delete(candidate).map_err(|err| err.to_string())
        })
        .unwrap();
        assert!(committed);
        assert!(
            matches!(fs::symlink_metadata(&file),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
        );
        assert!(tree.path(id).is_err());
        assert_eq!((tree.nodes[0].files, tree.nodes[0].bytes), (0, 0));
        assert!(tree.nodes[0].children.is_empty());
        println!("Windows recycle-only call succeeded; generated marker bytes 1777 -> 0; snapshot files 1 -> 0; no bin listing");
    }

    #[cfg(windows)]
    #[test]
    fn layout_locator_is_strictly_read_only_and_rejects_stale_or_unsafe_paths() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("read-only.bin");
        fs::write(&file, b"fixture").unwrap();
        let mut tree = scan(dir.path(), "locate", &AtomicBool::new(false), &|_| {}).unwrap();
        tree.mft = true;
        let id = tree.nodes[0].children[0];
        tree.nodes[id].stamp.created = None;
        tree.nodes[id].stamp.modified = None;
        assert_eq!(
            inspect_locator(&tree, id).unwrap(),
            dunce::canonicalize(&file).unwrap()
        );
        assert!(verify_chain(&tree, id).is_err());
        assert!(inspect_locator(&tree, 0).is_err());
        assert!(inspect_locator(&tree, usize::MAX).is_err());
        let original = tree.nodes[id].name.clone();
        tree.nodes[id].name = r"..\escape".into();
        assert!(inspect_locator(&tree, id).is_err());
        tree.nodes[id].name = original;
        fs::write(&file, b"size changed").unwrap();
        assert!(inspect_locator(&tree, id).is_err());
    }

    #[test]
    fn failure_or_missing_postcondition_keeps_the_original_tree() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("synthetic.txt");
        fs::write(&path, b"fixture").unwrap();
        let mut tree = scan(dir.path(), "fail", &AtomicBool::new(false), &|_| {}).unwrap();
        let id = tree.nodes[0].children[0];
        let path = tree.path(id).unwrap();
        assert!(apply_move(&mut tree, id, &path, |_| Err("unsupported".into())).is_err());
        assert!(apply_move(&mut tree, id, &path, |_| Ok(())).is_err());
        assert_eq!((tree.nodes[0].bytes, tree.nodes[0].files), (7, 1));
        assert!(tree.path(id).unwrap().exists());
        assert_eq!(fs::read(path).unwrap(), b"fixture");
    }
    #[test]
    fn incomplete_subtrees_are_never_actionable() {
        #[cfg(windows)]
        let d = trash_fixture();
        #[cfg(not(windows))]
        let d = tempfile::tempdir().unwrap();
        fs::create_dir(d.path().join("sub")).unwrap();
        let mut tree = scan(d.path(), "s", &AtomicBool::new(false), &|_| {}).unwrap();
        tree.nodes[1].skipped = 1;
        assert_eq!(
            guards().reason(&tree, 1, &tree.path(1).unwrap()),
            Some(INCOMPLETE)
        );
        tree.nodes[1].skipped = 0;
        tree.nodes[1].unsafe_child = 0x4;
        assert_eq!(
            guards().reason(&tree, 1, &tree.path(1).unwrap()),
            Some("含 SYSTEM 系统文件或目录")
        );
    }

    #[cfg(windows)]
    fn fixture_mft(dir:&Path)->Tree {
        let mut t=scan(dir,"mft-cleanup-test",&AtomicBool::new(false),&|_|{}).unwrap();
        let (_,root)=open_live(&t.root,false).unwrap();
        t.mft=true;
        t.mft_volume=Some(root.volume);
        for i in 0..t.nodes.len(){
            let p=t.path(i).unwrap();
            let (_,s)=open_live(&p,false).unwrap();
            t.nodes[i].mft_id=s.frn;
            t.nodes[i].stamp.created=None;
            t.nodes[i].stamp.modified=None;
        }
        t
    }
    #[cfg(windows)]
    fn trash_fixture()->tempfile::TempDir{
        let dir=Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        fs::create_dir_all(&dir).unwrap();
        tempfile::tempdir_in(dir).unwrap()
    }
    #[cfg(windows)]
    #[test]
    fn validated_mft_folder_can_commit_a_mock_recycle_with_no_timestamps(){
        let d=trash_fixture();
        let folder=d.path().join("recyclable");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("test-item.bin"),b"fixture").unwrap();
        let mut tree=fixture_mft(d.path());
        let id=tree.nodes[0].children[0];
        let dest=d.path().join("mock-recycle-destination");
        let target=tree.path(id).unwrap();
        let child=tree.nodes[id].children[0];
        tree.nodes[child].stamp.len=0;
        tree.nodes[child].mft_size_known=false;
        tree.nodes[child].bytes=0;
        tree.nodes[id].bytes=0;
        tree.nodes[0].bytes=0;
        assert_eq!(Guards::new(&tree.root).reason(&tree,id,&target),None);
        assert!(!recycle_checked(&mut tree,id,|prompt| {
            assert!(prompt.contains("7 字节"));
            false
        },|_|panic!("confirmation was declined")).unwrap());
        assert!(recycle_checked(&mut tree,id,|_|true,|p|{
            assert_eq!(p,target);
            fs::rename(p,&dest).map_err(|e|e.to_string())
        }).unwrap());
        assert_eq!(fs::read(dest.join("test-item.bin")).unwrap(),b"fixture");
        assert_eq!((tree.nodes[0].files,tree.nodes[0].bytes),(0,0));
        assert!(tree.path(id).is_err());
    }
    #[cfg(windows)]
    #[test]
    fn live_mft_allows_hidden_readonly_child_but_not_system_child() {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::SetFileAttributesW;
        let dir = trash_fixture();
        let folder = dir.path().join("games");
        fs::create_dir(&folder).unwrap();
        let file = folder.join("fixture.bin");
        fs::write(&file, b"fixture").unwrap();
        let wide: Vec<u16> = file.as_os_str().encode_wide().chain(Some(0)).collect();
        assert_ne!(unsafe { SetFileAttributesW(wide.as_ptr(), 0x23) }, 0);
        let tree = fixture_mft(dir.path());
        let id = tree.nodes[0].children[0];
        let outcome = verify_preflight_readonly(&tree, id);
        assert_ne!(unsafe { SetFileAttributesW(wide.as_ptr(), 0x24) }, 0);
        // A SYSTEM child added after the scan must be caught by live validation.
        let blocked = verify_preflight_readonly(&tree, id);
        assert_ne!(unsafe { SetFileAttributesW(wide.as_ptr(), 0x20) }, 0);
        assert_eq!(outcome.unwrap(), 2);
        assert_eq!(blocked.unwrap_err(), "含 SYSTEM 系统文件或目录");
        assert!(file.exists());
    }

    #[cfg(windows)]
    #[test]
    fn mft_rejects_same_size_replacement_during_confirmation(){
        let d=trash_fixture();
        let target=d.path().join("original.bin");
        fs::write(&target,b"old").unwrap();
        let mut tree=fixture_mft(d.path());
        let id=tree.nodes[0].children[0];
        let backup=d.path().join("mock-unmoved-backup");
        assert!(recycle_checked(&mut tree,id,|_| {
            fs::rename(&target,&backup).unwrap();
            fs::write(&target,b"new").unwrap();
            true
        },|_|panic!("stale FRN must never reach recycle")).is_err());
        assert_eq!(fs::read(target).unwrap(),b"new");
        assert_eq!(fs::read(backup).unwrap(),b"old");
        assert!(tree.path(id).is_ok());
    }
    #[cfg(windows)]
    #[test]
    fn mft_rejects_hardlinks_unknown_children_changed_volume_and_system_leaves(){
        let d=trash_fixture();
        let folder=d.path().join("folder");
        fs::create_dir(&folder).unwrap();
        let target=folder.join("child.bin");
        fs::write(&target,b"safe").unwrap();
        let mut t=fixture_mft(d.path());
        let id=t.nodes[0].children[0];
        let child=t.nodes[id].children[0];
        let fresh=|_:&str|panic!("preflight must fail");
        let mock=|_:&Path|panic!("blocked");
        let volume=t.mft_volume;
        t.mft_volume=Some(volume.unwrap()^1);
        assert!(recycle_checked(&mut t,id,fresh,mock).is_err());
        t.mft_volume=volume;
        t.nodes[child].stamp.attrs|=4;
        assert!(recycle_checked(&mut t,id,fresh,mock).is_err());
        t.nodes[child].stamp.attrs&=!4;
        let other=d.path().join("hardlinked-synthetic.bin");
        fs::hard_link(&target,&other).unwrap();
        assert!(recycle_checked(&mut t,id,fresh,mock).is_err());
        fs::remove_file(&other).unwrap();
        fs::write(folder.join("unindexed.bin"),b"unknown").unwrap();
        assert!(recycle_checked(&mut t,id,fresh,mock).is_err());
        assert_eq!(fs::read(target).unwrap(),b"safe");
        assert!(folder.join("unindexed.bin").is_file());
    }
    #[cfg(windows)]
    #[test]
    fn indexed_mft_ancestor_must_still_have_the_same_frn(){
        let d=trash_fixture();
        let folder=d.path().join("folder");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("child.bin"),b"data").unwrap();
        let mut t=fixture_mft(d.path());
        let id=t.nodes[0].children[0];
        let child=t.nodes[id].children[0];
        t.nodes[id].mft_id^=1<<48;
        assert!(recycle_checked(&mut t,child,|_|panic!("wrong parent identity"),|_|panic!("blocked")).is_err());
    }


    #[cfg(windows)]
    #[test]
    fn profile_scope_protects_home_and_its_ancestors_but_not_downloads(){
        let root=trash_fixture();
        let home=root.path().join("Relocated Test Profile");
        let downloads=home.join("Downloads");
        fs::create_dir_all(&downloads).unwrap();
        let mut guards=guards();
        let casing=home.with_file_name("relocated test profile");
        guards.home=Some(protected_home(&casing));
        assert!(guards.protect_path(root.path()).is_some());
        assert!(guards.protect_path(&home).is_some());
        assert_eq!(guards.protect_path(&downloads.join("normal.bin")),None);
        assert_eq!(protected_home(Path::new(r"X:\nonexistent\profile")),r"x:\nonexistent\profile");
    }

}
