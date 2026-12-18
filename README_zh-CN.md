<p align="center">
  <img src="docs/images/icon.png" width="72" alt="Sift icon" />
</p>

<h1 align="center">Sift</h1>

<p align="center">
  极速、高颜值、安全的 Windows 磁盘空间分析与清理工具<br />
  <sub>Fast, clean, safe disk space analyzer &amp; cleaner built with Rust, Tauri 2, and raw NTFS <code>$MFT</code> scanning.</sub>
</p>

<p align="center">
  <a href="https://github.com/qkwl3306-art/sift/actions/workflows/ci.yml"><img src="https://github.com/qkwl3306-art/sift/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/qkwl3306-art/sift/releases"><img src="https://img.shields.io/badge/release-v0.8.0-6d5dfc?style=flat-square" alt="Release v0.8.0" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-10b981?style=flat-square" alt="MIT License" /></a>
  <img src="https://img.shields.io/badge/platform-Windows-0ea5e9?style=flat-square" alt="Windows" />
  <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20Tauri%202-f97316?style=flat-square" alt="Rust + Tauri 2" />
</p>

<p align="center">
  <a href="README.md">English</a> | <strong>简体中文</strong>
</p>

---

## 核心特性

- **中 / 英文界面一键切换（`中文 / EN`）**：顶部栏支持即时无刷新切换简体中文与英文界面。
- **纯 Rust 原始 NTFS `$MFT` 秒扫**：零外部依赖只读解析 `$MFT` + Rayon 多核并行（实测 948 GiB / 71.5 万文件卷约 1.3s，系统盘约 4.8s）；非管理员模式或普通子目录无缝回退多线程遍历，支持边扫边出实时预览。
- **交互式 Treemap 色块图 + 大小排行联动**：点击下钻、面包屑导航、`Backspace` / `Esc` 快捷键、深浅主题切换、分阶段耗时诊断浮窗。
- **大文件雷达（零额外扫盘）**：直接复用内存目录树毫秒级提取 Top 100 大文件，支持按视频 / 压缩包 / 安装包与镜像 / AI 模型与数据（`.safetensors`、`.gguf`、`.ckpt` 等）/ 其他及体积阈值筛选。
- **离线智能用途识别 + 删除建议（可选 AI 兜底）**：无需联网即可通过本地图鉴与目录内容后缀体积占比自动标注 `🟢 建议可删` / `🟡 按需自定` / `🔴 建议保留` / `⚪ 未知`，并给出用途与删除影响说明；遇到陌生大目录可选启用 OpenAI 兼容接口或本地 Ollama 辅助识别（仅发送脱敏路径与前 20 个子项文件名，绝不上传任何文件内容）。
- **安全清理 & 防误删底线**：默认只移入系统回收站并由 Windows 原生弹窗二次确认；系统核心目录与敏感数据严格锁死；支持清理超过 24 小时的用户 `%TEMP%` 临时文件、回收站统计/清空，以及开发缓存（`node_modules` / Rust `target` / `.venv` / `__pycache__` / `.gradle`，内建项目标识与个人文件防误删校验）。

## 界面预览

![磁盘概览](docs/images/overview.png)

![空间分布与排行](docs/images/treemap.png)

## 为什么选择 Sift？

| 特性 | Sift | WizTree | WinDirStat |
| --- | --- | --- | --- |
| **开源免费 (MIT)** | ✅ | ❌ | ✅ |
| **NTFS `$MFT` 极速扫描** | ✅（71.5 万文件约 1.3s） | ✅ | ❌（较慢） |
| **现代 Treemap UI + 深浅色切换** | ✅ | ❌（传统 Win32） | ❌（传统 Win32） |
| **离线目录用途识别 & 删除建议** | ✅（支持可选 AI 兜底） | ❌ | ❌ |
| **开发缓存专清（`node_modules` / `target` / `.venv`）** | ✅ | ❌ | ❌ |
| **系统目录防误删锁死** | ✅ | ❌ | ❌ |

## 下载使用

前往 [GitHub Releases](https://github.com/qkwl3306-art/sift/releases) 下载最新的 `Sift-0.8.0.exe`（单文件便携版，无需安装，双击即可运行）。

> [!NOTE]
> **关于 Windows SmartScreen 提示**：由于 `Sift-0.8.0.exe` 暂未购买商业代码签名证书，首次运行时 Windows 可能会弹出“已保护你的电脑”提示。可点击 **更多信息 → 仍要运行**，或对照 Release 页的 SHA-256 校验码验证后使用 / 自行从源码编译。

## 从源码构建

Windows 环境需要 Node.js（24.x）、Rust stable MSVC、Visual Studio C++ Build Tools、Windows SDK 与 WebView2 Runtime：

```powershell
npm.cmd ci
npm.cmd run desktop
```

构建独立的桌面 Release 可执行文件：

```powershell
npm.cmd run build:desktop
# 输出位置：.\src-tauri\target\release\disk-cleaner.exe
```

## 测试与验证

```powershell
npm.cmd run build
npm.cmd test
cargo test --locked --manifest-path src-tauri/Cargo.toml
```

## 架构与安全边界

- `src-tauri/src/mft/`：只读原始 `$MFT` 解析器与卷身份校验，仅在管理员权限 + 本地固定 NTFS 卷根目录启用。
- `src-tauri/src/scanner.rs`：Rayon 并行遍历与内存树管理，跳过符号链接、Windows 目录联接等重解析点，按需分页返回前端。
- `src-tauri/src/cleaner.rs`：系统目录、用户主目录、`AppData`、`.ssh` 等敏感路径保护与回收站安全移动（固定使用 `trash` 调用 Windows Shell 回收，不提供静默永久删除后备）。
- `src-tauri/src/advisor.rs` & `src-tauri/src/ai_bridge.rs`：纯内存规则与内容占比归纳；AI 桥接仅在用户显式点击后由 Rust 后端发起请求，用户名自动脱敏。
- `src-tauri/src/radar.rs` & `src-tauri/src/junk.rs`：Top 100 大文件雷达与安全清理白名单。

## 开源协议

[MIT License](LICENSE) © 2026 qkwl3306-art
