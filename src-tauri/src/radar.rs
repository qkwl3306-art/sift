//! Top-100 analysis of a completed scan. No file access, path probing, or
//! destructive operation lives here; the resulting IDs use the original scan.
use crate::scanner::{Res, Tree};
use serde::{Deserialize, Serialize};
use std::{
    cmp::{Ordering, Reverse},
    collections::BinaryHeap,
    ffi::OsStr,
    path::Path,
};

const LIMIT: usize = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    #[default]
    All,
    Video,
    Archive,
    Installer,
    Model,
    Other,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Row {
    pub id: usize,
    pub name: String,
    pub path: String,
    pub bytes: u64,
    pub kind: Kind,
    pub protected: Option<&'static str>,
    pub advice: crate::advisor::Advice,
}

const VIDEO: &[&[u8]] = &[
    b"mp4", b"mkv", b"avi", b"mov", b"webm", b"wmv", b"m4v", b"flv", b"rm", b"rmvb", b"3gp",
    b"3g2", b"mpg", b"mpeg", b"m2ts", b"vob", b"mxf", b"f4v", b"ogv", b"asf", b"braw",
];
const ARCHIVE: &[&[u8]] = &[
    b"zip", b"rar", b"7z", b"tar", b"gz", b"bz2", b"xz", b"zst", b"tgz", b"tbz", b"tbz2", b"txz",
    b"tzst", b"br", b"cab", b"lz", b"lz4", b"zipx",
];
const INSTALLER: &[&[u8]] = &[
    b"exe",
    b"msi",
    b"msp",
    b"msix",
    b"msixbundle",
    b"appx",
    b"appxbundle",
    b"apk",
    b"apks",
    b"aab",
    b"ipa",
    b"iso",
    b"img",
    b"dmg",
    b"pkg",
    b"vhd",
    b"vhdx",
    b"vmdk",
    b"vdi",
    b"qcow",
    b"qcow2",
    b"wim",
    b"esd",
    b"deb",
    b"rpm",
    b"appimage",
    b"nrg",
    b"toast",
    b"udf",
];
const MODEL: &[&[u8]] = &[
    b"safetensors",
    b"gguf",
    b"ggml",
    b"ckpt",
    b"onnx",
    b"pt",
    b"pth",
    b"pb",
    b"tflite",
    b"mlmodel",
    b"mlpackage",
    b"h5",
    b"hdf5",
    b"npy",
    b"npz",
    b"mat",
    b"arrow",
    b"parquet",
    b"feather",
    b"avro",
    b"orc",
    b"csv",
    b"tsv",
    b"jsonl",
    b"db",
    b"db3",
    b"sqlite",
    b"sqlite3",
    b"mdb",
    b"accdb",
    b"mdf",
    b"ldf",
    b"bakdb",
    b"fbx",
    b"obj",
    b"gltf",
    b"glb",
    b"blend",
    b"stl",
    b"usd",
    b"usda",
    b"usdc",
    b"usdz",
];

