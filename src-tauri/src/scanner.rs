use rayon::{Scope, ThreadPool, ThreadPoolBuilder};
use serde::Serialize;
use std::{
    cell::Cell,
    cmp::{Ordering, Reverse},
    collections::BTreeSet,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering as Order},
        mpsc::{self, RecvTimeoutError},
        Mutex, OnceLock,
    },
    time::{Duration, Instant, SystemTime},
};

pub type Res<T> = Result<T, String>;
pub(crate) const MAX_NODES: usize = 4_000_000;
const CHUNK: usize = 256;
pub const PAGE: usize = 150;
pub const PROGRESS_PERIOD: Duration = Duration::from_millis(100);
const PREVIEW_PERIOD: Duration = Duration::from_millis(300);
const UNRANKED: u32 = u32::MAX;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Preview {
    pub id: usize,
    pub name: String,
    pub bytes: u64,
    pub dir: bool,
}
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub run_id: String,
    pub files: u64,
    pub bytes: u64,
    pub current: String,
    pub skipped: u64,
    pub organizing: bool,
    pub mft: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partial: Option<Vec<Preview>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
}
impl Progress {
    pub(crate) fn new(
        run_id: &str,
        files: u64,
        bytes: u64,
        current: &Path,
        skipped: u64,
        organizing: bool,
        mft: bool,
    ) -> Self {
        Self {
            run_id: run_id.into(),
            files,
            bytes,
            current: current.to_string_lossy().into_owned(),
            skipped,
            organizing,
            mft,
            partial: None,
            count: None,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    pub dir: bool,
    pub len: u64,
    pub modified: Option<SystemTime>,
    pub created: Option<SystemTime>,
    pub attrs: u32,
    #[cfg(unix)]
    pub inode: (u64, u64),
}

pub(crate) const PROTECTED_FILE_ATTRS: u32 = 0x4 | 0x400 | 0x1000 | 0x0004_0000 | 0x0040_0000;
const UNKNOWN_NODE_METADATA: u32 = 0x8000_0000;

impl Stamp {
    pub(crate) fn read(m: &fs::Metadata) -> Stamp {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        #[cfg(windows)]
        use std::os::windows::fs::MetadataExt;
        Stamp {
            dir: m.is_dir(),
            len: if m.is_dir() { 0 } else { m.len() },
            modified: m.modified().ok(),
            created: m.created().ok(),
            #[cfg(windows)]
            attrs: m.file_attributes(),
            #[cfg(not(windows))]
            attrs: 0,
            #[cfg(unix)]
            inode: (m.dev(), m.ino()),
        }
    }
    #[cfg(test)]
    pub(crate) fn blocked_attrs(&self) -> bool {
        self.attrs & PROTECTED_FILE_ATTRS != 0
    }
}

pub fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x0400 != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}

pub fn inspect(path: &Path) -> io::Result<Stamp> {
    let m = fs::symlink_metadata(path)?;
    if is_link(&m) || (!m.is_file() && !m.is_dir()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not an ordinary file or folder",
        ));
    }
    Ok(Stamp::read(&m))
}

pub fn checked_root(path: &Path) -> Res<PathBuf> {
    if !path.is_absolute() {
        return Err("请选择绝对路径。".into());
    }
    for ancestor in path.ancestors() {
        let m = fs::symlink_metadata(ancestor).map_err(|_| "无权读取该路径或路径已不存在。")?;
        if is_link(&m) || !m.is_dir() {
            return Err("请直接选择实际文件夹，不能通过联接或符号链接进入。".into());
        }
    }
    dunce::canonicalize(path).map_err(|_| "无法确认扫描路径。".into())
}

