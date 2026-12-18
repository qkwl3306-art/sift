<p align="center">
  <img src="docs/images/icon.png" width="72" alt="Sift icon" />
</p>

<h1 align="center">Sift</h1>

<p align="center">
  Fast, clean, safe Windows disk space analyzer &amp; cleaner built with Rust, Tauri 2, and raw NTFS <code>$MFT</code> scanning.
</p>

<p align="center">
  <a href="https://github.com/qkwl3306-art/sift/actions/workflows/ci.yml"><img src="https://github.com/qkwl3306-art/sift/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/qkwl3306-art/sift/releases"><img src="https://img.shields.io/badge/release-v0.8.0-6d5dfc?style=flat-square" alt="Release v0.8.0" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-10b981?style=flat-square" alt="MIT License" /></a>
  <img src="https://img.shields.io/badge/platform-Windows-0ea5e9?style=flat-square" alt="Windows" />
  <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20Tauri%202-f97316?style=flat-square" alt="Rust + Tauri 2" />
</p>

<p align="center">
  <strong>English</strong> | <a href="README_zh-CN.md">简体中文</a>
</p>

---

## Key Features

- **Bilingual UI (`中文 / EN`)**: Instant one-click Chinese / English interface switching in the top bar.
- **Raw Rust NTFS `$MFT` Scanning**: Zero-dependency read-only `$MFT` parser + Rayon parallel decoding (benchmarked at ~1.3s for a 948 GiB / 715k-file drive and ~4.8s for a system drive). Seamlessly falls back to multi-threaded traversal for non-elevated runs or subfolders, with live treemap previews while scanning.
- **Interactive Treemap & Synced Rank List**: Click to drill down, breadcrumb navigation, `Backspace` / `Esc` shortcuts, light/dark themes, and per-stage timing diagnostics.
- **Zero-Rescan Large File Radar**: Extracts the Top 100 largest files in milliseconds from the in-memory tree, with filters for Video, Archive, Installer & Disk Image, AI Models & Data (`.safetensors`, `.gguf`, `.ckpt`, etc.), Other, and size thresholds.
- **Offline Purpose & Deletion Advisor (Optional AI Lookup)**: Works 100% offline using built-in rules and directory content breakdown to label entries as `🟢 Safe to clean` / `🟡 Review first` / `🔴 Keep` / `⚪ Unknown` with plain-language purpose and impact notes. Optionally query an OpenAI-compatible API or local Ollama for unfamiliar folders (sends only redacted paths and top 20 child names — never file contents).
- **Safety-First Cleanup**: Moves items to the Windows Recycle Bin only after native confirmation; strictly locks down Windows system directories and sensitive paths; includes safe cleanup for >24h user `%TEMP%` files, Recycle Bin stats/empty, and developer caches (`node_modules`, Rust `target`, `.venv`, `__pycache__`, `.gradle`) with project-marker and personal-file guards.

## Screenshots

![Disk Overview](docs/images/overview.png)

![Treemap & Rank List](docs/images/treemap.png)

## Why Sift?

| Feature | Sift | WizTree | WinDirStat |
| --- | --- | --- | --- |
| **Open Source (MIT)** | ✅ | ❌ | ✅ |
| **NTFS `$MFT` Fast Scan** | ✅ (~1.3s for 715k files) | ✅ | ❌ (slow) |
| **Modern Treemap UI + Dark/Light** | ✅ | ❌ (classic Win32) | ❌ (classic Win32) |
| **Offline Folder Purpose & Delete Hints** | ✅ (optional AI fallback) | ❌ | ❌ |
| **Dev Cache Cleaner (`node_modules`, `target`, `.venv`)** | ✅ | ❌ | ❌ |
| **System Directory Guardrails** | ✅ (strictly read-only lock) | ❌ | ❌ |

## Download

Grab the portable `Sift-0.8.0.exe` from [GitHub Releases](https://github.com/qkwl3306-art/sift/releases) — single executable, no installer required.

> [!NOTE]
> **Windows SmartScreen**: Since `Sift-0.8.0.exe` is an unsigned open-source binary, Windows Defender SmartScreen may show *"Windows protected your PC"* on first launch. Click **More info → Run anyway**, or verify the SHA-256 checksum on the Release page / build from source.

## Build from Source

Requires Node.js (24.x), Rust stable MSVC, Visual Studio C++ Build Tools, Windows SDK, and WebView2 Runtime on Windows:

```powershell
npm.cmd ci
npm.cmd run desktop
```

Build a standalone Release executable:

```powershell
npm.cmd run build:desktop
# Output: .\src-tauri\target\release\disk-cleaner.exe
```

## Testing & Verification

```powershell
npm.cmd run build
npm.cmd test
cargo test --locked --manifest-path src-tauri/Cargo.toml
```

## Architecture & Safety Boundaries

- `src-tauri/src/mft/`: Read-only raw `$MFT` parser and volume identity verification, enabled only when elevated on fixed local NTFS volume roots.
- `src-tauri/src/scanner.rs`: Rayon parallel directory walker and in-memory tree, skipping symlinks and Windows junctions/reparse points with bounded paging to the UI.
- `src-tauri/src/cleaner.rs`: Protection guards for system directories, user profile roots, `AppData`, `.ssh`, etc., using `trash` (`ITransferSource::RecycleItem`) with no silent permanent-delete fallback.
- `src-tauri/src/advisor.rs` & `src-tauri/src/ai_bridge.rs`: In-memory rule & content-ratio advisor; optional AI lookup runs from Rust only on explicit user click with username redaction.
- `src-tauri/src/radar.rs` & `src-tauri/src/junk.rs`: Top 100 Large File Radar and whitelisted safe cleanup.

## License

[MIT License](LICENSE) © 2026 qkwl3306-art
