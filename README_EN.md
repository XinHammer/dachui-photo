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
    <img src="https://img.shields.io/badge/portable-1.57%20MB-6E7681?style=flat-square" alt="Portable 1.57 MB" />
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="MIT License" /></a>
  </p>

  <p>
    <a href="README.md">简体中文</a> · <strong>English</strong> · <a href="https://xinhammer.cn">Website</a>
  </p>
</div>

---

## Why Dachui Photo?

Most Windows photo viewers and screenshot suites either bundle a heavy Electron/WebView runtime or force you to juggle three separate tray utilities. **Dachui Photo** calls Win32, Direct2D, DirectWrite, and WinRT directly from pure Rust—combining instant image viewing, dual-image arena culling, multi-monitor magnetic screenshot annotation, live-preview scrolling capture, offline WinRT OCR, CleanShot-style presentation framing, and full live-recorded hotkey customization into a single **~3.30 MB native executable (1.57 MB portable ZIP)** that defaults to closing into a ~15 MB resident system tray with zero network access and zero telemetry.

## Measured Performance (`v1.0.0`)

Benchmarked on Windows 11 x64 against the `v1.0.0` release build:

| Benchmark | Measured Result | Notes |
| --- | --- | --- |
| **Installed Cold Start** | **29.1 ms** | 41.2 ms initial cold-run baseline; 29.1 ms post-install cold start |
| **50x Rapid Image Switching** | **4.48 ms / image** | Async background prefetch decoding + LRU cache, zero flicker |
| **10,000-Image Folder First Paint** | **33.1 ms** | Async incremental directory enumeration without blocking UI |
| **Silent Install (`/S`)** | **174.5 ms** | Native zero-UAC self-extracting installer with full HKCU registration |
| **Portable Package Size** | **1.57 MB** | `Portable.zip` is 1.57 MB (~3.30 MB standalone EXE / 5.25 MB Setup EXE) |
| **Runtime & Network Footprint** | **0 Electron / 0 WebView / 0 Telemetry** | Pure native Win32 + Direct2D + WinRT; 100% offline |

## Key Features

