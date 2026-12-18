//! Disk-use guidance only. Inspects the completed scan's in-memory nodes; never opens a file.
use crate::scanner::Tree;
use serde::{Deserialize, Serialize};
use std::path::Path;

const DIRECTORY_BUDGET: usize = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level { Safe, Caution, Keep, Unknown }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source { Rule, Content, Ai }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Advice {
    pub level: Level,
    pub purpose: String,
    pub impact: String,
    pub source: Source,
}
use Level::{Caution, Keep, Safe, Unknown};

fn make(level: Level, purpose: &str, impact: &str, source: Source) -> Advice {
    Advice { level, purpose: purpose.into(), impact: impact.into(), source }
}
fn rule(level: Level, purpose: &str, impact: &str) -> Advice {
    make(level, purpose, impact, Source::Rule)
}
fn unknown() -> Advice {
    rule(Unknown, "未知用途 · 请打开确认", "仅凭现有信息无法判断，先确认内容与是否已有备份。")
}
const CACHE: &str = "确认相关软件已退出后可清理；缓存通常会重建，首次打开可能更慢。";
const PERSONAL: &str = "可能是唯一副本或原始素材，确认已备份前不要删除。";
const INSTALLED: &str = "直接删除会影响应用或游戏运行；如不再使用，优先从官方客户端卸载。";
const MODEL: &str = "有关的本地任务将无法使用这些模型，可能需重新下载或训练。";
const DEV: &str = "先关闭项目，且确认依赖可重装；下次安装或构建会重新生成。";
const CODE: &str = "可能包含源码、配置和未提交改动，确认版本库及备份后再处理。";
const SYSTEM: &str = "由系统使用，删除可能导致系统或应用无法正常工作，请勿手动清理。";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
enum Kind { Model, Video, Image, Document, Installer, Audio, Bin, Archive, Other }
fn classify(name: &str) -> Kind {
    let Some((stem, ext)) = name.rsplit_once('.') else { return Kind::Other };
    if stem.is_empty() || ext.len() > 13 { return Kind::Other }
    match ext.to_ascii_lowercase().as_str() {
        "safetensors" | "gguf" | "ckpt" | "pth" | "pt" | "onnx" | "ggml" => Kind::Model,
        "mp4" | "mkv" | "mov" | "avi" | "flv" | "webm" | "ts" | "m2ts" | "wmv" | "m4v" => Kind::Video,
        "jpg" | "jpeg" | "png" | "heic" | "webp" | "raw" | "psd" | "ai" | "dng" | "svg" | "tiff" => Kind::Image,
        "docx" | "doc" | "pdf" | "xlsx" | "xls" | "pptx" | "ppt" | "md" | "txt" | "odt" | "rtf" => Kind::Document,
        "exe" | "msi" | "iso" | "vhdx" | "vmdk" | "img" | "vhd" | "msix" | "apk" | "dmg" | "ipa" => Kind::Installer,
        "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "bz2" | "zst" => Kind::Archive,
        "mp3" | "wav" | "flac" | "m4a" | "aac" | "ogg" | "aiff" => Kind::Audio,
        "bin" => Kind::Bin,
        _ => Kind::Other,
    }
}
pub fn classify_extension(name: &str) -> &'static str {
    match classify(name) {
        Kind::Model => "model",
        Kind::Video => "video",
        Kind::Image => "image",
        Kind::Document => "document",
        Kind::Installer => "installer",
        Kind::Archive => "archive",
        Kind::Audio => "audio",
        Kind::Bin => "binary",
        Kind::Other => "other",
    }
}
fn project_marker(s: &str) -> bool {
    ["package.json", "cargo.toml", "pyproject.toml", "pom.xml", ".git"]
        .iter().any(|v| s.eq_ignore_ascii_case(v))
        || s.rsplit_once('.').is_some_and(|(base, ext)| !base.is_empty() && ext.eq_ignore_ascii_case("sln"))
}
fn has_marker(tree: &Tree, id: usize, marker: &str, budget: &mut usize) -> bool {
    let Some(node) = tree.nodes.get(id) else { return false };
    for &i in node.children.iter().take((*budget).min(128)) {
        *budget -= 1;
        if tree.nodes.get(i).is_some_and(|n| !n.gone && !n.stamp.dir
            && n.name.to_str().is_some_and(|v| v.eq_ignore_ascii_case(marker))) {
            return true;
        }
    }
    false
}

