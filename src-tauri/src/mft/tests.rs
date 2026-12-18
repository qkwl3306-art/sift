//! Deliberately synthetic. No drive enumeration, volume handles or admin calls.
use super::{
    index::{assemble, Source},
    layout,
    native::letter,
    ResultMft,
    Stop::{Cancelled, Fallback},
};
use crate::scanner::Tree;
use std::{
    collections::VecDeque,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY as DIR, FILE_ATTRIBUTE_REPARSE_POINT as REPARSE,
};

const ROOT: u64 = 0x0005_0000_0000_0005;
const FOLDER: u64 = 0x1000_0000_0000_0020;
const MOCK_ROOT: &str = "Q:\\";

fn put32(b: &mut [u8], off: usize, value: u32) {
    b[off..off + 4].copy_from_slice(&value.to_le_bytes());
}
fn put64(b: &mut [u8], off: usize, value: u64) {
    b[off..off + 8].copy_from_slice(&value.to_le_bytes());
}
fn wide(dst: &mut Vec<u8>, s: &str) {
    dst.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
    while dst.len() % 8 != 0 {
        dst.push(0);
    }
}

fn record(
    id: u64,
    attrs: u32,
    links: &[(u64, &str, u32)],
    streams: &[(&str, u64, u32)],
) -> Vec<u8> {
    let mut b = vec![0; 40];
    put32(&mut b, 0, 1);
    put32(&mut b, 12, attrs);
    put64(&mut b, 16, id);
    if !links.is_empty() {
        put32(&mut b, 24, 40);
    }
    for (i, &(parent, name, flags)) in links.iter().enumerate() {
        let mut label = vec![0; 24];
        put32(&mut label, 4, flags);
        put64(&mut label, 8, parent);
        put32(&mut label, 16, 2 * name.encode_utf16().count() as u32);
        wide(&mut label, name);
        let size = label.len() as u32;
        if i + 1 < links.len() {
            put32(&mut label, 0, size);
        }
        b.extend(label);
    }
    let pos = b.len() as u32;
    if !streams.is_empty() {
        put32(&mut b, 28, pos);
    }
    for (i, &(name, size, kind)) in streams.iter().enumerate() {
        let mut s = vec![0; 48];
        put32(&mut s, 0, 2);
        put32(&mut s, 8, if size < 10 { 4 | 8 } else { 0 });
        put64(&mut s, 16, 4096);
        put64(&mut s, 24, size);
        put32(&mut s, 36, kind);
        put32(&mut s, 44, 2 * name.encode_utf16().count() as u32);
        wide(&mut s, name);
        let bytes = s.len() as u32;
        if i + 1 < streams.len() {
            put32(&mut s, 4, bytes);
        }
        b.extend(s);
    }
    b
}

fn entry(id: u64, parent: u64, name: &str, len: u64) -> Vec<u8> {
    record(id, 0, &[(parent, name, 1)], &[("::$DATA", len, 0x80)])
}
fn dir(id: u64, parent: u64, name: &str) -> Vec<u8> {
    record(id, DIR, &[(parent, name, 1)], &[])
}
fn page(mut records: Vec<Vec<u8>>) -> Vec<u8> {
    let mut b = vec![0; 16];
    let n = records.len();
    put32(&mut b, 0, n as u32);
    put32(&mut b, 4, 16);
    put32(&mut b, 8, 1);
    for (i, r) in records.iter_mut().enumerate() {
        let size = r.len() as u32;
        if i + 1 < n {
            put32(r, 4, size);
        }
        b.extend_from_slice(r);
    }
    b
}

struct Mock {
    chunks: VecDeque<Vec<u8>>,
    changed: bool,
}
impl Mock {
    fn new(chunks: Vec<Vec<u8>>) -> Self {
        Self {
            chunks: chunks.into(),
            changed: false,
        }
    }
    fn run(&mut self) -> ResultMft<Tree> {
        assemble(
            self,
            Path::new(MOCK_ROOT),
            "synthetic",
            &AtomicBool::new(false),
            &|_| {},
            &mut super::Timing::default(),
        )
    }
}
impl Source for Mock {
    fn next(&mut self, out: &mut [u8], cancel: &AtomicBool, visit: &mut dyn FnMut(layout::Record) -> ResultMft<()>) -> ResultMft<Option<u64>> {
        assert_eq!(out.len(), 8 * 1024 * 1024);
        assert_eq!(out.as_ptr().align_offset(8), 0);
        let Some(p) = self.chunks.pop_front() else {
            return Ok(None);
        };
        out[..p.len()].copy_from_slice(&p);
        layout::decode_counted(&out[..p.len()], cancel, visit).map(Some)
    }
    fn root_id(&self) -> u64 {
        ROOT
    }
    fn unchanged(&self, _: &Path) -> bool {
        !self.changed
    }

}

