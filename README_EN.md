<div align="center">
  <img src="assets/app-icon-1024.png" alt="Dachui Photo Logo" width="112" height="112" />
  <h1>Dachui Photo · 大锤看图</h1>
  <p><strong>Ultra-fast Windows 11 Native Photo Viewer, Magnetic Screenshot Annotator &amp; Offline OCR</strong></p>
  <p>Built with Rust + Win32 + Direct2D + DirectWrite + WinRT · Zero Electron · Zero WebView · Zero Telemetry</p>

  <p>
    <a href="https://github.com/XinHammer/dachui-photo/releases/latest"><img src="https://img.shields.io/badge/release-v1.0.0-1F7AE0?style=flat-square" alt="Release v1.0.0" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D4?style=flat-square" alt="Platform Windows x64" />
    <img src="https://img.shields.io/badge/Rust-1.85%2B%20(Edition%202024)-DEA584?style=flat-square" alt="Rust 1.85+" />
    <img src="https://img.shields.io/badge/cold%20start-29.1%20ms-2EA043?style=flat-square" alt="Cold Start 29.1 ms" />
    <img src="https://img.shields.io/badge/portable-1.53%20MB-6E7681?style=flat-square" alt="Portable 1.53 MB" />
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="MIT License" /></a>
  </p>

  <p>
    <a href="README.md">简体中文</a> · <strong>English</strong> · <a href="https://xinhammer.cn">Website</a>
  </p>
</div>

---

## Why Dachui Photo?

Most Windows photo viewers and screenshot suites either bundle a heavy Electron/WebView runtime or force you to juggle three separate tray utilities. **Dachui Photo** calls Win32, Direct2D, DirectWrite, and WinRT directly from pure Rust—combining instant image viewing, dual-image arena culling, multi-monitor magnetic screenshot annotation, offline WinRT OCR, and CleanShot-style presentation framing into a single **~3.2 MB native executable (1.53 MB portable ZIP)** with zero network access and zero telemetry.

## Measured Performance (`v1.0.0`)

Benchmarked on Windows 11 x64 against the `v1.0.0` release build:

| Benchmark | Measured Result | Notes |
| --- | --- | --- |
| **Installed Cold Start** | **29.1 ms** | 41.2 ms initial cold-run baseline; 29.1 ms post-install cold start |
| **50x Rapid Image Switching** | **4.48 ms / image** | Async background prefetch decoding + LRU cache, zero flicker |
| **10,000-Image Folder First Paint** | **33.1 ms** | Async incremental directory enumeration without blocking UI |
| **Silent Install (`/S`)** | **174.5 ms** | Native zero-UAC self-extracting installer with full HKCU registration |
| **Portable Package Size** | **1.53 MB** | `Portable.zip` is 1.53 MB (~3.2 MB standalone EXE / 5.16 MB Setup EXE) |
| **Runtime & Network Footprint** | **0 Electron / 0 WebView / 0 Telemetry** | Pure native Win32 + Direct2D + WinRT; 100% offline |

## Key Features

- **Borderless Canvas & Dual Themes**: Instant switch (`T`) between soft charcoal dark (`#111111`) and ice-blue light modes; floating capsule controls fade out after 1 second of cursor idle; clean 720px split-screen responsive layout.
- **Arena Dual-Image Sync Compare (`C`)**: Lock a defender image on the left and compare candidates on the right with **100% synchronized zoom & pan**. Press `1` to keep left or `2` to keep right and auto-advance.
- **Zero-Dialog Culling + Multi-Step `Ctrl+Z` Undo**: Optimistically mark images for cleanup (`X` / `Delete`), favorite (`F`), or rotate (`R` / `Shift+R`) with zero confirmation popups and full stacked `Ctrl+Z` undo. Commit to the Windows Recycle Bin in one shot with `Ctrl+Shift+Delete`.
- **Native Multi-Monitor Screenshot Suite (`F1`)**: Lightweight tray resident mode, Per-Monitor V2 HiDPI capture freeze, smart DWM window & child-control snapping, 7×7 pixel magnifier with `#RRGGBB` color copy (`C`), **6 vector annotation tools** (Rectangle, Arrow, Highlighter, Auto-Increment Step Counter, Mosaic/Blur Redaction, Text), instant multi-sticky floating pins (`T`), and auto-deduplicated scrolling long screenshots.
- **Five Daily Power-User Workflows**:
  - **`O` Offline Windows 11 WinRT OCR**: Calls native `Windows.Media.Ocr` locally (0 MB extra models, zero network) with drag-to-select text copy.
  - **`B` Presentation Frame Beautifier**: CleanShot-style rounded corners, soft contact shadow, and 3 curated backdrops (Ice Blue, Soft Gray, Porcelain White).
  - **`Ctrl+V` Instant Clipboard View & `Ctrl+Drag` Native OLE File Drag-Out**: View clipboard images with zero disk clutter, and `Ctrl+Drag` directly into WeChat, Feishu, PowerPoint, or browsers.
  - **`Ctrl+K` 0ms Command Palette**: Fuzzy search across Chinese, Pinyin initials, and English; includes **Privacy EXIF-Strip Copy** and **Smart `<1MB` Binary-Search Compression**.
  - **Side-by-Side `A / B` Collage & Single-Page PDF 1.4 Export**: Stitch 2–4 compared/favorite photos with automatic `A / B / C / D` badges or export a standards-compliant single-page PDF.
