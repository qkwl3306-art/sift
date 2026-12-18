#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod bin;
mod cleaner;
mod junk;
mod radar;
mod disks;
mod elevation;
mod mft;
mod scanner;
mod advisor;
mod ai_advice;
mod ai_bridge;

use scanner::{Res, Tree, PAGE};
use serde::Serialize;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard,
    },
    time::Instant,
};
use tauri::{Emitter, Manager, State, WebviewWindowBuilder};

const STALE: &str = "扫描结果已过期，请重新扫描。";
const BUSY: &str = "正在处理上一个请求，请稍候。";

#[derive(Default)]
struct Session(Mutex<Inner>);
#[derive(Default)]
struct Inner {
    volumes: HashMap<String, PathBuf>,
    picked: Option<(String, PathBuf)>,
    job: Option<(String, Arc<AtomicBool>)>,
    tree: Option<Tree>,
    junk: Option<(String, junk::Catalog)>,
    diagnostics: Option<ScanDiagnostics>,
    restarting: bool,
}
impl Session {
    fn access(&self) -> Res<MutexGuard<'_, Inner>> {
        let state = self.0.try_lock().map_err(|_| BUSY.to_string())?;
        if state.restarting {
            return Err(BUSY.into());
        }
        Ok(state)
    }
}
impl Inner {
    fn source(&self, id: &str) -> Res<PathBuf> {
        self.volumes
            .get(id)
            .or_else(|| {
                self.picked
                    .as_ref()
                    .filter(|(key, _)| key == id)
                    .map(|(_, path)| path)
            })
            .cloned()
            .ok_or_else(|| "位置已变更，请重新选择。".into())
    }
    fn snapshot(&mut self, run_id: &str) -> Res<&mut Tree> {
        if self.job.is_some() {
            return Err(BUSY.into());
        }
        self.tree
            .as_mut()
            .filter(|t| t.run_id == run_id)
            .ok_or_else(|| STALE.into())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: usize,
    name: String,
    dir: bool,
    bytes: u64,
    files: u64,
    skipped: u64,
    protected: Option<&'static str>,
    advice: advisor::Advice,
}
#[derive(Serialize)]
struct Crumb {
    id: usize,
    name: String,
}
#[derive(Clone, Debug, Default, Serialize)]
struct ScanDiagnostics {
    fallback_reason: Option<String>,
    index_read_ms: Option<f64>,
    tree_build_ms: Option<f64>,
    first_screen_ms: Option<f64>,
    mft_attempt_ms: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Directory {
    run_id: String,
    directory_id: usize,
    path: String,
    crumbs: Vec<Crumb>,
    bytes: u64,
    files: u64,
    skipped: u64,
    elapsed_ms: u64,
    mft: bool,
    fallback: bool,
    diagnostics: Option<ScanDiagnostics>,
    elevated: bool,
    count: usize,
    offset: usize,
    page_size: usize,
    rows: Vec<Item>,
    tiles: Vec<Item>,
}

fn page(tree: &Tree, id: usize, offset: usize) -> Res<Directory> {
    let base = tree.path(id)?;
    let n = &tree.nodes[id];
    if !n.stamp.dir {
        return Err("请选择文件夹。".into());
    }
    let elevated = mft::is_elevated();
    let locked = mutation_block_reason(mft::can_modify());
    let guards = locked.is_none().then(|| cleaner::Guards::new(&tree.root));
    let mut advice_budget = 2000;
    let mut slice = |start: usize| -> Vec<Item> {
        n.children
            .iter()
            .skip(start)
            .take(PAGE)
            .map(|&id| {
                let item = &tree.nodes[id];
                let path = base.join(&item.name);
                let protected = locked.or_else(|| {
                    guards
                        .as_ref()
                        .and_then(|g| g.reason(tree, id, &path))
                });
                Item {
                    id,
                    name: item.name.to_string_lossy().into_owned(),
                    dir: item.stamp.dir,
                    bytes: item.bytes,
                    files: item.files,
                    skipped: item.skipped,
                    protected,
                    advice: advisor::advise(tree, id, &path, protected, &mut advice_budget),
                }
            })
            .collect()
    };
    let count = n.children.len();
    let offset = offset.min(count.saturating_sub(1)) / PAGE * PAGE;
    let mut crumbs = vec![];
    let mut ix = Some(id);
    while let Some(i) = ix {
        crumbs.push(Crumb {
            id: i,
            name: tree.nodes[i].name.to_string_lossy().into_owned(),
        });
        ix = tree.nodes[i].parent;
    }
    crumbs.reverse();
    Ok(Directory {
        run_id: tree.run_id.clone(),
        directory_id: id,
        path: base.to_string_lossy().into_owned(),
        crumbs,
        bytes: n.bytes,
        files: n.files,
        skipped: n.skipped,
        elapsed_ms: tree.elapsed_ms,
        mft: tree.mft,
        fallback: tree.fallback,
        diagnostics: None,
        elevated,
        count,
        offset,
        page_size: PAGE,
        rows: slice(offset),
        tiles: if offset == 0 { vec![] } else { slice(0) },
    })
}

async fn work<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| "后台任务异常结束，请重试。")?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VolumeCard {
    #[serde(flatten)]
    volume: disks::Volume,
    elevated: bool,
    fast_capable: bool,
}

fn mutation_block_reason(verified_token: bool) -> Option<&'static str> {
    (!verified_token).then_some("无法核验 Windows 安全权限，回收操作已禁用")
}

