//! 《大锤看图》v1.0.0 纯原生 Windows 双击安装器（零 UAC / 零外部打包器依赖）
//!
//! 视觉严格遵循 XinHammer Windows Design System v6.1：
//! - 40px 一体无边框 Win11 标题栏 + 右上原生最小化/关闭键（关闭悬停 #C42B1C）
//! - 柔和深炭色（#111111）主画布 + 600 字重中文标题 + 单一主强调色 #1F7AE0 配纯白字
//! - 支持双击图形安装、`/S` 静默安装、`/UNINSTALL` 零残留卸载（复用 Windows「已安装的应用」）
#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn)]

#[allow(dead_code)]
mod assoc;
#[allow(dead_code)]
mod theme;
#[allow(dead_code)]
mod win_ops;

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use theme::{
    CAPTION_BTN_WIDTH, FONT_MIN_DIP, RADIUS_BUTTON, RADIUS_KEYCAP, TITLEBAR_HEIGHT, ThemeMode,
    palette, rgba,
};
use win_ops::{apply_dwm_attributes, apply_embedded_window_icon};

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES, D2D1_CAP_STYLE_ROUND,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LINE_JOIN_ROUND,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory,
    ID2D1HwndRenderTarget, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory,
    IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IPersistFile,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellExecuteW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    FindWindowW, GWLP_USERDATA, GetClientRect, GetMessageW, GetSystemMetrics, GetWindowLongPtrW,
    GetWindowRect, GetWindowThreadProcessId, HTCAPTION, HTCLIENT, IDC_ARROW, IDC_HAND, LoadCursorW,
    MSG, PostMessageW, PostQuitMessage, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SW_MINIMIZE,
    SW_SHOW, SW_SHOWNORMAL, SWP_FRAMECHANGED, SWP_NOZORDER, SetCursor, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, TranslateMessage, WM_APP, WM_CLOSE, WM_DESTROY, WM_DPICHANGED,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_NCCALCSIZE, WM_NCHITTEST, WM_PAINT,
    WM_SETCURSOR, WM_SIZE, WNDCLASSW, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_MINIMIZEBOX,
    WS_OVERLAPPED, WS_SYSMENU, WS_VISIBLE,
};
use windows::core::{Interface, PCWSTR};
use windows_numerics::Vector2;

static APP_EXE_BYTES: &[u8] = include_bytes!("../dist/dachui-photo-viewer.exe");
static APP_ICO_BYTES: &[u8] = include_bytes!("../assets/app-icon.ico");
static APP_PNG_BYTES: &[u8] = include_bytes!("../assets/app-icon-1024.png");

const SETUP_WND_CLASS: &str = "DachuiPhotoSetupWindowClass";
const MAIN_WND_CLASS: &str = "DachuiPhotoViewerMainClass";
const WIN_W_DIP: i32 = 540;
const WIN_H_DIP: i32 = 384;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const WM_APP_INSTALL_STATUS: u32 = WM_APP + 1;

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn wide_slice(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

fn d2d_rect(l: f32, t: f32, r: f32, b: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: l, top: t, right: r, bottom: b }
}

fn rrect(r: D2D_RECT_F, rad: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad }
}

fn rect_contains(r: D2D_RECT_F, x: f32, y: f32) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

fn loword_i16(v: isize) -> i32 {
    (v as u32 & 0xFFFF) as i16 as i32
}

fn hiword_i16(v: isize) -> i32 {
    ((v as u32 >> 16) & 0xFFFF) as i16 as i32
}

fn install_dir_path() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("Programs").join(assoc::APP_REG_NAME)
}

fn start_menu_shortcut_path() -> Option<PathBuf> {
    let appdata = std::env::var("APPDATA").ok()?;
    Some(
        PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("大锤看图.lnk"),
    )
}

fn desktop_shortcut_path() -> Option<PathBuf> {
    let profile = std::env::var("USERPROFILE").ok()?;
    Some(PathBuf::from(profile).join("Desktop").join("大锤看图.lnk"))
}

/// 温和关闭正在运行的大锤看图主进程，避免覆盖安装或卸载时文件被锁
fn stop_running_viewer() {
    let cls = wide_z(MAIN_WND_CLASS);
    for _ in 0..4 {
        let hwnd = unsafe { FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) };
        let Ok(h) = hwnd else { break };
        if h.0.is_null() {
            break;
        }
        let mut pid: u32 = 0;
        unsafe {
            let _ = GetWindowThreadProcessId(h, Some(&mut pid));
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        if pid != 0 {
            if let Ok(proc_h) = unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) } {
                let waited = unsafe { WaitForSingleObject(proc_h, 600) };
                if waited.0 != 0 {
                    unsafe {
                        let _ = TerminateProcess(proc_h, 0);
                        let _ = WaitForSingleObject(proc_h, 500);
                    }
                }
                unsafe {
                    let _ = CloseHandle(proc_h);
                }
            }
        } else {
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
}