- **Borderless Canvas & Dual Themes**: Instant switch (`T`) between soft charcoal dark (`#111111`) and ice-blue light modes; floating capsule controls fade out after 1 second of cursor idle; clean 720px split-screen responsive layout.
- **Arena Dual-Image Sync Compare (`C`)**: Lock a defender image on the left and compare candidates on the right with **100% synchronized zoom & pan**. Press `1` to keep left or `2` to keep right and auto-advance.
- **Zero-Dialog Culling + Multi-Step `Ctrl+Z` Undo**: Optimistically mark images for cleanup (`X` / `Delete`), favorite (`F`), or rotate (`R` / `Shift+R`) with zero confirmation popups and full stacked `Ctrl+Z` undo. Commit to the Windows Recycle Bin in one shot with `Ctrl+Shift+Delete`.
- **Universal Settings Panel, 12 Live-Recorded Hotkeys & Real-Time Status Badges (`Ctrl+,`)**: Reach Settings from anywhere—via `Ctrl+,`, the top-bar gear icon, the `Ctrl+K` Command Palette, or the system tray menu. Click any keycap to live-record any single key or `Ctrl/Alt/Shift` shortcut across **12 customizable bindings** (2 global + 10 viewer/workflow actions), with conflict protection, `Esc` cancel / `Backspace` unbind, one-click reset to defaults, live **Active / Smart Takeover / Inactive** status badges beside global hotkeys, and instant sync across the Command Palette, context menu, and tray tooltip. The General tab provides a **Close to System Tray** toggle, silent tray autostart, theme, wheel zoom/navigate mode, default beautifier backdrop, Windows Default Apps registration, and a **live background tray status card** (with one-click Minimize to Tray & Quit Background actions).
- **Default Close-to-Tray Persistence & Dual-Layer Global Hotkey Takeover**: Closing the main window defaults to minimizing quietly into the Windows system tray while releasing high-resolution bitmap & GPU texture caches (~**15 MB** background RAM), with **`TaskbarCreated` auto-recovery** so the tray icon restores automatically if Windows Explorer restarts. Global screenshot hotkeys use a **dual-layer `RegisterHotKey` + lightweight `WH_KEYBOARD_LL` fallback architecture**—automatically taking over `Alt+A` / `Alt+S` even when another app (such as WeChat or QQ) already occupies the shortcut.
- **Native Multi-Monitor Screenshot Suite (`Alt+A`) & Live-Preview Scrolling Capture (`Alt+S`)**: Lightweight tray resident mode, Per-Monitor V2 HiDPI capture freeze, smart DWM window & child-control snapping, 7×7 pixel magnifier with `#RRGGBB` color copy (`C`), **6 vector annotation tools** (Rectangle, Arrow, Highlighter, Auto-Increment Step Counter, Mosaic/Blur Redaction, Text), and instant multi-sticky floating pins (`T`). **`Alt+S` Scrolling Long Capture** adds a **side-docked live thumbnail preview window** (auto-snapped beside the capture region with live growth, auto-scroll toggle, and one-click Copy/Pin/Save), **`WDA_EXCLUDEFROMCAPTURE` capture-invisible overlays** (zero self-capture pollution), **smooth-scroll frame-settle waiting**, **focus-guard targeted wheel routing**, and a **high-gradient bidirectional anti-misstitching engine** (with **deferred footer stitching**, **adaptive wide header/footer & right scrollbar-track masking against black bands**, and **in-place `position:sticky` scroll-animation refresh for zero duplicate bands**, verified at **0px sticky-bar error**, up to 24,000 px).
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
      <img src="docs/screenshots/12-settings-hotkeys.png" alt="Settings Hotkeys Tab with Real-Time Global Hotkey Status Badges" />
      <p align="center"><strong>Settings · 12 Live-Recorded Hotkeys (<code>Ctrl+,</code>)</strong> · Live <code>Active / Smart Takeover</code> badges</p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/14-settings-general-tray.png" alt="Settings General & Background Tray Control Tab" />
      <p align="center"><strong>Settings · General &amp; Background Tray</strong> · Default close-to-tray (~15 MB) &amp; live status card</p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/06-arena-compare.png" alt="Arena Dual-Image Sync Compare" />
      <p align="center"><strong>Arena Dual-Image Sync Compare (<code>C</code>)</strong> · <code>1</code>/<code>2</code> fast culling</p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/07-screenshot-annotate.png" alt="Alt+A Magnetic Screenshot & Annotation" />
      <p align="center"><strong><code>Alt+A</code> Screenshot &amp; 6-Tool Annotation</strong> + 7×7 Magnifier</p>
    </td>
  </tr>
  <tr>
    <td colspan="2" align="center">
      <img src="docs/screenshots/13-scroll-capture-live-preview.png" alt="Alt+S Scrolling Capture Side-Docked Live Preview & Anti-Ghosting Stitcher" width="82%" />
      <p align="center"><strong><code>Alt+S</code> Scrolling Capture Live Side-Docked Preview</strong> · Smooth-scroll frame-settle + deferred footer &amp; right scrollbar-track anti-black-band masking + in-place sticky-animation refresh (0px sticky-bar error)</p>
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
    <td colspan="2" align="center">
      <img src="docs/screenshots/04-ctrlk-palette.png" alt="Ctrl+K Command Palette" width="76%" />
      <p align="center"><strong><code>Ctrl+K</code> 0ms Command Palette</strong> · Live-synced custom keycaps</p>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/11-installer-ui.png" alt="Native Zero-UAC Installer" />
      <p align="center"><strong>Native Zero-UAC Installer (5.25 MB)</strong> · Ready for <code>Alt+A</code> capture</p>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/05-snap-720px.png" alt="720px Responsive Layout" width="320" />
      <p align="center"><strong>720px Half-Screen Responsive Layout</strong> · Zero-overflow titlebar gear</p>
    </td>
  </tr>
</table>

## Download & Installation

