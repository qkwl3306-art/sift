
use super::{advisor, ai_advice, work, Res, Session, Tree, BUSY, STALE};
use serde_json::{json, Value};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap, HashMap},
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{AppHandle, Manager};

#[derive(Default)]
pub(crate) struct AiSession(Mutex<Inner>);
#[derive(Default)]
struct Inner {
    active: bool,
    generation: u64,
    scan: String,
    cache: HashMap<usize, ai_advice::AiResult>,
}
struct Lease<'a> { state: &'a AiSession, generation: u64 }
impl Drop for Lease<'_> {
    fn drop(&mut self) {
        if let Ok(mut state) = self.state.0.lock() { state.active = false; }
    }
}
impl AiSession {
    fn begin(&self) -> Res<Lease<'_>> {
        let mut state = self.0.lock().map_err(|_| BUSY)?;
        if state.active { return Err("另一个 AI 请求正在处理。".into()); }
        state.active = true;
        Ok(Lease { state: self, generation: state.generation })
    }
    pub(crate) fn invalidate(&self) {
        if let Ok(mut state) = self.0.lock() {
            state.cache.clear();
            state.generation = state.generation.wrapping_add(1);
        }
    }
}

fn dir(app: &AppHandle) -> Res<PathBuf> {
    app.path().app_local_data_dir().map(|p| p.join("advisor"))
        .map_err(|_| "无法找到 Sift 的本机配置目录。".into())
}