#[derive(Debug)]
pub struct Node {
    pub name: OsString,
    pub parent: Option<usize>,
    pub stamp: Stamp,
    pub(crate) mft_id: u64, // full NTFS FRN; zero means unavailable
    pub bytes: u64,
    pub files: u64,
    pub skipped: u64,
    pub children: Vec<usize>,
    pub unsafe_child: u32, // combined descendant attribute / missing-metadata flags
    pub gone: bool,
    pub(crate) mft_size_known: bool, // false when the base record has no unnamed $DATA
    // u32::MAX means no ranked page has been requested for this folder.
    window: u32,
}
impl Node {
    pub(crate) fn protection_flags(&self, mft: bool) -> u32 {
        let missing = if mft { self.mft_id == 0 } else {
            self.stamp.modified.is_none() || (cfg!(windows) && self.stamp.created.is_none())
        };
        (self.stamp.attrs & PROTECTED_FILE_ATTRS) | if missing { UNKNOWN_NODE_METADATA } else { 0 }
    }
    pub(crate) fn new(name: OsString, parent: Option<usize>, stamp: Stamp) -> Self {
        Self {
            name,
            parent,
            bytes: stamp.len,
            files: if stamp.dir { 0 } else { 1 },
            stamp,
            mft_id: 0,
            skipped: 0,
            children: vec![],
            unsafe_child: 0,
            gone: false,
            mft_size_known: true,
            window: UNRANKED,
        }
    }
}

#[derive(Debug)]
pub struct Tree {
    pub root: PathBuf,
    pub run_id: String,
    pub nodes: Vec<Node>,
    pub elapsed_ms: u64,
    pub mft: bool,
    pub(crate) mft_volume: Option<u32>,
    pub fallback: bool,
}
impl Tree {
    pub fn path(&self, id: usize) -> Res<PathBuf> {
        let mut parts = vec![];
        let mut cur = id;
        loop {
            let node = self
                .nodes
                .get(cur)
                .filter(|n| !n.gone)
                .ok_or("这条记录已经失效，请刷新。")?;
            if let Some(parent) = node.parent {
                parts.push(&node.name);
                cur = parent;
            } else {
                break;
            }
        }
        let mut path = self.root.clone();
        for part in parts.into_iter().rev() {
            path.push(part);
        }
        Ok(path)
    }

    fn order(&self, a: usize, b: usize) -> Ordering {
        let x = &self.nodes[a];
        let y = &self.nodes[b];
        y.bytes
            .cmp(&x.bytes)
            .then_with(|| x.name.cmp(&y.name))
            .then_with(|| a.cmp(&b))
    }

    // Only the top 150 and the requested rank window need ordering. Siblings outside
    // those intervals remain unsorted; selecting a distant page never sorts its prefix.
    pub(crate) fn prepare_page(&mut self, id: usize, requested: usize) -> Res<usize> {
        let node = self
            .nodes
            .get(id)
            .filter(|n| n.stamp.dir && !n.gone)
            .ok_or("请选择一个有效文件夹。")?;
        let count = node.children.len();
        let offset = requested.min(count.saturating_sub(1)) / PAGE * PAGE;
        let window = node.window;
        if window != UNRANKED && (offset == 0 || offset == window as usize) {
            return Ok(offset);
        }
        let mut children = std::mem::take(&mut self.nodes[id].children);
        let compare = |a: &usize, b: &usize| self.order(*a, *b);
        let pick = |ids: &mut [usize]| {
            let n = ids.len().min(PAGE);
            if ids.len() > n {
                ids.select_nth_unstable_by(n, compare);
            }
            ids[..n].sort_unstable_by(compare);
        };
        if window == UNRANKED {
            pick(&mut children);
        }
        if offset > 0 {
            let rest = &mut children[PAGE..];
            let start = offset - PAGE;
            if start > 0 {
                rest.select_nth_unstable_by(start, compare);
            }
            pick(&mut rest[start..]);
        }
        self.nodes[id].children = children;
        self.nodes[id].window = offset as u32;
        Ok(offset)
    }

    pub fn remove(&mut self, id: usize) -> Res<()> {
        self.path(id)?;
        let n = &self.nodes[id];
        let delta = (n.bytes, n.files, n.skipped);
        let mut cur = n.parent.ok_or("不能移动扫描根目录。")?;
        self.nodes[id].gone = true;
        self.nodes[cur].children.retain(|i| *i != id);
        loop {
            let unsafe_child = self.nodes[cur]
                .children
                .iter()
                .fold(0, |flags, i| {
                    let child = &self.nodes[*i];
                    flags | child.unsafe_child | child.protection_flags(self.mft)
                });
            let parent = &mut self.nodes[cur];
            parent.unsafe_child = unsafe_child;
            parent.bytes = parent.bytes.saturating_sub(delta.0);
            parent.files = parent.files.saturating_sub(delta.1);
            parent.skipped = parent.skipped.saturating_sub(delta.2);
            let old = std::mem::replace(&mut parent.window, UNRANKED);
            let ancestor = parent.parent;
            if old != UNRANKED {
                self.prepare_page(cur, old as usize)?;
            }
            if let Some(next) = ancestor {
                cur = next
            } else {
                break;
            }
        }
        Ok(())
    }