#[tauri::command]
async fn restart_elevated(app: tauri::AppHandle, state: State<'_, Session>) -> Res<()> {
    {
        let mut session = state.access()?;
        if session.tree.is_some() || session.job.is_some() || session.restarting {
            return Err(BUSY.into());
        }
        if mft::is_elevated() || !session.volumes.values().any(|p| mft::eligible_root(p)) {
            return Err("当前没有可启用极速模式的本地 NTFS 卷。".into());
        }
        session.restarting = true;
    }
    // Never pass paths, launch arguments or a pending scan through the UAC boundary.
    // A rejected prompt keeps the current process and its normal access level intact.
    match work(elevation::restart).await {
        Ok(()) => {
            app.exit(0);
            Ok(())
        }
        Err(message) => {
            state.0.lock().map_err(|_| BUSY)?.restarting = false;
            Err(message)
        }
    }
}

#[tauri::command]
async fn list_disks(state: State<'_, Session>) -> Res<Vec<VolumeCard>> {
    let (elevated, disks) = work(|| {
        let drives = disks::enumerate()
            .into_iter()
            .map(|(path, vol)| {
                let eligible = mft::eligible_root(&path);
                (path, vol, eligible)
            })
            .collect::<Vec<_>>();
        Ok((mft::is_elevated(), drives))
    })
    .await?;
    let mut state = state.access()?;
    // Retain the same ID on refresh only for mounts still present.
    let previous = std::mem::take(&mut state.volumes);
    Ok(disks
        .into_iter()
        .map(|(path, mut volume, fast_capable)| {
            if let Some((id, _)) = previous.iter().find(|(_, p)| **p == path) {
                volume.id = id.clone()
            }
            state.volumes.insert(volume.id.clone(), path);
            VolumeCard {
                volume,
                elevated,
                fast_capable,
            }
        })
        .collect())
}

#[derive(Serialize)]
struct Selected {
    id: String,
    mount: String,
}
#[tauri::command]
async fn choose_folder(
    state: State<'_, Session>,
    window: tauri::WebviewWindow,
) -> Res<Option<Selected>> {
    if state.access()?.job.is_some() {
        return Err(BUSY.into());
    }
    let selected = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .set_title("选择扫描文件夹")
        .pick_folder()
        .await;
    let Some(selected) = selected else {
        return Ok(None);
    };
    let path = selected.path().to_path_buf();
    let path = work(move || {
        if !disks::local(&path) {
            return Err("请从本地磁盘选择目录。".into());
        }
        let p = scanner::checked_root(&path)?;
        if !disks::local(&p) {
            return Err("不能扫描网络或虚拟重定向路径。".into());
        }
        Ok(p)
    })
    .await?;
    let id = uuid::Uuid::new_v4().to_string();
    let mount = path.to_string_lossy().into_owned();
    state.access()?.picked = Some((id.clone(), path));
    Ok(Some(Selected { id, mount }))
}

