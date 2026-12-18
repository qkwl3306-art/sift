//! Optional, query-only Windows NTFS path. An unsupported volume / response
//! restarts with the ordinary walker; cancellation MUST NOT restart the scan.
//! See mft/README.md for limits and why this is not a physical-space estimate.
use crate::scanner::{Progress, Res, Tree};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

#[cfg(windows)]
mod index;
#[cfg(windows)]
mod layout;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod raw;
#[cfg(all(windows, test))]
mod tests;

#[cfg(windows)]
#[derive(Debug, PartialEq, Eq)]
enum Stop {
    Fallback,
    Reason(String),
    Cancelled,
}
#[cfg(windows)]
type ResultMft<T> = Result<T, Stop>;

#[cfg(windows)]
fn check(cancel: &AtomicBool) -> ResultMft<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(Stop::Cancelled)
    } else {
        Ok(())
    }
}

pub fn is_elevated() -> bool {
    #[cfg(windows)]
    {
        native::elevated() == Some(true)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Recycle only with a verified token and normal Windows ACL checks.
 /// Elevation is not permission to bypass per-path protections.
pub fn can_modify() -> bool {
    #[cfg(windows)]
    {
        native::elevated().is_some() && native::ordinary_acl_checks().is_some()
    }
    #[cfg(not(windows))]
    {
        true
    }
}

pub fn eligible_root(root: &Path) -> bool {
    #[cfg(windows)]
    {
        native::identity(root).is_some()
    }
    #[cfg(not(windows))]
    {
        let _ = root;
        false
    }
}

pub enum Attempt {
    Ready { tree: Tree, index_read_ms: f64, tree_build_ms: f64 },
    Fallback { reason: String, index_read_ms: Option<f64>, tree_build_ms: Option<f64> },
}
#[cfg(windows)]
#[derive(Default)]
struct Timing {
    index_read_ms: Option<f64>,
    tree_build_ms: Option<f64>,
}

pub fn try_scan(
    root: &Path,
    run_id: &str,
    cancel: &AtomicBool,
    emit: &(dyn Fn(Progress) + Sync),
) -> Res<Attempt> {
    if cancel.load(Ordering::Relaxed) { return Err("CANCELLED".into()) }
    let unsupported = |reason: &str| Attempt::Fallback {
        reason: reason.into(), index_read_ms: None, tree_build_ms: None
    };
    #[cfg(windows)]
    {
        match native::elevated() {
            Some(true) => (),
            Some(false) => return Ok(unsupported("管理员权限未开启")),
            None => return Ok(unsupported("无法验证 Windows 提权令牌")),
        }
        let started = std::time::Instant::now();
        let mut timings = Timing::default();
        let volume = native::Volume::open(root, cancel);
        let prepare_ms = started.elapsed().as_secs_f64() * 1000.0;
        let attempted = volume.and_then(|mut volume| {
            let mut tree = index::assemble(&mut volume, root, run_id, cancel, emit, &mut timings)?;
            tree.elapsed_ms = started.elapsed().as_millis() as u64;
            Ok(tree)
        });
        timings.index_read_ms = Some(prepare_ms + timings.index_read_ms.unwrap_or_default());
        if cancel.load(Ordering::Relaxed) { return Err("CANCELLED".into()) }
        let failed = |reason: String| Attempt::Fallback {
            reason, index_read_ms: timings.index_read_ms, tree_build_ms: timings.tree_build_ms,
        };
        match attempted {
            Ok(tree) => Ok(Attempt::Ready {
                tree, index_read_ms: timings.index_read_ms.unwrap_or(0.0),
                tree_build_ms: timings.tree_build_ms.unwrap_or(0.0)
            }),
            Err(Stop::Cancelled) => Err("CANCELLED".into()),
            Err(Stop::Fallback) => Ok(failed("原始 NTFS 元数据结构或记录映射无效".into())),
            Err(Stop::Reason(reason)) => Ok(failed(reason)),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (root, run_id, emit);
        Ok(unsupported("此平台不支持 Windows NTFS 索引扫描"))
    }
}


#[cfg(all(windows, test))]
#[test]
#[ignore = "read-only real NTFS smoke; requires elevated token"]
fn riot_mft_readonly_probe() {
    let root = Path::new(r"C:\");
    let cancel = AtomicBool::new(false);
    let Attempt::Ready { tree, index_read_ms, tree_build_ms } =
        try_scan(root, "riot-mft-readonly", &cancel, &|_| {}).unwrap() else {
            panic!("raw MFT scan was unavailable");
        };
    let find = |parent: usize, label: &str| tree.nodes[parent].children.iter().copied()
        .find(|&i| tree.nodes[i].name.eq_ignore_ascii_case(label))
        .unwrap_or_else(|| panic!("{label} not indexed"));
    let guard = crate::cleaner::Guards::new(root);
    let base = find(0, "Riot Games");
    let names = ["League of Legends (PBE)", "Teamfight Tactics", "Riot Client"];
    println!("timings read={index_read_ms:.0}ms build={tree_build_ms:.0}ms");
    for name in names {
        let id = find(base, name);
        let node = &tree.nodes[id];
        let path = tree.path(id).unwrap();
        println!("{name}: files={} skipped={} unsafe={} reason={:?}", node.files,
            node.skipped, node.unsafe_child, guard.reason(&tree, id, &path));
        let mut queue = vec![id];
        let mut candidates = std::collections::BTreeMap::<(u32,u32), usize>::new();
        let mut unknown = 0;
        while let Some(i) = queue.pop() {
            let n = &tree.nodes[i];
            queue.extend(&n.children);
            if n.protection_flags(true) != 0 {
                use std::os::windows::fs::MetadataExt;
                let live = std::fs::symlink_metadata(tree.path(i).unwrap()).unwrap().file_attributes();
                *candidates.entry((n.stamp.attrs,live)).or_default() += 1;
                unknown += usize::from(n.mft_id==0);
            }
        }
        println!("blocked attribute pairs (MFT, Win32): {candidates:x?}; missing IDs: {unknown}");
        assert_eq!(node.skipped, 0);
        assert_eq!(guard.reason(&tree, id, &path), None);
        let count = crate::cleaner::verify_preflight_readonly(&tree, id)
            .unwrap_or_else(|why| panic!("{name}: recycle preflight failed: {why}"));
        assert!(count as u64 > node.files);
        println!("{name}: {count} verified by read-only preflight (nothing moved)");
    }
    for name in ["Windows", "Program Files"] {
        let id=find(0,name);
        assert!(guard.reason(&tree,id,&tree.path(id).unwrap()).is_some());
    }
}