#[test]
fn strict_drive_letter_gate() {
    assert_eq!(letter(Path::new(MOCK_ROOT)), Some(b'Q'));
    assert_eq!(letter(Path::new("z:\\")), Some(b'Z'));
    for s in [
        "Q:",
        "Q:/",
        "Q:\\sub\\..",
        "Q:\\\\",
        "\\\\?\\Q:\\",
        "\\\\.\\Q:",
        "\\\\server\\share\\",
        "1:\\",
        "／:\\",
    ] {
        assert_eq!(letter(Path::new(s)), None);
    }
}

#[test]
fn unordered_parents_hard_links_resident_and_sparse_sizes() {
    let big = (1u64 << 34) + 17;
    let mut src = Mock::new(vec![
        page(vec![
            entry(300, FOLDER, "文件🎵", big),
            entry(301, FOLDER, "empty", 0),
        ]),
        page(vec![
            dir(FOLDER, ROOT, "music"),
            record(
                302,
                0,
                &[
                    (ROOT, "original", 1),
                    (ROOT, "ORIG~1", 2),
                    (FOLDER, "second", 0),
                ],
                &[
                    (":mark:$DATA", 999, 0x80),
                    ("", 5, 0x80),
                    ("::$INDEX_ROOT", 23, 0x90),
                ],
            ),
        ]),
    ]);
    let tree = src.run().unwrap();
    assert!(tree.mft && !tree.fallback);
    assert_eq!(tree.nodes.len(), 6);
    assert_eq!(tree.nodes[0].bytes, big + 10);
    assert_eq!(tree.nodes[0].files, 4);
    assert_eq!(
        tree.nodes.iter().find(|n| n.name == "music").unwrap().bytes,
        big + 5
    );
    for (id, n) in tree.nodes.iter().enumerate().skip(1) {
        assert!(n.parent.unwrap() < id);
        assert!(n.stamp.modified.is_none() && n.stamp.created.is_none());
    }
}

#[test]
fn no_reparse_or_wrong_sequence_descendants() {
    let mut src = Mock::new(vec![page(vec![
        record(50, DIR | REPARSE, &[(ROOT, "junction", 1)], &[]),
        dir(51, 50, "bypassed"),
        entry(52, 51, "hidden", 150),
        dir(60, ROOT, "blocked"),
        dir(61, 60, "child"),
        entry(62, 61, "denied", 140),
        dir(70, ROOT, "good"),
        entry(71, 70, "ok", 5),
        entry(72, 70 + (1 << 48), "stale", 6),
        dir(80, 81, "cycle-a"),
        dir(81, 80, "cycle-b"),
        entry(9, ROOT, "reserved", 1024),
    ])]);
    let tree = src.run().unwrap();
    assert_eq!(
        (tree.nodes.len(), tree.nodes[0].bytes, tree.nodes[0].files),
        (6, 145, 2)
    );
    assert!(tree.nodes[0].skipped >= 2);
}

#[test]
fn rejects_bad_offsets_versions_lengths_and_unrecognized_stream_data() {
    let one = page(vec![entry(20, ROOT, "A", 17)]);
    let parse = |b: &[u8]| layout::decode(b, &AtomicBool::new(false), |_| Ok(()));
    assert!(parse(&one).is_ok());
    for cut in 0..56 {
        assert_eq!(parse(&one[..cut]), Err(Fallback), "{cut}");
    }
    for (off, value) in [(0, 10), (4, 4), (8, 0), (20, 8)] {
        let mut bad = one.clone();
        put32(&mut bad, off, value);
        assert_eq!(parse(&bad), Err(Fallback), "offset {off}");
    }
    for (off, value) in [(16, 2), (40, 44), (44, 40), (48, 80), (56, 1),
                         (72, u32::MAX), (88, 3), (92, 1), (96, 16), (100, 4),
                         (120, 8), (132, u32::MAX)] {
        let mut bad = one.clone();
        put32(&mut bad, off, value);
        let skipped = layout::decode_counted(&bad, &AtomicBool::new(false), |_| panic!("bad record visited"));
        assert_eq!(skipped, Ok(1), "offset {off}");
    }
}

#[test]
fn path_and_size_ambiguity_are_record_local() {
    for name in [".", "..", "\\bad", "sub/path", "name:stream", "C:foo", "tail ", "tail.", "nul.txt", "COM1", "lpt2.dll", "x\u{0}y"] {
        let data = page(vec![entry(20, ROOT, name, 7), entry(21, ROOT, "kept", 8)]);
        let tree = Mock::new(vec![data]).run().unwrap();
        assert_eq!((tree.nodes[0].bytes, tree.nodes[0].skipped), (8, 1));
    }
    for (streams, files) in [
        (vec![], 1),
        (vec![(":only:$DATA", 7, 128)], 1),
        (vec![("", u64::MAX, 128)], 0),
        (vec![("", 3, 128), ("::$DATA", 2, 128)], 0),
    ] {
        let mut src = Mock::new(vec![page(vec![record(20, 0, &[(ROOT, "x", 1)], &streams)])]);
        let tree = src.run().unwrap();
        assert_eq!((tree.nodes[0].files, tree.nodes[0].bytes), (files, 0));
    }
}

