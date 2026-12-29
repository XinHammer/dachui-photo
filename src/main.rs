//! 新大锤 Windows 纯原生高性能看图与截屏工作流软件（dachui-photo-viewer v1.0）
//! 技术栈：Rust + Win32 + Direct2D + DirectWrite + WinRT OCR + OLE DoDragDrop + DWM + Shell

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod annotate;
mod assoc;
mod capture;
mod config;
mod engine;
mod exif;
mod imaging_ops;
mod ocr;
mod renderer;
mod state;
mod theme;
mod tray;
mod win_ops;

use annotate::{AnnotShape, AnnotTool, RedactKind};
use capture::{
    CaptureDemoPreset, WM_APP_CAPTURE_TOAST, WM_APP_OPEN_IMAGE_BUF, launch_capture_overlay,
    launch_scroll_capture_demo, launch_scroll_capture_live_rect, save_temp_png,
    spawn_sticky_window,
};
use config::{BeautifyPreset, HotkeyAction, KeyBinding, apply_autostart_registry};
use engine::{CacheEntry, ImageEngine, is_supported_image_path, scan_directory_sync};
use exif::format_bytes;
use imaging_ops::{
    BgraBuffer, CollageDirection, ScrollStitcher, beautify_frame, build_collage,
    compress_under_target_bytes, export_single_page_pdf,
};
use ocr::{OcrResult, recognize_bgra_offline};
use parking_lot::Mutex;
use renderer::{CONTEXT_ACTIONS, HitId, Renderer, rect_contains, window_dpi_scale};
use state::{AppState, CommandId, OcrOverlayState, SettingsTab, WheelMode};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use theme::{TITLEBAR_HEIGHT, ThemeMode};
use tray::{
    COPYDATA_OPEN_PATH, ClipboardContent, GlobalHotkeyStates, HOTKEY_CAPTURE_ID, HOTKEY_SCROLL_ID,
    SingleInstanceGuard, TRAY_CMD_CAPTURE, TRAY_CMD_EXIT, TRAY_CMD_OPEN_SETTINGS,
    TRAY_CMD_SCROLL_CAPTURE, TRAY_CMD_SHOW_MAIN, TRAY_CMD_TOGGLE_AUTOSTART, TrayController,
    WM_APP_HOTKEY_FALLBACK, WM_TRAY_ICON, read_clipboard_image_or_files, register_global_hotkeys,
    register_taskbar_created_message, save_file_dialog, set_ll_hook_paused, start_ole_file_drag,
    unregister_global_hotkeys,
};
use win_ops::{
    apply_dwm_attributes, apply_embedded_window_icon, copy_bgra_image_to_clipboard,
    copy_text_to_clipboard, move_paths_to_recycle_bin, open_folder_dialog, open_image_file_dialog,
};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromWindow, PAINTSTRUCT, ScreenToClient,
};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_MENU, VK_NEXT, VK_PRIOR,
    VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GWL_EXSTYLE, GWLP_USERDATA,
    GetClientRect, GetMessageW, GetWindowLongPtrW, GetWindowLongW, GetWindowRect, HTBOTTOM,
    HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTMAXBUTTON, HTRIGHT, HTTOP,
    HTTOPLEFT, HTTOPRIGHT, HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, IDC_CROSS, IDC_HAND,
    IDC_SIZEALL, IDC_SIZEWE, IsZoomed, KillTimer, LWA_ALPHA, LoadCursorW, MINMAXINFO, MSG,
    NCCALCSIZE_PARAMS, PostMessageW, PostQuitMessage, RegisterClassW, SW_HIDE, SW_MAXIMIZE,
    SW_MINIMIZE, SW_RESTORE, SW_SHOW, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SetCursor, SetForegroundWindow, SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW,
    SetWindowLongW, SetWindowPos, SetWindowTextW, ShowWindow, TranslateMessage, WM_APP, WM_CHAR,
    WM_CLOSE, WM_COMMAND, WM_COPYDATA, WM_DESTROY, WM_DPICHANGED, WM_DROPFILES, WM_ERASEBKGND,
    WM_GETMINMAXINFO, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCALCSIZE, WM_NCHITTEST, WM_NCLBUTTONDOWN,
    WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR,
    WM_SIZE, WM_SYSKEYDOWN, WM_TIMER, WM_XBUTTONDOWN, WNDCLASSW, WS_CAPTION, WS_CLIPCHILDREN,
    WS_CLIPSIBLINGS, WS_EX_LAYERED, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
    WS_THICKFRAME, WS_VISIBLE,
};
use windows::core::PCWSTR;

const MAIN_WND_CLASS: &str = "DachuiPhotoViewerMainClass";
const WM_APP_DECODE_READY: u32 = WM_APP + 10;
const WM_APP_SCAN_READY: u32 = WM_APP + 11;
const WM_APP_OCR_READY: u32 = WM_APP + 12;
const TIMER_ANIM_ID: usize = 101;
const WM_USER_XBUTTON1: u16 = 0x0001;

struct ScanResult {
    paths: Vec<PathBuf>,
    elapsed_ms: u32,
}

#[derive(Default)]
struct CliOptions {
    target: Option<PathBuf>,
    theme: Option<ThemeMode>,
    width: Option<i32>,
    height: Option<i32>,
    open_exif: bool,
    open_palette: bool,
    palette_query: Option<String>,
    enter_arena: bool,
    enter_pin: bool,
    enter_eyedropper: bool,
    hide_capsule: bool,
    trigger_delete: bool,
    no_commit_trash: bool,
    zoom_override: Option<f32>,
    register_only: bool,
    unregister_only: bool,
    tray_mode: bool,
    isolated: bool,
    // 确定性真机截图自查触发器
    open_settings: bool,
    settings_general_tab: bool,
    demo_capture: bool,
    demo_sticky: bool,
    demo_scroll_preview: bool,
    live_scroll_rect: Option<(i32, i32, i32, i32)>,
    scroll_save_out: Option<PathBuf>,
    demo_beautify: bool,
    demo_ocr: bool,
    demo_collage: bool,
    export_pdf_out: Option<PathBuf>,
    bench_out: Option<PathBuf>,
}

fn parse_cli() -> CliOptions {
    let mut opts = CliOptions::default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--theme" => {
                if let Some(v) = args.get(i + 1) {
                    opts.theme = match v.to_ascii_lowercase().as_str() {
                        "light" => Some(ThemeMode::Light),
                        "dark" => Some(ThemeMode::Dark),
                        _ => None,
                    };
                    i += 1;
                }
            }
            "--width" => {
                if let Some(v) = args.get(i + 1).and_then(|s| s.parse().ok()) {
                    opts.width = Some(v);
                    i += 1;
                }
            }
            "--height" => {
                if let Some(v) = args.get(i + 1).and_then(|s| s.parse().ok()) {
                    opts.height = Some(v);
                    i += 1;
                }
            }
            "--zoom" => {
                if let Some(v) = args.get(i + 1).and_then(|s| s.parse().ok()) {
                    opts.zoom_override = Some(v);
                    i += 1;
                }
            }
            "--exif" => opts.open_exif = true,
            "--settings" => opts.open_settings = true,
            "--settings-general" => {
                opts.open_settings = true;
                opts.settings_general_tab = true;
            }
            "--palette" => opts.open_palette = true,
            "--palette-query" => {
                if let Some(v) = args.get(i + 1) {
                    opts.open_palette = true;
                    opts.palette_query = Some(v.clone());
                    i += 1;
                }
            }
            "--register" => opts.register_only = true,
            "--unregister" => opts.unregister_only = true,
            "--tray" => opts.tray_mode = true,
            "--isolated" => opts.isolated = true,
            "--demo-capture" => {
                opts.demo_capture = true;
                opts.isolated = true;
            }
            "--demo-sticky" => {
                opts.demo_sticky = true;
                opts.isolated = true;
            }
            "--demo-scroll-preview" => {
                opts.demo_scroll_preview = true;
                opts.isolated = true;
            }
            "--live-scroll-rect" => {
                if let Some(v) = args.get(i + 1) {
                    let nums: Vec<i32> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                    if nums.len() == 4 {
                        opts.live_scroll_rect = Some((nums[0], nums[1], nums[2], nums[3]));
                        opts.isolated = true;
                    }
                    i += 1;
                }
            }
            "--scroll-save-out" => {
                if let Some(v) = args.get(i + 1) {
                    opts.scroll_save_out = Some(PathBuf::from(v));
                    i += 1;
                }
            }
            "--demo-beautify" => {
                opts.demo_beautify = true;
                opts.isolated = true;
            }
            "--demo-ocr" => {
                opts.demo_ocr = true;
                opts.isolated = true;
            }
            "--demo-collage" => {
                opts.demo_collage = true;
                opts.isolated = true;
            }
            "--export-pdf-out" => {
                if let Some(v) = args.get(i + 1) {
                    opts.export_pdf_out = Some(PathBuf::from(v));
                    i += 1;
                }
            }
            "--bench-out" => {
                if let Some(v) = args.get(i + 1) {
                    opts.bench_out = Some(PathBuf::from(v));
                    opts.isolated = true;
                    i += 1;
                }
            }
            "--arena" => opts.enter_arena = true,
            "--pin" => opts.enter_pin = true,
            "--eyedropper" => opts.enter_eyedropper = true,
            "--hide-capsule" => opts.hide_capsule = true,
            "--trigger-delete" => opts.trigger_delete = true,
            "--no-commit-trash" => opts.no_commit_trash = true,
            other if !other.starts_with("--") => {
                if opts.target.is_none() {
                    opts.target = Some(PathBuf::from(other));
                }
            }
            _ => {}
        }
        i += 1;
    }
    opts
}

struct WindowApp {
    hwnd: HWND,
    state: AppState,
    engine: ImageEngine,
    renderer: Renderer,
    tray: TrayController,
    isolated: bool,
    tray_balloon_shown: bool,
    taskbar_created_msg: u32,
    force_exit: bool,
    pending_scan: Arc<Mutex<Option<ScanResult>>>,
    pending_ocr: Arc<Mutex<Option<Result<OcrResult, String>>>>,

    // 拖拽交互状态
    dragging_pan: bool,
    dragging_pin_window: bool,
    dragging_ocr_select: bool,
    resizing_exif: bool,
    drag_start_x: f32,
    drag_start_y: f32,
    drag_orig_pan_x: f32,
    drag_orig_pan_y: f32,
    drag_orig_win_rect: RECT,
    drag_start_screen: POINT,
    tracking_mouse: bool,

    saved_normal_rect: Option<RECT>,
    no_commit_trash: bool,
    memory_seq: u64,
}

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn loword_i16(v: isize) -> i32 {
    (v as u32 & 0xFFFF) as i16 as i32
}

fn hiword_i16(v: isize) -> i32 {
    ((v as u32 >> 16) & 0xFFFF) as i16 as i32
}

fn key_down(vk: i32) -> bool {
    unsafe { (GetKeyState(vk) as u16 & 0x8000) != 0 }
}

/// 记录最近一次全局热键注册结果，便于托盘运行诊断（卸载时随 %TEMP%\DachuiPhotoViewer 一并清理）
fn write_hotkey_status_probe(hotkeys: &config::HotkeyMap, st: GlobalHotkeyStates) {
    let dir = std::env::temp_dir().join("DachuiPhotoViewer");
    let _ = std::fs::create_dir_all(&dir);
    let line = format!(
        "region={} (status={:?}, active={}); scroll={} (status={:?}, active={})\n",
        hotkeys.capture_region.format_label(),
        st.region,
        st.region.is_active(),
        hotkeys.capture_scroll.format_label(),
        st.scroll,
        st.scroll.is_active()
    );
    let _ = std::fs::write(dir.join("last_hotkey_status.txt"), line);
}