#[tauri::command]
async fn scan(
    app: tauri::AppHandle,
    state: State<'_, Session>,
    root_id: String,
    run_id: String,
) -> Res<Directory> {
    if uuid::Uuid::parse_str(&run_id).is_err() {
        return Err("任务标识无效。".into());
    }
    let token = Arc::new(AtomicBool::new(false));
    let source = {
        let mut state = state.access()?;
        if state.job.is_some() {
            return Err(BUSY.into());
        }
        if state.tree.as_ref().is_some_and(|t| t.run_id == run_id) {
            return Err(STALE.into());
        }
        let path = state.source(&root_id)?;
        let explicit_drive = state.volumes.contains_key(&root_id);
        state.job = Some((run_id.clone(), token.clone()));
        state.diagnostics = None;
        (path, state.tree.take(), explicit_drive)
    };
    app.state::<ai_bridge::AiSession>().invalidate();
    let cancel = token.clone();
    let result = work(move || {
        let (path, previous, explicit_drive) = source;
        drop(previous);
        if !disks::local(&path) {
            return Err("不支持网络磁盘。".into());
        }
        let clock = Mutex::new(None::<Instant>);
        let emit = |mut p: scanner::Progress| {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            // An NTFS provider may fall back after having reported progress. Use
            // one final clock for both engines; no unthrottled terminal event.
            let Ok(mut last) = clock.lock() else {
                return;
            };
            if last.is_some_and(|at| at.elapsed() < scanner::PROGRESS_PERIOD) {
                return;
            }
            if let Some(ref mut part) = p.partial {
                part.truncate(PAGE);
            }
            let _ = app.emit_to("main", "scan:progress", p);
            *last = Some(Instant::now());
        };
        let mut diagnostics = ScanDiagnostics::default();
        let mut attempted = false;
        let fast = if !explicit_drive {
            diagnostics.fallback_reason = Some("请选择磁盘卡片以启动整盘 MFT；自选位置走普通扫描。".into());
            None
        } else if !mft::is_elevated() {
            diagnostics.fallback_reason = Some("未以管理员身份运行，使用普通扫描。".into());
            None
        } else if !mft::eligible_root(&path) {
            diagnostics.fallback_reason = Some("该位置不是受支持的本地固定 NTFS 卷根目录。".into());
            None
        } else {
            attempted = true;
            let started = Instant::now();
            let attempt = mft::try_scan(&path, &run_id, &cancel, &emit)?;
            diagnostics.mft_attempt_ms = Some(started.elapsed().as_secs_f64() * 1_000.0);
            match attempt {
                mft::Attempt::Ready { tree, index_read_ms, tree_build_ms } => {
                    diagnostics.index_read_ms = Some(index_read_ms);
                    diagnostics.tree_build_ms = Some(tree_build_ms);
                    Some(tree)
                }
                mft::Attempt::Fallback { reason, .. } => {
                    diagnostics.fallback_reason = Some(reason);
                    None
                }
            }
        };
        let mut tree = if let Some(tree) = fast {
            tree
        } else {
            let (mut ordinary, reading, building) = scanner::scan_timed(&path, &run_id, &cancel, &emit)?;
            ordinary.fallback = attempted;
            diagnostics.index_read_ms = Some(reading);
            diagnostics.tree_build_ms = Some(building);
            ordinary
        };
        let first_screen = Instant::now();
        tree.prepare_page(0, 0)?;
        // The immutable view token and the client-generated progress ID are independent.
        tree.run_id = uuid::Uuid::new_v4().to_string();
        let mut view = page(&tree, 0, 0)?;
        diagnostics.first_screen_ms = Some(first_screen.elapsed().as_secs_f64() * 1_000.0);
        view.diagnostics = Some(diagnostics.clone());
        Ok((tree, view, diagnostics))
    })
    .await;
    let mut session = state.0.lock().map_err(|_| BUSY)?;
    session.job = None;
    if token.load(Ordering::Relaxed) {
        return Err("CANCELLED".into());
    }
    let (tree, view, diagnostics) = result?;
    session.tree = Some(tree);
    session.diagnostics = Some(diagnostics);
    Ok(view)
}

#[tauri::command]
fn cancel_scan(state: State<'_, Session>, run_id: String) -> Res<()> {
    let state = state.access()?;
    if let Some((id, token)) = &state.job {
        if id == &run_id {
            token.store(true, Ordering::Relaxed);
            return Ok(());
        }
    }
    Err(STALE.into())
}