- **Supported Formats**: `.jpg`, `.jpeg`, `.png`, `.webp`, `.bmp`, `.gif`, `.tif`, `.tiff`, `.ico`.

## Screenshot Gallery

> All screenshots below are authentic `v1.0.0` captures on Windows 11 using sanitized demo images.

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/01-dark-main.png" alt="Dark Theme Main View" />
      <p align="center"><strong>Soft Charcoal Dark Canvas</strong> (Auto-hiding capsule controls)</p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/02-light-main.png" alt="Light Theme Main View" />
      <p align="center"><strong>Ice-Blue Light Theme</strong> (Press <code>T</code> to toggle)</p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/06-arena-compare.png" alt="Arena Dual-Image Sync Compare" />
      <p align="center"><strong>Arena Dual-Image Sync Compare (<code>C</code>)</strong> · <code>1</code>/<code>2</code> fast culling</p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/07-screenshot-annotate.png" alt="F1 Magnetic Screenshot & Annotation" />
      <p align="center"><strong><code>F1</code> Screenshot &amp; 6-Tool Annotation</strong> + 7×7 Magnifier</p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/08-beautify-frame.png" alt="Presentation Frame Beautifier" />
      <p align="center"><strong>Presentation Frame Beautifier (<code>B</code>)</strong> · 3 clean backdrops</p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/09-ocr-overlay.png" alt="Offline Win11 Native OCR" />
      <p align="center"><strong>Offline Win11 Native OCR (<code>O</code>)</strong> · Drag-select &amp; copy</p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/10-collage-ab.png" alt="Side-by-Side A/B Collage" />
      <p align="center"><strong>Side-by-Side A/B Collage</strong> + Single-Page PDF 1.4 Export</p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/03-exif-drawer-clean.png" alt="Resizable EXIF Drawer" />
      <p align="center"><strong>Resizable EXIF Drawer (<code>I</code>)</strong> · Camera, lens &amp; exposure</p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/04-ctrlk-palette.png" alt="Ctrl+K Command Palette" />
      <p align="center"><strong><code>Ctrl+K</code> 0ms Command Palette</strong></p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/11-installer-ui.png" alt="Native Zero-UAC Installer" />
      <p align="center"><strong>Native Zero-UAC Installer</strong> · 174.5 ms silent install</p>
    </td>
  </tr>
</table>

<details>
  <summary>View 720px half-screen responsive layout capture</summary>
  <p align="center">
    <img src="docs/screenshots/05-snap-720px.png" alt="720px Responsive Layout" width="480" />
  </p>
</details>

## Download & Installation