    pub(crate) fn summarize(&mut self, cancel: &AtomicBool) -> Res<()> {
        // No recursive sorting: children follow parents. Accumulate once, then
        // partition the displayed root page only. Other folders are ranked on click.
        for id in (1..self.nodes.len()).rev() {
            if id & 1023 == 0 && cancel.load(Order::Relaxed) {
                return Err("CANCELLED".into());
            }
            let child = &self.nodes[id];
            if let Some(p) = child.parent {
                let (bytes, files, skipped, unsafe_child) = (
                    child.bytes,
                    child.files,
                    child.skipped,
                    child.unsafe_child | child.protection_flags(self.mft),
                );
                let n = &mut self.nodes[p];
                n.bytes = n.bytes.saturating_add(bytes);
                n.files += files;
                n.skipped += skipped;
                n.unsafe_child |= unsafe_child;
            }
        }
        if cancel.load(Order::Relaxed) {
            return Err("CANCELLED".into());
        }
        self.prepare_page(0, 0)?;
        Ok(())
    }
}

// A monotonically growing top-level total can only enter or climb in this
// leaderboard. It is never necessary to copy or sort all root children on a tick.
#[derive(Default)]
pub(crate) struct Leaders(BTreeSet<(Reverse<u64>, usize)>);
impl Leaders {
    pub(crate) fn update(&mut self, id: usize, before: u64, now: u64) {
        if before >= now {
            return;
        }
        let k = (Reverse(now), id);
        if self.0.len() == PAGE && self.0.last().is_some_and(|tail| k >= *tail) {
            return;
        }
        if before > 0 {
            self.0.remove(&(Reverse(before), id));
        }
        self.0.insert(k);
        if self.0.len() > PAGE {
            self.0.pop_last();
        }
    }
    pub(crate) fn snapshot(&self, nodes: &[Node]) -> Vec<Preview> {
        self.0
            .iter()
            .map(|&(Reverse(bytes), id)| Preview {
                id,
                bytes,
                name: nodes[id].name.to_string_lossy().into_owned(),
                dir: nodes[id].stamp.dir,
            })
            .collect()
    }
}

struct Index {
    nodes: Vec<Node>,
    top: Leaders,
    current: usize,
    files: u64,
    bytes: u64,
    skipped: u64,
}
impl Index {
    fn event(&self, root: &Path, run_id: &str, preview: bool) -> Progress {
        let mut path = root.to_path_buf();
        let mut id = self.current;
        let mut names = vec![];
        while let Some(parent) = self.nodes[id].parent {
            names.push(&self.nodes[id].name);
            id = parent;
        }
        for name in names.into_iter().rev() {
            path.push(name)
        }
        let mut event = Progress::new(
            run_id,
            self.files,
            self.bytes,
            &path,
            self.skipped,
            false,
            false,
        );
        if preview {
            event.count = Some(self.nodes[0].children.len());
            event.partial = Some(self.top.snapshot(&self.nodes));
        }
        event
    }
}