/// 使用 Windows 原生 COM IShellLinkW + IPersistFile 创建 Unicode 快捷方式（支持任意系统区域中文名）
fn create_shortcut(
    lnk_path: &Path,
    target_exe: &Path,
    work_dir: &Path,
    icon_file: &Path,
    desc: &str,
) -> Result<(), String> {
    if let Some(parent) = lnk_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let res = (|| -> Result<(), String> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("CoCreateInstance ShellLink: {e}"))?;
            let t_w = wide_z(&target_exe.to_string_lossy());
            let d_w = wide_z(&work_dir.to_string_lossy());
            let i_w = wide_z(&icon_file.to_string_lossy());
            let desc_w = wide_z(desc);
            link.SetPath(PCWSTR(t_w.as_ptr()))
                .map_err(|e| format!("SetPath: {e}"))?;
            link.SetWorkingDirectory(PCWSTR(d_w.as_ptr()))
                .map_err(|e| format!("SetWorkingDirectory: {e}"))?;
            link.SetIconLocation(PCWSTR(i_w.as_ptr()), 0)
                .map_err(|e| format!("SetIconLocation: {e}"))?;
            link.SetDescription(PCWSTR(desc_w.as_ptr()))
                .map_err(|e| format!("SetDescription: {e}"))?;
            let persist: IPersistFile = link
                .cast()
                .map_err(|e| format!("cast IPersistFile: {e}"))?;
            let out_w = wide_z(&lnk_path.to_string_lossy());
            persist
                .Save(PCWSTR(out_w.as_ptr()), true)
                .map_err(|e| format!("IPersistFile::Save: {e}"))?;
            Ok(())
        })();
        CoUninitialize();
        res
    }
}

fn set_autostart_for_exe(exe_path: &Path, enabled: bool) -> Result<(), String> {
    let sub_w = wide_z(assoc::RUN_REL_PATH);
    let val_w = wide_z(assoc::APP_REG_NAME);
    if enabled {
        let cmd = format!("\"{}\" --tray", exe_path.to_string_lossy());
        let data_w = wide_z(&cmd);
        let mut hkey = HKEY::default();
        let st = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(sub_w.as_ptr()),
                Some(0),
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut hkey,
                None,
            )
        };
        if st.is_err() {
            return Err(format!("写入开机自启注册表失败: {st:?}"));
        }
        let bytes = unsafe {
            std::slice::from_raw_parts(data_w.as_ptr() as *const u8, data_w.len() * 2)
        };
        let wr = unsafe { RegSetValueExW(hkey, PCWSTR(val_w.as_ptr()), Some(0), REG_SZ, Some(bytes)) };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if wr.is_err() {
            return Err(format!("写入开机自启键值失败: {wr:?}"));
        }
    } else {
        let mut hkey = HKEY::default();
        let st = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(sub_w.as_ptr()),
                Some(0),
                KEY_SET_VALUE,
                &mut hkey,
            )
        };
        if st.is_ok() {
            unsafe {
                let _ = RegDeleteValueW(hkey, PCWSTR(val_w.as_ptr()));
                let _ = RegCloseKey(hkey);
            }
        }
    }
    Ok(())
}

/// 执行完整零 UAC 安装流程（供图形向导与 `/S` 静默模式共用）
fn perform_install(
    autostart: bool,
    desktop_shortcut: bool,
    mut on_step: impl FnMut(f32, &str),
) -> Result<PathBuf, String> {
    let dir = install_dir_path();
    let dst_exe = dir.join(assoc::EXE_APP_NAME);
    let dst_ico = dir.join("app-icon.ico");
    let dst_uninst = dir.join("uninstall.exe");

    on_step(0.15, "正在准备安装目录...");
    stop_running_viewer();
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建安装目录失败：{e}"))?;

    on_step(0.40, "正在写入大锤看图主程序与图标...");
    std::fs::write(&dst_exe, APP_EXE_BYTES).map_err(|e| format!("写入主程序失败：{e}"))?;
    std::fs::write(&dst_ico, APP_ICO_BYTES).map_err(|e| format!("写入应用图标失败：{e}"))?;

    // 将安装器自身复制为 uninstall.exe，供系统「已安装的应用」随时调用 /UNINSTALL
    if let Ok(self_exe) = std::env::current_exe() {
        let same = self_exe
            .canonicalize()
            .ok()
            .zip(dst_uninst.canonicalize().ok())
            .map(|(a, b)| a == b)
            .unwrap_or(false);
        if !same {
            let _ = std::fs::copy(&self_exe, &dst_uninst);
        }
    }

    on_step(0.62, "正在创建快捷方式...");
    if let Some(sm) = start_menu_shortcut_path() {
        create_shortcut(
            &sm,
            &dst_exe,
            &dir,
            &dst_ico,
            "大锤看图 · 纯原生零延迟看图与截屏标注工具",
        )?;
    }
    if desktop_shortcut {
        if let Some(desk) = desktop_shortcut_path() {
            let _ = create_shortcut(
                &desk,
                &dst_exe,
                &dir,
                &dst_ico,
                "大锤看图 · 纯原生零延迟看图与截屏标注工具",
            );
        }
    }

    on_step(0.80, "正在注册 Windows 11 默认应用与右键菜单...");
    let reg_status = Command::new(&dst_exe)
        .arg("--register")
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    let registered_via_exe = reg_status.map(|s| s.success()).unwrap_or(false);
    if !registered_via_exe {
        assoc::register_exe_for_current_user(&dst_exe)?;
    }

    let _ = set_autostart_for_exe(&dst_exe, autostart);

    let icon_val = format!("{},0", dst_ico.to_string_lossy());
    let est_kb = ((APP_EXE_BYTES.len() + APP_ICO_BYTES.len()) / 1024) as u32 + 512;
    let uninst_target = if dst_uninst.is_file() {
        dst_uninst.as_path()
    } else {
        dst_exe.as_path()
    };
    assoc::register_uninstall_entry(&dir, uninst_target, &icon_val, est_kb)?;

    on_step(1.0, "安装完成");
    Ok(dst_exe)
}