fn named(tree: &Tree, id: usize, path: &Path, budget: &mut usize) -> Option<Advice> {
    let node = tree.nodes.get(id)?;
    let raw_name = path.file_name().unwrap_or(&node.name).to_str()?;
    let name = raw_name.to_ascii_lowercase();
    // Accept both separators. Context matters for generic names such as Cache or Msg.
    let p = path.to_str()?.to_ascii_lowercase();
    let mut components = p.split(['\\','/']).filter(|s| !s.is_empty() && *s != "?");
    let first = components.next().unwrap_or("");
    let top = if first.ends_with(':') { components.next().unwrap_or("") } else { first };
    let is = |needle: &str| p.split(['\\','/']).any(|x| x == needle);
    let chat = ["wechat", "weixin", "wechat files", "xwechat_files", "tencent files", "qq", "qqnt"]
        .iter().any(|s| is(s));
    let editing = ["jianyingpro", "capcut", "剪映"].iter().any(|s| is(s));
    if matches!(name.as_str(), "pagefile.sys" | "hiberfil.sys" | "swapfile.sys") && !node.stamp.dir {
        return Some(rule(Keep, match name.as_str() {
            "pagefile.sys" => "Windows 虚拟内存页文件",
            "hiberfil.sys" => "Windows 系统休眠文件",
            _ => "Windows 系统交换文件",
        }, SYSTEM));
    }
    if is(".ssh") || is(".gnupg") || is(".aws") {
        return Some(rule(Keep, "安全密钥、证书或服务凭据", "删除后可能无法登录服务器、解密文件或恢复账号配置。"));
    }
    if chat && ["msg", "message", "messages", "nt_qq"].iter().any(|s| is(s))
        && !matches!(name.as_str(), "cache" | "temp" | "code cache" | "gpucache") {
        return Some(rule(Keep, "微信或 QQ 聊天数据与索引", "可能导致聊天记录或本地备份丢失。"));
    }
    if node.stamp.dir {
        let a = match name.as_str() {
            "windows" if top == "windows" => rule(Keep, "Windows 系统及组件目录", SYSTEM),
            "system32" | "syswow64" | "winsxs" => rule(Keep, "系统组件与运行库目录", SYSTEM),
            "program files" | "program files (x86)" => rule(Keep, "已安装应用程序的主目录", SYSTEM),
            "programdata" => rule(Keep, "各用户共用的应用配置与数据", SYSTEM),
            "users" if top == "users" => rule(Keep, "本机所有用户的账户资料目录", SYSTEM),
            "$recycle.bin" => rule(Keep, "Windows 用来暂存已回收项目", "请通过 Windows 回收站管理，别直接改动这个目录。"),
            "system volume information" => rule(Keep, "系统还原与卷管理数据目录", SYSTEM),
            "recovery" | "boot" | "efi" if name == top => rule(Keep, "Windows 启动或系统恢复文件", SYSTEM),
            "appdata" if is("users") => rule(Keep, "个人软件设置和本地数据", "可能丢失应用设置、存档和聊天记录。"),
            "desktop" | "documents" | "pictures" | "music" | "videos" | "桌面" | "文档" | "图片" | "音乐" | "视频"
                if is("users") || is("onedrive") => rule(Keep, "个人资料与媒体的主要目录", PERSONAL),
            "temp" if is("appdata") || top == "windows" || (is("temp") && name == top) => rule(Safe, "系统或应用写入的临时数据", "关闭有关应用，确认没有正在安装或处理的任务；必要时应用会重建。"),
            "dxcache" | "nv_cache" | "glcache" | "shadercache" | "d3dscache" => rule(Safe,
                if is("nvidia") || name == "nv_cache" { "NVIDIA 显卡着色器缓存" } else { "显卡或游戏的着色器缓存" }, CACHE),
            "cache" | "code cache" | "gpucache" | "cache2"
                if ["google", "chrome", "microsoft", "edge", "firefox", "mozilla", "brave-browser", "opera stable", "vivaldi"]
                    .iter().any(|s| is(s)) => rule(Safe, "浏览器网页、脚本或渲染缓存", CACHE),
            "cache" | "temp" | "download" | "installer" | "installers" if chat =>
                rule(Safe, "聊天软件缓存或安装包暂存目录", "确认不是聊天附件的唯一副本，再关闭应用清理。"),
            "cache" | "draftcache" | "rendercache" | "cachefile" | "proxy" if editing =>
                rule(Safe, "剪辑软件生成的预览或渲染缓存", "关闭剪辑软件并确认素材、项目仍在；软件可能重新生成预览。"),
            "crashdumps" => rule(Safe, "程序崩溃转储和故障诊断记录", "删除不影响正常运行，但会失去这些故障诊断材料。"),
            "node_modules" => rule(Safe, "JavaScript 项目安装的依赖包", DEV),
            "target" if has_marker(tree, id, "CACHEDIR.TAG", budget)
                || node.parent.is_some_and(|p| has_marker(tree, p, "Cargo.toml", budget)) =>
                rule(Safe, "Rust 项目的编译产物与构建缓存", DEV),
            ".venv" => rule(Safe, "Python 项目独立的包与运行环境", "若有依赖清单可重建；手动安装的包需要重新配置。"),
            "__pycache__" => rule(Safe, "Python 自动编译生成的字节码缓存", CACHE),
            ".gradle" => rule(Safe, "Gradle 构建和已下载依赖的缓存", DEV),
            ".npm" | "npm-cache" | "_cacache" | ".pnpm-store" =>
                rule(Safe, "JavaScript 包管理器的下载缓存", CACHE),
            "pip" if is("cache") || is("local") => rule(Safe, "Python pip 下载的安装包缓存", CACHE),
            "steamlibrary" | "steamapps" => rule(Caution, "Steam 游戏安装库与下载数据", INSTALLED),
            "wegameapps" | "riot games" | "epic games" | "ubisoft" | "ea games" =>
                rule(Caution, "游戏客户端与游戏本体安装目录", INSTALLED),
            "huggingface" | "ollama" | ".ollama" | "comfyui" | "models" | "stable-diffusion" | "gpt-sovits" | "rvc" =>
                rule(Caution, "本地 AI 工具、模型或权重目录", MODEL),
            "downloads" | "下载" => rule(Caution, "浏览器或应用保存的下载文件", "目标可能包含安装包或个人资料，请逐项检查。"),
            "jianyingpro drafts" | "capcut drafts" => rule(Caution, "视频剪辑项目草稿与工程数据", "可能失去未导出的剪辑项目，不再编辑且有备份时才清理。"),
            _ => return None,
        };
        return Some(a);
    }
    let ext = name.rsplit_once('.').map(|(_, ext)| ext).unwrap_or("");
    Some(match ext {
        "tmp" | "temp" => rule(Safe, "应用或安装过程生成的临时文件", CACHE),
        "log" | "dmp" => rule(Safe, "运行日志或崩溃诊断记录文件", "确认当前服务不依赖这份记录；删除后无法用它追查故障。"),
        "bak" => rule(Caution, "应用留下的备份或旧版本文件", "只在确认已有另一份可用备份、且不需要回退时删除。"),
        "ts" if !is("recordings") && !is("videos") => rule(Caution, "可能是视频片段或 TypeScript 源码", "两种文件使用相同后缀，先确认实际用途再决定。"),
        "pak" => rule(Caution, "游戏或软件读取的资源包文件", INSTALLED),
        _ if name.ends_with(".wad.client") => rule(Caution, "游戏使用的客户端资源封包", INSTALLED),
        _ => match classify(&name) {
            Kind::Model => rule(Caution, "本地模型权重或模型检查点文件", MODEL),
            Kind::Video => rule(Caution, "视频、演示录制或屏幕录屏文件", PERSONAL),
            Kind::Image => rule(Keep, "照片、设计稿或其他图像素材", PERSONAL),
            Kind::Document => rule(Keep, "文档、表格或项目资料文件", PERSONAL),
            Kind::Archive => rule(Caution, "打包保存的压缩归档文件", "确认解压后文件仍在，或压缩包不是唯一备份。"),
            Kind::Installer => rule(Caution, "安装程序、可执行程序或磁盘镜像", "检查它是否仍在用；删除虚拟磁盘可能丢失其中的数据。"),
            Kind::Audio => rule(Caution, "音乐、录音或音频工作素材文件", PERSONAL),
            _ => return None,
        },
    })
}