thread_local! {
    // Reuse directory buffers only on this pool's workers. The vector is drained
    // before it is returned to the slot, so it never retains names between scans.
    static BUFFER:Cell<Vec<Node>>=const{ Cell::new(Vec::new()) };
}
struct Collector<'a> {
    index: Mutex<Index>,
    cancel: &'a AtomicBool,
    full: AtomicBool,
    #[cfg(unix)]
    device: u64,
}
impl Collector<'_> {
    fn stop(&self) -> bool {
        self.cancel.load(Order::Relaxed) || self.full.load(Order::Relaxed)
    }
    fn flush<'s>(
        &'s self,
        scope: &Scope<'s>,
        parent: usize,
        branch: usize,
        path: &Path,
        rows: &mut Vec<Node>,
        skipped: u64,
        refreshed: Option<Stamp>,
    ) {
        if rows.is_empty() && skipped == 0 && refreshed.is_none() {
            return;
        }
        let mut dirs = vec![];
        let mut bytes = 0_u64;
        for (at, item) in rows.iter().enumerate() {
            if item.stamp.dir {
                dirs.push((at, path.join(&item.name), item.stamp.created));
            } else {
                bytes = bytes.saturating_add(item.bytes);
            }
        }
        let base;
        {
            let Ok(mut index) = self.index.lock() else {
                self.full.store(true, Order::Relaxed);
                return;
            };
            base = index.nodes.len();
            let end = base + rows.len();
            if end > MAX_NODES
                || index.nodes.try_reserve(rows.len()).is_err()
                || index.nodes[parent]
                    .children
                    .try_reserve(rows.len())
                    .is_err()
            {
                self.full.store(true, Order::Relaxed);
                return;
            }
            if let Some(stamp) = refreshed {
                index.nodes[parent].stamp = stamp;
            }
            index.nodes[parent].skipped += skipped;
            index.skipped += skipped;
            index.files += (rows.len() - dirs.len()) as u64;
            index.bytes = index.bytes.saturating_add(bytes);
            index.current = parent;
            if parent == 0 {
                for (n, item) in rows.iter().enumerate() {
                    if !item.stamp.dir {
                        index.top.update(base + n, 0, item.bytes);
                    }
                }
            } else if bytes > 0 {
                // Top-level folder bytes are temporary live totals. Reset below
                // before the single, definitive bottom-up aggregation.
                let previous = index.nodes[branch].bytes;
                let total = previous.saturating_add(bytes);
                index.nodes[branch].bytes = total;
                index.top.update(branch, previous, total);
            }
            index.nodes[parent].children.extend(base..end);
            index.nodes.append(rows);
        }
        for (offset, dir, expected_created) in dirs {
            if self.stop() {
                return;
            }
            let id = base + offset;
            let top = if parent == 0 { id } else { branch };
            scope.spawn(move |s| self.walk(s, id, top, &dir, expected_created));
        }
    }

    fn walk<'s>(&'s self, scope: &Scope<'s>, id: usize, branch: usize, path: &Path, expected_created: Option<SystemTime>) {
        if self.stop() {
            return;
        }
        let mut skipped = 0u64;
        let mut rows = BUFFER.with(Cell::take);
        let mut refreshed = None;
        let iter = inspect(path).and_then(|stamp| {
            if !stamp.dir {
                return Err(io::Error::other("directory replaced"));
            }
            #[cfg(windows)]
            {
                // NTFS caches parent-index directory timestamps. The reparse guard
                // already retrieved this direct stamp, so no additional I/O is needed.
                // The parent carries the identity check to this task. Publish
                // the refreshed metadata with the first batch, not a second lock.
                if expected_created != stamp.created {
                    return Err(io::Error::other("directory replaced before enumeration"));
                }
                refreshed = Some(stamp);
            }
            fs::read_dir(path)
        });
        if let Ok(entries) = iter {
            for entry in entries {
                if self.stop() {
                    return;
                }
                let Ok(entry) = entry else {
                    skipped += 1;
                    continue;
                };
                // On Windows this consumes cached WIN32_FIND_DATA, never an
                // additional GetFileAttributes or fs::metadata call per file.
                let Ok(meta) = entry.metadata() else {
                    skipped += 1;
                    continue;
                };
                if is_link(&meta) || (!meta.is_file() && !meta.is_dir()) {
                    skipped += 1;
                    continue;
                }
                #[cfg(unix)]
                if meta.is_dir() {
                    use std::os::unix::fs::MetadataExt;
                    if self.device != meta.dev() {
                        skipped += 1;
                        continue;
                    }
                }
                rows.push(Node::new(entry.file_name(), Some(id), Stamp::read(&meta)));
                if rows.len() >= CHUNK {
                    self.flush(scope, id, branch, path, &mut rows, skipped, refreshed.take());
                    skipped = 0;
                }
            }
        } else {
            skipped = 1;
        }
        self.flush(scope, id, branch, path, &mut rows, skipped, refreshed.take());
        if rows.is_empty() {
            BUFFER.with(|buf| buf.set(rows));
        }
    }
}