#[test]
fn duplicate_records_and_links_are_skipped_but_changed_volumes_fall_back() {
    let top = page(vec![entry(20, ROOT, "x", 7)]);
    let mut changed = Mock::new(vec![top.clone()]);
    changed.changed = true;
    assert!(matches!(changed.run(), Err(super::Stop::Reason(_))));
    let mut dup = Mock::new(vec![top.clone(), top, page(vec![entry(21, ROOT, "x", 2)])]);
    let tree = dup.run().unwrap();
    assert_eq!((tree.nodes[0].bytes, tree.nodes[0].skipped), (7, 2));
}

#[test]
fn cancellation_before_or_during_decode_is_terminal() {
    let flag = AtomicBool::new(true);
    let data = page(vec![entry(20, ROOT, "a", 1), entry(21, ROOT, "b", 1)]);
    let mut src = Mock::new(vec![data.clone()]);
    assert!(matches!(
        assemble(&mut src, Path::new(MOCK_ROOT), "qa", &flag, &|_| {}, &mut super::Timing::default()),
        Err(Cancelled)
    ));
    assert_eq!(src.chunks.len(), 1);
    flag.store(false, Ordering::Relaxed);
    let mut visits = 0;
    assert_eq!(
        layout::decode(&data, &flag, |_| {
            visits += 1;
            flag.store(true, Ordering::Relaxed);
            Ok(())
        }),
        Err(Cancelled)
    );
    assert_eq!(visits, 1);
}

#[test]
fn staged_pages_and_future_parents_are_consistent() {
    let mut pages = vec![];
    for row in 0..16 {
        pages.push(page(
            (0..512)
                .map(|col| {
                    entry(
                        10_000 + row * 512 + col,
                        100 + col,
                        &format!("file{row}"),
                        row + 1,
                    )
                })
                .collect(),
        ));
    }
    pages.push(page(
        (0..512)
            .map(|col| dir(100 + col, ROOT, &format!("folder{col}")))
            .collect(),
    ));
    let mut src = Mock::new(pages);
    let tree = src.run().unwrap();
    assert_eq!(
        (tree.nodes[0].files, tree.nodes[0].bytes),
        (8192, 512 * 136)
    );
    assert_eq!(tree.nodes[0].children.len(), 512);
}

#[test]
fn v03_single_bad_record_preserves_valid_neighbors_and_never_opens_directories() {
    let mut src = Mock::new(vec![
        page(vec![
            entry(101, FOLDER, "good-child", 22),
            entry(102, ROOT, "bad/name", 99),
            record(103, 0, &[(ROOT, "no-unnamed-data", 1)], &[(":x:$DATA", 7, 128)]),
        ]),
        page(vec![
            dir(FOLDER, ROOT, "good-dir"),
            entry(104, ROOT, "good-root", 11),
            entry(105, FOLDER + (1 << 48), "orphan", 99),
        ]),
    ]);
    let tree = src.run().unwrap();
    assert_eq!((tree.nodes[0].files, tree.nodes[0].bytes), (3, 33));
    assert!(tree.nodes[0].skipped >= 2);
}


#[test]
fn v03_wide_multipage_staged_build_reports_times_and_keeps_good_records() {
    let mut pages = Vec::new();
    const DIRS: u64 = 512;
    const ROWS: u64 = 200;
    for row in 0..ROWS {
        let mut records: Vec<_> = (0..DIRS)
            .map(|i| entry(100_000 + row * DIRS + i, 1000 + i, &format!("f{row}"), row + 1))
            .collect();
        records.push(entry(500_000 + row, ROOT, "bad/name", 99));
        pages.push(page(records));
    }
    pages.push(page((0..DIRS).map(|i| dir(1000 + i, ROOT, &format!("d{i}"))).collect()));
    let mut source = Mock::new(pages);
    let mut timing = super::Timing::default();
    let tree = assemble(&mut source, Path::new(MOCK_ROOT), "perf-synthetic",
        &AtomicBool::new(false), &|_| {}, &mut timing).unwrap();
    assert_eq!(tree.nodes[0].files, DIRS * ROWS);
    assert_eq!(tree.nodes[0].bytes, DIRS * ROWS * (ROWS + 1) / 2);
    assert_eq!(tree.nodes[0].skipped, ROWS);
    assert_eq!(tree.nodes[0].children.len() as u64, DIRS);
    let read = timing.index_read_ms.unwrap();
    let build = timing.tree_build_ms.unwrap();
    assert!(read.is_finite() && read >= 0.0 && build.is_finite() && build >= 0.0);
    eprintln!("synthetic records={}, layout/decode={read:.3} ms, tree={build:.3} ms", DIRS * ROWS + ROWS + DIRS);
}