fn sampled(tree: &Tree, id: usize, budget: &mut usize) -> Option<Advice> {
    let root = tree.nodes.get(id)?;
    let mut left = (*budget).min(DIRECTORY_BUDGET);
    if left == 0 { return None; }
    let mut amounts = [0u64; 9];
    let mut model_markers = (false, false);
    // Scan direct children before descendants to prioritize project markers.
    // Cap stack allocations by visited nodes, rather than copying child arrays.
    let mut children = Vec::new();
    for &child in &root.children {
        if left == 0 { break; }
        left -= 1;
        *budget -= 1;
        let Some(n) = tree.nodes.get(child).filter(|n| !n.gone && n.parent == Some(id) && child > id) else {continue};
        let name = n.name.to_str().unwrap_or("");
        if project_marker(name) && (!n.stamp.dir || name.eq_ignore_ascii_case(".git")) {
            return Some(make(Caution, "源码、依赖配置与版本记录的开发项目", CODE, Source::Content));
        }
        if n.stamp.dir {
            children.push((child, n.children.iter()));
        } else {
            model_markers.0 |= name.eq_ignore_ascii_case("config.json");
            model_markers.1 |= ["tokenizer.json", "tokenizer_config.json", "model_index.json", "pytorch_model.bin.index.json"]
                .iter().any(|v| name.eq_ignore_ascii_case(v));
            let kind = classify(name) as usize;
            if n.mft_size_known { amounts[kind] = amounts[kind].saturating_add(n.bytes); }
        }
    }
    while left > 0 {
        let Some((parent, iter)) = children.last_mut() else { break };
        let Some(&child) = iter.next() else { children.pop(); continue };
        left -= 1;
        *budget -= 1;
        let Some(n) = tree.nodes.get(child).filter(|n| !n.gone && n.parent == Some(*parent) && child > *parent) else {continue};
        if n.stamp.dir {
            children.push((child, n.children.iter()));
        } else if n.mft_size_known {
            let kind = classify(n.name.to_str().unwrap_or("")) as usize;
            amounts[kind] = amounts[kind].saturating_add(n.bytes);
        }
    }
    // Divide by the full indexed size, not the inspected prefix: samples may
    // prove a threshold, but uninspected bytes never inflate the estimate.
    if root.bytes == 0 || root.skipped > 0 { return None; }
    let get = |k: Kind| amounts[k as usize];
    let fits = |amount: u64, cut: u128| u128::from(amount) * 100 >= u128::from(root.bytes) * cut;
    let models = get(Kind::Model).saturating_add(if get(Kind::Model) > 0 || (model_markers.0 && model_markers.1) {
        get(Kind::Bin)
    } else { 0 });
    let (level, purpose, impact) = if fits(models, 35) { (Caution, "本地 AI 模型与权重文件目录", MODEL) }
    else if fits(get(Kind::Video), 55) { (Caution, "视频、录屏和剪辑片段合集", PERSONAL) }
    else if fits(get(Kind::Image), 55) { (Keep, "照片、设计图与图片素材目录", PERSONAL) }
    else if fits(get(Kind::Document), 55) { (Keep, "办公文档与个人资料目录", PERSONAL) }
    else if fits(get(Kind::Installer).saturating_add(get(Kind::Archive)), 55) {
        (Caution, "安装包、磁盘镜像或压缩包合集", "先检查是否仍需安装、还原或备份其中的数据。")
    } else if fits(get(Kind::Audio), 55) { (Caution, "音乐、录音和音频素材合集", PERSONAL) }
    else { return None; };
    Some(make(level, purpose, impact, Source::Content))
}

