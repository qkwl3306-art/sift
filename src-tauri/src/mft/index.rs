//! Two-phase, read-only FRN join: decode into parent buckets, then walk
//! reachable buckets from the verified volume root. No per-entry system calls.
use super::{check, layout::{Name, Record}, ResultMft, Timing, Stop};
use crate::scanner::{Leaders, Node, Progress, Stamp, Tree};
use std::{collections::{HashMap, HashSet, VecDeque}, path::Path,
    sync::atomic::AtomicBool, time::{Duration, Instant}};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY as DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT as REPARSE,
};

const MAX_PATHS: usize = crate::scanner::MAX_NODES;
const MAX_PENDING: usize = 512 * 1024 * 1024;
const BUFFER_BYTES: usize = 8 * 1024 * 1024;

pub(super) trait Source {
    fn root_id(&self) -> u64;
    fn volume_serial(&self) -> Option<u32> { None }
    fn next(&mut self, out: &mut [u8], cancel: &AtomicBool, visit: &mut dyn FnMut(Record) -> ResultMft<()>) -> ResultMft<Option<u64>>;
    fn unchanged(&self, path: &Path) -> bool;
}
#[derive(Clone, Copy)]
struct Parent {
    node: usize,
    branch: usize,
    units: usize,
}
struct Child {
    id: u64,
    name: Name,
    attrs: u32,
    eof: Option<u64>,
}

fn stamp(attrs: u32, len: u64) -> Stamp {
    Stamp { dir: attrs & DIRECTORY != 0, len, modified: None, created: None, attrs }
}

struct ProgressState<'a> {
    cancel: &'a AtomicBool,
    emit: &'a (dyn Fn(Progress) + Sync),
    event: Instant,
    partial: Instant,
}
impl ProgressState<'_> {
    fn pulse(&mut self, tree: &Tree, files: u64, bytes: u64, skipped: u64,
             building: bool, totals: Option<&[(usize, u64)]>) {
        let now = Instant::now();
        if now.duration_since(self.event) < crate::scanner::PROGRESS_PERIOD { return }
        let mut info = Progress::new(&tree.run_id, files, bytes, &tree.root, skipped, building, true);
        if now.duration_since(self.partial) >= Duration::from_millis(300) {
            if let Some(totals) = totals {
                let mut leaders = Leaders::default();
                for &(top, bytes) in totals { leaders.update(top, 0, bytes); }
                info.partial = Some(leaders.snapshot(&tree.nodes));
                info.count = Some(tree.nodes[0].children.len());
                self.partial = now;
            }
        }
        self.event = now;
        (self.emit)(info);
    }
}
fn skip(tree: &mut Tree, parent: usize, count: u64) {
    tree.nodes[parent].skipped += count;
}