fn pool() -> Res<&'static ThreadPool> {
    static POOL: OnceLock<Result<ThreadPool, String>> = OnceLock::new();
    POOL.get_or_init(|| {
        let size = std::thread::available_parallelism()
            .map_or(4, |n| n.get())
            .clamp(2, 8);
        ThreadPoolBuilder::new()
            .num_threads(size)
            .thread_name(|n| format!("sift-index-{n}"))
            .build()
            .map_err(|_| "无法启动扫描线程。".into())
    })
    .as_ref()
    .map_err(Clone::clone)
}

fn report_until_complete(
    done: &mpsc::Receiver<()>,
    state: &Collector,
    root: &Path,
    run_id: &str,
    emit: &(dyn Fn(Progress) + Sync),
) {
    // One wall-clock producer instead of per-file callbacks. Receive disconnects
    // immediately when the walk finishes; fast scans never wait out a tick.
    let mut next_preview = None;
    while let Err(RecvTimeoutError::Timeout) = done.recv_timeout(PROGRESS_PERIOD) {
        if state.stop() {
            return;
        }
        let preview = next_preview.is_none_or(|when| Instant::now() >= when);
        let Ok(index) = state.index.lock() else {
            return;
        };
        let event = index.event(root, run_id, preview);
        drop(index);
        if done.try_recv() != Err(mpsc::TryRecvError::Empty) {
            return;
        }
        if preview {
            next_preview = Some(Instant::now() + PREVIEW_PERIOD);
        }
        emit(event);
    }
}

#[allow(dead_code)] // Retained for tests and standalone benchmark clients.
pub fn scan(
    root: &Path,
    run_id: &str,
    cancel: &AtomicBool,
    emit: &(dyn Fn(Progress) + Sync),
) -> Res<Tree> {
    scan_timed(root, run_id, cancel, emit).map(|(tree, _, _)| tree)
}