pub fn advise(tree: &Tree, id: usize, path: &Path, protected: Option<&str>, budget: &mut usize) -> Advice {
    let known = named(tree, id, path, budget);
    if let Some(reason) = protected {
        let mut a = known.unwrap_or_else(|| rule(Keep, "受保护或需进一步核验的项目", SYSTEM));
        // A recognized ordinary cache may still live under guarded AppData.
        // Keep that advisory classification only if the policy lock, rather
        // than a hazard or incomplete scan, is the sole known restriction.
        let contextual_cache = a.level == Safe
            && reason == "系统或应用数据受保护"
            && path.to_str().is_some_and(|p| p.split(['\\', '/']).any(|s| s.eq_ignore_ascii_case("appdata")))
            && tree.nodes.get(id).is_some_and(|node| node.stamp.dir && node.skipped == 0
                && node.unsafe_child == 0 && node.protection_flags(tree.mft) == 0);
        if contextual_cache {
            a.impact = format!("{}该位置受保护，Sift 不会执行回收。", a.impact);
        } else {
            a.level = Keep;
            a.impact = "该项目受保护或暂不能安全核验，Sift 不会执行回收。".into();
        }
        return a;
    }
    known.or_else(|| {
        tree.nodes.get(id).filter(|n| n.stamp.dir && !n.gone)?;
        sampled(tree, id, budget)
    }).unwrap_or_else(unknown)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::{Node, Stamp};

    fn tree(path: &str, children: &[(&str, u64, bool)]) -> Tree {
        let mk = |dir, len| Stamp {
            dir, len, modified: Some(std::time::UNIX_EPOCH),
            created: Some(std::time::UNIX_EPOCH), attrs: 0,
            #[cfg(unix)]
            inode: (0, 0),
        };
        let mut root = Node::new("folder".into(), None, mk(true, 0));
        root.bytes = children.iter().map(|(_, b, _)| b).sum();
        root.children = (1..=children.len()).collect();
        let mut nodes = vec![root];
        nodes.extend(children.iter().map(|(name, bytes, dir)| {
            Node::new((*name).into(), Some(0), mk(*dir, *bytes))
        }));
        Tree { root: path.into(), run_id: "test".into(), nodes, elapsed_ms: 0,
            mft: false, mft_volume: None, fallback: false }
    }
    fn get(path: &str, children: &[(&str, u64, bool)]) -> Advice {
        advise(&tree(path, children), 0, Path::new(path), None, &mut DIRECTORY_BUDGET.clone())
    }

    #[test]
    fn system_context_and_exact_cache_rules() {
        assert_eq!(get("C:/Windows", &[]).level, Keep);
        assert_eq!(get("C:/Program Files/App", &[]).level, Unknown);
        assert_eq!(get("C:/Riot Games/Engine/ThirdParty/Windows", &[]).level, Unknown);
        assert_eq!(get("C:/SteamLibrary", &[]).level, Caution);
        assert_eq!(get("C:/Ai/ComfyUI", &[]).level, Caution);
        assert_eq!(get("C:/Users/Guest/Documents", &[]).level, Keep);
        assert_eq!(get("C:/Users/Guest/xwechat_files/a/Msg", &[]).level, Keep);
        assert_eq!(get("C:/Users/Guest/.gnupg", &[]).level, Keep);
        assert_eq!(get("C:/NVIDIA/DXCache", &[]).level, Safe);
        assert_eq!(get("C:/work/Chrome/Default/GPUCache", &[]).level, Safe);
        assert_eq!(get("C:/work/Cache", &[]).level, Unknown);
        assert_eq!(get("C:/work/target", &[("CACHEDIR.TAG", 50, false)]).level, Safe);
        assert_eq!(get("C:/work/target", &[]).level, Unknown);
    }

    #[test]
    fn content_threshold_uses_total_indexed_bytes() {
        let path = "C:/Moved";
        for (name, bytes, level) in [
            ("shot.webm", 55, Caution), ("part.png", 55, Keep), ("overview.pdf", 55, Keep),
            ("weights.Onnx", 35, Caution), ("bundle.7z", 55, Caution), ("voice.wav", 55, Caution),
        ] {
            let a = get(path, &[(name, bytes, false), ("untyped.???", 100 - bytes, false)]);
            assert_eq!((a.level, a.source), (level, Source::Content), "{name}");
        }
        assert_eq!(get(path, &[("photo.jpg", 54, false), ("opaque",46,false)]).level, Unknown);
        assert_eq!(get(path, &[("asset.bin", 100, false)]).level, Unknown);
        assert_eq!(get(path, &[("pytorch_model.bin",100,false),("config.json",1,false),
            ("tokenizer.json",1,false)]).source, Source::Content);
        assert_eq!(get(path, &[("POM.XML",0,false),("screen.mp4",100,false)]).purpose,
            "源码、依赖配置与版本记录的开发项目");
    }
    #[test]
    fn bounded_shared_budget_and_lock_precedence() {
        let p = "C:/Moved";
        let t = tree(p, &[("photo.png", 1, false), ("bulk.blob", 99, false)]);
        let mut budget = 1;
        assert_eq!(advise(&t, 0, Path::new(p), None, &mut budget).level, Unknown);
        assert_eq!(budget, 0);
        let p = "C:/NVIDIA/DXCache";
        let mut budget = 0;
        let a = advise(&tree(p,&[]), 0, Path::new(p), Some("lock"), &mut budget);
        assert_eq!(a.level, Keep);
        assert!(a.purpose.contains("NVIDIA"));
        let p = "C:/Users/Guest/AppData/Local/Google/Chrome/Default/GPUCache";
        let mut t = tree(p, &[]);
        let a = advise(&t, 0, Path::new(p), Some("系统或应用数据受保护"), &mut budget);
        assert_eq!(a.level, Safe);
        assert!(a.impact.contains("Sift 不会执行回收"));
        t.nodes[0].unsafe_child = 4;
        assert_eq!(advise(&t, 0, Path::new(p), Some("系统或应用数据受保护"), &mut budget).level, Keep);
    }
    #[test]
    fn enum_wire_values_and_filename_types_are_stable() {
        assert_eq!(serde_json::to_value(get("C:/Ai/models", &[])).unwrap()["level"], "caution");
        assert_eq!(serde_json::to_value(get("C:/random", &[])).unwrap()["source"], "rule");
        let p = "C:/work/only-copy.bak";
        let t = tree("C:/work", &[("only-copy.bak",5,false)]);
        assert_eq!(advise(&t, 1, Path::new(p), None, &mut 0).level, Caution);
        assert_eq!(classify_extension("raw_video.MOV"), "video");
        assert_eq!(classify_extension("sample.bin"), "binary");
        assert_eq!(classify_extension(".git"), "other");
    }
}