#[tauri::command]
async fn read_directory(
    app: tauri::AppHandle,
    run_id: String,
    directory_id: usize,
    offset: usize,
) -> Res<Directory> {
    work(move || {
        let session = app.state::<Session>();
        let mut access = session.access()?;
        let diagnostics = access.diagnostics.clone();
        let tree = access.snapshot(&run_id)?;
        let offset = tree.prepare_page(directory_id, offset)?;
        let mut view = page(tree, directory_id, offset)?;
        view.diagnostics = diagnostics;
        Ok(view)
    })
    .await
}
#[tauri::command]
async fn reveal(app: tauri::AppHandle, run_id: String, id: usize) -> Res<()> {
    work(move || {
        let session = app.state::<Session>();
        let mut access = session.access()?;
        cleaner::reveal(access.snapshot(&run_id)?, id)
    })
    .await
}
#[tauri::command]
async fn close_scan(app: tauri::AppHandle, run_id: String) -> Res<()> {
    work(move || {
        let session = app.state::<Session>();
        let mut guard = session.access()?;
        guard.snapshot(&run_id)?;
        let tree = guard.tree.take();
        app.state::<ai_bridge::AiSession>().invalidate();
        guard.picked = None;
        drop(guard);
        drop(tree);
        Ok(())
    })
    .await
}
#[tauri::command]
async fn recycle(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    run_id: String,
    id: usize,
) -> Res<bool> {
    #[cfg(windows)]
    let owner = window.hwnd().map_err(|_| "无法创建确认对话框。")?.0 as isize;
    #[cfg(not(windows))]
    let owner = {
        let _ = window;
        0
    };
    work(move || {
        let session = app.state::<Session>();
        let mut access = session.access()?;
        let tree = access.snapshot(&run_id)?;
        if let Some(reason) = mutation_block_reason(mft::can_modify()) {
            return Err(reason.into());
        }
        let moved = cleaner::recycle(tree, id, owner)?;
        if moved { app.state::<ai_bridge::AiSession>().invalidate(); }
        Ok(moved)
    })
    .await
}


#[tauri::command]
async fn radar_list(app: tauri::AppHandle, run_id: String, kind: radar::Kind, min_bytes: u64) -> Res<Vec<radar::Row>> {
    work(move || {
        let state = app.state::<Session>();
        let mut access = state.access()?;
        let tree = access.snapshot(&run_id)?;
        let blocked = mutation_block_reason(mft::can_modify());
        let guards = blocked.is_none().then(|| cleaner::Guards::new(&tree.root));
        radar::query(tree, kind, min_bytes, |id, path| {
            blocked.or_else(|| guards.as_ref().and_then(|g| g.reason(tree, id, path)))
        })
    }).await
}