fn classify(name: &OsStr) -> Kind {
    // Extension-based labels only. In particular, .ts and .bin are too
    // ambiguous to classify as video or model. Inspect no file contents.
    let Some(ext) = Path::new(name).extension() else {
        return Kind::Other;
    };
    let ext = ext.as_encoded_bytes();
    if ext.is_empty() || ext.len() > 16 || !ext.is_ascii() {
        return Kind::Other;
    }
    let contains = |list: &[&[u8]]| list.iter().any(|e| ext.eq_ignore_ascii_case(e));
    if contains(VIDEO) {
        Kind::Video
    } else if contains(ARCHIVE) {
        Kind::Archive
    } else if contains(INSTALLER) {
        Kind::Installer
    } else if contains(MODEL) {
        Kind::Model
    } else {
        Kind::Other
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Rank<'a> {
    id: usize,
    size: u64,
    name: &'a OsStr,
}
impl Ord for Rank<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        // Larger files first, then lexicographically smaller names, then
        // original node ID. A tie is deterministic for this snapshot.
        self.size
            .cmp(&other.size)
            .then_with(|| other.name.cmp(self.name))
            .then_with(|| other.id.cmp(&self.id))
    }
}
impl PartialOrd for Rank<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub(crate) fn query(
    tree: &Tree,
    kind: Kind,
    min_bytes: u64,
    mut blocked: impl FnMut(usize, &Path) -> Option<&'static str>,
) -> Res<Vec<Row>> {
    let Some(root) = tree
        .nodes
        .first()
        .filter(|n| n.stamp.dir && n.parent.is_none() && !n.gone)
    else {
        return Err("没有可用的扫描结果，请先扫描。".into());
    };
    let mut best: BinaryHeap<Reverse<Rank<'_>>> = BinaryHeap::with_capacity(LIMIT);
    // Don't push all siblings or follow every parent chain. The stack's
    // storage tracks only depth; gone folders automatically prune all their
    // descendants, even though those node slots may still exist in Tree.
    let mut visits = vec![(0, root.children.iter())];
    while let Some((parent, children)) = visits.last_mut() {
        let Some(&id) = children.next() else {
            visits.pop();
            continue;
        };
        let Some(n) = tree
            .nodes
            .get(id)
            .filter(|n| !n.gone && id > *parent && n.parent == Some(*parent))
        else {
            continue;
        };
        if n.stamp.dir {
            if !n.children.is_empty() {
                visits.push((id, n.children.iter()));
            }
            continue;
        }
        if min_bytes > 0 && n.bytes <= min_bytes {
            continue;
        }
        let rank = Rank {
            id,
            size: n.bytes,
            name: &n.name,
        };
        // Once full, records already worse than the worst selected rank
        // cannot enter, regardless of category. Rejected categories never
        // consume a Top 100 slot.
        if best.len() == LIMIT && best.peek().is_some_and(|last| rank <= last.0) {
            continue;
        }
        if kind != Kind::All && classify(&n.name) != kind {
            continue;
        }
        if best.len() == LIMIT {
            if let Some(mut worst) = best.peek_mut() {
                *worst = Reverse(rank);
            }
        } else {
            best.push(Reverse(rank));
        }
    }

    // Only selected records need an owned path, owned names or a protection
    // callback. No caller-controlled path is accepted by the action handlers.
    best.into_sorted_vec()
        .into_iter()
        .map(|Reverse(rank)| {
            let id = rank.id;
            let path = tree.path(id)?;
            let protected = blocked(id, &path);
            let advice = crate::advisor::advise(tree, id, &path, protected, &mut 0);
            Ok(Row {
                id,
                name: rank.name.to_string_lossy().into_owned(),
                path: path.to_string_lossy().into_owned(),
                bytes: rank.size,
                kind: if kind == Kind::All {
                    classify(rank.name)
                } else {
                    kind
                },
                protected,
                advice,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::{Node, Stamp};
    use std::{path::PathBuf, time::SystemTime};

    // All radar tests use purely in-memory trees and nonexistent paths.
    fn node(name: &str, parent: Option<usize>, dir: bool, len: u64) -> Node {
        Node::new(
            name.into(),
            parent,
            Stamp {
                dir,
                len,
                modified: Some(SystemTime::UNIX_EPOCH),
                created: Some(SystemTime::UNIX_EPOCH),
                attrs: 0,
                #[cfg(unix)]
                inode: (0, 0),
            },
        )
    }
    fn tree() -> Tree {
        Tree {
            root: PathBuf::from("synthetic-radar"),
            run_id: "radar-test".into(),
            nodes: vec![node("synthetic", None, true, 0)],
            elapsed_ms: 0,
            mft: false,
            mft_volume: None,
            fallback: false,
        }
    }
    fn add(t: &mut Tree, parent: usize, name: &str, dir: bool, size: u64) -> usize {
        let id = t.nodes.len();
        t.nodes.push(node(name, Some(parent), dir, size));
        t.nodes[parent].children.push(id);
        id
    }

    #[test]
    fn classify_examples_case_insensitively_without_implying_file_content() {
        for (name, want) in [
            ("纪录片.MP4", Kind::Video),
            ("clip.m2ts", Kind::Video),
            ("cam.BRAW", Kind::Video),
            ("backup.tar.zst", Kind::Archive),
            ("volume.7z", Kind::Archive),
            ("image.ISO", Kind::Installer),
            ("setup.msixbundle", Kind::Installer),
            ("vm.qcow2", Kind::Installer),
            ("app.apk", Kind::Installer),
            ("weights.SAFETENSORS", Kind::Model),
            ("tables.parquet", Kind::Model),
            ("asset.glb", Kind::Model),
            ("db.sqlite3", Kind::Model),
            ("code.ts", Kind::Other),
            ("bytes.bin", Kind::Other),
            ("hidden", Kind::Other),
            (".mp4", Kind::Other),
            ("README.", Kind::Other),
            ("副本.视频", Kind::Other),
        ] {
            assert_eq!(classify(OsStr::new(name)), want, "{name}");
        }
    }

    #[test]
    fn limited_order_matches_a_full_sort_including_size_ties() {
        let mut t = tree();
        for group in 0..7 {
            let p = add(&mut t, 0, &format!("group-{group}"), true, 30_000);
            for n in 0..500 {
                let size = (n * 997 % 127) as u64;
                add(&mut t, p, &format!("file-{n:04}.zip"), false, size);
            }
        }
        // Child traversal can be differently ordered by directory paging.
        t.nodes[0].children.reverse();
        let mut callbacks = 0;
        let rows = query(&t, Kind::All, 0, |id, path| {
            callbacks += 1;
            assert_eq!(path.file_name().unwrap(), t.nodes[id].name);
            None
        })
        .unwrap();
        assert_eq!(rows.len(), LIMIT);
        assert_eq!(callbacks, LIMIT);
        let mut expected: Vec<_> = t
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| !n.stamp.dir)
            .collect();
        expected.sort_unstable_by(|(ia, a), (ib, b)| {
            b.bytes
                .cmp(&a.bytes)
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| ia.cmp(ib))
        });
        assert_eq!(
            rows.iter().map(|r| r.id).collect::<Vec<_>>(),
            expected.iter().take(LIMIT).map(|e| e.0).collect::<Vec<_>>()
        );
        assert_eq!(rows[0].path, t.path(rows[0].id).unwrap().to_string_lossy());
    }

    #[test]
    fn applies_type_and_strict_byte_threshold_before_taking_top_100() {
        let mut t = tree();
        for i in 0..200 {
            add(&mut t, 0, &format!("other-{i}.iso"), false, 2_000_000_000);
        }
        for i in 0..140 {
            add(
                &mut t,
                0,
                &format!("video-{i:03}.mp4"),
                false,
                500_000_000 + i,
            );
        }
        let v = query(&t, Kind::Video, 500_000_000, |_, _| None).unwrap();
        assert_eq!(v.len(), LIMIT);
        assert_eq!(v[0].name, "video-139.mp4");
        assert_eq!(v[99].name, "video-040.mp4");
        let at_edge = query(&t, Kind::Video, 500_000_138, |_, _| None).unwrap();
        assert_eq!(at_edge.len(), 1);
        assert_eq!(at_edge[0].bytes, 500_000_139);
        let zero = add(&mut t, 0, "ordinary.txt", false, 0);
        assert_eq!(query(&t, Kind::Other, 0, |_, _| None).unwrap()[0].id, zero);
        assert!(query(&t, Kind::Other, 1, |_, _| None).unwrap().is_empty());
        assert!(query(&t, Kind::All, u64::MAX, |_, _| None)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn excludes_tombstones_orphans_and_folders_and_tracks_protection() {
        let mut t = tree();
        let dropped = add(&mut t, 0, "gone-dir", true, 9_999);
        let invisible = add(&mut t, dropped, "tombstone.mkv", false, 9_999);
        let existing = add(&mut t, 0, "eligible.MKV", false, 45);
        let recycled = add(&mut t, 0, "gone.mkv", false, 9_999);
        t.nodes[dropped].gone = true;
        t.nodes[recycled].gone = true;
        t.nodes[0].children.push(invisible); // not its true parent
        let live = query(&t, Kind::Video, 0, |id, _| {
            assert_eq!(id, existing);
            Some("系统文件受保护")
        })
        .unwrap();
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].protected, Some("系统文件受保护"));
        t.mft = true;
        let locked = query(&t, Kind::All, 0, |_, _| None).unwrap();
        assert_eq!(locked[0].id, existing);
        assert_eq!(locked[0].protected, None);
    }

    #[test]
    fn serde_wire_contract_has_no_directories_or_unclassified_all_label() {
        assert_eq!(
            serde_json::from_str::<Kind>("\"installer\"").unwrap(),
            Kind::Installer
        );
        assert!(serde_json::from_str::<Kind>("\"unsupported\"").is_err());
        let mut t = tree();
        add(&mut t, 0, "Z.ZIP", false, 73);
        let rows = query(&t, Kind::All, 0, |_, _| None).unwrap();
        let payload = serde_json::to_value(&rows[0]).unwrap();
        assert_eq!(payload["id"], 1);
        assert_eq!(payload["bytes"], 73);
        assert_eq!(payload["kind"], "archive");
        assert_eq!(payload["protected"], serde_json::Value::Null);
        assert_eq!(payload["advice"]["level"], "caution");
        assert_eq!(payload["advice"]["source"], "rule");
        assert_eq!(payload.as_object().unwrap().len(), 7);
    }
}