Download the latest release from [GitHub Releases](https://github.com/XinHammer/dachui-photo/releases/latest):

### Option 1: Native Double-Click Installer (Recommended · Zero UAC)

1. Download and run `DachuiPhotoViewer-Setup-v1.0.0-win64.exe` (5.25 MB).
2. Installs per-user into `%LocalAppData%\Programs\DachuiPhotoViewer` with no administrator prompt, registering Start Menu shortcuts, optional tray autostart, Windows 11 Default Apps, and Explorer context menus.
3. Silent CLI switches:
   ```powershell
   # Unattended silent install (~174.5 ms)
   .\DachuiPhotoViewer-Setup-v1.0.0-win64.exe /S

   # Zero-residue uninstall (also available via Windows Settings -> Installed Apps)
   "%LocalAppData%\Programs\DachuiPhotoViewer\uninstall.exe" /UNINSTALL
   ```

### Option 2: Portable ZIP

1. Extract `DachuiPhotoViewer-Portable-v1.0.0-win64.zip` (1.57 MB) and run `dachui-photo-viewer.exe` directly.
2. Optionally register/unregister HKCU file associations and context menus using the bundled scripts:
   ```powershell
   powershell -ExecutionPolicy Bypass -File .\install.ps1 -OpenSettings
   powershell -ExecutionPolicy Bypass -File .\uninstall.ps1
   ```

### SHA256 Checksums (`v1.0.0`)

| Asset | Size | SHA256 |
| --- | --- | --- |
| `DachuiPhotoViewer-Setup-v1.0.0-win64.exe` | 5.25 MB | `0ddade851d1e83c566c1fde0421ddef4e4dce7e62a616e36b1318defe202c326` |
| `DachuiPhotoViewer-Portable-v1.0.0-win64.zip` | 1.57 MB | `03b4115cd16599dd1995b95601d62c29ee72e48b661b7174829de30fd2f896af` |

## Keyboard Shortcuts & Customization

> Open Settings from anywhere via **`Ctrl+,`**, the top-bar **gear icon**, the `Ctrl+K` Command Palette, or the system tray menu. All **12 customizable hotkeys** marked **(Customizable)** below (2 global + 10 viewer/workflow bindings) support **live key-recording** on click, conflict protection, one-click reset to defaults, and instant sync across the Command Palette, context menu, and tray.

### Global Hotkeys (Active System-Wide · `RegisterHotKey` + `WH_KEYBOARD_LL` Smart Takeover)

| Default Shortcut | Action |
| --- | --- |
| `Alt+A` | Multi-monitor magnetic screenshot & 6-tool annotation (with conflict fallback takeover & live status badge; Customizable) |
| `Alt+S` | Scrolling long screenshot (live side-docked preview, smooth-scroll frame-settle, deferred footer & wide header/footer/right scrollbar-track anti-black-band masking, in-place sticky scroll-animation refresh with zero duplicates, 0px sticky-bar error & conflict fallback takeover; Customizable) |

### Main Viewer

| Default Shortcut | Action |
| --- | --- |
| `Ctrl+,` | Open / close the universal Settings & Hotkeys panel |
| `←` / `→` / `A` / `D` / `PgUp` / `PgDn` | Previous / Next image |
| `Wheel` / `Shift+Wheel` | Cursor-centered zoom / Navigate images (`W` or Settings swaps default mode) |
| `Space` / `0` / `1` | Toggle Fit-to-Window & 100% / Jump to 100% |
| `C` | Toggle Arena Dual-Image Sync Compare (`1` keep left, `2` keep right) (Customizable) |
| `O` | Offline Windows 11 native OCR overlay (Customizable) |
| `B` | Toggle presentation frame beautifier, press again to cycle backdrops, `Enter` to copy (Customizable) |
| `P` | Borderless always-on-top pin mode (`[` / `]` or `Ctrl+Wheel` adjusts opacity) (Customizable) |
| `E` | Eyedropper color picker, click to copy `#RRGGBB` (Customizable) |
| `I` | Toggle resizable EXIF info drawer (Customizable) |
| `F` | Toggle favorite (Customizable) |
| `R` / `Shift+R` | Rotate 90° clockwise (Customizable) / counter-clockwise |
| `X` / `Delete` | Optimistically mark for cleanup with no confirmation popup (`X` Customizable) |
| `T` | Toggle dark / light theme (Customizable) |
| `Ctrl+Z` / `Ctrl+Shift+Delete` | Multi-step undo / Move cleanup queue to Windows Recycle Bin |
| `Ctrl+C` / `Ctrl+V` / `Ctrl+S` | Copy image / Paste clipboard image / Save PNG |
| `Ctrl+Left-Drag` | Native OLE file drag-out to chat apps, slides, or browsers |
| `Ctrl+O` / `Ctrl+Shift+O` | Open image file / Open folder |
| `Ctrl+K` | 0ms Command Palette (Settings, EXIF-strip copy, `<1MB` compress, A/B collage, PDF export) |
| `Esc` | Dismiss Settings / palette / active overlay, or close window |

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
dachui-photo-viewer.exe --settings
dachui-photo-viewer.exe --register
dachui-photo-viewer.exe --unregister
```

Supported flags: `--theme <dark|light>`, `--width <px>`, `--height <px>`, `--zoom <scale>`, `--exif`, `--arena`, `--pin`, `--eyedropper`, `--palette`, `--settings`, `--settings-general`, `--tray`, `--isolated`.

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