/// 100% 零残留静默卸载（复用于 `/UNINSTALL` 及 Windows「设置 -> 应用 -> 已安装的应用」）
fn perform_uninstall() {
    stop_running_viewer();

    let dir = install_dir_path();
    let installed_exe = dir.join(assoc::EXE_APP_NAME);
    if installed_exe.is_file() {
        let _ = Command::new(&installed_exe)
            .arg("--unregister")
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    // 双保险：确保全部 HKCU 关联、Run、Uninstall、%APPDATA%、%TEMP% 均彻底清零
    assoc::unregister_current_user();

    if let Some(sm) = start_menu_shortcut_path() {
        let _ = std::fs::remove_file(&sm);
    }
    if let Some(desk) = desktop_shortcut_path() {
        let _ = std::fs::remove_file(&desk);
    }

    let self_in_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .map(|d| {
            d.to_string_lossy()
                .eq_ignore_ascii_case(&dir.to_string_lossy())
        })
        .unwrap_or(false);

    if !self_in_dir {
        assoc::remove_dir_if_exists(&dir);
    } else {
        // 先删主程序与图标，随后延迟 1 秒在无窗口子进程中删除自身所在安装目录
        let _ = std::fs::remove_file(&installed_exe);
        let _ = std::fs::remove_file(dir.join("app-icon.ico"));
        let cmd_str = format!(
            "ping -n 2 127.0.0.1 >nul & rmdir /s /q \"{}\"",
            dir.to_string_lossy()
        );
        let _ = Command::new("cmd.exe")
            .args(["/C", &cmd_str])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HitBtn {
    None,
    Minimize,
    Close,
    CheckAutostart,
    CheckDesktop,
    InstallNow,
    LaunchApp,
    OpenDefaultApps,
}

#[derive(Clone, Copy)]
struct HitItem {
    id: HitBtn,
    rect: D2D_RECT_F,
}

#[derive(Debug, Clone)]
enum Phase {
    Ready,
    Installing { progress: f32, step: String },
    Done { installed_exe: PathBuf },
    Failed { message: String },
}

struct SetupApp {
    hwnd: HWND,
    dpi: f32,
    autostart: bool,
    desktop_shortcut: bool,
    phase: Phase,
    shared_phase: Arc<Mutex<Option<Phase>>>,
    hovered: HitBtn,
    tracking_mouse: bool,
    hits: Vec<HitItem>,

    // 预解码纯瓷白 3D 图标像素（128×128 预乘 BGRA，高 DPI 锐利）
    icon_bgra: Option<(u32, u32, Vec<u8>)>,

    // Direct2D / DirectWrite 资源
    d2d: ID2D1Factory,
    #[allow(dead_code)]
    dwrite: IDWriteFactory,
    rt: Option<ID2D1HwndRenderTarget>,
    icon_bmp: Option<ID2D1Bitmap>,
    stroke_16: ID2D1StrokeStyle,
    fmt_titlebar: IDWriteTextFormat,
    fmt_hero: IDWriteTextFormat,
    fmt_body: IDWriteTextFormat,
    fmt_btn: IDWriteTextFormat,
    fmt_mono: IDWriteTextFormat,
    fmt_pill: IDWriteTextFormat,
    fmt_small: IDWriteTextFormat,
}

fn rounded_rect_sdf(px: f32, py: f32, half: f32, rad: f32) -> f32 {
    let qx = px.abs() - (half - rad);
    let qy = py.abs() - (half - rad);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - rad
}

fn decode_embedded_hero_icon() -> Option<(u32, u32, Vec<u8>)> {
    let img = image::load_from_memory(APP_PNG_BYTES).ok()?.to_rgba8();
    let resized = image::imageops::resize(&img, 128, 128, image::imageops::FilterType::Lanczos3);
    // 按纯瓷白微立体 Squircle（~28% 圆角比）做抗锯齿圆角遮罩，避免深色画布出现直角白边
    let size = 128.0_f32;
    let half = size * 0.5;
    let rad = size * 0.28;
    let mut bgra = Vec::with_capacity(128 * 128 * 4);
    for (y, row) in resized.enumerate_rows() {
        for (x, _, px) in row {
            let d = rounded_rect_sdf(x as f32 + 0.5 - half, y as f32 + 0.5 - half, half, rad);
            let mask = (0.5 - d).clamp(0.0, 1.0);
            let eff_a = ((px[3] as f32) * mask).round().clamp(0.0, 255.0) as u32;
            bgra.push(((px[2] as u32 * eff_a + 127) / 255) as u8);
            bgra.push(((px[1] as u32 * eff_a + 127) / 255) as u8);
            bgra.push(((px[0] as u32 * eff_a + 127) / 255) as u8);
            bgra.push(eff_a as u8);
        }
    }
    Some((128, 128, bgra))
}

impl SetupApp {
    fn try_new(hwnd: HWND, dpi: f32) -> Option<Self> {
        let d2d: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok()? };
        let dwrite: IDWriteFactory =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()? };
        let sp = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            ..Default::default()
        };
        let stroke_16 = unsafe { d2d.CreateStrokeStyle(&sp, None).ok()? };

        let make_fmt = |fam: &str, wt, sz: f32, align| -> Option<IDWriteTextFormat> {
            let f = wide_z(fam);
            let loc = wide_z("zh-CN");
            let tf = unsafe {
                dwrite
                    .CreateTextFormat(
                        PCWSTR(f.as_ptr()),
                        None,
                        wt,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        sz.max(FONT_MIN_DIP),
                        PCWSTR(loc.as_ptr()),
                    )
                    .ok()?
            };
            unsafe {
                let _ = tf.SetTextAlignment(align);
                let _ = tf.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            }
            Some(tf)
        };

        let ui_font = "Microsoft YaHei UI";
        let fmt_titlebar = make_fmt(ui_font, DWRITE_FONT_WEIGHT_SEMI_BOLD, 13.0, DWRITE_TEXT_ALIGNMENT_LEADING)?;
        let fmt_hero = make_fmt(ui_font, DWRITE_FONT_WEIGHT_SEMI_BOLD, 24.0, DWRITE_TEXT_ALIGNMENT_LEADING)?;
        let fmt_body = make_fmt(ui_font, DWRITE_FONT_WEIGHT_REGULAR, 13.5, DWRITE_TEXT_ALIGNMENT_LEADING)?;
        let fmt_btn = make_fmt(ui_font, DWRITE_FONT_WEIGHT_SEMI_BOLD, 13.5, DWRITE_TEXT_ALIGNMENT_CENTER)?;
        let fmt_mono = make_fmt("Consolas", DWRITE_FONT_WEIGHT_MEDIUM, 12.0, DWRITE_TEXT_ALIGNMENT_LEADING)?;
        let fmt_pill = make_fmt("Consolas", DWRITE_FONT_WEIGHT_MEDIUM, 12.0, DWRITE_TEXT_ALIGNMENT_CENTER)?;
        let fmt_small = make_fmt(ui_font, DWRITE_FONT_WEIGHT_REGULAR, 12.0, DWRITE_TEXT_ALIGNMENT_LEADING)?;

        Some(Self {
            hwnd,
            dpi,
            autostart: true,
            desktop_shortcut: true,
            phase: Phase::Ready,
            shared_phase: Arc::new(Mutex::new(None)),
            hovered: HitBtn::None,
            tracking_mouse: false,
            hits: Vec::with_capacity(12),
            icon_bgra: decode_embedded_hero_icon(),
            d2d,
            dwrite,
            rt: None,
            icon_bmp: None,
            stroke_16,
            fmt_titlebar,
            fmt_hero,
            fmt_body,
            fmt_btn,
            fmt_mono,
            fmt_pill,
            fmt_small,
        })
    }

    fn ensure_rt(&mut self) -> bool {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let pw = (rc.right - rc.left).max(1) as u32;
        let ph = (rc.bottom - rc.top).max(1) as u32;

        if self.rt.is_none() {
            let rtp = D2D1_RENDER_TARGET_PROPERTIES {
                dpiX: self.dpi,
                dpiY: self.dpi,
                ..Default::default()
            };
            let hp = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd: self.hwnd,
                pixelSize: D2D_SIZE_U { width: pw, height: ph },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            let Ok(rt) = (unsafe { self.d2d.CreateHwndRenderTarget(&rtp, &hp) }) else {
                return false;
            };
            if let Some((iw, ih, pixels)) = &self.icon_bgra {
                let bp = D2D1_BITMAP_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                };
                self.icon_bmp = unsafe {
                    rt.CreateBitmap(
                        D2D_SIZE_U { width: *iw, height: *ih },
                        Some(pixels.as_ptr() as *const _),
                        *iw * 4,
                        &bp,
                    )
                    .ok()
                };
            }
            self.rt = Some(rt);
        } else if let Some(rt) = &self.rt {
            unsafe {
                rt.SetDpi(self.dpi, self.dpi);
                let _ = rt.Resize(&D2D_SIZE_U { width: pw, height: ph });
            }
        }
        true
    }

    fn request_paint(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn draw_txt(
        &self,
        rt: &ID2D1HwndRenderTarget,
        text: &str,
        fmt: &IDWriteTextFormat,
        r: D2D_RECT_F,
        col: D2D1_COLOR_F,
    ) {
        let w = wide_slice(text);
        if let Ok(br) = unsafe { rt.CreateSolidColorBrush(&col, None) } {
            unsafe {
                rt.DrawText(&w, fmt, &r, &br, Default::default(), Default::default());
            }
        }
    }

    fn render(&mut self) {
        if !self.ensure_rt() {
            return;
        }
        let Some(rt) = self.rt.clone() else { return };
        let pal = palette(ThemeMode::Dark);
        let size = unsafe { rt.GetSize() };
        let w = size.width;
        let h = size.height;
        self.hits.clear();

        unsafe {
            rt.BeginDraw();
            rt.Clear(Some(&pal.stage_bg));

            // 1. 40px 一体无边框 Win11 标题栏
            let tb_r = d2d_rect(0.0, 0.0, w, TITLEBAR_HEIGHT);
            if let Ok(tb_b) = rt.CreateSolidColorBrush(&pal.titlebar_bg, None) {
                rt.FillRectangle(&tb_r, &tb_b);
            }
            if let Ok(hl) = rt.CreateSolidColorBrush(&pal.hairline, None) {
                rt.DrawLine(pt(0.0, TITLEBAR_HEIGHT - 0.5), pt(w, TITLEBAR_HEIGHT - 0.5), &hl, 1.0, None);
            }
            if let Some(bmp) = &self.icon_bmp {
                let ir = d2d_rect(14.0, 10.0, 34.0, 30.0);
                rt.DrawBitmap(bmp, Some(&ir), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
            }
            self.draw_txt(
                &rt,
                "大锤看图 · 安装向导",
                &self.fmt_titlebar,
                d2d_rect(42.0, 0.0, w - 110.0, TITLEBAR_HEIGHT),
                pal.text_primary,
            );

            // 原生 Win11 最小化 & 关闭按钮（46×40px）
            let close_r = d2d_rect(w - CAPTION_BTN_WIDTH, 0.0, w, TITLEBAR_HEIGHT);
            let min_r = d2d_rect(w - CAPTION_BTN_WIDTH * 2.0, 0.0, w - CAPTION_BTN_WIDTH, TITLEBAR_HEIGHT);
            self.hits.push(HitItem { id: HitBtn::Minimize, rect: min_r });
            self.hits.push(HitItem { id: HitBtn::Close, rect: close_r });

            if self.hovered == HitBtn::Minimize {
                if let Ok(hb) = rt.CreateSolidColorBrush(&pal.hover_overlay, None) {
                    rt.FillRectangle(&min_r, &hb);
                }
            }
            if let Ok(ic) = rt.CreateSolidColorBrush(&pal.text_primary, None) {
                let mx = (min_r.left + min_r.right) * 0.5;
                let my = (min_r.top + min_r.bottom) * 0.5;
                rt.DrawLine(pt(mx - 5.0, my), pt(mx + 5.0, my), &ic, 1.25, None);
            }
            if self.hovered == HitBtn::Close {
                if let Ok(cb) = rt.CreateSolidColorBrush(&pal.win_close_hover, None) {
                    rt.FillRectangle(&close_r, &cb);
                }
            }
            let close_col = if self.hovered == HitBtn::Close { pal.on_accent } else { pal.text_primary };
            if let Ok(ic) = rt.CreateSolidColorBrush(&close_col, None) {
                let cx = (close_r.left + close_r.right) * 0.5;
                let cy = (close_r.top + close_r.bottom) * 0.5;
                rt.DrawLine(pt(cx - 4.8, cy - 4.8), pt(cx + 4.8, cy + 4.8), &ic, 1.3, Some(&self.stroke_16));
                rt.DrawLine(pt(cx + 4.8, cy - 4.8), pt(cx - 4.8, cy + 4.8), &ic, 1.3, Some(&self.stroke_16));
            }

            // 2. Hero 区：纯瓷白 3D 镜头 Squircle 图标 + 600 字重「大锤看图」+ v1.0.0 标签 + 一句话价值说明
            let pad_x = 32.0;
            let hero_y = 66.0;
            if let Some(bmp) = &self.icon_bmp {
                let ir = d2d_rect(pad_x, hero_y, pad_x + 62.0, hero_y + 62.0);
                rt.DrawBitmap(bmp, Some(&ir), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
            }
            let text_x = pad_x + 78.0;
            self.draw_txt(
                &rt,
                "大锤看图",
                &self.fmt_hero,
                d2d_rect(text_x, hero_y + 1.0, text_x + 112.0, hero_y + 34.0),
                pal.text_primary,
            );
            // 版本胶囊 v1.0.0
            let pill_r = d2d_rect(text_x + 106.0, hero_y + 7.0, text_x + 162.0, hero_y + 29.0);
            if let Ok(pb) = rt.CreateSolidColorBrush(&rgba(0x3AA2FF, 0.16), None) {
                rt.FillRoundedRectangle(&rrect(pill_r, RADIUS_KEYCAP), &pb);
            }
            self.draw_txt(
                &rt,
                "v1.0.0",
                &self.fmt_pill,
                pill_r,
                pal.accent,
            );
            self.draw_txt(
                &rt,
                "纯原生零延迟看图 · 磁吸截屏标注 · 离线 OCR · 擂台拼图",
                &self.fmt_body,
                d2d_rect(text_x, hero_y + 37.0, w - pad_x, hero_y + 60.0),
                pal.text_secondary,
            );

            // 3. 克制安装路径信息行（无套娃卡片，仅一层实底浅槽）
            let loc_r = d2d_rect(pad_x, 152.0, w - pad_x, 190.0);
            if let Ok(bg) = rt.CreateSolidColorBrush(&pal.card_bg, None) {
                rt.FillRoundedRectangle(&rrect(loc_r, RADIUS_BUTTON), &bg);
            }
            if let Ok(hl) = rt.CreateSolidColorBrush(&pal.hairline, None) {
                rt.DrawRoundedRectangle(&rrect(loc_r, RADIUS_BUTTON), &hl, 1.0, None);
            }
            self.draw_txt(
                &rt,
                "安装位置",
                &self.fmt_small,
                d2d_rect(loc_r.left + 14.0, loc_r.top, loc_r.left + 76.0, loc_r.bottom),
                pal.text_muted,
            );
            self.draw_txt(
                &rt,
                r"%LocalAppData%\Programs\DachuiPhotoViewer",
                &self.fmt_mono,
                d2d_rect(loc_r.left + 76.0, loc_r.top, loc_r.right - 74.0, loc_r.bottom),
                pal.text_primary,
            );
            self.draw_txt(
                &rt,
                "免管理员",
                &self.fmt_small,
                d2d_rect(loc_r.right - 66.0, loc_r.top, loc_r.right - 10.0, loc_r.bottom),
                pal.accent,
            );

            // 4. 两个清晰复选框
            let interactive_checks = matches!(self.phase, Phase::Ready | Phase::Failed { .. });
            let cb1_r = d2d_rect(pad_x, 210.0, w - pad_x, 242.0);
            let cb2_r = d2d_rect(pad_x, 248.0, w - pad_x, 280.0);
            if interactive_checks {
                self.hits.push(HitItem { id: HitBtn::CheckAutostart, rect: cb1_r });
                self.hits.push(HitItem { id: HitBtn::CheckDesktop, rect: cb2_r });
            }
            self.draw_checkbox(
                &rt,
                &pal,
                cb1_r,
                self.autostart,
                self.hovered == HitBtn::CheckAutostart && interactive_checks,
                "开机静默常驻托盘，随时 Alt+A 截屏",
            );
            self.draw_checkbox(
                &rt,
                &pal,
                cb2_r,
                self.desktop_shortcut,
                self.hovered == HitBtn::CheckDesktop && interactive_checks,
                "创建桌面快捷方式",
            );

            // 5. 底部操作区（留足 32px 底部呼吸留白）
            let foot_y = h - 72.0;
            let foot_h = 40.0;
            match self.phase.clone() {
                Phase::Ready => {
                    self.draw_txt(
                        &rt,
                        "同时注册系统默认应用与右键菜单 · 可随时零残留卸载",
                        &self.fmt_small,
                        d2d_rect(pad_x, foot_y, w - pad_x - 160.0, foot_y + foot_h),
                        pal.text_muted,
                    );
                    let btn_r = d2d_rect(w - pad_x - 148.0, foot_y, w - pad_x, foot_y + foot_h);
                    self.hits.push(HitItem { id: HitBtn::InstallNow, rect: btn_r });
                    let bg_col = if self.hovered == HitBtn::InstallNow {
                        pal.primary_btn_hover
                    } else {
                        pal.primary_btn_bg
                    };
                    if let Ok(b) = rt.CreateSolidColorBrush(&bg_col, None) {
                        rt.FillRoundedRectangle(&rrect(btn_r, RADIUS_BUTTON), &b);
                    }
                    self.draw_txt(&rt, "立即安装", &self.fmt_btn, btn_r, pal.on_accent);
                }
                Phase::Installing { progress, step } => {
                    self.draw_txt(
                        &rt,
                        &step,
                        &self.fmt_small,
                        d2d_rect(pad_x, foot_y - 2.0, w - pad_x, foot_y + 18.0),
                        pal.text_secondary,
                    );
                    let track = d2d_rect(pad_x, foot_y + 24.0, w - pad_x, foot_y + 32.0);
                    if let Ok(tb) = rt.CreateSolidColorBrush(&pal.subtle_bg, None) {
                        rt.FillRoundedRectangle(&rrect(track, 4.0), &tb);
                    }
                    let fw = ((track.right - track.left) * progress.clamp(0.05, 1.0)).max(12.0);
                    let fill = d2d_rect(track.left, track.top, track.left + fw, track.bottom);
                    if let Ok(fb) = rt.CreateSolidColorBrush(&pal.accent, None) {
                        rt.FillRoundedRectangle(&rrect(fill, 4.0), &fb);
                    }
                }
                Phase::Done { .. } => {
                    // 完成态直达双按钮：去系统默认应用设默认 + 立即打开大锤看图
                    let def_r = d2d_rect(pad_x, foot_y, pad_x + 196.0, foot_y + foot_h);
                    let run_r = d2d_rect(w - pad_x - 172.0, foot_y, w - pad_x, foot_y + foot_h);
                    self.hits.push(HitItem { id: HitBtn::OpenDefaultApps, rect: def_r });
                    self.hits.push(HitItem { id: HitBtn::LaunchApp, rect: run_r });

                    let sec_col = if self.hovered == HitBtn::OpenDefaultApps {
                        pal.subtle_hover
                    } else {
                        pal.subtle_bg
                    };
                    if let Ok(sb) = rt.CreateSolidColorBrush(&sec_col, None) {
                        rt.FillRoundedRectangle(&rrect(def_r, RADIUS_BUTTON), &sb);
                    }
                    if let Ok(hl) = rt.CreateSolidColorBrush(&pal.hairline, None) {
                        rt.DrawRoundedRectangle(&rrect(def_r, RADIUS_BUTTON), &hl, 1.0, None);
                    }
                    self.draw_txt(&rt, "去系统默认应用设默认", &self.fmt_btn, def_r, pal.text_primary);

                    let pri_col = if self.hovered == HitBtn::LaunchApp {
                        pal.primary_btn_hover
                    } else {
                        pal.primary_btn_bg
                    };
                    if let Ok(pb) = rt.CreateSolidColorBrush(&pri_col, None) {
                        rt.FillRoundedRectangle(&rrect(run_r, RADIUS_BUTTON), &pb);
                    }
                    self.draw_txt(&rt, "立即打开大锤看图", &self.fmt_btn, run_r, pal.on_accent);

                    // 上方轻提示已完成
                    self.draw_txt(
                        &rt,
                        "安装完成 · 已写入开始菜单、默认应用能力与右键菜单",
                        &self.fmt_small,
                        d2d_rect(pad_x, foot_y - 24.0, w - pad_x, foot_y - 4.0),
                        pal.success,
                    );
                }
                Phase::Failed { message } => {
                    self.draw_txt(
                        &rt,
                        &message,
                        &self.fmt_small,
                        d2d_rect(pad_x, foot_y, w - pad_x - 150.0, foot_y + foot_h),
                        pal.danger,
                    );
                    let btn_r = d2d_rect(w - pad_x - 132.0, foot_y, w - pad_x, foot_y + foot_h);
                    self.hits.push(HitItem { id: HitBtn::InstallNow, rect: btn_r });
                    if let Ok(b) = rt.CreateSolidColorBrush(&pal.primary_btn_bg, None) {
                        rt.FillRoundedRectangle(&rrect(btn_r, RADIUS_BUTTON), &b);
                    }
                    self.draw_txt(&rt, "重试安装", &self.fmt_btn, btn_r, pal.on_accent);
                }
            }

            // 外窗极细 1px 轮廓
            if let Ok(bd) = rt.CreateSolidColorBrush(&pal.hairline, None) {
                rt.DrawRectangle(&d2d_rect(0.5, 0.5, w - 0.5, h - 0.5), &bd, 1.0, None);
            }

            if rt.EndDraw(None, None).is_err() {
                self.rt = None;
                self.icon_bmp = None;
            }
        }
    }

    fn draw_checkbox(
        &self,
        rt: &ID2D1HwndRenderTarget,
        pal: &theme::Palette,
        row: D2D_RECT_F,
        checked: bool,
        hovered: bool,
        label: &str,
    ) {
        let cy = (row.top + row.bottom) * 0.5;
        let box_r = d2d_rect(row.left, cy - 9.0, row.left + 18.0, cy + 9.0);
        unsafe {
            if checked {
                let col = if hovered { pal.primary_btn_hover } else { pal.primary_btn_bg };
                if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
                    rt.FillRoundedRectangle(&rrect(box_r, 5.0), &b);
                }
                if let Ok(w) = rt.CreateSolidColorBrush(&pal.on_accent, None) {
                    rt.DrawLine(
                        pt(box_r.left + 4.3, cy + 0.2),
                        pt(box_r.left + 7.6, cy + 3.5),
                        &w,
                        1.8,
                        Some(&self.stroke_16),
                    );
                    rt.DrawLine(
                        pt(box_r.left + 7.6, cy + 3.5),
                        pt(box_r.left + 13.7, cy - 3.6),
                        &w,
                        1.8,
                        Some(&self.stroke_16),
                    );
                }
            } else {
                let bg = if hovered { pal.subtle_hover } else { pal.subtle_bg };
                if let Ok(b) = rt.CreateSolidColorBrush(&bg, None) {
                    rt.FillRoundedRectangle(&rrect(box_r, 5.0), &b);
                }
                if let Ok(bd) = rt.CreateSolidColorBrush(&pal.border_strong, None) {
                    rt.DrawRoundedRectangle(&rrect(box_r, 5.0), &bd, 1.2, None);
                }
            }
        }
        self.draw_txt(
            rt,
            label,
            &self.fmt_body,
            d2d_rect(row.left + 28.0, row.top, row.right, row.bottom),
            pal.text_primary,
        );
    }

    fn hit_test(&self, x_dip: f32, y_dip: f32) -> HitBtn {
        for h in self.hits.iter().rev() {
            if rect_contains(h.rect, x_dip, y_dip) {
                return h.id;
            }
        }
        HitBtn::None
    }

    fn start_install(&mut self) {
        if matches!(self.phase, Phase::Installing { .. }) {
            return;
        }
        self.phase = Phase::Installing {
            progress: 0.12,
            step: "正在准备安装目录...".to_string(),
        };
        self.request_paint();

        let autostart = self.autostart;
        let desktop_shortcut = self.desktop_shortcut;
        let shared = Arc::clone(&self.shared_phase);
        let hwnd_raw = self.hwnd.0 as usize;

        let _ = std::thread::spawn(move || {
            let push = |p: Phase| {
                *shared.lock().unwrap() = Some(p);
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(hwnd_raw as *mut _)),
                        WM_APP_INSTALL_STATUS,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            };
            match perform_install(autostart, desktop_shortcut, |prog, msg| {
                push(Phase::Installing {
                    progress: prog,
                    step: msg.to_string(),
                });
            }) {
                Ok(exe) => push(Phase::Done { installed_exe: exe }),
                Err(err) => push(Phase::Failed { message: err }),
            }
        });
    }

    fn activate(&mut self, btn: HitBtn) {
        match btn {
            HitBtn::Minimize => unsafe {
                let _ = ShowWindow(self.hwnd, SW_MINIMIZE);
            },
            HitBtn::Close => unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            },
            HitBtn::CheckAutostart => {
                self.autostart = !self.autostart;
                self.request_paint();
            }
            HitBtn::CheckDesktop => {
                self.desktop_shortcut = !self.desktop_shortcut;
                self.request_paint();
            }
            HitBtn::InstallNow => self.start_install(),
            HitBtn::LaunchApp => {
                if let Phase::Done { installed_exe } = &self.phase {
                    let verb = wide_z("open");
                    let path = wide_z(&installed_exe.to_string_lossy());
                    unsafe {
                        let _ = ShellExecuteW(
                            Some(self.hwnd),
                            PCWSTR(verb.as_ptr()),
                            PCWSTR(path.as_ptr()),
                            PCWSTR::null(),
                            PCWSTR::null(),
                            SW_SHOWNORMAL,
                        );
                        let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                }
            }
            HitBtn::OpenDefaultApps => {
                let _ = assoc::open_default_apps_settings(self.hwnd);
            }
            HitBtn::None => {}
        }
    }
}