Download the latest release from [GitHub Releases](https://github.com/XinHammer/dachui-photo/releases/latest):

### Option 1: Native Double-Click Installer (Recommended · Zero UAC)

1. Download and run `DachuiPhotoViewer-Setup-v1.0.0-win64.exe`.
2. Installs per-user into `%LocalAppData%\Programs\DachuiPhotoViewer` with no administrator prompt, registering Start Menu shortcuts, optional tray autostart, Windows 11 Default Apps, and Explorer context menus.
3. Silent CLI switches:
   ```powershell
   # Unattended silent install (~174.5 ms)
   .\DachuiPhotoViewer-Setup-v1.0.0-win64.exe /S

   # Zero-residue uninstall (also available via Windows Settings -> Installed Apps)
   "%LocalAppData%\Programs\DachuiPhotoViewer\uninstall.exe" /UNINSTALL
   ```

### Option 2: Portable ZIP

1. Extract `DachuiPhotoViewer-Portable-v1.0.0-win64.zip` (1.53 MB) and run `dachui-photo-viewer.exe` directly.
2. Optionally register/unregister HKCU file associations and context menus using the bundled scripts:
   ```powershell
   powershell -ExecutionPolicy Bypass -File .\install.ps1 -OpenSettings
   powershell -ExecutionPolicy Bypass -File .\uninstall.ps1
   ```

### SHA256 Checksums (`v1.0.0`)

| Asset | SHA256 |
| --- | --- |
| `DachuiPhotoViewer-Setup-v1.0.0-win64.exe` | `dbf787cc197c6f7e5af7da58fa98e532924be287ae772b02f1100fba383d2c2c` |
| `DachuiPhotoViewer-Portable-v1.0.0-win64.zip` | `0b1308f2c633381dbaa8604a292cb6be4172aa9f75b96f3fd556409f99f64eb6` |

## Keyboard Shortcuts

### Main Viewer

| Shortcut | Action |
| --- | --- |
| `←` / `→` / `A` / `D` / `PgUp` / `PgDn` | Previous / Next image |
| `Wheel` / `Shift+Wheel` | Cursor-centered zoom / Navigate images (`W` swaps default mode) |
| `Space` / `0` / `1` | Toggle Fit-to-Window & 100% / Jump to 100% |
| `C` | Toggle Arena Dual-Image Sync Compare (`1` keep left, `2` keep right) |
| `F1` | Global magnetic screenshot & annotation (switch to `Alt+A` / `Ctrl+Shift+A` via `Ctrl+K`) |
| `O` | Offline Windows 11 native OCR overlay |
| `B` | Toggle presentation frame beautifier (press `B` again to cycle backdrops, `Enter` to copy) |
| `I` | Toggle resizable EXIF info drawer |
| `E` | Eyedropper color picker (click to copy `#RRGGBB`) |
| `P` | Borderless always-on-top pin mode (`[` / `]` or `Ctrl+Wheel` adjusts opacity) |
| `R` / `Shift+R` | Rotate 90° clockwise / counter-clockwise |
| `F` | Toggle favorite |
| `X` / `Delete` | Optimistically mark for cleanup (no confirmation popup) |
| `Ctrl+Z` / `Ctrl+Shift+Delete` | Multi-step undo / Move cleanup queue to Windows Recycle Bin |
| `Ctrl+C` / `Ctrl+V` / `Ctrl+S` | Copy image / Paste clipboard image / Save PNG |
| `Ctrl+Left-Drag` | Native OLE file drag-out to chat apps, slides, or browsers |
| `Ctrl+O` / `Ctrl+Shift+O` | Open image file / Open folder |
| `Ctrl+K` | 0ms Command Palette (EXIF-strip copy, `<1MB` compress, A/B collage, PDF export, scroll capture) |
| `T` / `Esc` | Toggle dark/light theme / Dismiss active overlay or close window |

### Screenshot Overlay

| Shortcut | Action |
| --- | --- |
| `Enter` / `Ctrl+C` | Copy annotated selection to clipboard |
| `T` | Pin selection as a floating always-on-top sticky window |
| `B` / `O` | Beautify & copy / Run offline OCR directly on selection |
| `C` | Copy `#RRGGBB` color under the 7×7 magnifier and exit |
| `Ctrl+S` | Save selection as PNG |
| `Ctrl+Z` / `Ctrl+Y` | Undo / Redo vector annotation |
| `Arrow` / `Shift+Arrow` | 1px fine-tune selection position / size |
| `Esc` | Cancel capture |

## CLI Reference

```powershell
dachui-photo-viewer.exe "C:\Pictures\sample.jpg"
dachui-photo-viewer.exe --theme light --exif "C:\Pictures\sample.jpg"
dachui-photo-viewer.exe --tray
dachui-photo-viewer.exe --register
dachui-photo-viewer.exe --unregister
```

Supported flags: `--theme <dark|light>`, `--width <px>`, `--height <px>`, `--zoom <scale>`, `--exif`, `--arena`, `--pin`, `--eyedropper`, `--palette`, `--tray`, `--isolated`.

## Building from Source

Prerequisites: **Windows 10/11 x64**, **Rust 1.85+**, and **Visual Studio Build Tools (Windows 10/11 SDK)** (or LLVM via `DACHUI_LLVM_BIN`).

```powershell
git clone https://github.com/XinHammer/dachui-photo.git
cd dachui-photo

# Run unit tests & build release viewer with Cargo
cargo test --locked --bin dachui-photo-viewer
cargo build --release --locked --bin dachui-photo-viewer

# Or use build.ps1 (auto-detects MSVC SDK / LLVM fallback)
powershell -ExecutionPolicy Bypass -File .\build.ps1 -Test -Release

# Build complete dual-track release bundle (Setup.exe + Portable.zip + SHA256SUMS.txt)
powershell -ExecutionPolicy Bypass -File .\package-release.ps1
```

## Privacy Commitment

- **100% Offline & Zero Telemetry**: Neither the viewer nor the installer contains any HTTP client, analytics SDK, or background network activity.
- **Zero UAC & Zero Residue**: All registration stays strictly inside per-user `%LocalAppData%` and `HKCU`, and uninstall removes every file, shortcut, and registry key cleanly.

## License

Licensed under the [MIT License](LICENSE). See [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt) for third-party dependency attributions.

---

<div align="center">
  Made with ❤️ by <strong>大锤 · 新大锤创新（XinHammer）</strong> · <a href="https://xinhammer.cn">https://xinhammer.cn</a>
</div>