pub fn scan_timed(
    root: &Path,
    run_id: &str,
    cancel: &AtomicBool,
    emit: &(dyn Fn(Progress) + Sync),
) -> Res<(Tree, f64, f64)> {
    let started = Instant::now();
    if cancel.load(Order::Relaxed) {
        return Err("CANCELLED".into());
    }
    let root = checked_root(root)?;
    let stamp = inspect(&root).map_err(|_| "无法读取扫描根目录。")?;
    #[cfg(unix)]
    let device = stamp.inode.0;
    let expected_created = stamp.created;
    let first = Node::new(
        root.file_name()
            .unwrap_or_else(|| root.as_os_str())
            .to_owned(),
        None,
        stamp,
    );
    let state = Collector {
        index: Mutex::new(Index {
            nodes: vec![first],
            top: Leaders::default(),
            current: 0,
            files: 0,
            bytes: 0,
            skipped: 0,
        }),
        cancel,
        full: AtomicBool::new(false),
        #[cfg(unix)]
        device,
    };
    let pool = pool()?;
    pool.in_place_scope(|launch| {
        let (finished, done) = mpsc::channel();
        let state = &state;
        let root = root.as_path();
        launch.spawn(move |_| {
            pool.scope(|scope| state.walk(scope, 0, 0, root, expected_created));
            drop(finished);
        });
        report_until_complete(&done, state, root, run_id, emit);
    });
    if state.stop() {
        return Err(if state.full.load(Order::Relaxed) {
            "目录项超出安全上限，请改扫子文件夹。"
        } else {
            "CANCELLED"
        }
        .into());
    }
    let rollup = Instant::now();
    let index_read_ms = started.elapsed().as_secs_f64() * 1_000.0;
    let mut nodes = state
        .index
        .into_inner()
        .map_err(|_| "扫描任务异常。")?
        .nodes;
    for i in 0..nodes[0].children.len() {
        let child = nodes[0].children[i];
        if nodes[child].stamp.dir {
            nodes[child].bytes = 0;
        }
    }
    let mut tree = Tree {
        root,
        run_id: run_id.into(),
        nodes,
        elapsed_ms: 0,
        mft: false,
        mft_volume: None,
        fallback: false,
    };
    tree.summarize(cancel)?;
    tree.elapsed_ms = started.elapsed().as_millis() as u64;
    Ok((tree, index_read_ms, rollup.elapsed().as_secs_f64() * 1_000.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(windows)]
    fn windows_directory_metadata_matches_a_fresh_lookup() {
        let root = tempfile::tempdir().unwrap();
        // NTFS can cache an old LastWriteTime on a directory's parent index entry.
        // Populate children only after all parents exist, crossing a filesystem clock tick.
        for i in 0..96 {
            fs::create_dir(root.path().join(i.to_string())).unwrap()
        }
        for i in 0..96 {
            fs::write(root.path().join(i.to_string()).join("new.bin"), [7; 8]).unwrap()
        }
        let tree = scan(
            root.path(),
            "directory-metadata",
            &AtomicBool::new(false),
            &|_| {},
        )
        .unwrap();
        assert_eq!(tree.nodes[0].files, 96);
        for id in 1..tree.nodes.len() {
            let actual = inspect(&tree.path(id).unwrap()).unwrap();
            assert_eq!(
                tree.nodes[id].stamp,
                actual,
                "kind={} index={id}",
                if actual.dir { "folder" } else { "file" }
            );
        }
    }

    #[test]
    fn ordinary_scan_reports_separate_finite_stage_timings() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("sub")).unwrap();
        fs::write(dir.path().join("sub/f"), b"fixture").unwrap();
        let (tree, reading, building) = scan_timed(dir.path(), "stage-test", &AtomicBool::new(false), &|_| {}).unwrap();
        assert_eq!((tree.nodes[0].files, tree.nodes[0].bytes), (1, 7));
        assert!(reading.is_finite() && reading >= 0.0);
        assert!(building.is_finite() && building >= 0.0);
        assert!((reading + building - tree.elapsed_ms as f64).abs() < 2.0);
    }

    #[test]
    fn nested_sizes_and_incremental_resort() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path();
        fs::create_dir(p.join("sub")).unwrap();
        fs::write(p.join("sub/large"), [7; 800]).unwrap();
        fs::write(p.join("sub/stay"), [1; 100]).unwrap();
        fs::write(p.join("other"), [0; 200]).unwrap();
        let mut tree = scan(p, "s", &AtomicBool::new(false), &|_| {}).unwrap();
        assert_eq!((tree.nodes[0].files, tree.nodes[0].bytes), (3, 1100));
        let sub = tree.nodes[0].children[0];
        assert_eq!(tree.nodes[sub].name, "sub");
        tree.prepare_page(sub, 0).unwrap();
        let large = tree.nodes[sub].children[0];
        tree.remove(large).unwrap();
        assert!(tree.path(large).is_err());
        assert_eq!((tree.nodes[0].files, tree.nodes[0].bytes), (2, 300));
        assert_eq!(tree.nodes[tree.nodes[0].children[0]].name, "other");
        let stay = tree.nodes[sub].children[0];
        tree.remove(sub).unwrap();
        assert!(tree.path(stay).is_err());
        assert!(tree.remove(0).is_err());
    }
    #[test]
    fn no_partial_result_after_cancellation() {
        let root = tempfile::tempdir().unwrap();
        let token = AtomicBool::new(true);
        let tree = scan(root.path(), "t", &token, &|_| {
            panic!("cancelled scans have no events")
        });
        assert_eq!(tree.unwrap_err(), "CANCELLED");
    }
    #[test]
    fn job_clock_is_throttled_and_partial_event_contains_only_top_level_sizes() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("sample"), [0; 17]).unwrap();
        let token = AtomicBool::new(false);
        let tree = scan(d.path(), "clock", &token, &|_| {}).unwrap();
        let mut top = Leaders::default();
        top.update(1, 0, 17);
        let state = Collector {
            index: Mutex::new(Index {
                nodes: tree.nodes,
                top,
                current: 0,
                files: 1,
                bytes: 17,
                skipped: 1,
            }),
            cancel: &token,
            full: AtomicBool::new(false),
            #[cfg(unix)]
            device: 0,
        };
        // A synthetic, held-open work channel exercises the actual ticker. The callback
        // signals completion after two maps, independent of machine speed or real files.
        let (tx, rx) = mpsc::channel();
        let log = Mutex::new(vec![]);
        report_until_complete(&rx, &state, d.path(), "clock", &|event| {
            let at = Instant::now();
            let mut log = log.lock().unwrap();
            assert_eq!((event.files, event.bytes, event.skipped), (1, 17, 1));
            if let Some(ref rows) = event.partial {
                assert_eq!(rows.len(), 1);
                assert_eq!((rows[0].id, rows[0].bytes, event.count), (1, 17, Some(1)));
            }
            log.push((at, event.partial.is_some()));
            if log.iter().filter(|(_, p)| *p).count() == 2 {
                tx.send(()).unwrap();
            }
        });
        let events = log.into_inner().unwrap();
        for pair in events.windows(2) {
            assert!(pair[1].0.duration_since(pair[0].0) >= PROGRESS_PERIOD);
        }
        assert!(events.last().unwrap().0.duration_since(events[0].0) >= PREVIEW_PERIOD);
    }
    #[test]
    fn bounded_leaders_keep_growing_branches_without_duplicates() {
        let mut top = Leaders::default();
        let mut bytes = vec![0u64; 1200];
        for round in 1..5 {
            for (id, total) in bytes.iter_mut().enumerate() {
                let old = *total;
                *total += ((id * 17 * round + 5) % 103) as u64;
                top.update(id, old, *total);
                assert!(top.0.len() <= PAGE);
            }
            let mut expected = bytes
                .iter()
                .enumerate()
                .map(|(id, &size)| (Reverse(size), id))
                .collect::<Vec<_>>();
            expected.sort_unstable();
            assert_eq!(top.0.iter().copied().collect::<Vec<_>>(), &expected[..PAGE]);
        }
    }
    #[test]
    fn exact_lazy_windows_and_incremental_rerank() {
        let d = tempfile::tempdir().unwrap();
        let stamp = inspect(d.path()).unwrap();
        let mut root = Node::new("root".into(), None, stamp.clone());
        root.children = (1..=12_003).collect();
        let mut tree = Tree {
            root: d.path().into(),
            run_id: "rank".into(),
            nodes: vec![root],
            elapsed_ms: 0,
            mft: false,
            mft_volume: None,
            fallback: false,
        };
        for i in 1..=12_003 {
            let mut file = stamp.clone();
            file.dir = false;
            file.len = (i * 11 % 333) as u64;
            tree.nodes
                .push(Node::new(i.to_string().into(), Some(0), file));
        }
        tree.summarize(&AtomicBool::new(false)).unwrap();
        let mut expected = (1..tree.nodes.len()).collect::<Vec<_>>();
        expected.sort_unstable_by(|&a, &b| tree.order(a, b));
        for at in [0, 150, 6000, usize::MAX, 450, 0, 150] {
            let i = tree.prepare_page(0, at).unwrap();
            let end = (i + PAGE).min(expected.len());
            assert_eq!(tree.nodes[0].children[..PAGE], expected[..PAGE]);
            assert_eq!(tree.nodes[0].children[i..end], expected[i..end]);
        }
        tree.remove(expected.remove(0)).unwrap();
        assert_eq!(tree.nodes[0].children[..2 * PAGE], expected[..2 * PAGE]);
    }
    #[cfg(unix)]
    #[test]
    fn skips_symlink_back_into_tree() {
        let d = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(d.path(), d.path().join("loop")).unwrap();
        let tree = scan(d.path(), "s", &AtomicBool::new(false), &|_| {}).unwrap();
        assert_eq!(tree.nodes[0].skipped, 1);
    }
}

#[cfg(test)]
#[test]
fn ordinary_hidden_readonly_and_encrypted_bits_are_not_system_protection() {
    let mut stamp = Stamp { dir: false, len: 1,
        modified: Some(std::time::UNIX_EPOCH), created: Some(std::time::UNIX_EPOCH), attrs: 0x4023,
        #[cfg(unix)]
        inode: (0, 0),
    };
    assert!(!stamp.blocked_attrs());
    for flag in [0x4, 0x400, 0x1000, 0x00040000, 0x00400000] {
        stamp.attrs = flag | 0x23;
        assert!(stamp.blocked_attrs(), "flag {flag:#x}");
    }
}