// Replace case-insensitive username text, including if it occurs in a
// filename. Preserve UTF-8 boundaries; this never opens the named file.
fn redact(s: &str, usernames: &[String]) -> String {
    let mut out = String::new();
    let mut rest = s;
    while !rest.is_empty() && out.len() < 2048 {
        let matched = usernames.iter().filter(|u| !u.is_empty()).find_map(|n| {
            let count = n.chars().count();
            let end = rest.char_indices().nth(count).map_or(rest.len(), |(p, _)| p);
            (rest[..end].to_lowercase() == *n).then_some(end)
        });
        if let Some(end) = matched {
            out.push_str("<USER>");
            rest = &rest[end..];
        } else if let Some(c) = rest.chars().next() {
            if c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') { out.push(' '); }
            else { out.push(c); }
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

fn usernames() -> Vec<String> {
    let mut names: Vec<_> = ["USERNAME", "USER"].into_iter().filter_map(|k| std::env::var(k).ok()).collect();
    for k in ["USERPROFILE", "HOME"] {
        if let Some(p) = std::env::var_os(k) {
            if let Some(name) = Path::new(&p).file_name() { names.push(name.to_string_lossy().into_owned()); }
        }
    }
    let mut lower: Vec<_> = names.into_iter().filter(|s| !s.is_empty()).map(|s| s.to_lowercase()).collect();
    lower.sort_unstable_by_key(|n| Reverse(n.chars().count()));
    lower.dedup();
    lower
}

const SAMPLE: usize = 2000;
fn metadata(tree: &Tree, id: usize, users: &[String]) -> Res<Value> {
    let path = tree.path(id)?;
    let n = &tree.nodes[id];
    let mut largest = BinaryHeap::<Reverse<(u64,usize)>>::with_capacity(20);
    for &i in &n.children {
        let child = &tree.nodes[i];
        if child.gone { continue; }
        let pair = Reverse((child.bytes,i));
        if largest.len() < 20 { largest.push(pair); }
        else if largest.peek().is_some_and(|old| pair < *old) { largest.pop(); largest.push(pair); }
    }
    let names: Vec<_> = largest.into_sorted_vec().into_iter().map(|Reverse((_,i))| {
        redact(&tree.nodes[i].name.to_string_lossy(), users)
    }).collect();
    let mut by_extension: BTreeMap<String,u64> = BTreeMap::new();
    let mut stack = vec![n.children.iter()];
    let mut visited = 0;
    while let Some(children) = stack.last_mut() {
        if visited >= SAMPLE { break; }
        let Some(&i) = children.next() else { stack.pop(); continue; };
        visited += 1;
        let child = &tree.nodes[i];
        if child.gone { continue; }
        if child.stamp.dir {
            if !child.children.is_empty() { stack.push(child.children.iter()); }
        } else {
            let name = child.name.to_string_lossy();
            let kind = advisor::classify_extension(&name);
            let key = match name.rsplit_once('.') {
                Some((stem, ext)) if !stem.is_empty() && kind != "other" =>
                    format!(".{}", ext.to_ascii_lowercase()),
                _ => "other".into(),
            };
            let bucket = by_extension.entry(key).or_default();
            *bucket = bucket.saturating_add(child.bytes);
        }
    }
    Ok(json!({
        "name": redact(&n.name.to_string_lossy(), users),
        "path": redact(&path.to_string_lossy(), users),
        "bytes": n.bytes,
        "file_count": n.files,
        "largest_child_names": names,
        "extension_bytes_sample": by_extension,
        "distribution_is_sampled": visited == SAMPLE || n.skipped != 0
    }))
}

#[tauri::command]
pub(crate) async fn ai_config(app: AppHandle) -> Res<Option<ai_advice::ConfigView>> {
    let root = dir(&app)?;
    work(move || ai_advice::get_config(&root)).await
}

#[tauri::command]
pub(crate) async fn ai_save(app: AppHandle, base_url: String, model: String, api_key: Option<String>) -> Res<ai_advice::ConfigView> {
    let root = dir(&app)?;
    work(move || {
        let ai = app.state::<AiSession>();
        let _lease = ai.begin()?;
        let result = ai_advice::save_config(&root, ai_advice::ConfigInput { base_url, model, api_key })?;
        ai.invalidate();
        Ok(result)
    }).await
}

#[tauri::command]
pub(crate) async fn ai_clear(app: AppHandle) -> Res<()> {
    let root = dir(&app)?;
    work(move || {
        let ai = app.state::<AiSession>();
        let _lease = ai.begin()?;
        ai_advice::clear_config(&root)?;
        ai.invalidate();
        Ok(())
    }).await
}

#[tauri::command]
pub(crate) async fn ai_test(app: AppHandle) -> Res<()> {
    let root = dir(&app)?;
    let ai = app.state::<AiSession>();
    let _lease = ai.begin()?;
    ai_advice::test_config(&root).await
}

#[tauri::command]
pub(crate) async fn ai_identify(app: AppHandle, run_id: String, id: usize, expected_base_url: String, expected_model: String) -> Res<ai_advice::AiResult> {
    let root = dir(&app)?;
    let ai = app.state::<AiSession>();
    let lease = ai.begin()?;
    let selected = {
        let session = app.state::<Session>();
        let mut access = session.access()?;
        let tree = access.snapshot(&run_id)?;
        tree.path(id)?;
        let mut inner = ai.0.lock().map_err(|_| BUSY)?;
        if inner.scan != run_id {
            inner.cache.clear();
            inner.scan = run_id.clone();
        }
        if let Some(found) = inner.cache.get(&id) { return Ok(found.clone()); }
        if inner.cache.len() >= 512 { return Err("当前扫描的 AI 缓存已满，请重新扫描。".into()); }
        drop(inner);
        metadata(tree,id,&usernames())?
    };
    let result = ai_advice::recognize_for(&root, &expected_base_url, &expected_model, selected).await?;
    {
        let mut inner = ai.0.lock().map_err(|_| BUSY)?;
        if inner.generation != lease.generation { return Err(STALE.into()); }
        inner.cache.insert(id, result.clone());
    }
    let session = app.state::<Session>();
    session.access()?.snapshot(&run_id)?.path(id)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn path_username_redaction_is_case_insensitive_and_preserves_unicode() {
        assert_eq!(redact(r"C:\Users\DemoUser\素材\DEMOUSER.mp4",&["demouser".into()]),
            r"C:\Users\<USER>\素材\<USER>.mp4");
        assert_eq!(redact("王小五-文档", &["王小五".into()]), "<USER>-文档");
    }
    #[test]
    fn metadata_uses_only_scan_nodes_and_twenty_biggest_children() {
        let temp = tempfile::tempdir().unwrap();
        for i in 1..=24 {
            std::fs::write(temp.path().join(format!("user-{i:02}.mp4")), vec![b'X';i]).unwrap();
        }
        let tree = crate::scanner::scan(temp.path(), "fixture", &std::sync::atomic::AtomicBool::new(false), &|_|{}).unwrap();
        let payload = metadata(&tree,0,&["user".into()]).unwrap();
        let names = payload["largest_child_names"].as_array().unwrap();
        assert_eq!(names.len(),20);
        assert_eq!(names.first().unwrap(),"<USER>-24.mp4");
        assert_eq!(names.last().unwrap(),"<USER>-05.mp4");
        assert_eq!(payload["file_count"],24);
        assert!(!payload.to_string().contains("XXXXX"));
    }
}