fn native_owner(window: &tauri::WebviewWindow) -> Res<isize> {
    #[cfg(windows)]
    { Ok(window.hwnd().map_err(|_| "无法创建系统对话框。")?.0 as isize) }
    #[cfg(not(windows))]
    { let _ = window; Ok(0) }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JunkView {
    scan_id: String,
    candidates: Vec<junk::Candidate>,
    readonly: bool,
    warnings: Vec<String>,
    skipped: u64,
}

#[tauri::command]
async fn junk_scan(app: tauri::AppHandle, window: tauri::WebviewWindow, pick_developer_root: bool) -> Res<Option<JunkView>> {
    let root = if pick_developer_root {
        let Some(p) = rfd::AsyncFileDialog::new().set_parent(&window)
            .set_title("选择要检查的开发项目目录").pick_folder().await else {
                return Ok(None);
            };
        Some(p.path().to_owned())
    } else { None };
    work(move || {
        let state = app.state::<Session>();
        let mut access = state.access()?;
        if access.job.is_some() { return Err(BUSY.into()); }
        let catalog = junk::scan(root.as_deref(), &AtomicBool::new(false))?;
        let scan_id = uuid::Uuid::new_v4().to_string();
        let view = JunkView {
            scan_id: scan_id.clone(),
            candidates: catalog.candidates.clone(),
            readonly: !mft::can_modify(),
            warnings: catalog.warnings.clone(),
            skipped: catalog.skipped,
        };
        access.junk = Some((scan_id, catalog));
        Ok(Some(view))
    }).await
}

#[tauri::command]
async fn junk_recycle(app: tauri::AppHandle, window: tauri::WebviewWindow, scan_id: String, ids: Vec<String>) -> Res<junk::RecycleReport> {
    let owner = native_owner(&window)?;
    work(move || {
        let state = app.state::<Session>();
        let mut access = state.access()?;
        if let Some(reason) = mutation_block_reason(mft::can_modify()) {
            return Err(reason.into());
        }
        if access.job.is_some() { return Err(BUSY.into()); }
        let (_, catalog) = access.junk.as_ref().filter(|(token, _)| *token == scan_id)
            .ok_or("清理结果已过期，请重新扫描。")?;
        if ids.is_empty() || ids.len() > catalog.candidates.len() || ids.len() > 200 ||
            ids.iter().any(|id| uuid::Uuid::parse_str(id).is_err()) {
            return Err("请选择有效的清理项目。".into());
        }
        let ids_set = ids.iter().collect::<std::collections::HashSet<_>>();
        if ids_set.len() != ids.len() { return Err("清理项目重复。".into()); }
        let rows = catalog.candidates.iter().filter(|r| ids_set.contains(&r.id)).collect::<Vec<_>>();
        if rows.len() != ids.len() { return Err("清理项目已变化，请重新扫描。".into()); }
        let tmp = rows.iter().filter(|r| r.kind == "temp").count();
        let bytes = rows.iter().fold(0u64, |n, r| n.saturating_add(r.bytes));
        let message = format!("将选中项目移入回收站？\n\n用户临时文件：{tmp} 项\n开发缓存：{} 项\n共 {} 项，逻辑大小 {bytes} 字节。\n移入回收站不会立即释放这些空间。没有永久删除。", ids.len() - tmp, ids.len());
        if !cleaner::confirmed(owner, &message) {
            return Err("已取消，未移动任何项目。".into());
        }
        let (_, catalog) = access.junk.take().ok_or(STALE)?;
        let report = catalog.recycle(&ids)?;
        // Cleanup works on a separately verified scope. An existing analysis
        // may now be stale; reject its old IDs rather than silently reusing them.
        if !report.recycled_ids.is_empty() {
            access.tree = None;
            access.diagnostics = None;
        }
        Ok(report)
    }).await
}

#[tauri::command]
async fn bin_stats() -> Res<bin::Stats> { work(bin::stats).await }

#[tauri::command]
async fn bin_open(window: tauri::WebviewWindow) -> Res<()> {
    let owner = native_owner(&window)?;
    work(move || bin::open(owner)).await
}

#[tauri::command]
async fn bin_empty_confirmed(app: tauri::AppHandle, window: tauri::WebviewWindow) -> Res<bin::Stats> {
    let owner = native_owner(&window)?;
    work(move || {
        let session = app.state::<Session>();
        let access = session.access()?;
        if access.job.is_some() { return Err(BUSY.into()); }
        if let Some(reason) = mutation_block_reason(mft::can_modify()) {
            return Err(reason.into());
        }
        bin::empty_with_system_prompt(owner)
    }).await
}

fn main() {
    tauri::Builder::default()
        .manage(Session::default())
        .manage(ai_bridge::AiSession::default())
        .setup(|app| {
            let config = &app.config().app.windows[0];
            let mut builder = WebviewWindowBuilder::from_config(app, config)?;
            if std::env::args().any(|arg| arg == "--verify-home") {
                builder = builder.on_document_title_changed(|window, title| {
                    if matches!(title.as_str(), "Fangcun native smoke passed" | "Fangcun native smoke failed") {
                        let _ = window.set_title(&title);
                    }
                }).initialization_script(r#"
                    (() => {
                      if (location.origin !== 'https://tauri.localhost') return;
                      let tries = 0;
                      const timer = setInterval(async () => {
                        if (++tries > 120) {
                          clearInterval(timer); document.title = 'Fangcun native smoke failed'; return;
                        }
                        if (!document.querySelector('#root')?.childElementCount) return;
                        clearInterval(timer);
                        try {
                          const disks = await window.__TAURI_INTERNALS__.invoke('list_disks');
                          if (!Array.isArray(disks) || !disks.length) throw Error('No drives reported'); if (!['\u78c1\u76d8\u5206\u6790','\u5927\u6587\u4ef6\u96f7\u8fbe','\u5b89\u5168\u6e05\u7406'].every(x => document.body.innerText.includes(x))) throw Error('Primary tabs missing');
                          if (![...document.querySelectorAll('button')].some(x=>x.textContent.includes('AI \u8bbe\u7f6e'))) throw Error('AI settings missing');
                          const config = await window.__TAURI_INTERNALS__.invoke('ai_config');
                          if (config !== null && (!config || typeof config.has_key !== 'boolean' || 'api_key' in config)) throw Error('Invalid AI settings contract');
                          document.title = 'Fangcun native smoke passed';
                        } catch { document.title = 'Fangcun native smoke failed'; }
                      }, 100);
                    })();
                "#);
            }
            builder.on_navigation(|url| {
                    (url.host_str() == Some("tauri.localhost")
                        && url.scheme() == "https"
                        && url.port().is_none())
                        || (url.host_str() == Some("localhost") && url.scheme() == "tauri")
                        || (cfg!(debug_assertions)
                            && url.scheme() == "http"
                            && url.host_str() == Some("127.0.0.1")
                            && url.port() == Some(1420))
                })
                .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
                .build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_disks,
            restart_elevated,
            choose_folder,
            scan,
            cancel_scan,
            read_directory,
            reveal,
            recycle,
            close_scan,
            radar_list, junk_scan, junk_recycle, bin_stats, bin_open, bin_empty_confirmed,
            ai_bridge::ai_config, ai_bridge::ai_save, ai_bridge::ai_test, ai_bridge::ai_clear, ai_bridge::ai_identify
        ])
        .run(tauri::generate_context!())
        .expect("Sift could not start");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advisor_does_not_modify_guard_or_rank_contract() {
        let fixture = tempfile::tempdir_in(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target")).unwrap();
        for n in ["capture.mp4", "notes.pdf", "unknown.zzz"] {
            std::fs::write(fixture.path().join(n), b"fixture").unwrap();
        }
        let root = scanner::scan(fixture.path(),"advice", &AtomicBool::new(false), &|_|{}).unwrap();
        let p = page(&root, 0, 0).unwrap();
        let wire = serde_json::to_value(p).unwrap();
        assert_eq!(wire["count"], 3);
        for (name, level) in [("capture.mp4","caution"),("notes.pdf","keep"),("unknown.zzz","unknown")] {
            let row = wire["rows"].as_array().unwrap().iter().find(|r|r["name"]==name).unwrap();
            assert_eq!(row["advice"]["level"],level);
            assert_eq!(row["advice"]["source"],"rule");
            assert_eq!(row["protected"],serde_json::Value::Null);
        }
    }


    #[test]
    #[ignore = "Run in release to measure isolated offline adviser latency (synthetic tree)"]
    fn advisor_page_latency_fixture() {
        use scanner::{Node,Stamp};
        let mut tree = Tree { root:"C:/fixtures".into(),run_id:"latency".into(),nodes:vec![],
            elapsed_ms:0,mft:false,mft_volume:None,fallback:false };
        let stamp = |dir,len| Stamp { dir,len,modified:Some(std::time::UNIX_EPOCH),created:Some(std::time::UNIX_EPOCH),attrs:0,
            #[cfg(unix)]
            inode:(0,0),
        };
        tree.nodes.push(Node::new("fixtures".into(),None,stamp(true,0)));
        for row in 0..150 {
            let id=tree.nodes.len();
            tree.nodes.push(Node::new(format!("camera-{row}").into(),Some(0),stamp(true,0)));
            tree.nodes[0].children.push(id);
            for n in 0..(if row < 145 { 12 } else { 200 }) {
                let child=tree.nodes.len();
                tree.nodes.push(Node::new(format!("{n}.mp4").into(),Some(id),stamp(false,100)));
                tree.nodes[id].children.push(child);
            }
            tree.nodes[id].bytes=tree.nodes[id].children.len() as u64 * 100;
        }
        let paths:Vec<_>=tree.nodes[0].children.iter().map(|&i|tree.path(i).unwrap()).collect();
        let mut times=vec![];
        for _ in 0..61 {
            let t0=Instant::now();
            let mut budget=2000;
            for (&id,path) in tree.nodes[0].children.iter().zip(&paths) {
                std::hint::black_box(advisor::advise(&tree,id,path,None,&mut budget));
            }
            times.push(t0.elapsed().as_secs_f64()*1000.);
        }
        times.sort_by(f64::total_cmp);
        println!("150 rows, 2,000-node shared allowance: p50={:.3}ms p95={:.3}ms",times[30],times[57]);
    }

    #[test]
    fn elevation_or_mft_is_not_a_mutation_override_and_unknown_access_fails_closed() {
        assert!(mutation_block_reason(false).is_some());
        assert!(mutation_block_reason(true).is_none());
    }
    #[test]
    fn diagnostics_wire_uses_snake_case_and_keeps_unmeasured_null() {
        let values = serde_json::to_value(ScanDiagnostics {
            fallback_reason: Some("Win32 5".into()),
            index_read_ms: Some(12.5),
            tree_build_ms: Some(3.0),
            first_screen_ms: None,
            mft_attempt_ms: Some(2.0),
        }).unwrap();
        assert_eq!(values["fallback_reason"], "Win32 5");
        assert_eq!(values["index_read_ms"], 12.5);
        assert_eq!(values["tree_build_ms"], 3.0);
        assert!(values["first_screen_ms"].is_null());
        assert_eq!(values["mft_attempt_ms"], 2.0);
    }

    #[test]
    fn stale_or_unknown_ids_and_inflight_actions_are_rejected() {
        let d = tempfile::tempdir().unwrap();
        let mut state = Inner::default();
        assert!(state.source(&d.path().display().to_string()).is_err());
        let t = scanner::scan(d.path(), "new", &AtomicBool::new(false), &|_| {}).unwrap();
        state.tree = Some(t);
        assert!(state.snapshot("old").is_err());
        assert!(state.snapshot("new").is_ok());
        state.job = Some(("working".into(), Arc::new(AtomicBool::new(false))));
        assert!(state.snapshot("new").is_err());
    }
    #[test]
    #[cfg(windows)]
    #[ignore = "Requires an explicitly designated temporary QA fixture with a loop junction"]
    fn verify_windows_loop_fixture_read_only() {
        let path = std::env::var_os("FANGCUN_QA_FIXTURE").expect("Set FANGCUN_QA_FIXTURE");
        let root = scanner::checked_root(std::path::Path::new(&path)).unwrap();
        let temp = dunce::canonicalize(std::env::temp_dir()).unwrap();
        assert_eq!(root.parent(), Some(temp.as_path()));
        assert!(root
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("disk-cleaner-qa-"));
        let t = scanner::scan(&root, "qa", &AtomicBool::new(false), &|_| {}).unwrap();
        let p = page(&t, 0, 0).unwrap();
        println!(
            "files={} bytes={} skipped={} elapsed={}ms",
            p.files, p.bytes, p.skipped, p.elapsed_ms
        );
        assert_eq!((p.files, p.bytes), (1026, 5244657));
        assert!(p.skipped >= 1);
        assert!(p.rows.iter().all(|row| row.protected.is_some()));
    }
    #[test]
    fn bounded_pages_and_map_share_order() {
        let d = tempfile::tempdir().unwrap();
        for n in 0..305 {
            std::fs::write(d.path().join(n.to_string()), vec![1; n]).unwrap()
        }
        let mut t = scanner::scan(d.path(), "page", &AtomicBool::new(false), &|_| {}).unwrap();
        let first = page(&t, 0, 0).unwrap();
        t.prepare_page(0, usize::MAX).unwrap();
        let last = page(&t, 0, usize::MAX).unwrap();
        assert_eq!(first.rows.len(), PAGE);
        assert_eq!(last.tiles.len(), PAGE);
        assert_eq!(last.offset, 300);
        assert_eq!(last.rows.len(), 5);
        assert_eq!(first.rows[0].bytes, 304);
        assert!(first.tiles.is_empty());
        assert_eq!(last.rows[4].bytes, 0);
        assert_eq!(first.rows[0].id, last.tiles[0].id);
        assert!(page(&t, first.rows[0].id, 0).is_err());
    }
}