impl WindowApp {
    fn request_paint(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn update_window_title(&self) {
        let title = if let Some(p) = self.state.current_path() {
            let name = p
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            format!("{name} - 大锤看图")
        } else {
            "大锤看图".to_string()
        };
        let w = wide_z(&title);
        unsafe {
            let _ = SetWindowTextW(self.hwnd, PCWSTR(w.as_ptr()));
        }
    }

    fn schedule_prefetch(&self) {
        let targets = self.state.prefetch_targets();
        if !targets.is_empty() {
            self.engine.schedule_prefetch(&targets);
        }
    }

    fn open_memory_buffer(&mut self, buf: BgraBuffer, label: &str) {
        self.memory_seq += 1;
        let vpath = PathBuf::from(format!("memory://dachui/{}/{label}", self.memory_seq));
        self.engine
            .insert_memory_image(vpath.clone(), buf.width, buf.height, buf.data, label);
        self.state.set_items(vec![vpath.clone()], Some(&vpath));
        self.update_window_title();
        self.request_paint();
    }

    fn open_path(&mut self, path: &Path) {
        if path.is_dir() {
            let dir = path.to_path_buf();
            self.state.scanning_dir = true;
            self.state.items.clear();
            self.state.current_index = 0;
            self.state.arena_active = false;
            self.start_async_scan(dir);
            self.update_window_title();
            self.request_paint();
            return;
        }
        if path.is_file() {
            let pb = path.to_path_buf();
            self.state.set_items(vec![pb.clone()], Some(&pb));
            self.schedule_prefetch();
            if let Some(parent) = pb.parent() {
                self.state.scanning_dir = true;
                self.start_async_scan(parent.to_path_buf());
            }
            self.update_window_title();
            self.request_paint();
        }
    }

    fn open_dropped_paths(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        if paths.len() == 1 {
            self.open_path(&paths[0]);
            return;
        }
        let mut collected = Vec::new();
        for p in paths {
            if p.is_dir() {
                collected.extend(scan_directory_sync(&p));
            } else if is_supported_image_path(&p) || p.is_file() {
                collected.push(p);
            }
        }
        if !collected.is_empty() {
            let first = collected[0].clone();
            self.state.set_items(collected, Some(&first));
            self.schedule_prefetch();
            self.update_window_title();
            self.request_paint();
        }
    }

    fn start_async_scan(&self, dir: PathBuf) {
        let pending = Arc::clone(&self.pending_scan);
        let hwnd_raw = self.hwnd.0 as usize;
        self.engine.start_directory_scan(dir, move |paths, elapsed_ms| {
            *pending.lock() = Some(ScanResult { paths, elapsed_ms });
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd_raw as *mut _)),
                    WM_APP_SCAN_READY,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        });
    }

    /// 提取当前画面（应用当前旋转与套壳状态）的直通 BGRA 像素缓冲
    fn current_active_bgra(&self) -> Option<BgraBuffer> {
        if self.state.beautify.active {
            if let Some(vp) = &self.state.beautify.virtual_path {
                if let Some(CacheEntry::Ready(img)) = self.engine.get_cached(vp) {
                    return Some(BgraBuffer {
                        width: img.width,
                        height: img.height,
                        data: (*img.bgra_straight).clone(),
                    });
                }
            }
        }
        let path = if self.state.arena_active {
            self.state.items.get(self.state.arena_defender).cloned()
        } else {
            self.state.current_path().cloned()
        }?;
        let CacheEntry::Ready(img) = self.engine.get_cached(&path)? else {
            return None;
        };
        let rot = self.state.rotation_of(&path);
        let (w, h, data) = img.export_rotated_bgra(rot);
        Some(BgraBuffer { width: w, height: h, data })
    }

    fn refresh_beautify_preview(&mut self, preset: BeautifyPreset) {
        let path = self.state.current_path().cloned();
        let Some(p) = path else {
            self.state.show_toast("当前没有可套壳的图像", false);
            return;
        };
        let Some(CacheEntry::Ready(img)) = self.engine.get_cached(&p) else {
            self.state.show_toast("图像尚未加载完成", false);
            return;
        };
        let rot = self.state.rotation_of(&p);
        let (w, h, data) = img.export_rotated_bgra(rot);
        let framed = beautify_frame(&BgraBuffer { width: w, height: h, data }, preset);

        self.memory_seq += 1;
        let vp = PathBuf::from(format!("memory://beautify/{}", self.memory_seq));
        self.engine.insert_memory_image(
            vp.clone(),
            framed.width,
            framed.height,
            framed.data,
            &format!("套壳预览 · {}", preset.label()),
        );
        self.state.beautify.active = true;
        self.state.beautify.preset = preset;
        self.state.beautify.virtual_path = Some(vp);
        self.state.config.beautify_preset = preset;
        let _ = self.state.config.save();
        self.state.ocr_overlay = None;
        self.state.fit_mode = true;
        self.state.pan_x = 0.0;
        self.state.pan_y = 0.0;
        self.request_paint();
    }

    fn start_offline_ocr(&mut self) {
        if self.state.ocr_overlay.is_some() {
            self.state.ocr_overlay = None;
            self.request_paint();
            return;
        }
        let Some(buf) = self.current_active_bgra() else {
            self.state.show_toast("当前没有可识别的图像", false);
            return;
        };
        self.state.ocr_running = true;
        self.state.show_toast("正在离线识别文字...", false);
        self.request_paint();

        let pending = Arc::clone(&self.pending_ocr);
        let hwnd_raw = self.hwnd.0 as usize;
        let _ = std::thread::Builder::new()
            .name("dachui-winrt-ocr".to_string())
            .spawn(move || {
                let res = recognize_bgra_offline(&buf);
                *pending.lock() = Some(res);
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(hwnd_raw as *mut _)),
                        WM_APP_OCR_READY,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            });
    }

    fn paste_from_clipboard(&mut self) {
        match read_clipboard_image_or_files() {
            Some(ClipboardContent::Image(buf)) => {
                let (w, h) = (buf.width, buf.height);
                self.open_memory_buffer(buf, "剪贴板图像.png");
                self.state.show_toast(&format!("已粘贴剪贴板图像 ({w}×{h})"), false);
            }
            Some(ClipboardContent::Files(paths)) => {
                self.open_dropped_paths(paths);
                self.state.show_toast("已打开剪贴板图片文件", false);
            }
            None => {
                self.state.show_toast("剪贴板中暂无图片或文件路径", false);
            }
        }
        self.request_paint();
    }

    fn strip_exif_and_copy(&mut self) {
        let Some(buf) = self.current_active_bgra() else {
            self.state.show_toast("当前没有可脱敏的图像", false);
            return;
        };
        if copy_bgra_image_to_clipboard(buf.width, buf.height, &buf.data) {
            self.state
                .show_toast("已彻底剥离 GPS / 相机 EXIF 并复制纯净图到剪贴板", false);
        } else {
            self.state.show_toast("写入剪贴板失败", false);
        }
        self.request_paint();
    }

    fn compress_under_1mb_export(&mut self) {
        let orig_bytes = self
            .state
            .current_path()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| m.len())
            .unwrap_or(0);
        let Some(buf) = self.current_active_bgra() else {
            self.state.show_toast("当前没有可压缩的图像", false);
            return;
        };
        match compress_under_target_bytes(&buf, 980_000) {
            Ok(res) => {
                let final_bytes = res.jpeg_bytes.len() as u64;
                // 同步写入剪贴板（压缩后高清图）并提示保存
                if let Ok(decoded) = imaging_ops::decode_bytes_to_bgra(&res.jpeg_bytes) {
                    let _ = copy_bgra_image_to_clipboard(decoded.width, decoded.height, &decoded.data);
                }
                let stem = self
                    .state
                    .current_path()
                    .and_then(|p| p.file_stem())
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "image".to_string());
                let def_name = format!("{stem}_compact.jpg");
                let saved = if let Some(out_path) = save_file_dialog(
                    self.hwnd,
                    "导出轻量 <1MB 高清图 · 大锤看图",
                    &def_name,
                    &[("JPEG 图像 (*.jpg)", "*.jpg")],
                    "jpg",
                ) {
                    std::fs::write(&out_path, &res.jpeg_bytes).is_ok()
                } else {
                    false
                };
                let orig_s = if orig_bytes > 0 {
                    format_bytes(orig_bytes)
                } else {
                    format_bytes((buf.width as u64) * (buf.height as u64) * 4)
                };
                let new_s = format_bytes(final_bytes);
                let suffix = if saved { "已导出并复制" } else { "已复制到剪贴板" };
                self.state
                    .show_toast(&format!("{suffix}：{orig_s} → {new_s} (Q{})", res.quality), false);
            }
            Err(e) => self.state.show_toast(&format!("压缩失败：{e}"), false),
        }
        self.request_paint();
    }

    fn collect_collage_sources(&self) -> Vec<BgraBuffer> {
        let mut paths: Vec<PathBuf> = Vec::new();
        if self.state.arena_active {
            if let Some(p) = self.state.items.get(self.state.arena_defender) {
                paths.push(p.clone());
            }
            if let Some(p) = self.state.items.get(self.state.arena_challenger) {
                paths.push(p.clone());
            }
        } else if self.state.favorites.len() >= 2 {
            for p in &self.state.items {
                if self.state.favorites.contains(p) {
                    paths.push(p.clone());
                    if paths.len() >= 4 {
                        break;
                    }
                }
            }
        } else if self.state.items.len() >= 2 {
            let cur = self.state.current_index;
            paths.push(self.state.items[cur].clone());
            paths.push(self.state.items[(cur + 1) % self.state.items.len()].clone());
        }

        let mut bufs = Vec::new();
        for p in paths {
            let entry = self
                .engine
                .get_cached(&p)
                .unwrap_or_else(|| engine::decode_image_file(&p));
            if let CacheEntry::Ready(img) = entry {
                let rot = self.state.rotation_of(&p);
                let (w, h, data) = img.export_rotated_bgra(rot);
                bufs.push(BgraBuffer { width: w, height: h, data });
            }
        }
        bufs
    }

    fn build_collage_and_show(&mut self, export_pdf_path: Option<&Path>) {
        let sources = self.collect_collage_sources();
        if sources.len() < 2 {
            self.state
                .show_toast("至少需要 2 张有效图片（或在擂台/收藏中选 2~4 张）", false);
            return;
        }
        let refs: Vec<&BgraBuffer> = sources.iter().collect();
        match build_collage(&refs, CollageDirection::Horizontal, true, self.state.theme.is_dark()) {
            Ok(col) => {
                let _ = copy_bgra_image_to_clipboard(col.width, col.height, &col.data);
                if let Some(pdf_path) = export_pdf_path {
                    if let Ok(pdf_bytes) = export_single_page_pdf(&col) {
                        let _ = std::fs::write(pdf_path, pdf_bytes);
                    }
                }
                let (cw, ch) = (col.width, col.height);
                self.state.arena_active = false;
                self.open_memory_buffer(col, "擂台并排拼图_AB.png");
                self.state.show_toast(
                    &format!("已生成并排拼图 ({cw}×{ch}) 并复制到剪贴板 · 可在 Ctrl+K 导出单页 PDF"),
                    false,
                );
            }
            Err(e) => self.state.show_toast(&e, false),
        }
        self.request_paint();
    }

    fn export_current_single_pdf(&mut self) {
        let Some(buf) = self.current_active_bgra() else {
            self.state.show_toast("当前没有可导出的图像", false);
            return;
        };
        let stem = self
            .state
            .current_path()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "dachui_photo".to_string());
        let def_name = format!("{stem}.pdf");
        let Some(out_path) = save_file_dialog(
            self.hwnd,
            "导出单页 PDF · 大锤看图",
            &def_name,
            &[("PDF 文档 (*.pdf)", "*.pdf")],
            "pdf",
        ) else {
            return;
        };
        match export_single_page_pdf(&buf) {
            Ok(pdf) => match std::fs::write(&out_path, &pdf) {
                Ok(()) => self.state.show_toast(
                    &format!("已导出单页 PDF ({})", format_bytes(pdf.len() as u64)),
                    false,
                ),
                Err(_) => self.state.show_toast("写入 PDF 文件失败", false),
            },
            Err(e) => self.state.show_toast(&format!("PDF 生成失败：{e}"), false),
        }
        self.request_paint();
    }

    fn open_settings_panel(&mut self, tab: Option<SettingsTab>) {
        self.state.palette.open = false;
        self.state.context_menu.open = false;
        self.state.settings.open = true;
        if let Some(t) = tab {
            self.state.settings.tab = t;
        }
        self.state.settings.recording = None;
        self.state.settings.status_msg = None;
        self.request_paint();
    }

    fn close_settings_panel(&mut self) {
        let was_recording = self.state.settings.recording.take().is_some();
        self.state.settings.open = false;
        self.state.settings.status_msg = None;
        set_ll_hook_paused(false);
        if was_recording {
            self.sync_global_hotkeys_now();
        }
        self.request_paint();
    }

    fn sync_global_hotkeys_now(&mut self) -> GlobalHotkeyStates {
        if self.isolated {
            return self.state.hotkey_states;
        }
        let res = register_global_hotkeys(self.hwnd, &self.state.config.hotkeys);
        self.state.hotkey_states = res;
        self.tray.update_tip(&self.state.config.hotkeys);
        write_hotkey_status_probe(&self.state.config.hotkeys, res);
        res
    }

    fn hide_to_tray_now(&mut self) {
        if !self.no_commit_trash && !self.state.pending_trash.is_empty() {
            let to_delete = self.state.take_pending_trash();
            let _ = move_paths_to_recycle_bin(&to_delete);
        }
        self.state.settings.open = false;
        self.state.palette.open = false;
        self.state.context_menu.open = false;
        // 释放高清解码位图与 GPU 纹理，将后台常驻内存稳压在 ~15 MB
        self.engine.clear_cache();
        self.renderer.clear_bitmap_cache();
        if !self.isolated && !self.tray.is_active() {
            self.state.tray_installed = self.tray.install(&self.state.config.hotkeys);
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        if !self.isolated && !self.tray_balloon_shown {
            self.tray_balloon_shown = true;
            self.tray.show_first_hide_balloon(&self.state.config.hotkeys);
        }
    }

    fn restore_from_tray(&mut self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_RESTORE);
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
        }
        if !self.state.items.is_empty() {
            self.schedule_prefetch();
        }
        self.request_paint();
    }

    fn begin_recording_hotkey(&mut self, action: HotkeyAction) {
        if self.state.settings.recording == Some(action) {
            self.state.settings.recording = None;
            self.state.settings.status_msg = None;
            set_ll_hook_paused(false);
            self.sync_global_hotkeys_now();
            self.request_paint();
            return;
        }
        // 录制全局热键前先暂停低级键盘钩子并临时注销全局热键，确保原按键完整进入录制框
        set_ll_hook_paused(true);
        if action.is_global() && !self.isolated {
            unregister_global_hotkeys(self.hwnd);
        }
        self.state.settings.recording = Some(action);
        self.state.settings.status_msg = None;
        self.request_paint();
    }

    fn apply_recorded_hotkey(&mut self, action: HotkeyAction, binding: KeyBinding) {
        match self.state.config.hotkeys.set_checked(action, binding) {
            Err(conflict) => {
                self.state.settings.status_msg = Some((
                    format!("该按键已分配给「{}」，请换一个按键", conflict.label()),
                    true,
                ));
                self.request_paint();
            }
            Ok(()) => {
                self.state.settings.recording = None;
                set_ll_hook_paused(false);
                let _ = self.state.config.save();
                let label = binding.format_label();
                if action.is_global() {
                    let st = self.sync_global_hotkeys_now();
                    let act_st = st.of(action).unwrap_or(tray::GlobalHotkeyStatus::Registered);
                    match act_st {
                        tray::GlobalHotkeyStatus::Registered => {
                            self.state.settings.status_msg =
                                Some((format!("已将「{}」设为 {label}（已生效）", action.label()), false));
                        }
                        tray::GlobalHotkeyStatus::HookFallback => {
                            self.state.settings.status_msg = Some((
                                format!("已将「{}」设为 {label}（已智能接管冲突热键）", action.label()),
                                false,
                            ));
                        }
                        _ => {
                            self.state.settings.status_msg = Some((
                                format!("{label} 暂时未能注册，请点击重新录制"),
                                true,
                            ));
                        }
                    }
                } else {
                    self.state.settings.status_msg =
                        Some((format!("已将「{}」设为 {label}", action.label()), false));
                }
                self.request_paint();
            }
        }
    }

    fn clear_hotkey_binding(&mut self, action: HotkeyAction) {
        self.state.config.hotkeys.clear(action);
        self.state.settings.recording = None;
        set_ll_hook_paused(false);
        let _ = self.state.config.save();
        if action.is_global() {
            self.sync_global_hotkeys_now();
        }
        self.state.settings.status_msg =
            Some((format!("已清除「{}」的快捷键绑定", action.label()), false));
        self.request_paint();
    }

    fn reset_all_hotkeys_default(&mut self) {
        self.state.config.hotkeys.reset_defaults();
        self.state.settings.recording = None;
        set_ll_hook_paused(false);
        let _ = self.state.config.save();
        let st = self.sync_global_hotkeys_now();
        if st.region.is_active() {
            self.state.settings.status_msg = Some((
                format!(
                    "已恢复全部默认快捷键（截图 Alt+A {} · 长截图 Alt+S {}）",
                    st.region.short_label(),
                    st.scroll.short_label()
                ),
                false,
            ));
        } else {
            self.state.settings.status_msg = Some((
                "已恢复默认，但 Alt+A 暂时未能生效，可点击改键".to_string(),
                true,
            ));
        }
        self.request_paint();
    }

    fn toggle_close_to_tray(&mut self) {
        self.state.config.close_to_tray = !self.state.config.close_to_tray;
        let _ = self.state.config.save();
        self.state.settings.status_msg = Some((
            if self.state.config.close_to_tray {
                "已开启：关闭窗口时自动常驻右下角托盘".to_string()
            } else {
                "已关闭：点击关闭按钮将直接退出程序".to_string()
            },
            false,
        ));
        self.request_paint();
    }

    fn set_theme_mode(&mut self, mode: ThemeMode) {
        if self.state.theme == mode {
            return;
        }
        self.state.theme = mode;
        self.state.config.theme = mode;
        let _ = self.state.config.save();
        apply_dwm_attributes(self.hwnd, mode.is_dark());
        self.request_paint();
    }

    fn set_wheel_mode(&mut self, mode: WheelMode) {
        self.state.wheel_mode = mode;
        self.state.config.wheel_navigate = mode == WheelMode::Navigate;
        let _ = self.state.config.save();
        self.request_paint();
    }

    fn set_beautify_preset_config(&mut self, preset: BeautifyPreset) {
        self.state.config.beautify_preset = preset;
        self.state.beautify.preset = preset;
        let _ = self.state.config.save();
        if self.state.beautify.active {
            self.refresh_beautify_preview(preset);
        } else {
            self.request_paint();
        }
    }

    fn toggle_autostart(&mut self) {
        let next = !self.state.config.autostart;
        match apply_autostart_registry(next) {
            Ok(()) => {
                self.state.config.autostart = next;
                let _ = self.state.config.save();
                self.state.show_toast(
                    if next {
                        "已开启开机静默托盘自启"
                    } else {
                        "已关闭开机自启"
                    },
                    false,
                );
            }
            Err(_) => self.state.show_toast("写入开机自启项失败", false),
        }
        self.request_paint();
    }

    fn toggle_theme(&mut self) {
        self.state.theme = self.state.theme.toggle();
        self.state.config.theme = self.state.theme;
        let _ = self.state.config.save();
        apply_dwm_attributes(self.hwnd, self.state.theme.is_dark());
        self.state.show_toast(
            if self.state.theme.is_dark() {
                "已切换柔和深炭色（#111111）"
            } else {
                "已切换冰晶蔚蓝浅色"
            },
            false,
        );
        self.request_paint();
    }

    fn toggle_pin_mode(&mut self) {
        self.state.pin_mode = !self.state.pin_mode;
        if self.state.pin_mode {
            self.state.exif_open = false;
            self.state.palette.open = false;
            self.state.context_menu.open = false;
            unsafe {
                let mut rc = RECT::default();
                let _ = GetWindowRect(self.hwnd, &mut rc);
                self.saved_normal_rect = Some(rc);

                let w = (rc.right - rc.left).min(760);
                let h = (rc.bottom - rc.top).min(540);
                let ex = GetWindowLongW(self.hwnd, GWL_EXSTYLE) as u32;
                SetWindowLongW(self.hwnd, GWL_EXSTYLE, (ex | WS_EX_LAYERED.0) as i32);
                let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), self.state.pin_opacity, LWA_ALPHA);
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    rc.left + 40,
                    rc.top + 40,
                    w,
                    h,
                    SWP_FRAMECHANGED,
                );
            }
            self.state.show_toast("桌面图钉已置顶 · [ / ] 调透明度 · P 取消置顶", false);
        } else {
            unsafe {
                let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), 255, LWA_ALPHA);
                let ex = GetWindowLongW(self.hwnd, GWL_EXSTYLE) as u32;
                SetWindowLongW(self.hwnd, GWL_EXSTYLE, (ex & !WS_EX_LAYERED.0) as i32);
                if let Some(rc) = self.saved_normal_rect.take() {
                    let _ = SetWindowPos(
                        self.hwnd,
                        Some(HWND_NOTOPMOST),
                        rc.left,
                        rc.top,
                        rc.right - rc.left,
                        rc.bottom - rc.top,
                        SWP_FRAMECHANGED,
                    );
                } else {
                    let _ = SetWindowPos(
                        self.hwnd,
                        Some(HWND_NOTOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED,
                    );
                }
            }
            self.state.show_toast("已退出桌面图钉置顶", false);
        }
        self.request_paint();
    }

    fn apply_pin_opacity(&self) {
        if self.state.pin_mode {
            unsafe {
                let _ = SetLayeredWindowAttributes(
                    self.hwnd,
                    COLORREF(0),
                    self.state.pin_opacity,
                    LWA_ALPHA,
                );
            }
        }
    }

    fn toggle_fit_or_actual(&mut self) {
        if self.state.fit_mode {
            self.state.fit_mode = false;
            self.state.zoom = 1.0;
            self.state.pan_x = 0.0;
            self.state.pan_y = 0.0;
            self.state.show_toast("100% 原始像素", false);
        } else {
            self.state.fit_mode = true;
            self.state.zoom = 1.0;
            self.state.pan_x = 0.0;
            self.state.pan_y = 0.0;
            self.state.show_toast("适应窗口", false);
        }
        self.request_paint();
    }

    fn zoom_at_cursor(&mut self, cursor_x_dip: f32, cursor_y_dip: f32, factor: f32) {
        let Some((pane, img, rot)) = self.active_image_for_point(cursor_x_dip, cursor_y_dip) else {
            return;
        };
        let (_, cur_zoom) = Renderer::compute_image_layout(
            pane,
            img.width,
            img.height,
            rot,
            self.state.fit_mode,
            self.state.zoom,
            self.state.pan_x,
            self.state.pan_y,
            if self.state.pin_mode { 0.0 } else { 20.0 },
        );
        let new_zoom = (cur_zoom * factor).clamp(0.05, 32.0);
        let ratio = new_zoom / cur_zoom;
        let pcx = (pane.left + pane.right) * 0.5;
        let pcy = (pane.top + pane.bottom) * 0.5;
        let dx = cursor_x_dip - (pcx + self.state.pan_x);
        let dy = cursor_y_dip - (pcy + self.state.pan_y);

        self.state.fit_mode = false;
        self.state.zoom = new_zoom;
        self.state.pan_x += dx * (1.0 - ratio);
        self.state.pan_y += dy * (1.0 - ratio);
        self.request_paint();
    }

    fn active_image_for_point(
        &self,
        x_dip: f32,
        y_dip: f32,
    ) -> Option<(windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F, Arc<engine::DecodedImage>, u8)> {
        if self.state.beautify.active {
            if let Some(vp) = &self.state.beautify.virtual_path {
                if let Some(CacheEntry::Ready(img)) = self.engine.get_cached(vp) {
                    return Some((self.renderer.stage_rects.stage, img, 0));
                }
            }
        }
        if self.state.arena_active {
            let (pane, idx) = if rect_contains(self.renderer.stage_rects.right_pane, x_dip, y_dip) {
                (self.renderer.stage_rects.right_pane, self.state.arena_challenger)
            } else {
                (self.renderer.stage_rects.left_pane, self.state.arena_defender)
            };
            let path = self.state.items.get(idx)?;
            let CacheEntry::Ready(img) = self.engine.get_cached(path)? else {
                return None;
            };
            return Some((pane, img, self.state.rotation_of(path)));
        }
        let path = self.state.current_path()?;
        let CacheEntry::Ready(img) = self.engine.get_cached(path)? else {
            return None;
        };
        Some((self.renderer.stage_rects.stage, img, self.state.rotation_of(path)))
    }

    fn stage_point_to_image_px(&self, x_dip: f32, y_dip: f32) -> Option<(f32, f32)> {
        let (pane, img, rot) = self.active_image_for_point(x_dip, y_dip)?;
        let (dest, eff_zoom) = Renderer::compute_image_layout(
            pane,
            img.width,
            img.height,
            rot,
            self.state.fit_mode,
            self.state.zoom,
            self.state.pan_x,
            self.state.pan_y,
            if self.state.pin_mode { 0.0 } else { 20.0 },
        );
        if eff_zoom <= 0.001 {
            return None;
        }
        Some(((x_dip - dest.left) / eff_zoom, (y_dip - dest.top) / eff_zoom))
    }

    fn update_eyedropper_sample(&mut self, x_dip: f32, y_dip: f32) {
        self.state.eyedropper.cursor_x = x_dip;
        self.state.eyedropper.cursor_y = y_dip;
        let Some((pane, img, rot)) = self.active_image_for_point(x_dip, y_dip) else {
            self.state.eyedropper.sampled_rgb = None;
            self.state.eyedropper.sampled_pixel = None;
            self.state.eyedropper.loupe.clear();
            return;
        };
        let (dest, eff_zoom) = Renderer::compute_image_layout(
            pane,
            img.width,
            img.height,
            rot,
            self.state.fit_mode,
            self.state.zoom,
            self.state.pan_x,
            self.state.pan_y,
            if self.state.pin_mode { 0.0 } else { 20.0 },
        );
        if !rect_contains(dest, x_dip, y_dip) || eff_zoom <= 0.001 {
            self.state.eyedropper.sampled_rgb = None;
            self.state.eyedropper.sampled_pixel = None;
            self.state.eyedropper.loupe.clear();
            return;
        }
        let px = ((x_dip - dest.left) / eff_zoom).floor() as i32;
        let py = ((y_dip - dest.top) / eff_zoom).floor() as i32;
        self.state.eyedropper.sampled_pixel = Some((px, py));
        self.state.eyedropper.sampled_rgb = img.sample_rgb_rotated(px, py, rot);
        let mut loupe = Vec::with_capacity(49);
        for dy in -3..=3 {
            for dx in -3..=3 {
                loupe.push(img.sample_rgb_rotated(px + dx, py + dy, rot));
            }
        }
        self.state.eyedropper.loupe = loupe;
    }

    fn copy_current_image(&mut self) {
        if let Some(ocr) = &self.state.ocr_overlay {
            let txt = if !ocr.selected_text.is_empty() {
                ocr.selected_text.clone()
            } else {
                ocr.result.full_text.clone()
            };
            if !txt.is_empty() && copy_text_to_clipboard(&txt) {
                let cnt = txt.chars().filter(|c| !c.is_whitespace()).count();
                self.state.show_toast(&format!("已复制 OCR 文字 ({cnt} 字)"), false);
                self.request_paint();
                return;
            }
        }
        let Some(buf) = self.current_active_bgra() else {
            self.state.show_toast("当前没有可复制的图像", false);
            return;
        };
        if copy_bgra_image_to_clipboard(buf.width, buf.height, &buf.data) {
            let label = if self.state.beautify.active {
                "已复制套壳汇报成图到剪贴板"
            } else {
                "已复制图像到剪贴板"
            };
            self.state
                .show_toast(&format!("{label} ({}×{})", buf.width, buf.height), false);
        } else {
            self.state.show_toast("写入剪贴板失败，请重试", false);
        }
        self.request_paint();
    }

    fn save_current_png(&mut self) {
        let Some(buf) = self.current_active_bgra() else {
            self.state.show_toast("当前没有可保存的图像", false);
            return;
        };
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let def = if self.state.beautify.active {
            format!("dachui_beautify_{ts}.png")
        } else {
            format!("dachui_image_{ts}.png")
        };
        if let Some(out) = save_file_dialog(
            self.hwnd,
            "另存为 PNG · 大锤看图",
            &def,
            &[("PNG 图像 (*.png)", "*.png")],
            "png",
        ) {
            if let Ok(png) = buf.encode_clean_png() {
                if std::fs::write(out, png).is_ok() {
                    self.state.show_toast("已保存 PNG 图像", false);
                    self.request_paint();
                }
            }
        }
    }

    fn flush_pending_trash_now(&mut self) {
        let paths = self.state.take_pending_trash();
        if paths.is_empty() {
            self.state.show_toast("待清理队列为空", false);
            self.request_paint();
            return;
        }
        let moved = move_paths_to_recycle_bin(&paths);
        self.state
            .show_toast(&format!("已安全移入 Windows 回收站 ({moved} 项)"), false);
        self.request_paint();
    }

    fn execute_command(&mut self, cmd: CommandId) {
        self.state.palette.open = false;
        self.state.context_menu.open = false;
        match cmd {
            CommandId::OpenFile => {
                if let Some(p) = open_image_file_dialog(self.hwnd) {
                    self.open_path(&p);
                }
            }
            CommandId::OpenFolder => {
                if let Some(d) = open_folder_dialog(self.hwnd) {
                    self.open_path(&d);
                }
            }
            CommandId::ToggleArena => {
                self.state.toggle_arena();
                self.schedule_prefetch();
            }
            CommandId::ToggleExif => {
                if !self.state.pin_mode {
                    self.state.exif_open = !self.state.exif_open;
                }
            }
            CommandId::ToggleEyedropper => {
                self.state.eyedropper.active = !self.state.eyedropper.active;
                if self.state.eyedropper.active {
                    let cx = (self.renderer.stage_rects.stage.left + self.renderer.stage_rects.stage.right) * 0.5;
                    let cy = (self.renderer.stage_rects.stage.top + self.renderer.stage_rects.stage.bottom) * 0.5;
                    self.update_eyedropper_sample(cx, cy);
                    self.state.show_toast("吸色准星已开启 · 点击复制 #RRGGBB · Esc 退出", false);
                }
            }
            CommandId::TogglePin => self.toggle_pin_mode(),
            CommandId::CopyImage => self.copy_current_image(),
            CommandId::ToggleTheme => self.toggle_theme(),
            CommandId::FitOrActual => self.toggle_fit_or_actual(),
            CommandId::Zoom100 => {
                self.state.fit_mode = false;
                self.state.zoom = 1.0;
                self.state.pan_x = 0.0;
                self.state.pan_y = 0.0;
                self.state.show_toast("100% 原始像素", false);
            }
            CommandId::RotateCw => {
                self.state.rotate_current(1);
            }
            CommandId::RotateCcw => {
                self.state.rotate_current(-1);
            }
            CommandId::ToggleFavorite => {
                self.state.toggle_favorite_current();
            }
            CommandId::DeleteCurrent => {
                if self.state.remove_current_optimistic() {
                    self.schedule_prefetch();
                    self.update_window_title();
                }
            }
            CommandId::Undo => {
                if self.state.undo() {
                    self.schedule_prefetch();
                    self.update_window_title();
                }
            }
            CommandId::EmptyTrash => self.flush_pending_trash_now(),
            CommandId::ToggleWheelMode => {
                let next = match self.state.wheel_mode {
                    WheelMode::Zoom => WheelMode::Navigate,
                    WheelMode::Navigate => WheelMode::Zoom,
                };
                self.set_wheel_mode(next);
                self.state.show_toast(
                    match self.state.wheel_mode {
                        WheelMode::Zoom => "滚轮模式：以光标为中心缩放",
                        WheelMode::Navigate => "滚轮模式：上下切换图片",
                    },
                    false,
                );
            }
            CommandId::SetDefaultApp => {
                let _ = assoc::register_current_exe();
                let opened = assoc::open_default_apps_settings(self.hwnd);
                if opened {
                    self.state
                        .show_toast("已打开系统默认应用页，点击即可设为默认", false);
                } else {
                    self.state
                        .show_toast("已完成关联注册，请在 Windows 默认应用中选择大锤看图", false);
                }
            }
            CommandId::StartCapture => {
                let _ = launch_capture_overlay(
                    self.hwnd,
                    self.state.theme,
                    self.state.beautify.preset,
                    false,
                    None,
                );
            }
            CommandId::StartScrollCapture => {
                let _ = launch_capture_overlay(
                    self.hwnd,
                    self.state.theme,
                    self.state.beautify.preset,
                    true,
                    None,
                );
            }
            CommandId::RunOcr => self.start_offline_ocr(),
            CommandId::ToggleBeautify => {
                if self.state.beautify.active {
                    self.state.beautify.active = false;
                    self.state.beautify.virtual_path = None;
                } else {
                    let preset = self.state.beautify.preset;
                    self.refresh_beautify_preview(preset);
                }
            }
            CommandId::PasteClipboard => self.paste_from_clipboard(),
            CommandId::StripExifCopy => self.strip_exif_and_copy(),
            CommandId::CompressUnder1Mb => self.compress_under_1mb_export(),
            CommandId::BuildCollageCopy => self.build_collage_and_show(None),
            CommandId::ExportSinglePdf => self.export_current_single_pdf(),
            CommandId::OpenSettings => {
                self.open_settings_panel(None);
                return;
            }
            CommandId::ToggleAutostart => self.toggle_autostart(),
        }
        self.request_paint();
    }

    fn activate_hit(&mut self, hit: HitId) {
        match hit {
            HitId::CaptionMinimize => unsafe {
                let _ = ShowWindow(self.hwnd, SW_MINIMIZE);
            },
            HitId::CaptionMaximize => unsafe {
                let zoomed = IsZoomed(self.hwnd).as_bool();
                let _ = ShowWindow(self.hwnd, if zoomed { SW_RESTORE } else { SW_MAXIMIZE });
            },
            HitId::CaptionClose | HitId::PinClose => unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            },
            HitId::TitleThemeBtn => self.execute_command(CommandId::ToggleTheme),
            HitId::TitleExifBtn | HitId::CapsuleExif => self.execute_command(CommandId::ToggleExif),
            HitId::TitleSettingsBtn => {
                if self.state.settings.open {
                    self.close_settings_panel();
                } else {
                    self.open_settings_panel(None);
                }
            }
            HitId::TitlePaletteBtn => {
                self.state.settings.open = false;
                self.state.palette.open = !self.state.palette.open;
                self.state.palette.query.clear();
                self.state.palette.selected = 0;
                self.request_paint();
            }
            HitId::ExifCloseBtn => {
                self.state.exif_open = false;
                self.request_paint();
            }
            HitId::ExifCopyPathBtn => {
                if let Some(p) = self.state.current_path() {
                    let s = p.to_string_lossy().into_owned();
                    if copy_text_to_clipboard(&s) {
                        self.state.show_toast("已复制完整文件路径", false);
                        self.request_paint();
                    }
                }
            }
            HitId::CapsulePrev => {
                if self.state.prev_image() {
                    self.schedule_prefetch();
                    self.update_window_title();
                    self.request_paint();
                }
            }
            HitId::CapsuleNext => {
                if self.state.next_image() {
                    self.schedule_prefetch();
                    self.update_window_title();
                    self.request_paint();
                }
            }
            HitId::CapsuleZoomToggle => self.execute_command(CommandId::FitOrActual),
            HitId::CapsuleRotateCcw => self.execute_command(CommandId::RotateCcw),
            HitId::CapsuleRotateCw => self.execute_command(CommandId::RotateCw),
            HitId::CapsuleFavorite => self.execute_command(CommandId::ToggleFavorite),
            HitId::CapsuleArena => self.execute_command(CommandId::ToggleArena),
            HitId::CapsulePin | HitId::PinUnpin => self.execute_command(CommandId::TogglePin),
            HitId::CapsuleEyedropper => self.execute_command(CommandId::ToggleEyedropper),
            HitId::CapsuleDelete => self.execute_command(CommandId::DeleteCurrent),
            HitId::EmptyOpenFile => self.execute_command(CommandId::OpenFile),
            HitId::EmptyOpenFolder => self.execute_command(CommandId::OpenFolder),
            HitId::ToastUndo => self.execute_command(CommandId::Undo),
            HitId::ToastEmptyTrash => self.execute_command(CommandId::EmptyTrash),
            HitId::PaletteRow(idx) => {
                let cmds = self.state.palette.filtered_commands();
                if let Some(c) = cmds.get(idx) {
                    let id = c.id;
                    self.execute_command(id);
                }
            }
            HitId::ContextMenuRow(idx) => {
                if let Some(act) = CONTEXT_ACTIONS.get(idx) {
                    self.execute_command(act.id);
                }
            }
            HitId::PinOpacityDown => {
                self.state.adjust_pin_opacity(-26);
                self.apply_pin_opacity();
                self.request_paint();
            }
            HitId::PinOpacityUp => {
                self.state.adjust_pin_opacity(26);
                self.apply_pin_opacity();
                self.request_paint();
            }
            HitId::ArenaPickLeft => {
                if self.state.arena_keep_left() {
                    self.schedule_prefetch();
                    self.update_window_title();
                    self.request_paint();
                }
            }
            HitId::ArenaPickRight => {
                if self.state.arena_keep_right() {
                    self.schedule_prefetch();
                    self.update_window_title();
                    self.request_paint();
                }
            }
            HitId::OcrCopyAll => {
                if let Some(ocr) = &self.state.ocr_overlay {
                    if copy_text_to_clipboard(&ocr.result.full_text) {
                        let cnt = ocr.result.full_text.chars().filter(|c| !c.is_whitespace()).count();
                        self.state.show_toast(&format!("已复制全部识别文字 ({cnt} 字)"), false);
                        self.request_paint();
                    }
                }
            }
            HitId::OcrClose => {
                self.state.ocr_overlay = None;
                self.request_paint();
            }
            HitId::BeautifyPresetBtn(p) => self.refresh_beautify_preview(p),
            HitId::BeautifyCopy => self.copy_current_image(),
            HitId::BeautifySave => self.save_current_png(),
            HitId::BeautifyClose => {
                self.state.beautify.active = false;
                self.state.beautify.virtual_path = None;
                self.request_paint();
            }
            HitId::SettingsBackdrop | HitId::SettingsClose => self.close_settings_panel(),
            HitId::SettingsTabHotkeys => {
                self.state.settings.tab = SettingsTab::Hotkeys;
                self.state.settings.recording = None;
                self.request_paint();
            }
            HitId::SettingsTabGeneral => {
                if self.state.settings.recording.take().is_some() {
                    self.sync_global_hotkeys_now();
                }
                self.state.settings.tab = SettingsTab::General;
                self.request_paint();
            }
            HitId::SettingsHotkeyBtn(act) => self.begin_recording_hotkey(act),
            HitId::SettingsResetHotkeys => self.reset_all_hotkeys_default(),
            HitId::SettingsToggleAutostart => self.toggle_autostart(),
            HitId::SettingsToggleCloseToTray => self.toggle_close_to_tray(),
            HitId::SettingsHideToTray => self.hide_to_tray_now(),
            HitId::SettingsForceExit => {
                self.force_exit = true;
                unsafe {
                    let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
            HitId::SettingsThemeDark => self.set_theme_mode(ThemeMode::Dark),
            HitId::SettingsThemeLight => self.set_theme_mode(ThemeMode::Light),
            HitId::SettingsWheelZoom => self.set_wheel_mode(WheelMode::Zoom),
            HitId::SettingsWheelNav => self.set_wheel_mode(WheelMode::Navigate),
            HitId::SettingsBeautify(p) => self.set_beautify_preset_config(p),
            HitId::SettingsOpenDefaultApps => {
                let _ = assoc::register_current_exe();
                let opened = assoc::open_default_apps_settings(self.hwnd);
                self.state.settings.status_msg = Some((
                    if opened {
                        "已打开 Windows 默认应用设置页".to_string()
                    } else {
                        "已完成关联注册，请在系统默认应用中选择大锤看图".to_string()
                    },
                    false,
                ));
                self.request_paint();
            }
            HitId::None | HitId::ExifResizeGrip => {}
        }
    }

    fn execute_hotkey_action(&mut self, act: HotkeyAction) {
        match act {
            HotkeyAction::CaptureRegion => self.execute_command(CommandId::StartCapture),
            HotkeyAction::CaptureScroll => self.execute_command(CommandId::StartScrollCapture),
            HotkeyAction::ToggleArena => self.execute_command(CommandId::ToggleArena),
            HotkeyAction::RunOcr => self.execute_command(CommandId::RunOcr),
            HotkeyAction::ToggleBeautify => {
                if self.state.beautify.active {
                    let next = self.state.beautify.preset.cycle();
                    self.refresh_beautify_preview(next);
                } else {
                    self.execute_command(CommandId::ToggleBeautify);
                }
            }
            HotkeyAction::TogglePin => self.execute_command(CommandId::TogglePin),
            HotkeyAction::ToggleEyedropper => self.execute_command(CommandId::ToggleEyedropper),
            HotkeyAction::ToggleExif => self.execute_command(CommandId::ToggleExif),
            HotkeyAction::ToggleFavorite => self.execute_command(CommandId::ToggleFavorite),
            HotkeyAction::RotateCw => self.execute_command(CommandId::RotateCw),
            HotkeyAction::DeleteCurrent => self.execute_command(CommandId::DeleteCurrent),
            HotkeyAction::ToggleTheme => self.execute_command(CommandId::ToggleTheme),
        }
    }

    fn handle_key_down(&mut self, vk: u16) {
        let ctrl = key_down(VK_CONTROL.0 as i32);
        let alt = key_down(VK_MENU.0 as i32);
        let shift = key_down(VK_SHIFT.0 as i32);

        // 1. 设置面板优先拦截按键（支持按键直录、Esc 取消录制、Backspace 清除）
        if self.state.settings.open {
            if let Some(rec_act) = self.state.settings.recording {
                if vk == VK_ESCAPE.0 {
                    self.state.settings.recording = None;
                    self.state.settings.status_msg = None;
                    set_ll_hook_paused(false);
                    if rec_act.is_global() {
                        self.sync_global_hotkeys_now();
                    }
                    self.request_paint();
                    return;
                }
                if vk == VK_BACK.0 {
                    self.clear_hotkey_binding(rec_act);
                    return;
                }
                if KeyBinding::is_modifier_vk(vk) {
                    return;
                }
                if let Some(kb) = KeyBinding::from_recorded(ctrl, alt, shift, vk) {
                    self.apply_recorded_hotkey(rec_act, kb);
                } else {
                    self.state.settings.status_msg =
                        Some(("暂不支持该特殊键，请按字母 / 数字 / F1-F12 或组合键".to_string(), true));
                    self.request_paint();
                }
                return;
            }
            if vk == VK_ESCAPE.0 || (ctrl && vk == 0xBC) {
                self.close_settings_panel();
            }
            return;
        }

        if self.state.palette.open {
            if vk == VK_ESCAPE.0 || (ctrl && vk == b'K' as u16) {
                self.state.palette.open = false;
                self.request_paint();
                return;
            }
            let cmds = self.state.palette.filtered_commands();
            if vk == VK_DOWN.0 && !cmds.is_empty() {
                self.state.palette.selected = (self.state.palette.selected + 1) % cmds.len();
                self.request_paint();
                return;
            }
            if vk == VK_UP.0 && !cmds.is_empty() {
                self.state.palette.selected = if self.state.palette.selected == 0 {
                    cmds.len() - 1
                } else {
                    self.state.palette.selected - 1
                };
                self.request_paint();
                return;
            }
            if vk == VK_RETURN.0 {
                if let Some(c) = cmds.get(self.state.palette.selected) {
                    let id = c.id;
                    self.execute_command(id);
                }
                return;
            }
            if vk == VK_BACK.0 {
                self.state.palette.query.pop();
                self.state.palette.selected = 0;
                self.request_paint();
                return;
            }
            return;
        }

        if ctrl {
            match vk {
                0xBC => {
                    // Ctrl+, 随处开关极简设置面板
                    self.open_settings_panel(None);
                    return;
                }
                x if x == b'K' as u16 => {
                    self.state.context_menu.open = false;
                    self.state.palette.open = true;
                    self.state.palette.query.clear();
                    self.state.palette.selected = 0;
                    self.request_paint();
                    return;
                }
                x if x == b'Z' as u16 => {
                    self.execute_command(CommandId::Undo);
                    return;
                }
                x if x == b'C' as u16 => {
                    self.execute_command(CommandId::CopyImage);
                    return;
                }
                x if x == b'V' as u16 => {
                    self.execute_command(CommandId::PasteClipboard);
                    return;
                }
                x if x == b'S' as u16 => {
                    self.save_current_png();
                    return;
                }
                x if x == b'O' as u16 => {
                    if shift {
                        self.execute_command(CommandId::OpenFolder);
                    } else {
                        self.execute_command(CommandId::OpenFile);
                    }
                    return;
                }
                x if x == VK_DELETE.0 && shift => {
                    self.execute_command(CommandId::EmptyTrash);
                    return;
                }
                _ => {}
            }
        }

        if vk == VK_TAB.0 {
            let focusables = self.renderer.focusable_hits();
            if !focusables.is_empty() {
                self.state.touch_pointer();
                self.state.focused_button = Some(match self.state.focused_button {
                    None => 0,
                    Some(cur) if shift => {
                        if cur == 0 { focusables.len() - 1 } else { cur - 1 }
                    }
                    Some(cur) => (cur + 1) % focusables.len(),
                });
                self.request_paint();
            }
            return;
        }
        if vk == VK_RETURN.0 {
            if let Some(idx) = self.state.focused_button {
                let focusables = self.renderer.focusable_hits();
                if let Some(hb) = focusables.get(idx) {
                    self.activate_hit(hb.id);
                    return;
                }
            } else if self.state.beautify.active {
                self.copy_current_image();
                return;
            }
        }

        if vk == VK_ESCAPE.0 {
            if self.state.context_menu.open {
                self.state.context_menu.open = false;
            } else if self.state.focused_button.is_some() {
                self.state.focused_button = None;
            } else if self.state.ocr_overlay.is_some() {
                self.state.ocr_overlay = None;
            } else if self.state.beautify.active {
                self.state.beautify.active = false;
                self.state.beautify.virtual_path = None;
            } else if self.state.eyedropper.active {
                self.state.eyedropper.active = false;
            } else if self.state.arena_active {
                self.state.toggle_arena();
            } else if self.state.pin_mode {
                self.toggle_pin_mode();
            } else if !self.state.fit_mode {
                self.state.reset_view();
            } else {
                unsafe {
                    let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
            self.request_paint();
            return;
        }

        // 优先分发用户在设置中自定义的全部看图/工作流快捷键（支持任意组合键与单键）
        if let Some(custom_act) = self.state.config.hotkeys.match_viewer_action(ctrl, alt, shift, vk) {
            self.state.focused_button = None;
            self.execute_hotkey_action(custom_act);
            return;
        }

        self.state.focused_button = None;
        match vk {
            x if x == VK_RIGHT.0 || x == VK_NEXT.0 || x == b'D' as u16 => {
                if self.state.next_image() {
                    self.schedule_prefetch();
                    self.update_window_title();
                    self.request_paint();
                }
            }
            x if x == VK_LEFT.0 || x == VK_PRIOR.0 || x == b'A' as u16 => {
                if self.state.prev_image() {
                    self.schedule_prefetch();
                    self.update_window_title();
                    self.request_paint();
                }
            }
            x if x == VK_SPACE.0 || x == b'0' as u16 => {
                self.execute_command(CommandId::FitOrActual);
            }
            x if x == b'1' as u16 => {
                if self.state.arena_active {
                    if self.state.arena_keep_left() {
                        self.schedule_prefetch();
                        self.update_window_title();
                        self.request_paint();
                    }
                } else {
                    self.execute_command(CommandId::Zoom100);
                }
            }
            x if x == b'2' as u16 => {
                if self.state.arena_active {
                    if self.state.arena_keep_right() {
                        self.schedule_prefetch();
                        self.update_window_title();
                        self.request_paint();
                    }
                }
            }
            x if x == VK_DELETE.0 => {
                self.execute_command(CommandId::DeleteCurrent);
            }
            x if x == b'R' as u16 && shift => {
                self.execute_command(CommandId::RotateCcw);
            }
            x if x == b'W' as u16 => self.execute_command(CommandId::ToggleWheelMode),
            0xDB if self.state.pin_mode => {
                self.state.adjust_pin_opacity(-26);
                self.apply_pin_opacity();
                self.request_paint();
            }
            0xDD if self.state.pin_mode => {
                self.state.adjust_pin_opacity(26);
                self.apply_pin_opacity();
                self.request_paint();
            }
            _ => {}
        }
    }

    fn handle_char(&mut self, ch: char) {
        if !self.state.palette.open {
            return;
        }
        if !ch.is_control() {
            self.state.palette.query.push(ch);
            self.state.palette.selected = 0;
            self.request_paint();
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCCALCSIZE {
        if wparam.0 != 0 {
            let params = unsafe { &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS) };
            if unsafe { IsZoomed(hwnd).as_bool() } {
                let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if unsafe { GetMonitorInfoW(mon, &mut mi).as_bool() } {
                    params.rgrc[0] = mi.rcWork;
                }
            }
        }
        return LRESULT(0);
    }

    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowApp };
    if ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let app = unsafe { &mut *ptr };

    match msg {
        WM_ERASEBKGND => LRESULT(1),

        WM_GETMINMAXINFO => {
            let mmi = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
            let scale = window_dpi_scale(hwnd);
            mmi.ptMinTrackSize.x = (if app.state.pin_mode { 240.0 } else { 420.0 } * scale) as i32;
            mmi.ptMinTrackSize.y = (if app.state.pin_mode { 180.0 } else { 320.0 } * scale) as i32;
            LRESULT(0)
        }

        WM_NCHITTEST => {
            let sx = loword_i16(lparam.0);
            let sy = hiword_i16(lparam.0);
            let mut pt = POINT { x: sx, y: sy };
            unsafe { let _ = ScreenToClient(hwnd, &mut pt); }
            let scale = window_dpi_scale(hwnd);
            let x_dip = pt.x as f32 / scale;
            let y_dip = pt.y as f32 / scale;
            let mut rc = RECT::default();
            unsafe { let _ = GetClientRect(hwnd, &mut rc); }
            let w_dip = (rc.right - rc.left) as f32 / scale;
            let h_dip = (rc.bottom - rc.top) as f32 / scale;

            if !unsafe { IsZoomed(hwnd).as_bool() } {
                let b = 6.0;
                let left = x_dip < b;
                let right = x_dip >= w_dip - b;
                let top = y_dip < b;
                let bottom = y_dip >= h_dip - b;
                if top && left { return LRESULT(HTTOPLEFT as isize); }
                if top && right { return LRESULT(HTTOPRIGHT as isize); }
                if bottom && left { return LRESULT(HTBOTTOMLEFT as isize); }
                if bottom && right { return LRESULT(HTBOTTOMRIGHT as isize); }
                if left { return LRESULT(HTLEFT as isize); }
                if right { return LRESULT(HTRIGHT as isize); }
                if top { return LRESULT(HTTOP as isize); }
                if bottom { return LRESULT(HTBOTTOM as isize); }
            }

            if !app.state.pin_mode && y_dip < TITLEBAR_HEIGHT {
                let hit = app.renderer.hit_test(x_dip, y_dip);
                if hit == HitId::CaptionMaximize {
                    return LRESULT(HTMAXBUTTON as isize);
                }
                if hit == HitId::None {
                    return LRESULT(HTCAPTION as isize);
                }
            }
            LRESULT(HTCLIENT as isize)
        }

        WM_NCMOUSEMOVE => {
            if wparam.0 as u32 == HTMAXBUTTON {
                if app.renderer.hovered_hit != HitId::CaptionMaximize {
                    app.renderer.hovered_hit = HitId::CaptionMaximize;
                    app.request_paint();
                }
            } else if app.renderer.hovered_hit == HitId::CaptionMaximize {
                app.renderer.hovered_hit = HitId::None;
                app.request_paint();
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }

        WM_NCMOUSELEAVE => {
            if app.renderer.hovered_hit == HitId::CaptionMaximize {
                app.renderer.hovered_hit = HitId::None;
                app.request_paint();
            }
            LRESULT(0)
        }

        WM_NCLBUTTONDOWN => {
            if wparam.0 as u32 == HTMAXBUTTON {
                return LRESULT(0);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }

        WM_NCLBUTTONUP => {
            if wparam.0 as u32 == HTMAXBUTTON {
                app.activate_hit(HitId::CaptionMaximize);
                return LRESULT(0);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }

        WM_SETCURSOR => {
            if loword_i16(lparam.0) as u32 == HTCLIENT {
                let cursor_id = if app.resizing_exif || app.renderer.hovered_hit == HitId::ExifResizeGrip {
                    IDC_SIZEWE
                } else if app.state.eyedropper.active || app.state.ocr_overlay.is_some() {
                    if app.renderer.hovered_hit != HitId::None { IDC_HAND } else { IDC_CROSS }
                } else if app.dragging_pan || app.dragging_pin_window {
                    IDC_SIZEALL
                } else if app.renderer.hovered_hit != HitId::None {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                unsafe {
                    if let Ok(c) = LoadCursorW(None, cursor_id) {
                        SetCursor(Some(c));
                    }
                }
                return LRESULT(1);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }

        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe { let _ = BeginPaint(hwnd, &mut ps); }
            let zoomed = unsafe { IsZoomed(hwnd).as_bool() };
            app.renderer.render(&app.state, &app.engine, zoomed);
            unsafe { let _ = EndPaint(hwnd, &ps); }
            LRESULT(0)
        }

        WM_SIZE => {
            app.request_paint();
            LRESULT(0)
        }

        WM_DPICHANGED => {
            let suggested = unsafe { &*(lparam.0 as *const RECT) };
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    SWP_NOZORDER,
                );
            }
            app.request_paint();
            LRESULT(0)
        }

        WM_TIMER => {
            if wparam.0 == TIMER_ANIM_ID {
                if app.state.tick_animations(Instant::now()) {
                    app.request_paint();
                }
            }
            LRESULT(0)
        }

        WM_HOTKEY | WM_APP_HOTKEY_FALLBACK => {
            match wparam.0 as i32 {
                HOTKEY_CAPTURE_ID => app.execute_command(CommandId::StartCapture),
                HOTKEY_SCROLL_ID => app.execute_command(CommandId::StartScrollCapture),
                _ => {}
            }
            LRESULT(0)
        }

        WM_TRAY_ICON => {
            let ev = (lparam.0 as u32) & 0xFFFF;
            if ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK {
                app.restore_from_tray();
            } else if ev == WM_RBUTTONUP {
                app.tray.show_context_menu(
                    &app.state.config.hotkeys,
                    app.state.hotkey_states,
                    app.state.config.autostart,
                );
            }
            LRESULT(0)
        }

        WM_COMMAND => {
            match wparam.0 & 0xFFFF {
                TRAY_CMD_CAPTURE => app.execute_command(CommandId::StartCapture),
                TRAY_CMD_SCROLL_CAPTURE => app.execute_command(CommandId::StartScrollCapture),
                TRAY_CMD_SHOW_MAIN => app.restore_from_tray(),
                TRAY_CMD_OPEN_SETTINGS => {
                    app.restore_from_tray();
                    app.open_settings_panel(Some(SettingsTab::Hotkeys));
                }
                TRAY_CMD_TOGGLE_AUTOSTART => app.toggle_autostart(),
                TRAY_CMD_EXIT => {
                    app.force_exit = true;
                    unsafe {
                        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }

        WM_COPYDATA => {
            let cds = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
            if cds.dwData == COPYDATA_OPEN_PATH && !cds.lpData.is_null() && cds.cbData >= 2 {
                let len = (cds.cbData as usize) / 2;
                let slice = unsafe { std::slice::from_raw_parts(cds.lpData as *const u16, len) };
                let nul = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
                let path_s = String::from_utf16_lossy(&slice[..nul]);
                if !path_s.is_empty() {
                    app.open_path(Path::new(&path_s));
                }
                app.restore_from_tray();
            }
            LRESULT(1)
        }

        WM_APP_DECODE_READY => {
            app.request_paint();
            LRESULT(0)
        }

        WM_APP_SCAN_READY => {
            let res = app.pending_scan.lock().take();
            if let Some(sr) = res {
                app.state.merge_scanned_items(sr.paths, sr.elapsed_ms);
                app.schedule_prefetch();
                app.update_window_title();
                app.request_paint();
            }
            LRESULT(0)
        }

        WM_APP_OCR_READY => {
            app.state.ocr_running = false;
            if let Some(res) = app.pending_ocr.lock().take() {
                match res {
                    Ok(ocr_res) => {
                        if ocr_res.full_text.is_empty() {
                            app.state.show_toast("未在当前图像中识别到文字", false);
                        } else {
                            let ms = ocr_res.elapsed_ms;
                            let lines = ocr_res.lines.len();
                            app.state.ocr_overlay = Some(OcrOverlayState {
                                result: Arc::new(ocr_res),
                                drag_rect: None,
                                selected_text: String::new(),
                            });
                            app.state.show_toast(
                                &format!("离线 OCR 完成（{lines} 行 · {ms}ms）· 拖拽划字复制"),
                                false,
                            );
                        }
                    }
                    Err(e) => app.state.show_toast(&e, false),
                }
            }
            app.request_paint();
            LRESULT(0)
        }

        WM_APP_OPEN_IMAGE_BUF => {
            if wparam.0 != 0 {
                let buf = unsafe { *Box::from_raw(wparam.0 as *mut BgraBuffer) };
                let flags = lparam.0 as usize;
                app.open_memory_buffer(buf, "大锤截图.png");
                unsafe {
                    let _ = ShowWindow(hwnd, SW_SHOW);
                    let _ = SetForegroundWindow(hwnd);
                }
                if (flags & 1) != 0 {
                    app.start_offline_ocr();
                } else if (flags & 2) != 0 {
                    let preset = app.state.beautify.preset;
                    app.refresh_beautify_preview(preset);
                }
            }
            LRESULT(0)
        }

        WM_APP_CAPTURE_TOAST => {
            if wparam.0 != 0 {
                let msg = unsafe { *Box::from_raw(wparam.0 as *mut String) };
                app.state.show_toast(&msg, false);
                app.request_paint();
            }
            LRESULT(0)
        }

        WM_DROPFILES => {
            let hdrop = HDROP(wparam.0 as *mut _);
            let count = unsafe { DragQueryFileW(hdrop, 0xFFFF_FFFF, None) };
            let mut dropped = Vec::with_capacity(count as usize);
            for i in 0..count {
                let len = unsafe { DragQueryFileW(hdrop, i, None) } as usize;
                if len > 0 {
                    let mut buf = vec![0u16; len + 1];
                    unsafe { DragQueryFileW(hdrop, i, Some(&mut buf)); }
                    dropped.push(PathBuf::from(String::from_utf16_lossy(&buf[..len])));
                }
            }
            unsafe { DragFinish(hdrop); }
            app.open_dropped_paths(dropped);
            LRESULT(0)
        }

        WM_MOUSEMOVE => {
            if !app.tracking_mouse {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe { let _ = TrackMouseEvent(&mut tme); }
                app.tracking_mouse = true;
            }

            let scale = window_dpi_scale(hwnd);
            let x_dip = loword_i16(lparam.0) as f32 / scale;
            let y_dip = hiword_i16(lparam.0) as f32 / scale;
            app.state.touch_pointer();

            if app.resizing_exif {
                let new_w = app.renderer.width_dip - x_dip;
                app.state.set_exif_width(new_w);
                app.request_paint();
                return LRESULT(0);
            }

            if app.dragging_ocr_select {
                if let Some((ix, iy)) = app.stage_point_to_image_px(x_dip, y_dip) {
                    if let Some(ov) = &mut app.state.ocr_overlay {
                        if let Some((x0, y0, _, _)) = ov.drag_rect {
                            ov.drag_rect = Some((x0, y0, ix, iy));
                            ov.selected_text = ov.result.extract_text_in_rect(x0, y0, ix, iy);
                        }
                    }
                    app.request_paint();
                }
                return LRESULT(0);
            }

            if app.dragging_pin_window {
                let mut cur = POINT::default();
                unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut cur); }
                let dx = cur.x - app.drag_start_screen.x;
                let dy = cur.y - app.drag_start_screen.y;
                unsafe {
                    let _ = SetWindowPos(
                        hwnd,
                        Some(HWND_TOPMOST),
                        app.drag_orig_win_rect.left + dx,
                        app.drag_orig_win_rect.top + dy,
                        0,
                        0,
                        SWP_NOSIZE,
                    );
                }
                return LRESULT(0);
            }

            if app.dragging_pan {
                app.state.fit_mode = false;
                app.state.pan_x = app.drag_orig_pan_x + (x_dip - app.drag_start_x);
                app.state.pan_y = app.drag_orig_pan_y + (y_dip - app.drag_start_y);
                app.request_paint();
                return LRESULT(0);
            }

            if app.state.eyedropper.active {
                app.update_eyedropper_sample(x_dip, y_dip);
                app.request_paint();
                return LRESULT(0);
            }

            let hit = app.renderer.hit_test(x_dip, y_dip);
            app.state.hover_controls = hit != HitId::None;
            if hit != app.renderer.hovered_hit {
                app.renderer.hovered_hit = hit;
                app.request_paint();
            } else if app.state.capsule_alpha < 0.99 {
                app.request_paint();
            }
            LRESULT(0)
        }

        WM_MOUSELEAVE => {
            app.tracking_mouse = false;
            app.state.hover_controls = false;
            if app.renderer.hovered_hit != HitId::None {
                app.renderer.hovered_hit = HitId::None;
                app.request_paint();
            }
            LRESULT(0)
        }

        WM_LBUTTONDOWN => {
            let scale = window_dpi_scale(hwnd);
            let x_dip = loword_i16(lparam.0) as f32 / scale;
            let y_dip = hiword_i16(lparam.0) as f32 / scale;
            app.state.touch_pointer();
            app.state.focused_button = None;

            let hit = app.renderer.hit_test(x_dip, y_dip);

            if app.state.settings.open {
                if hit != HitId::None {
                    app.activate_hit(hit);
                }
                return LRESULT(0);
            }

            if app.state.palette.open {
                if matches!(hit, HitId::PaletteRow(_)) {
                    app.activate_hit(hit);
                } else {
                    app.state.palette.open = false;
                    app.request_paint();
                }
                return LRESULT(0);
            }

            if app.state.context_menu.open {
                if matches!(hit, HitId::ContextMenuRow(_)) {
                    app.activate_hit(hit);
                } else {
                    app.state.context_menu.open = false;
                    app.request_paint();
                }
                return LRESULT(0);
            }

            if app.state.eyedropper.active {
                app.update_eyedropper_sample(x_dip, y_dip);
                if let Some((r, g, b)) = app.state.eyedropper.sampled_rgb {
                    let hex = format!("#{r:02X}{g:02X}{b:02X}");
                    copy_text_to_clipboard(&hex);
                    app.state.eyedropper.active = false;
                    app.state.show_toast(&format!("已复制色号 {hex}"), false);
                } else {
                    app.state.eyedropper.active = false;
                }
                app.request_paint();
                return LRESULT(0);
            }

            if hit == HitId::ExifResizeGrip {
                app.resizing_exif = true;
                unsafe { SetCapture(hwnd); }
                return LRESULT(0);
            }

            if hit != HitId::None {
                app.activate_hit(hit);
                return LRESULT(0);
            }

            // OCR 叠层拖拽划字选框
            if app.state.ocr_overlay.is_some()
                && rect_contains(app.renderer.stage_rects.stage, x_dip, y_dip)
            {
                if let Some((ix, iy)) = app.stage_point_to_image_px(x_dip, y_dip) {
                    app.dragging_ocr_select = true;
                    if let Some(ov) = &mut app.state.ocr_overlay {
                        ov.drag_rect = Some((ix, iy, ix, iy));
                        ov.selected_text.clear();
                    }
                    unsafe { SetCapture(hwnd); }
                    app.request_paint();
                    return LRESULT(0);
                }
            }

            // Ctrl + 左键拖拽：原生 OLE DoDragDrop 拖出即发图（直接拖进微信/飞书/PPT/网页上传框）
            if key_down(VK_CONTROL.0 as i32)
                && !app.state.items.is_empty()
                && rect_contains(app.renderer.stage_rects.stage, x_dip, y_dip)
            {
                if let Some(buf) = app.current_active_bgra() {
                    if let Some(tmp_path) = save_temp_png(&buf, "drag") {
                        let _ = start_ole_file_drag(hwnd, &tmp_path);
                    }
                }
                return LRESULT(0);
            }

            if app.state.pin_mode && !key_down(VK_SHIFT.0 as i32) {
                app.dragging_pin_window = true;
                unsafe {
                    let _ = GetWindowRect(hwnd, &mut app.drag_orig_win_rect);
                    let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut app.drag_start_screen);
                    SetCapture(hwnd);
                }
                return LRESULT(0);
            }

            if !app.state.items.is_empty() && rect_contains(app.renderer.stage_rects.stage, x_dip, y_dip) {
                if app.state.fit_mode {
                    if let Some((pane, img, rot)) = app.active_image_for_point(x_dip, y_dip) {
                        let (_, ez) = Renderer::compute_image_layout(
                            pane,
                            img.width,
                            img.height,
                            rot,
                            true,
                            1.0,
                            0.0,
                            0.0,
                            if app.state.pin_mode { 0.0 } else { 20.0 },
                        );
                        app.state.zoom = ez;
                    }
                }
                app.dragging_pan = true;
                app.drag_start_x = x_dip;
                app.drag_start_y = y_dip;
                app.drag_orig_pan_x = app.state.pan_x;
                app.drag_orig_pan_y = app.state.pan_y;
                unsafe { SetCapture(hwnd); }
            }
            LRESULT(0)
        }

        WM_LBUTTONUP => {
            if app.dragging_ocr_select {
                app.dragging_ocr_select = false;
                unsafe { let _ = ReleaseCapture(); }
                if let Some(ov) = &app.state.ocr_overlay {
                    if !ov.selected_text.is_empty() {
                        let txt = ov.selected_text.clone();
                        let cnt = txt.chars().filter(|c| !c.is_whitespace()).count();
                        if copy_text_to_clipboard(&txt) {
                            app.state.show_toast(&format!("已复制划选文字 ({cnt} 字)"), false);
                        }
                    }
                }
                app.request_paint();
                return LRESULT(0);
            }
            if app.dragging_pan || app.dragging_pin_window || app.resizing_exif {
                app.dragging_pan = false;
                app.dragging_pin_window = false;
                app.resizing_exif = false;
                unsafe { let _ = ReleaseCapture(); }
            }
            LRESULT(0)
        }

        WM_LBUTTONDBLCLK => {
            let scale = window_dpi_scale(hwnd);
            let x_dip = loword_i16(lparam.0) as f32 / scale;
            let y_dip = hiword_i16(lparam.0) as f32 / scale;
            if rect_contains(app.renderer.stage_rects.stage, x_dip, y_dip)
                && app.renderer.hit_test(x_dip, y_dip) == HitId::None
                && !app.state.items.is_empty()
                && app.state.ocr_overlay.is_none()
            {
                app.toggle_fit_or_actual();
            }
            LRESULT(0)
        }

        WM_RBUTTONUP => {
            let scale = window_dpi_scale(hwnd);
            let x_dip = loword_i16(lparam.0) as f32 / scale;
            let y_dip = hiword_i16(lparam.0) as f32 / scale;
            if app.state.eyedropper.active {
                app.state.eyedropper.active = false;
                app.request_paint();
                return LRESULT(0);
            }
            app.state.palette.open = false;
            app.state.context_menu.open = true;
            app.state.context_menu.x = x_dip;
            app.state.context_menu.y = y_dip;
            app.request_paint();
            LRESULT(0)
        }

        WM_MOUSEWHEEL => {
            let delta = hiword_i16(wparam.0 as isize);
            let mut pt = POINT {
                x: loword_i16(lparam.0),
                y: hiword_i16(lparam.0),
            };
            unsafe { let _ = ScreenToClient(hwnd, &mut pt); }
            let scale = window_dpi_scale(hwnd);
            let x_dip = pt.x as f32 / scale;
            let y_dip = pt.y as f32 / scale;
            app.state.touch_pointer();

            if app.state.settings.open {
                let (_, _, max_scroll) = Renderer::settings_panel_geometry(
                    app.renderer.width_dip,
                    app.renderer.height_dip,
                );
                app.state.scroll_settings(-(delta as f32 / 120.0) * 40.0, max_scroll);
                app.request_paint();
                return LRESULT(0);
            }

            if app.state.exif_open && x_dip > app.renderer.stage_rects.stage.right {
                app.state.exif_scroll = (app.state.exif_scroll - (delta as f32 / 120.0) * 36.0).clamp(0.0, 260.0);
                app.request_paint();
                return LRESULT(0);
            }

            if app.state.pin_mode && key_down(VK_CONTROL.0 as i32) {
                app.state.adjust_pin_opacity(if delta > 0 { 18 } else { -18 });
                app.apply_pin_opacity();
                app.request_paint();
                return LRESULT(0);
            }

            if key_down(VK_SHIFT.0 as i32) || app.state.wheel_mode == WheelMode::Navigate {
                let changed = if delta > 0 {
                    app.state.prev_image()
                } else {
                    app.state.next_image()
                };
                if changed {
                    app.schedule_prefetch();
                    app.update_window_title();
                    app.request_paint();
                }
            } else {
                let notches = delta as f32 / 120.0;
                let factor = 1.15_f32.powf(notches);
                app.zoom_at_cursor(x_dip, y_dip, factor);
            }
            LRESULT(0)
        }

        WM_MOUSEHWHEEL => {
            let delta = hiword_i16(wparam.0 as isize);
            let changed = if delta > 0 {
                app.state.next_image()
            } else {
                app.state.prev_image()
            };
            if changed {
                app.schedule_prefetch();
                app.update_window_title();
                app.request_paint();
            }
            LRESULT(0)
        }

        WM_XBUTTONDOWN => {
            let btn = ((wparam.0 as u32) >> 16) as u16;
            let changed = if btn == WM_USER_XBUTTON1 {
                app.state.prev_image()
            } else {
                app.state.next_image()
            };
            if changed {
                app.schedule_prefetch();
                app.update_window_title();
                app.request_paint();
            }
            LRESULT(1)
        }

        WM_KEYDOWN => {
            app.handle_key_down(wparam.0 as u16);
            LRESULT(0)
        }

        WM_SYSKEYDOWN => {
            // 捕获 Alt+字母/数字 等组合键用于设置面板直录与自定义 Alt 看图快捷键，抑制系统菜单蜂鸣
            let vk = wparam.0 as u16;
            if app.state.settings.open && app.state.settings.recording.is_some() {
                app.handle_key_down(vk);
                return LRESULT(0);
            }
            if vk != 0x73 {
                // 保留 Alt+F4 正常关闭窗口
                let ctrl = key_down(VK_CONTROL.0 as i32);
                let shift = key_down(VK_SHIFT.0 as i32);
                if app
                    .state
                    .config
                    .hotkeys
                    .match_viewer_action(ctrl, true, shift, vk)
                    .is_some()
                {
                    app.handle_key_down(vk);
                    return LRESULT(0);
                }
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }

        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                app.handle_char(ch);
            }
            LRESULT(0)
        }

        WM_CLOSE => {
            if !app.force_exit && !app.isolated && app.state.config.close_to_tray {
                app.hide_to_tray_now();
                return LRESULT(0);
            }
            if !app.no_commit_trash && !app.state.pending_trash.is_empty() {
                let to_delete = app.state.take_pending_trash();
                let _ = move_paths_to_recycle_bin(&to_delete);
            }
            unregister_global_hotkeys(hwnd);
            app.tray.remove();
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_ANIM_ID);
                let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd);
            }
            LRESULT(0)
        }

        WM_DESTROY => {
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
                PostQuitMessage(0);
            }
            LRESULT(0)
        }

        _ => {
            // Windows Explorer 重启后自动重新挂回托盘图标，绝不消失
            if msg != 0 && msg == app.taskbar_created_msg && !app.isolated {
                app.state.tray_installed = app.tray.reinstall_after_explorer_restart(&app.state.config.hotkeys);
                return LRESULT(0);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

fn main() {
    let opts = parse_cli();

    if opts.register_only {
        match assoc::register_current_exe() {
            Ok(()) => std::process::exit(0),
            Err(_) => std::process::exit(1),
        }
    }
    if opts.unregister_only {
        assoc::unregister_current_user();
        std::process::exit(0);
    }

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    // 单实例控制（独立 QA/Demo 进程通过 --isolated 绕过，避免干扰日常常驻实例）
    let _single_guard = if !opts.isolated {
        match SingleInstanceGuard::try_acquire(opts.target.as_deref(), MAIN_WND_CLASS) {
            Some(g) => Some(g),
            None => std::process::exit(0),
        }
    } else {
        None
    };

    // 真实 Release 性能微基准（冻结截屏 / 离线 WinRT OCR / <1MB 压缩 / 套壳）
    if let Some(bench_out) = opts.bench_out.as_deref() {
        let mut lines = Vec::new();
        if let Some(cap) = capture::capture_virtual_desktop() {
            lines.push(format!(
                "desktop_capture_ms={};desktop_res={}x{}",
                cap.elapsed_ms, cap.image.width, cap.image.height
            ));
        }
        if let Some(p) = opts.target.as_deref() {
            let t_dec = Instant::now();
            if let CacheEntry::Ready(img) = engine::decode_image_file(p) {
                let dec_ms = t_dec.elapsed().as_millis();
                let buf = BgraBuffer {
                    width: img.width,
                    height: img.height,
                    data: (*img.bgra_straight).clone(),
                };
                let t_ocr = Instant::now();
                let ocr_info = match recognize_bgra_offline(&buf) {
                    Ok(r) => format!(
                        "ok;ocr_ms={};ocr_lines={};ocr_chars={}",
                        t_ocr.elapsed().as_millis(),
                        r.lines.len(),
                        r.full_text.chars().count()
                    ),
                    Err(e) => format!("err={e}"),
                };
                let raw_png_len = buf.encode_clean_png().map(|b| b.len()).unwrap_or(0);
                let t_cmp = Instant::now();
                let cmp_info = match compress_under_target_bytes(&buf, 980 * 1024) {
                    Ok(c) => format!(
                        "cmp_ms={};cmp_raw_bytes={};cmp_out_bytes={};cmp_q={};cmp_res={}x{}",
                        t_cmp.elapsed().as_millis(),
                        raw_png_len,
                        c.jpeg_bytes.len(),
                        c.quality,
                        c.width,
                        c.height
                    ),
                    Err(e) => format!("cmp_err={e}"),
                };
                lines.push(format!("decode_ms={dec_ms};{ocr_info};{cmp_info}"));
            }
        }
        let _ = std::fs::write(bench_out, lines.join("\n"));
        return;
    }

    // 独立演示截屏覆层（真机自查 v1-01-screenshot-overlay-annotate.png）
    if opts.demo_capture {
        let backdrop = opts.target.as_deref().and_then(|p| {
            if let CacheEntry::Ready(img) = engine::decode_image_file(p) {
                Some(BgraBuffer {
                    width: img.width,
                    height: img.height,
                    data: (*img.bgra_straight).clone(),
                })
            } else {
                None
            }
        });
        let demo = CaptureDemoPreset {
            custom_backdrop: backdrop,
            sel: (170, 108, 1110, 668),
            preset_shapes: vec![
                AnnotShape::Rect {
                    x0: 64.0, y0: 56.0, x1: 356.0, y1: 204.0,
                    color: 0xEF4444, stroke: 3.6,
                },
                AnnotShape::Arrow {
                    x0: 520.0, y0: 270.0, x1: 364.0, y1: 186.0,
                    color: 0x3AA2FF, stroke: 3.8,
                },
                AnnotShape::Highlighter {
                    points: vec![(86.0, 250.0), (340.0, 250.0)],
                    color: 0xF59E0B, width: 18.0,
                },
                AnnotShape::StepNumber { x: 64.0, y: 56.0, num: 1, color: 0xEF4444 },
                AnnotShape::StepNumber { x: 528.0, y: 276.0, num: 2, color: 0x3AA2FF },
                AnnotShape::Redact {
                    x0: 576.0, y0: 348.0, x1: 888.0, y1: 452.0,
                    kind: RedactKind::Mosaic,
                },
            ],
            active_tool: AnnotTool::Rect,
            cursor_pos: (880, 152),
            win_size: Some((opts.width.unwrap_or(1280), opts.height.unwrap_or(800))),
            force_show_loupe: true,
        };
        if launch_capture_overlay(HWND::default(), ThemeMode::Dark, BeautifyPreset::IceBlue, false, Some(demo)).is_some() {
            let mut msg = MSG::default();
            unsafe {
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        return;
    }

    // 真实可滚动窗口端到端实测入口（真实 BitBlt + WDA_EXCLUDEFROMCAPTURE + 原子 SendInput 自动滚动 + 实时预览）
    if let Some((rx, ry, rw, rh)) = opts.live_scroll_rect {
        let theme = opts.theme.unwrap_or(ThemeMode::Dark);
        if launch_scroll_capture_live_rect(rx, ry, rw, rh, theme, opts.scroll_save_out.clone()).is_some() {
            let mut msg = MSG::default();
            unsafe {
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        return;
    }

    // 独立演示 QQ/PixPin 级双窗口滚动长截图（真实多帧拼接 + 蓝框选区 + 右侧实时生长长图预览窗）
    if opts.demo_scroll_preview {
        if let Some(p) = opts.target.as_deref() {
            if let CacheEntry::Ready(img) = engine::decode_image_file(p) {
                let full = BgraBuffer {
                    width: img.width,
                    height: img.height,
                    data: (*img.bgra_straight).clone(),
                };
                // 将传入长图按 5 帧真实滚动步进（带顶部 52px 吸顶导航栏模拟）喂给 ScrollStitcher 实时拼接
                let view_h = 620u32.min(full.height);
                let header_h = 52u32.min(view_h / 6);
                let body_h = view_h - header_h;
                let max_scroll = full.height.saturating_sub(view_h);
                let row_bytes = (full.width as usize) * 4;
                let slice_frame = |scroll_y: u32| -> BgraBuffer {
                    let mut data = Vec::with_capacity((view_h as usize) * row_bytes);
                    // 顶部吸顶栏（每帧保持固定，验证防重影拼接！）
                    data.extend_from_slice(&full.data[0..(header_h as usize) * row_bytes]);
                    // 滚动主内容视口
                    let start_row = (header_h + scroll_y).min(full.height.saturating_sub(body_h));
                    let s0 = (start_row as usize) * row_bytes;
                    let s1 = ((start_row + body_h) as usize) * row_bytes;
                    data.extend_from_slice(&full.data[s0..s1]);
                    BgraBuffer { width: full.width, height: view_h, data }
                };

                let mut stitcher = ScrollStitcher::new(&slice_frame(0));
                let step_px = ((body_h as f64) * 0.42).max(120.0);
                let num_steps = ((max_scroll as f64) / step_px).ceil().max(1.0) as u32;
                for step in 1..=num_steps {
                    let sy = ((max_scroll as f64 * step as f64) / (num_steps as f64)).round() as u32;
                    let _ = stitcher.append_frame(&slice_frame(sy));
                }

                let cap_x = 140;
                let cap_y = 92;
                let cap_w = opts.width.unwrap_or(820);
                let cap_h = opts.height.unwrap_or(620);
                let theme = opts.theme.unwrap_or(ThemeMode::Dark);
                if launch_scroll_capture_demo(cap_x, cap_y, cap_w, cap_h, theme, stitcher).is_some() {
                    let mut msg = MSG::default();
                    unsafe {
                        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                            let _ = TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                    }
                }
            }
        }
        return;
    }

    // 独立演示多贴图无框置顶窗（真机自查 v1-02-pin-stickies.png）
    if opts.demo_sticky {
        if let Some(p) = opts.target.as_deref() {
            if let CacheEntry::Ready(img) = engine::decode_image_file(p) {
                let buf = if img.width <= 640 && img.height <= 420 {
                    BgraBuffer {
                        width: img.width,
                        height: img.height,
                        data: (*img.bgra_straight).clone(),
                    }
                } else {
                    let scale = (640.0 / img.width as f32).min(420.0 / img.height as f32);
                    let nw = ((img.width as f32 * scale).round() as u32).max(1);
                    let nh = ((img.height as f32 * scale).round() as u32).max(1);
                    let resized = image::imageops::resize(
                        &BgraBuffer {
                            width: img.width,
                            height: img.height,
                            data: (*img.bgra_straight).clone(),
                        }
                        .to_rgba_image(),
                        nw,
                        nh,
                        image::imageops::FilterType::Lanczos3,
                    );
                    BgraBuffer::from_rgba_image(&resized)
                };
                if spawn_sticky_window(HWND::default(), buf, 180, 140, ThemeMode::Dark, BeautifyPreset::IceBlue).is_some() {
                    let mut msg = MSG::default();
                    unsafe {
                        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                            let _ = TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                    }
                }
            }
        }
        return;
    }

    let hinst = unsafe { GetModuleHandleW(None).expect("GetModuleHandleW failed") };
    let cls_name = wide_z(MAIN_WND_CLASS);
    let wc = WNDCLASSW {
        style: windows::Win32::UI::WindowsAndMessaging::CS_DBLCLKS
            | windows::Win32::UI::WindowsAndMessaging::CS_HREDRAW
            | windows::Win32::UI::WindowsAndMessaging::CS_VREDRAW,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinst.into(),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: PCWSTR(cls_name.as_ptr()),
        ..Default::default()
    };
    unsafe { RegisterClassW(&wc); }

    let init_w = opts.width.unwrap_or(1280);
    let init_h = opts.height.unwrap_or(820);
    let win_title = wide_z("大锤看图");
    let vis_flag = if opts.tray_mode { Default::default() } else { WS_VISIBLE };
    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            PCWSTR(cls_name.as_ptr()),
            PCWSTR(win_title.as_ptr()),
            WS_OVERLAPPED
                | WS_CAPTION
                | WS_SYSMENU
                | WS_THICKFRAME
                | WS_MINIMIZEBOX
                | WS_MAXIMIZEBOX
                | WS_CLIPCHILDREN
                | WS_CLIPSIBLINGS
                | vis_flag,
            120,
            72,
            init_w,
            init_h,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .expect("CreateWindowExW failed")
    };

    let mut state = AppState::new();
    let init_theme = opts.theme.unwrap_or(state.theme);
    state.theme = init_theme;

    apply_dwm_attributes(hwnd, init_theme.is_dark());
    apply_embedded_window_icon(hwnd);
    unsafe { DragAcceptFiles(hwnd, true); }

    let engine = ImageEngine::new(256 * 1024 * 1024, 16);
    let hwnd_raw = hwnd.0 as usize;
    engine.set_notify_callback(move || unsafe {
        let _ = PostMessageW(
            Some(HWND(hwnd_raw as *mut _)),
            WM_APP_DECODE_READY,
            WPARAM(0),
            LPARAM(0),
        );
    });

    let renderer = Renderer::try_new(hwnd).expect("Direct2D/DirectWrite init failed");
    let taskbar_created_msg = register_taskbar_created_message();
    let mut tray_ctrl = TrayController::new(hwnd);
    if !opts.isolated {
        state.tray_installed = tray_ctrl.install(&state.config.hotkeys);
        let reg_st = register_global_hotkeys(hwnd, &state.config.hotkeys);
        state.hotkey_states = reg_st;
        write_hotkey_status_probe(&state.config.hotkeys, reg_st);
        if !reg_st.region.is_active() && !opts.tray_mode {
            let hk = state.config.hotkeys.capture_region.format_label();
            state.show_toast(
                &format!("{hk} 暂时未能注册，点右上角设置可一键改键"),
                false,
            );
        }
    } else if opts.open_settings {
        // 独立截图自查模式下模拟真实常驻状态以完整展示状态微标与托盘卡片排版
        state.tray_installed = true;
        state.hotkey_states = GlobalHotkeyStates {
            region: tray::GlobalHotkeyStatus::HookFallback,
            scroll: tray::GlobalHotkeyStatus::Registered,
        };
    }

    let mut app = Box::new(WindowApp {
        hwnd,
        state,
        engine,
        renderer,
        tray: tray_ctrl,
        isolated: opts.isolated,
        tray_balloon_shown: false,
        taskbar_created_msg,
        force_exit: false,
        pending_scan: Arc::new(Mutex::new(None)),
        pending_ocr: Arc::new(Mutex::new(None)),
        dragging_pan: false,
        dragging_pin_window: false,
        dragging_ocr_select: false,
        resizing_exif: false,
        drag_start_x: 0.0,
        drag_start_y: 0.0,
        drag_orig_pan_x: 0.0,
        drag_orig_pan_y: 0.0,
        drag_orig_win_rect: RECT::default(),
        drag_start_screen: POINT::default(),
        tracking_mouse: false,
        saved_normal_rect: None,
        no_commit_trash: opts.no_commit_trash,
        memory_seq: 0,
    });

    if let Some(target) = opts.target.as_deref() {
        app.open_path(target);
        if (opts.enter_arena || opts.demo_collage) && target.is_file() {
            if let Some(parent) = target.parent() {
                let all = scan_directory_sync(parent);
                app.state.set_items(all, Some(target));
                app.schedule_prefetch();
            }
        }
    }

    if opts.open_exif {
        app.state.exif_open = true;
    }
    if opts.open_settings {
        app.state.settings.open = true;
        app.state.settings.tab = if opts.settings_general_tab {
            SettingsTab::General
        } else {
            SettingsTab::Hotkeys
        };
    }
    if opts.open_palette {
        app.state.palette.open = true;
        if let Some(q) = opts.palette_query {
            app.state.palette.query = q;
            app.state.palette.selected = 0;
        }
    }
    if opts.enter_arena {
        app.state.toggle_arena();
        app.schedule_prefetch();
    }
    if let Some(z) = opts.zoom_override {
        app.state.fit_mode = false;
        app.state.zoom = z;
    }
    if opts.hide_capsule {
        app.state.force_hide_capsule = true;
        app.state.capsule_alpha = 0.0;
    }
    if opts.trigger_delete {
        app.state.remove_current_optimistic();
        app.schedule_prefetch();
    }

    let app_ptr = Box::into_raw(app);
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, app_ptr as isize);
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
        );
        let _ = SetTimer(Some(hwnd), TIMER_ANIM_ID, 33, None);
        if !opts.tray_mode {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
    }

    unsafe {
        let app_ref = &mut *app_ptr;
        // 若需要等首图解码完成再触发 Demo 模式
        if opts.demo_beautify || opts.demo_ocr || opts.demo_collage || opts.enter_eyedropper {
            if let Some(p) = app_ref.state.current_path().cloned() {
                for _ in 0..50 {
                    if app_ref.engine.get_cached(&p).is_some() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            }
        }
        if opts.enter_pin {
            app_ref.toggle_pin_mode();
        }
        if opts.demo_beautify {
            app_ref.refresh_beautify_preview(BeautifyPreset::IceBlue);
        }
        if opts.demo_ocr {
            if let Some(buf) = app_ref.current_active_bgra() {
                if let Ok(res) = recognize_bgra_offline(&buf) {
                    let sel_rect = res.lines.first().and_then(|l| {
                        let first = l.words.first()?;
                        let last = l.words.last()?;
                        Some((first.x - 4.0, first.y - 4.0, last.x + last.w + 4.0, last.y + last.h + 4.0))
                    });
                    let sel_txt = sel_rect
                        .map(|(x0, y0, x1, y1)| res.extract_text_in_rect(x0, y0, x1, y1))
                        .unwrap_or_default();
                    app_ref.state.ocr_overlay = Some(OcrOverlayState {
                        result: Arc::new(res),
                        drag_rect: sel_rect,
                        selected_text: sel_txt,
                    });
                }
            }
        }
        if opts.demo_collage {
            app_ref.build_collage_and_show(opts.export_pdf_out.as_deref());
        }
        if opts.enter_eyedropper {
            app_ref.renderer.render(&app_ref.state, &app_ref.engine, false);
            app_ref.state.eyedropper.active = true;
            let st = app_ref.renderer.stage_rects.stage;
            let cx = st.left + (st.right - st.left) * 0.50;
            let cy = st.top + (st.bottom - st.top) * 0.352;
            app_ref.update_eyedropper_sample(cx, cy);
        }
        app_ref.request_paint();
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