pub(super) fn assemble(
    src: &mut impl Source, root: &Path, run_id: &str, cancel: &AtomicBool,
    emit: &(dyn Fn(Progress) + Sync), timings: &mut Timing,
) -> ResultMft<Tree> {
    check(cancel)?;
    let start = Instant::now();
    let mut tree = Tree {
        root: root.into(), run_id: run_id.into(), elapsed_ms: 0, mft: true, mft_volume: src.volume_serial(),
        fallback: false, nodes: vec![Node::new(root.as_os_str().to_owned(), None, stamp(DIRECTORY, 0))],
    };
    tree.nodes[0].mft_id = src.root_id();
    let mut progress = ProgressState { cancel, emit, event: start, partial: start };
    let mut pending = HashMap::<u64, Vec<Child>>::new();
    let mut seen = HashSet::new();
    let mut staged = 0;
    let mut mem = 0;
    let mut skipped = 0u64;
    let mut skipped_at_root = 0u64;
    let mut indexed_files = 0u64;
    let mut indexed_bytes = 0u64;
    let mut storage = vec![0u64; BUFFER_BYTES / 8];
    // SAFETY: initialized unique 8-byte-aligned storage; all byte patterns valid.
    let output = unsafe { std::slice::from_raw_parts_mut(storage.as_mut_ptr().cast::<u8>(), BUFFER_BYTES) };
    let read = (|| {
        let mut pages = 0;
        loop {
            pages += 1;
            if pages > MAX_PATHS {
                return Err(Stop::Reason("NTFS layout enumeration exceeded its page limit".into()));
            }
            check(progress.cancel)?;
            let Some(malformed) = src.next(output, progress.cancel, &mut |record| {
                let Record { id, attrs, eof, names } = record;
                if attrs & DIRECTORY != 0 && names.len() != 1 || seen.contains(&id) {
                    skipped_at_root += names.len().max(1) as u64;
                    return Ok(());
                }
                if seen.len() < MAX_PATHS { seen.insert(id); }
                for name in names {
                    check(progress.cancel)?;
                    let cost = std::mem::size_of::<Child>() + name.component.len();
                    if staged >= MAX_PATHS - 1 || cost > MAX_PENDING - mem {
                        skipped_at_root += 1;
                        continue;
                    }
                    staged += 1;
                    mem += cost;
                    let bytes = eof.unwrap_or(0);
                    if attrs & (DIRECTORY | REPARSE) == 0 {
                        indexed_files += 1;
                        indexed_bytes = indexed_bytes.saturating_add(bytes);
                    }
                    pending.entry(name.parent).or_default().push(Child { id, name, attrs, eof });
                }
                Ok(())
            })? else { break };
            skipped_at_root += malformed;
            progress.pulse(&tree, indexed_files, indexed_bytes, skipped_at_root, false, None);
        }
        if !src.unchanged(root) {
            return Err(Stop::Reason("NTFS volume identity changed during enumeration".into()));
        }
        Ok(())
    })();
    timings.index_read_ms = Some(start.elapsed().as_secs_f64() * 1000.0);
    read?;
    drop(storage);
    drop(seen);

    let build_start = Instant::now();
    let build = (|| {
        let mut queue = VecDeque::from([(src.root_id(), Parent { node: 0, branch: 0, units: 2 })]);
        let mut branch_totals = Vec::<(usize, u64)>::new();
        let mut files = 0u64;
        let mut bytes = 0u64;
        let mut names_seen = HashSet::new();
        while let Some((frn, parent)) = queue.pop_front() {
            check(progress.cancel)?;
            let Some(children) = pending.remove(&frn) else { continue };
            staged -= children.len();
            names_seen.clear();
            for (i, child) in children.into_iter().enumerate() {
                check(progress.cancel)?;
                let units = parent.units + 1 + child.name.units;
                let known_bytes = child.eof.unwrap_or(0);
                if child.attrs & REPARSE != 0 || units >= 32767 ||
                   bytes.checked_add(known_bytes).is_none() ||
                   !names_seen.insert(child.name.component.clone()) {
                    skipped += 1;
                    skip(&mut tree, parent.node, 1);
                    continue;
                }
                let node = tree.nodes.len();
                let dir = child.attrs & DIRECTORY != 0;
                tree.nodes.push(Node::new(child.name.component, Some(parent.node), stamp(child.attrs, known_bytes)));
                tree.nodes[node].mft_id = child.id;
                tree.nodes[node].mft_size_known = dir || child.eof.is_some();
                tree.nodes[parent.node].children.push(node);
                let branch = if parent.node == 0 {
                    branch_totals.push((node, 0));
                    branch_totals.len() - 1
                } else { parent.branch };
                if dir {
                    queue.push_back((child.id, Parent { node, branch, units }));
                } else {
                    files += 1;
                    bytes += known_bytes;
                    let (_, total) = &mut branch_totals[branch];
                    *total += known_bytes;
                }
                if i % 256 == 0 {
                    progress.pulse(&tree, files, bytes, skipped + skipped_at_root, true, Some(&branch_totals));
                }
            }
        }
        if skipped_at_root + staged as u64 != 0 {
            skip(&mut tree, 0, skipped_at_root + staged as u64);
        }
        check(progress.cancel)?;
        tree.summarize(progress.cancel).map_err(|reason| {
            if reason == "CANCELLED" { Stop::Cancelled }
            else { Stop::Reason(format!("NTFS tree summary failed: {reason}")) }
        })?;
        Ok(())
    })();
    timings.tree_build_ms = Some(build_start.elapsed().as_secs_f64() * 1000.0);
    build?;
    tree.elapsed_ms = start.elapsed().as_millis() as u64;
    Ok(tree)
}