unsafe extern "system" fn setup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCALCSIZE && wparam.0 != 0 {
        return LRESULT(0);
    }

    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SetupApp };
    if ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let app = unsafe { &mut *ptr };
    let scale = app.dpi / 96.0;

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe {
                let _ = BeginPaint(hwnd, &mut ps);
            }
            app.render();
            unsafe {
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_SIZE => {
            app.request_paint();
            LRESULT(0)
        }
        WM_DPICHANGED => {
            app.dpi = (wparam.0 & 0xFFFF) as f32;
            let suggested = lparam.0 as *const RECT;
            if !suggested.is_null() {
                unsafe {
                    let r = &*suggested;
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOZORDER,
                    );
                }
            }
            app.request_paint();
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let mut pt_s = POINT {
                x: loword_i16(lparam.0),
                y: hiword_i16(lparam.0),
            };
            let mut wr = RECT::default();
            unsafe {
                let _ = GetWindowRect(hwnd, &mut wr);
            }
            pt_s.x -= wr.left;
            pt_s.y -= wr.top;
            let x_dip = pt_s.x as f32 / scale;
            let y_dip = pt_s.y as f32 / scale;
            if y_dip <= TITLEBAR_HEIGHT && app.hit_test(x_dip, y_dip) == HitBtn::None {
                return LRESULT(HTCAPTION as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_MOUSEMOVE => {
            if !app.tracking_mouse {
                app.tracking_mouse = true;
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    let _ = TrackMouseEvent(&mut tme);
                }
            }
            let x_dip = loword_i16(lparam.0) as f32 / scale;
            let y_dip = hiword_i16(lparam.0) as f32 / scale;
            let hit = app.hit_test(x_dip, y_dip);
            if hit != app.hovered {
                app.hovered = hit;
                app.request_paint();
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            app.tracking_mouse = false;
            if app.hovered != HitBtn::None {
                app.hovered = HitBtn::None;
                app.request_paint();
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let cur = if app.hovered != HitBtn::None { IDC_HAND } else { IDC_ARROW };
            unsafe {
                if let Ok(c) = LoadCursorW(None, cur) {
                    SetCursor(Some(c));
                }
            }
            LRESULT(1)
        }
        WM_LBUTTONDOWN => {
            let x_dip = loword_i16(lparam.0) as f32 / scale;
            let y_dip = hiword_i16(lparam.0) as f32 / scale;
            let hit = app.hit_test(x_dip, y_dip);
            app.activate(hit);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if vk == VK_ESCAPE.0 {
                unsafe {
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            } else if vk == VK_RETURN.0 && matches!(app.phase, Phase::Ready) {
                app.start_install();
            }
            LRESULT(0)
        }
        WM_APP_INSTALL_STATUS => {
            if let Some(next) = app.shared_phase.lock().unwrap().take() {
                app.phase = next;
                app.request_paint();
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            unsafe {
                let _ = DestroyWindow(hwnd);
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
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let is_uninstall = args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("/UNINSTALL") || a.eq_ignore_ascii_case("--uninstall"));
    if is_uninstall {
        perform_uninstall();
        std::process::exit(0);
    }

    let is_silent = args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("/S") || a.eq_ignore_ascii_case("--silent"));
    if is_silent {
        match perform_install(true, true, |_, _| {}) {
            Ok(_) => std::process::exit(0),
            Err(_) => std::process::exit(1),
        }
    }

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let hinst = unsafe { GetModuleHandleW(None).expect("GetModuleHandleW failed") };
    let cls_w = wide_z(SETUP_WND_CLASS);
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(setup_wnd_proc),
        hInstance: hinst.into(),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: PCWSTR(cls_w.as_ptr()),
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&wc);
    }

    let title_w = wide_z("大锤看图 · 安装向导");
    let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    let x = ((sw - WIN_W_DIP) / 2).max(40);
    let y = ((sh - WIN_H_DIP) / 2).max(40);

    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            PCWSTR(cls_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            WS_OVERLAPPED | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN | WS_CLIPSIBLINGS | WS_VISIBLE,
            x,
            y,
            WIN_W_DIP,
            WIN_H_DIP,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .expect("CreateWindowExW failed")
    };

    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
    let phys_w = ((WIN_W_DIP as f32) * (dpi / 96.0)).round() as i32;
    let phys_h = ((WIN_H_DIP as f32) * (dpi / 96.0)).round() as i32;
    let cx = ((sw - phys_w) / 2).max(20);
    let cy = ((sh - phys_h) / 2).max(20);

    apply_dwm_attributes(hwnd, true);
    apply_embedded_window_icon(hwnd);

    let app = Box::new(SetupApp::try_new(hwnd, dpi).expect("Setup Direct2D init failed"));
    let ptr = Box::into_raw(app);
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
        let _ = SetWindowPos(
            hwnd,
            None,
            cx,
            cy,
            phys_w,
            phys_h,
            SWP_FRAMECHANGED | SWP_NOZORDER,
        );
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
