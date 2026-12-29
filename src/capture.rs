//! 0ms 多屏 HiDPI 截屏覆盖层 + Snipaste 级智能窗口/控件磁吸 + 极简 6 件套标注 + 多贴图浮窗 + 滚动长截图
#![allow(unsafe_op_in_unsafe_fn)]

use crate::annotate::{
    ANNOT_COLORS, AnnotShape, AnnotTool, AnnotationDoc, RedactKind,
    bake_annotations_onto_bgra,
};
use crate::config::BeautifyPreset;
use crate::imaging_ops::{BgraBuffer, ScrollStitcher, beautify_frame};
use crate::ocr::{OcrResult, recognize_bgra_offline};
use crate::theme::{FONT_MIN_DIP, Palette, RADIUS_BUTTON, RADIUS_DRAWER, RADIUS_KEYCAP, ThemeMode, palette, rgba};
use crate::tray::save_file_dialog;
use crate::win_ops::{apply_dwm_attributes, copy_bgra_image_to_clipboard, copy_text_to_clipboard};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_PROPERTIES, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LINE_JOIN_ROUND,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE, D2D1CreateFactory,
    ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory,
    IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, BeginPaint, CreateCompatibleBitmap,
    CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, EndPaint, GetDC, GetDIBits,
    InvalidateRect, PAINTSTRUCT, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_WHEEL, MOUSEINPUT, ReleaseCapture,
    SendInput, SetCapture, VK_BACK, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT,
    VK_SHIFT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CS_DBLCLKS, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, EnumChildWindows, EnumWindows, GWLP_USERDATA, GetClientRect, GetCursorPos,
    GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST, IDC_ARROW, IDC_CROSS,
    IDC_HAND, IDC_SIZEALL, IsIconic, IsWindowVisible, KillTimer, LWA_ALPHA, LoadCursorW,
    MF_SEPARATOR, MF_STRING, PostMessageW, RegisterClassW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOW, SWP_NOMOVE, SWP_NOSIZE,
    SetCursor, SetForegroundWindow, SetLayeredWindowAttributes, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TPM_LEFTALIGN, TPM_RIGHTBUTTON, TPM_TOPALIGN,
    TrackPopupMenu, WM_APP, WM_CHAR, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_RBUTTONUP, WM_SETCURSOR, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};
use windows::core::{BOOL, PCWSTR};
use windows_numerics::Vector2;

pub const WM_APP_OPEN_IMAGE_BUF: u32 = WM_APP + 40;
pub const WM_APP_CAPTURE_TOAST: u32 = WM_APP + 41;

/// 矩形结构体（屏幕物理像素坐标）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub is_child: bool,
}

impl SnapRect {
    pub fn width(self) -> i32 {
        (self.right - self.left).max(0)
    }
    pub fn height(self) -> i32 {
        (self.bottom - self.top).max(0)
    }
    pub fn area(self) -> i64 {
        self.width() as i64 * self.height() as i64
    }
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

/// 纯函数磁吸算法：按 Z-order 与控件粒度优先选择包含光标的最合适窗口/控件矩形
pub fn pick_best_snap_rect(rects: &[SnapRect], x: i32, y: i32, fallback: SnapRect) -> SnapRect {
    // 优先命中 Z-order 最靠前的窗口，若该窗口内有匹配的子控件则选面积最小的可见子控件
    let mut best: Option<SnapRect> = None;
    for &r in rects {
        if r.width() < 24 || r.height() < 24 {
            continue;
        }
        if !r.contains(x, y) {
            continue;
        }
        match best {
            None => best = Some(r),
            Some(prev) => {
                // 如果同属更细粒度子控件且面积显著小于前一个命中，切换为子控件磁吸
                if r.is_child && r.area() < prev.area() && r.area() >= 24 * 24 {
                    best = Some(r);
                } else if !prev.is_child && !r.is_child {
                    // 顶层窗口严格遵循 Z-order，保留第一个命中的最上层窗口
                    break;
                }
            }
        }
    }
    best.unwrap_or(fallback)
}

/// 枚举当前桌面所有可见窗口及子控件边界（使用 DWMWA_EXTENDED_FRAME_BOUNDS 精准贴合 Win11 阴影内边）
pub fn collect_desktop_snap_rects(exclude_hwnd: HWND, vx: i32, vy: i32, vw: i32, vh: i32) -> Vec<SnapRect> {
    struct Ctx {
        exclude: isize,
        vx: i32,
        vy: i32,
        vx1: i32,
        vy1: i32,
        out: Vec<SnapRect>,
    }
    let mut ctx = Ctx {
        exclude: exclude_hwnd.0 as isize,
        vx,
        vy,
        vx1: vx + vw,
        vy1: vy + vh,
        out: Vec::with_capacity(128),
    };

    unsafe extern "system" fn child_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut Ctx);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_ok() {
            let sr = SnapRect {
                left: r.left.max(ctx.vx),
                top: r.top.max(ctx.vy),
                right: r.right.min(ctx.vx1),
                bottom: r.bottom.min(ctx.vy1),
                is_child: true,
            };
            if sr.width() >= 32 && sr.height() >= 32 && ctx.out.len() < 320 {
                ctx.out.push(sr);
            }
        }
        BOOL(1)
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut Ctx);
        if hwnd.0 as isize == ctx.exclude {
            return BOOL(1);
        }
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return BOOL(1);
        }
        // 过滤 Win11 隐藏 UWP / 虚拟桌面 Cloaked 窗口
        let mut cloaked: u32 = 0;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut _ as *mut _,
            std::mem::size_of::<u32>() as u32,
        );
        if cloaked != 0 {
            return BOOL(1);
        }

        let mut r = RECT::default();
        let got_dwm = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut _ as *mut _,
            std::mem::size_of::<RECT>() as u32,
        )
        .is_ok();
        if !got_dwm && GetWindowRect(hwnd, &mut r).is_err() {
            return BOOL(1);
        }
        let sr = SnapRect {
            left: r.left.max(ctx.vx),
            top: r.top.max(ctx.vy),
            right: r.right.min(ctx.vx1),
            bottom: r.bottom.min(ctx.vy1),
            is_child: false,
        };
        if sr.width() >= 48 && sr.height() >= 48 && ctx.out.len() < 320 {
            ctx.out.push(sr);
            let _ = EnumChildWindows(Some(hwnd), Some(child_cb), lparam);
        }
        BOOL(1)
    }

    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut ctx as *mut _ as isize));
    }
    ctx.out
}

/// 0ms 抓取整个多屏虚拟桌面（支持 Per-Monitor V2 HiDPI 零错位）
#[allow(dead_code)]
pub struct DesktopCapture {
    pub origin_x: i32,
    pub origin_y: i32,
    pub image: BgraBuffer,
    pub elapsed_ms: u32,
}

pub fn capture_screen_rect(x: i32, y: i32, w: i32, h: i32) -> Option<BgraBuffer> {
    if w <= 0 || h <= 0 {
        return None;
    }
    unsafe {
        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return None;
        }
        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        let hbmp = CreateCompatibleBitmap(hdc_screen, w, h);
        let old = SelectObject(hdc_mem, hbmp.into());
        let ok = BitBlt(hdc_mem, 0, 0, w, h, Some(hdc_screen), x, y, SRCCOPY).is_ok();

        let mut data = vec![0u8; (w as usize) * (h as usize) * 4];
        if ok {
            let mut bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let _ = GetDIBits(
                hdc_mem,
                hbmp,
                0,
                h as u32,
                Some(data.as_mut_ptr() as *mut _),
                &mut bi,
                DIB_RGB_COLORS,
            );
            for px in data.chunks_exact_mut(4) {
                px[3] = 255;
            }
        }
        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbmp.into());
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(None, hdc_screen);

        if ok {
            Some(BgraBuffer {
                width: w as u32,
                height: h as u32,
                data,
            })
        } else {
            None
        }
    }
}

pub fn capture_virtual_desktop() -> Option<DesktopCapture> {
    let t0 = Instant::now();
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        let image = capture_screen_rect(vx, vy, vw, vh)?;
        Some(DesktopCapture {
            origin_x: vx,
            origin_y: vy,
            image,
            elapsed_ms: t0.elapsed().as_millis() as u32,
        })
    }
}

pub fn crop_bgra(src: &BgraBuffer, x0: i32, y0: i32, x1: i32, y1: i32) -> BgraBuffer {
    let lx = x0.min(x1).clamp(0, src.width as i32) as u32;
    let rx = x0.max(x1).clamp(0, src.width as i32) as u32;
    let ty = y0.min(y1).clamp(0, src.height as i32) as u32;
    let by = y0.max(y1).clamp(0, src.height as i32) as u32;
    let cw = (rx - lx).max(1);
    let ch = (by - ty).max(1);
    let mut out = vec![255u8; (cw as usize) * (ch as usize) * 4];
    for row in 0..ch {
        let sy = (ty + row).min(src.height - 1);
        let src_off = ((sy * src.width + lx.min(src.width - 1)) * 4) as usize;
        let dst_off = (row * cw * 4) as usize;
        let copy_len = ((cw as usize) * 4).min(src.data.len().saturating_sub(src_off));
        out[dst_off..dst_off + copy_len].copy_from_slice(&src.data[src_off..src_off + copy_len]);
    }
    BgraBuffer {
        width: cw,
        height: ch,
        data: out,
    }
}

/// 生成系统临时 PNG 路径（用于跨窗口传递与 OLE 拖出）
pub fn save_temp_png(buf: &BgraBuffer, prefix: &str) -> Option<PathBuf> {
    let dir = std::env::temp_dir().join("DachuiPhotoViewer");
    let _ = std::fs::create_dir_all(&dir);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let path = dir.join(format!("{prefix}_{ts}.png"));
    let png = buf.encode_clean_png().ok()?;
    std::fs::write(&path, png).ok()?;
    Some(path)
}

// MARK: - 1. 截屏覆层窗口（磁吸选区 + 6 件套标注 + 放大镜 + 滚动/套壳/OCR/贴图出口）

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CapBtn {
    None,
    ToolRect,
    ToolArrow,
    ToolHighlighter,
    ToolStep,
    ToolMosaic,
    ToolText,
    Undo,
    Redo,
    ScrollCap,
    Beautify,
    Ocr,
    PinSticky,
    Save,
    CopyOk,
    Cancel,
    Color(usize),
    Width(usize),
    ToggleRedactKind,
}

#[derive(Clone, Copy)]
struct BtnHit {
    id: CapBtn,
    rect: D2D_RECT_F,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragAction {
    None,
    Selecting,
    MovingSel,
    Resizing(u8), // 0..7 handles
    Drawing,
}

pub struct CaptureDemoPreset {
    pub custom_backdrop: Option<BgraBuffer>,
    pub sel: (i32, i32, i32, i32),
    pub preset_shapes: Vec<AnnotShape>,
    pub active_tool: AnnotTool,
    pub cursor_pos: (i32, i32),
    pub win_size: Option<(i32, i32)>,
    pub force_show_loupe: bool,
}

struct CaptureOverlayState {
    owner_hwnd: HWND,
    hwnd: HWND,
    origin_x: i32,
    origin_y: i32,
    desktop: BgraBuffer,
    snap_rects: Vec<SnapRect>,
    theme: ThemeMode,
    beautify_preset: BeautifyPreset,
    immediate_scroll_mode: bool,
    force_show_loupe: bool,

    // 选区（相对于覆盖窗体像素坐标）
    has_selection: bool,
    sel_x0: i32,
    sel_y0: i32,
    sel_x1: i32,
    sel_y1: i32,
    hover_snap: SnapRect,

    cursor_x: i32,
    cursor_y: i32,
    drag: DragAction,
    drag_start: (i32, i32),
    drag_orig_sel: (i32, i32, i32, i32),

    // 6 件套标注
    annot: AnnotationDoc,
    typing_text: Option<(f32, f32, String)>,

    // 渲染资源
    d2d: ID2D1Factory,
    #[allow(dead_code)]
    dwrite: IDWriteFactory,
    rt: Option<ID2D1HwndRenderTarget>,
    bmp: Option<ID2D1Bitmap>,
    stroke: ID2D1StrokeStyle,
    fmt_mono: IDWriteTextFormat,
    fmt_body: IDWriteTextFormat,
    fmt_step: IDWriteTextFormat,
    hits: Vec<BtnHit>,
    hovered_btn: CapBtn,
}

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

fn loword_i16(v: isize) -> i32 {
    (v as u32 & 0xFFFF) as i16 as i32
}

fn hiword_i16(v: isize) -> i32 {
    ((v as u32 >> 16) & 0xFFFF) as i16 as i32
}

fn key_down(vk: i32) -> bool {
    unsafe { (GetKeyState(vk) as u16 & 0x8000) != 0 }
}

/// 启动 0ms 全屏冻结截屏覆盖层（支持普通截图、滚动长截图或 Demo 真机自拍）
pub fn launch_capture_overlay(
    owner_hwnd: HWND,
    theme: ThemeMode,
    beautify_preset: BeautifyPreset,
    immediate_scroll_mode: bool,
    demo: Option<CaptureDemoPreset>,
) -> Option<HWND> {
    let (origin_x, origin_y, desktop, snap_rects, win_w, win_h) = if let Some(d) = &demo {
        let img = d
            .custom_backdrop
            .clone()
            .or_else(|| capture_virtual_desktop().map(|c| c.image))?;
        let (ww, wh) = d.win_size.unwrap_or((img.width as i32, img.height as i32));
        (0, 0, img, Vec::new(), ww, wh)
    } else {
        let cap = capture_virtual_desktop()?;
        let snaps = collect_desktop_snap_rects(
            owner_hwnd,
            cap.origin_x,
            cap.origin_y,
            cap.image.width as i32,
            cap.image.height as i32,
        )
        .into_iter()
        .map(|s| SnapRect {
            left: s.left - cap.origin_x,
            top: s.top - cap.origin_y,
            right: s.right - cap.origin_x,
            bottom: s.bottom - cap.origin_y,
            is_child: s.is_child,
        })
        .collect();
        let w = cap.image.width as i32;
        let h = cap.image.height as i32;
        (cap.origin_x, cap.origin_y, cap.image, snaps, w, h)
    };

    let hinst = unsafe { GetModuleHandleW(None).ok()? };
    let cls = wide_z("DachuiCaptureOverlayClass");
    let wc = WNDCLASSW {
        style: CS_DBLCLKS,
        lpfnWndProc: Some(capture_wnd_proc),
        hInstance: hinst.into(),
        hCursor: unsafe { LoadCursorW(None, IDC_CROSS).unwrap_or_default() },
        lpszClassName: PCWSTR(cls.as_ptr()),
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&wc);
    }

    let pos_x = if demo.is_some() { 90 } else { origin_x };
    let pos_y = if demo.is_some() { 60 } else { origin_y };

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            PCWSTR(cls.as_ptr()),
            PCWSTR(wide_z("大锤截图").as_ptr()),
            WS_POPUP | WS_VISIBLE,
            pos_x,
            pos_y,
            win_w,
            win_h,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .ok()?
    };

    let d2d: ID2D1Factory =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok()? };
    let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()? };
    let sp = D2D1_STROKE_STYLE_PROPERTIES {
        startCap: D2D1_CAP_STYLE_ROUND,
        endCap: D2D1_CAP_STYLE_ROUND,
        dashCap: D2D1_CAP_STYLE_ROUND,
        lineJoin: D2D1_LINE_JOIN_ROUND,
        miterLimit: 10.0,
        ..Default::default()
    };
    let stroke = unsafe { d2d.CreateStrokeStyle(&sp, None).ok()? };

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

    let fmt_mono = make_fmt("Consolas", DWRITE_FONT_WEIGHT_MEDIUM, 12.0, DWRITE_TEXT_ALIGNMENT_LEADING)?;
    let fmt_body = make_fmt("Microsoft YaHei UI", DWRITE_FONT_WEIGHT_REGULAR, 14.0, DWRITE_TEXT_ALIGNMENT_LEADING)?;
    let fmt_step = make_fmt("Segoe UI", DWRITE_FONT_WEIGHT_SEMI_BOLD, 13.0, DWRITE_TEXT_ALIGNMENT_CENTER)?;

    let mut cur = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut cur);
    }
    let mut cx = (cur.x - origin_x).clamp(0, win_w.saturating_sub(1));
    let mut cy = (cur.y - origin_y).clamp(0, win_h.saturating_sub(1));
    let full = SnapRect {
        left: 0,
        top: 0,
        right: win_w,
        bottom: win_h,
        is_child: false,
    };
    let init_snap = pick_best_snap_rect(&snap_rects, cx, cy, full);

    let mut annot = AnnotationDoc::new();
    let (has_sel, sx0, sy0, sx1, sy1, force_show_loupe) = if let Some(d) = demo {
        annot.tool = d.active_tool;
        for sh in d.preset_shapes {
            annot.push_shape(sh);
        }
        cx = d.cursor_pos.0;
        cy = d.cursor_pos.1;
        (true, d.sel.0, d.sel.1, d.sel.2, d.sel.3, d.force_show_loupe)
    } else {
        (false, 0, 0, 0, 0, false)
    };

    let st = Box::new(CaptureOverlayState {
        owner_hwnd,
        hwnd,
        origin_x,
        origin_y,
        desktop,
        snap_rects,
        theme,
        beautify_preset,
        immediate_scroll_mode,
        force_show_loupe,
        has_selection: has_sel,
        sel_x0: sx0,
        sel_y0: sy0,
        sel_x1: sx1,
        sel_y1: sy1,
        hover_snap: init_snap,
        cursor_x: cx,
        cursor_y: cy,
        drag: DragAction::None,
        drag_start: (0, 0),
        drag_orig_sel: (0, 0, 0, 0),
        annot,
        typing_text: None,
        d2d,
        dwrite,
        rt: None,
        bmp: None,
        stroke,
        fmt_mono,
        fmt_body,
        fmt_step,
        hits: Vec::new(),
        hovered_btn: CapBtn::None,
    });

    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(st) as isize);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
    Some(hwnd)
}

impl CaptureOverlayState {
    fn normalized_sel(&self) -> (i32, i32, i32, i32) {
        if self.has_selection {
            (
                self.sel_x0.min(self.sel_x1),
                self.sel_y0.min(self.sel_y1),
                self.sel_x0.max(self.sel_x1),
                self.sel_y0.max(self.sel_y1),
            )
        } else {
            (
                self.hover_snap.left,
                self.hover_snap.top,
                self.hover_snap.right,
                self.hover_snap.bottom,
            )
        }
    }

    fn bake_selected_image(&self) -> BgraBuffer {
        let (x0, y0, x1, y1) = self.normalized_sel();
        let cropped = crop_bgra(&self.desktop, x0, y0, x1, y1);
        bake_annotations_onto_bgra(&cropped, &self.annot.shapes)
    }

    fn commit_typing_text(&mut self) {
        if let Some((tx, ty, text)) = self.typing_text.take() {
            if !text.trim().is_empty() {
                let col = self.annot.active_color();
                self.annot.push_shape(AnnotShape::Text {
                    x: tx,
                    y: ty,
                    text,
                    color: col,
                    font_size: 16.0,
                });
            }
        }
    }

    fn notify_owner_toast(&self, msg: &str) {
        if self.owner_hwnd.0.is_null() {
            return;
        }
        let boxed = Box::into_raw(Box::new(msg.to_string()));
        unsafe {
            let _ = PostMessageW(
                Some(self.owner_hwnd),
                WM_APP_CAPTURE_TOAST,
                WPARAM(boxed as usize),
                LPARAM(0),
            );
        }
    }

    fn send_image_to_owner(&self, buf: BgraBuffer, open_ocr: bool, open_beautify: bool) {
        if self.owner_hwnd.0.is_null() {
            return;
        }
        let flags = (if open_ocr { 1usize } else { 0 }) | (if open_beautify { 2usize } else { 0 });
        let boxed = Box::into_raw(Box::new(buf));
        unsafe {
            let _ = PostMessageW(
                Some(self.owner_hwnd),
                WM_APP_OPEN_IMAGE_BUF,
                WPARAM(boxed as usize),
                LPARAM(flags as isize),
            );
        }
    }

    fn finish_copy(&mut self) {
        self.commit_typing_text();
        let img = self.bake_selected_image();
        let ok = copy_bgra_image_to_clipboard(img.width, img.height, &img.data);
        if ok {
            self.notify_owner_toast(&format!("截图已复制到剪贴板 ({}×{})", img.width, img.height));
        }
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    fn finish_save(&mut self) {
        self.commit_typing_text();
        let img = self.bake_selected_image();
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let default_name = format!("dachui_shot_{ts}.png");
        if let Some(path) = save_file_dialog(
            self.hwnd,
            "保存截图 · 大锤看图",
            &default_name,
            &[("PNG 图像 (*.png)", "*.png")],
            "png",
        ) {
            if let Ok(png) = img.encode_clean_png() {
                if std::fs::write(&path, png).is_ok() {
                    self.notify_owner_toast("截图已保存为 PNG");
                }
            }
        }
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    fn finish_pin_sticky(&mut self) {
        self.commit_typing_text();
        let (x0, y0, _, _) = self.normalized_sel();
        let img = self.bake_selected_image();
        let screen_x = self.origin_x + x0;
        let screen_y = self.origin_y + y0;
        let owner = self.owner_hwnd;
        let theme = self.theme;
        let bp = self.beautify_preset;
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
        spawn_sticky_window(owner, img, screen_x, screen_y, theme, bp);
    }

    fn finish_beautify_copy(&mut self) {
        self.commit_typing_text();
        let img = self.bake_selected_image();
        let framed = beautify_frame(&img, self.beautify_preset);
        let _ = copy_bgra_image_to_clipboard(framed.width, framed.height, &framed.data);
        self.send_image_to_owner(img, false, true);
        self.notify_owner_toast("已套壳并复制汇报成图到剪贴板");
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    fn finish_ocr(&mut self) {
        self.commit_typing_text();
        let img = self.bake_selected_image();
        self.send_image_to_owner(img, true, false);
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    fn finish_start_scroll_capture(&mut self) {
        let (x0, y0, x1, y1) = self.normalized_sel();
        let rx = self.origin_x + x0;
        let ry = self.origin_y + y0;
        let rw = (x1 - x0).max(120);
        let rh = (y1 - y0).max(120);
        let owner = self.owner_hwnd;
        let theme = self.theme;
        let bp = self.beautify_preset;
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
        launch_scroll_capture(owner, rx, ry, rw, rh, theme, bp);
    }

    fn handle_rects(&self) -> [D2D_RECT_F; 8] {
        let (x0, y0, x1, y1) = self.normalized_sel();
        let (l, t, r, b) = (x0 as f32, y0 as f32, x1 as f32, y1 as f32);
        let mx = (l + r) * 0.5;
        let my = (t + b) * 0.5;
        let h = 4.5;
        [
            d2d_rect(l - h, t - h, l + h, t + h),
            d2d_rect(mx - h, t - h, mx + h, t + h),
            d2d_rect(r - h, t - h, r + h, t + h),
            d2d_rect(r - h, my - h, r + h, my + h),
            d2d_rect(r - h, b - h, r + h, b + h),
            d2d_rect(mx - h, b - h, mx + h, b + h),
            d2d_rect(l - h, b - h, l + h, b + h),
            d2d_rect(l - h, my - h, l + h, my + h),
        ]
    }

    fn hit_test_btn(&self, x: f32, y: f32) -> CapBtn {
        for h in self.hits.iter().rev() {
            if x >= h.rect.left && x <= h.rect.right && y >= h.rect.top && y <= h.rect.bottom {
                return h.id;
            }
        }
        CapBtn::None
    }

    fn render(&mut self) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let w = (rc.right - rc.left).max(1) as u32;
        let h = (rc.bottom - rc.top).max(1) as u32;

        if self.rt.is_none() {
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let hp = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd: self.hwnd,
                pixelSize: D2D_SIZE_U { width: w, height: h },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            if let Ok(rt) = unsafe { self.d2d.CreateHwndRenderTarget(&props, &hp) } {
                unsafe {
                    rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
                }
                let bp = D2D1_BITMAP_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                };
                if let Ok(bmp) = unsafe {
                    rt.CreateBitmap(
                        D2D_SIZE_U {
                            width: self.desktop.width,
                            height: self.desktop.height,
                        },
                        Some(self.desktop.data.as_ptr() as *const _),
                        self.desktop.width * 4,
                        &bp,
                    )
                } {
                    self.bmp = Some(bmp);
                }
                self.rt = Some(rt);
            }
        }

        let Some(rt) = self.rt.clone() else { return };
        let pal = palette(self.theme);
        self.hits.clear();

        let (sx0, sy0, sx1, sy1) = self.normalized_sel();
        let (l, t, r, b) = (sx0 as f32, sy0 as f32, sx1 as f32, sy1 as f32);
        let wf = w as f32;
        let hf = h as f32;

        unsafe {
            rt.BeginDraw();
            // 1. 原桌面冻结底图
            if let Some(bmp) = &self.bmp {
                let dest = d2d_rect(0.0, 0.0, wf, hf);
                rt.DrawBitmap(bmp, Some(&dest), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
            }

            // 2. 四周压暗蒙版（中间选区 100% 透亮）
            if let Ok(dim) = rt.CreateSolidColorBrush(&rgba(0x000000, 0.44), None) {
                rt.FillRectangle(&d2d_rect(0.0, 0.0, wf, t), &dim);
                rt.FillRectangle(&d2d_rect(0.0, b, wf, hf), &dim);
                rt.FillRectangle(&d2d_rect(0.0, t, l, b), &dim);
                rt.FillRectangle(&d2d_rect(r, t, wf, b), &dim);
            }

            // 3. 实时渲染所有标注图元（裁剪到选区内，像素马赛克直接在选区实时显示！）
            if self.has_selection {
                rt.PushAxisAlignedClip(&d2d_rect(l, t, r, b), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                for sh in self.annot.shapes.iter().chain(self.annot.draft.iter()) {
                    self.draw_shape(&rt, l, t, sh);
                }
                if let Some((tx, ty, txt)) = &self.typing_text {
                    let preview = format!("{txt}|");
                    let col = rgba(self.annot.active_color(), 1.0);
                    let tr = d2d_rect(l + *tx, t + *ty - 4.0, r - 8.0, t + *ty + 28.0);
                    if let Ok(bg) = rt.CreateSolidColorBrush(&rgba(0x111111, 0.72), None) {
                        rt.FillRoundedRectangle(&rrect(d2d_rect(tr.left - 4.0, tr.top, (tr.left + (preview.len() as f32 * 10.0 + 28.0)).min(r - 6.0), tr.bottom), 4.0), &bg);
                    }
                    self.draw_txt(&rt, &preview, &self.fmt_body, tr, col);
                }
                rt.PopAxisAlignedClip();
            }

            // 4. 选区 2px 冰晶蔚蓝高亮边框 + 8 控制点
            if let Ok(ab) = rt.CreateSolidColorBrush(&pal.accent, None) {
                rt.DrawRectangle(&d2d_rect(l, t, r, b), &ab, 2.0, None);
            }
            if self.has_selection {
                if let (Ok(fill), Ok(bd)) = (
                    rt.CreateSolidColorBrush(&rgba(0xFFFFFF, 1.0), None),
                    rt.CreateSolidColorBrush(&pal.accent, None),
                ) {
                    for hr in self.handle_rects() {
                        rt.FillRectangle(&hr, &fill);
                        rt.DrawRectangle(&hr, &bd, 1.4, None);
                    }
                }
            }

            // 5. 选区左上角尺寸胶囊（W × H）
            let dim_label = format!("{} × {}", (sx1 - sx0).max(0), (sy1 - sy0).max(0));
            let badge_w = (dim_label.len() as f32 * 7.8 + 18.0).max(78.0);
            let badge_y = if t >= 32.0 { t - 28.0 } else { t + 8.0 };
            let badge_r = d2d_rect(l.max(8.0), badge_y, l.max(8.0) + badge_w, badge_y + 24.0);
            if let Ok(bg) = rt.CreateSolidColorBrush(&rgba(0x191919, 0.92), None) {
                rt.FillRoundedRectangle(&rrect(badge_r, RADIUS_KEYCAP), &bg);
            }
            self.draw_txt(&rt, &dim_label, &self.fmt_mono, d2d_rect(badge_r.left + 8.0, badge_r.top, badge_r.right - 4.0, badge_r.bottom), rgba(0xFFFFFF, 0.92));

            // 6. 实时 7×7 放大镜与截屏取色（未锁选区、正在框选、未选绘图工具或 Demo 展示时跟随光标）
            if self.force_show_loupe
                || !self.has_selection
                || matches!(self.drag, DragAction::Selecting)
                || (self.has_selection && self.annot.tool == AnnotTool::None)
            {
                self.draw_capture_loupe(&rt, &pal, wf, hf);
            }

            // 7. 选区下方极简 6 件套悬浮标注工具条（选定区域后贴合弹出）
            if self.has_selection && !matches!(self.drag, DragAction::Selecting) {
                self.draw_floating_toolbar(&rt, &pal, l, t, r, b, wf, hf);
            }

            let _ = rt.EndDraw(None, None);
        }
    }

    unsafe fn draw_shape(&self, rt: &ID2D1HwndRenderTarget, ox: f32, oy: f32, sh: &AnnotShape) {
        match sh {
            AnnotShape::Redact { x0, y0, x1, y1, kind } => {
                // 实时马赛克像素块预览（直接从冻结桌面采样绘制 12px 块）
                let lx = (ox + x0.min(*x1)).floor() as i32;
                let ty = (oy + y0.min(*y1)).floor() as i32;
                let rx = (ox + x0.max(*x1)).ceil() as i32;
                let by = (oy + y0.max(*y1)).ceil() as i32;
                let step = match kind {
                    RedactKind::Mosaic => 12,
                    RedactKind::Blur => 8,
                };
                let mut py = ty;
                while py < by {
                    let mut px = lx;
                    while px < rx {
                        let sx = (px + step / 2).clamp(0, self.desktop.width as i32 - 1) as u32;
                        let sy = (py + step / 2).clamp(0, self.desktop.height as i32 - 1) as u32;
                        let idx = ((sy * self.desktop.width + sx) * 4) as usize;
                        let col = D2D1_COLOR_F {
                            r: self.desktop.data[idx + 2] as f32 / 255.0,
                            g: self.desktop.data[idx + 1] as f32 / 255.0,
                            b: self.desktop.data[idx] as f32 / 255.0,
                            a: if matches!(kind, RedactKind::Blur) { 0.90 } else { 1.0 },
                        };
                        if let Ok(br) = rt.CreateSolidColorBrush(&col, None) {
                            rt.FillRectangle(
                                &d2d_rect(px as f32, py as f32, (px + step).min(rx) as f32, (py + step).min(by) as f32),
                                &br,
                            );
                        }
                        px += step;
                    }
                    py += step;
                }
            }
            AnnotShape::Highlighter { points, color, width } => {
                if let Ok(br) = rt.CreateSolidColorBrush(&rgba(*color, 0.34), None) {
                    for win in points.windows(2) {
                        rt.DrawLine(
                            pt(ox + win[0].0, oy + win[0].1),
                            pt(ox + win[1].0, oy + win[1].1),
                            &br,
                            *width,
                            Some(&self.stroke),
                        );
                    }
                }
            }
            AnnotShape::Rect { x0, y0, x1, y1, color, stroke } => {
                if let Ok(br) = rt.CreateSolidColorBrush(&rgba(*color, 1.0), None) {
                    rt.DrawRectangle(
                        &d2d_rect(ox + x0.min(*x1), oy + y0.min(*y1), ox + x0.max(*x1), oy + y0.max(*y1)),
                        &br,
                        *stroke,
                        Some(&self.stroke),
                    );
                }
            }
            AnnotShape::Arrow { x0, y0, x1, y1, color, stroke } => {
                if let Ok(br) = rt.CreateSolidColorBrush(&rgba(*color, 1.0), None) {
                    let ax0 = ox + x0;
                    let ay0 = oy + y0;
                    let ax1 = ox + x1;
                    let ay1 = oy + y1;
                    let dx = ax1 - ax0;
                    let dy = ay1 - ay0;
                    let len = (dx * dx + dy * dy).sqrt().max(1.0);
                    let ux = dx / len;
                    let uy = dy / len;
                    let head = (*stroke * 4.2).clamp(12.0, 22.0).min(len * 0.65);
                    let hw = head * 0.56;
                    let bx = ax1 - ux * head;
                    let by = ay1 - uy * head;
                    rt.DrawLine(pt(ax0, ay0), pt(bx, by), &br, *stroke, Some(&self.stroke));
                    let px = -uy;
                    let py = ux;
                    // 实心三角箭矢
                    if let Ok(geo) = self.d2d.CreatePathGeometry() {
                        if let Ok(sink) = geo.Open() {
                            sink.BeginFigure(pt(ax1, ay1), windows::Win32::Graphics::Direct2D::Common::D2D1_FIGURE_BEGIN_FILLED);
                            sink.AddLine(pt(bx + px * hw, by + py * hw));
                            sink.AddLine(pt(bx - px * hw, by - py * hw));
                            sink.EndFigure(windows::Win32::Graphics::Direct2D::Common::D2D1_FIGURE_END_CLOSED);
                            if sink.Close().is_ok() {
                                rt.FillGeometry(&geo, &br, None);
                            }
                        }
                    }
                }
            }
            AnnotShape::StepNumber { x, y, num, color } => {
                let cx = ox + x;
                let cy = oy + y;
                if let Ok(wb) = rt.CreateSolidColorBrush(&rgba(0xFFFFFF, 0.96), None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt(cx, cy), radiusX: 14.5, radiusY: 14.5 }, &wb);
                }
                if let Ok(cb) = rt.CreateSolidColorBrush(&rgba(*color, 1.0), None) {
                    rt.FillEllipse(&D2D1_ELLIPSE { point: pt(cx, cy), radiusX: 12.5, radiusY: 12.5 }, &cb);
                }
                let tc = if *color == 0xFFFFFF { rgba(0x111111, 1.0) } else { rgba(0xFFFFFF, 1.0) };
                self.draw_txt(rt, &num.to_string(), &self.fmt_step, d2d_rect(cx - 14.0, cy - 14.0, cx + 14.0, cy + 14.0), tc);
            }
            AnnotShape::Text { x, y, text, color, .. } => {
                self.draw_txt(
                    rt,
                    text,
                    &self.fmt_body,
                    d2d_rect(ox + x, oy + y, ox + x + 600.0, oy + y + 28.0),
                    rgba(*color, 1.0),
                );
            }
        }
    }

    unsafe fn draw_capture_loupe(&self, rt: &ID2D1HwndRenderTarget, pal: &Palette, wf: f32, hf: f32) {
        let cx = self.cursor_x as f32;
        let cy = self.cursor_y as f32;
        let card_w = 148.0;
        let card_h = 178.0;
        let ox = if cx + 22.0 + card_w > wf - 12.0 { cx - 22.0 - card_w } else { cx + 22.0 };
        let oy = if cy + 22.0 + card_h > hf - 12.0 { cy - 22.0 - card_h } else { cy + 22.0 };
        let card = d2d_rect(ox.max(12.0), oy.max(12.0), ox.max(12.0) + card_w, oy.max(12.0) + card_h);

        if let Ok(bg) = rt.CreateSolidColorBrush(&pal.float_bg, None) {
            rt.FillRoundedRectangle(&rrect(card, RADIUS_DRAWER), &bg);
        }
        if let Ok(bd) = rt.CreateSolidColorBrush(&pal.border_strong, None) {
            rt.DrawRoundedRectangle(&rrect(card, RADIUS_DRAWER), &bd, 1.0, None);
        }

        let cell = 16.0;
        let gl = card.left + (card_w - cell * 7.0) * 0.5;
        let gt = card.top + 10.0;
        let grid_br = rt.CreateSolidColorBrush(&rgba(0xFFFFFF, 0.09), None).ok();
        let mut center_rgb = (0u8, 0u8, 0u8);
        for dy in -3..=3i32 {
            for dx in -3..=3i32 {
                let px = (self.cursor_x + dx).clamp(0, self.desktop.width as i32 - 1) as u32;
                let py = (self.cursor_y + dy).clamp(0, self.desktop.height as i32 - 1) as u32;
                let idx = ((py * self.desktop.width + px) * 4) as usize;
                let (r, g, b) = (self.desktop.data[idx + 2], self.desktop.data[idx + 1], self.desktop.data[idx]);
                if dx == 0 && dy == 0 {
                    center_rgb = (r, g, b);
                }
                let cr = d2d_rect(
                    gl + (dx + 3) as f32 * cell,
                    gt + (dy + 3) as f32 * cell,
                    gl + (dx + 4) as f32 * cell,
                    gt + (dy + 4) as f32 * cell,
                );
                if let Ok(br) = rt.CreateSolidColorBrush(&D2D1_COLOR_F { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }, None) {
                    rt.FillRectangle(&cr, &br);
                }
                if let Some(gb) = &grid_br {
                    rt.DrawRectangle(&cr, gb, 0.5, None);
                }
            }
        }
        if let Ok(ab) = rt.CreateSolidColorBrush(&pal.accent, None) {
            rt.DrawRectangle(&d2d_rect(gl + 48.0, gt + 48.0, gl + 64.0, gt + 64.0), &ab, 2.0, None);
        }

        let iy = gt + 112.0 + 8.0;
        let sw = d2d_rect(card.left + 12.0, iy + 3.0, card.left + 32.0, iy + 23.0);
        if let Ok(br) = rt.CreateSolidColorBrush(&D2D1_COLOR_F { r: center_rgb.0 as f32 / 255.0, g: center_rgb.1 as f32 / 255.0, b: center_rgb.2 as f32 / 255.0, a: 1.0 }, None) {
            rt.FillRoundedRectangle(&rrect(sw, RADIUS_KEYCAP), &br);
        }
        let hex = format!("#{:02X}{:02X}{:02X}", center_rgb.0, center_rgb.1, center_rgb.2);
        self.draw_txt(rt, &hex, &self.fmt_mono, d2d_rect(sw.right + 8.0, iy - 1.0, card.right - 8.0, iy + 18.0), pal.text_primary);
        self.draw_txt(rt, "按 C 复制色号", &self.fmt_mono, d2d_rect(sw.right + 8.0, iy + 17.0, card.right - 8.0, iy + 35.0), pal.text_secondary);
    }

    unsafe fn draw_floating_toolbar(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        l: f32,
        t: f32,
        r: f32,
        b: f32,
        wf: f32,
        hf: f32,
    ) {
        let buttons = [
            CapBtn::ToolRect,
            CapBtn::ToolArrow,
            CapBtn::ToolHighlighter,
            CapBtn::ToolStep,
            CapBtn::ToolMosaic,
            CapBtn::ToolText,
            CapBtn::Undo,
            CapBtn::Redo,
            CapBtn::ScrollCap,
            CapBtn::Beautify,
            CapBtn::Ocr,
            CapBtn::PinSticky,
            CapBtn::Save,
            CapBtn::Cancel,
            CapBtn::CopyOk,
        ];
        let btn_w = 32.0;
        let gap = 3.0;
        let sep_extra = 24.0; // 3 dividers
        let bar_w = buttons.len() as f32 * (btn_w + gap) + sep_extra + 12.0;
        let bar_h = 40.0;
        let bx = (r - bar_w).max(l).min(wf - bar_w - 10.0).max(10.0);
        let below_y = b + 10.0;
        let by = if below_y + bar_h + 44.0 <= hf {
            below_y
        } else if t - bar_h - 10.0 >= 8.0 {
            t - bar_h - 10.0
        } else {
            (b - bar_h - 10.0).max(8.0)
        };
        let bar = d2d_rect(bx, by, bx + bar_w, by + bar_h);

        if let Ok(bg) = rt.CreateSolidColorBrush(&pal.float_bg, None) {
            rt.FillRoundedRectangle(&rrect(bar, RADIUS_DRAWER), &bg);
        }
        if let Ok(bd) = rt.CreateSolidColorBrush(&pal.border_strong, None) {
            rt.DrawRoundedRectangle(&rrect(bar, RADIUS_DRAWER), &bd, 1.0, None);
        }

        let mut x = bar.left + 6.0;
        for (idx, id) in buttons.iter().copied().enumerate() {
            if idx == 6 || idx == 8 || idx == 13 {
                if let Ok(hl) = rt.CreateSolidColorBrush(&pal.hairline, None) {
                    rt.DrawLine(pt(x + 3.0, bar.top + 9.0), pt(x + 3.0, bar.bottom - 9.0), &hl, 1.0, None);
                }
                x += 8.0;
            }
            let br = d2d_rect(x, bar.top + 4.0, x + btn_w, bar.bottom - 4.0);
            self.hits.push(BtnHit { id, rect: br });

            let active = match id {
                CapBtn::ToolRect => self.annot.tool == AnnotTool::Rect,
                CapBtn::ToolArrow => self.annot.tool == AnnotTool::Arrow,
                CapBtn::ToolHighlighter => self.annot.tool == AnnotTool::Highlighter,
                CapBtn::ToolStep => self.annot.tool == AnnotTool::StepNumber,
                CapBtn::ToolMosaic => self.annot.tool == AnnotTool::Mosaic,
                CapBtn::ToolText => self.annot.tool == AnnotTool::Text,
                _ => false,
            };
            let hovered = self.hovered_btn == id;

            if id == CapBtn::CopyOk {
                let bg = if hovered { pal.primary_btn_hover } else { pal.primary_btn_bg };
                if let Ok(bsh) = rt.CreateSolidColorBrush(&bg, None) {
                    rt.FillRoundedRectangle(&rrect(br, RADIUS_BUTTON), &bsh);
                }
            } else if active {
                if let Ok(bsh) = rt.CreateSolidColorBrush(&pal.accent_soft, None) {
                    rt.FillRoundedRectangle(&rrect(br, RADIUS_BUTTON), &bsh);
                }
            } else if hovered {
                if let Ok(bsh) = rt.CreateSolidColorBrush(&pal.hover_overlay, None) {
                    rt.FillRoundedRectangle(&rrect(br, RADIUS_BUTTON), &bsh);
                }
            }

            let fg = if id == CapBtn::CopyOk {
                pal.on_accent
            } else if id == CapBtn::Cancel && hovered {
                pal.danger
            } else if active {
                pal.accent
            } else {
                pal.text_primary
            };

            self.draw_toolbar_icon(rt, br, id, fg);
            x += btn_w + gap;
        }

        // 上下文子选项栏（仅选中标注工具时展示：5 色圆点 + 3 档线宽 或 马赛克/模糊切换）
        if self.annot.tool != AnnotTool::None {
            let sub_w = 248.0;
            let sub_h = 34.0;
            let sy = if by + bar_h + 6.0 + sub_h <= hf {
                by + bar_h + 6.0
            } else {
                (by - sub_h - 6.0).max(8.0)
            };
            let sub = d2d_rect(bar.left, sy, bar.left + sub_w, sy + sub_h);
            if let Ok(bg) = rt.CreateSolidColorBrush(&pal.float_bg, None) {
                rt.FillRoundedRectangle(&rrect(sub, RADIUS_BUTTON + 2.0), &bg);
            }
            if let Ok(bd) = rt.CreateSolidColorBrush(&pal.hairline, None) {
                rt.DrawRoundedRectangle(&rrect(sub, RADIUS_BUTTON + 2.0), &bd, 1.0, None);
            }

            if self.annot.tool == AnnotTool::Mosaic {
                let lbl = if self.annot.redact_kind == RedactKind::Mosaic {
                    "当前：像素马赛克（点击切模糊）"
                } else {
                    "当前：高斯模糊（点击切马赛克）"
                };
                self.hits.push(BtnHit { id: CapBtn::ToggleRedactKind, rect: sub });
                self.draw_txt(rt, lbl, &self.fmt_mono, d2d_rect(sub.left + 12.0, sub.top, sub.right - 8.0, sub.bottom), pal.text_primary);
            } else {
                // 3 档线宽点
                let mut sx = sub.left + 12.0;
                for (wi, &rad) in [2.5f32, 4.0, 5.5].iter().enumerate() {
                    let wr = d2d_rect(sx - 6.0, sub.top + 4.0, sx + 14.0, sub.bottom - 4.0);
                    self.hits.push(BtnHit { id: CapBtn::Width(wi), rect: wr });
                    let col = if self.annot.width_idx == wi { pal.accent } else { pal.text_secondary };
                    if let Ok(bsh) = rt.CreateSolidColorBrush(&col, None) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: pt(sx + 4.0, (sub.top + sub.bottom) * 0.5), radiusX: rad, radiusY: rad }, &bsh);
                    }
                    sx += 22.0;
                }
                // 分割线
                if let Ok(hl) = rt.CreateSolidColorBrush(&pal.hairline, None) {
                    rt.DrawLine(pt(sx + 2.0, sub.top + 8.0), pt(sx + 2.0, sub.bottom - 8.0), &hl, 1.0, None);
                }
                sx += 16.0;
                // 5 色强调圆点
                for (ci, &hex) in ANNOT_COLORS.iter().enumerate() {
                    let cr = d2d_rect(sx - 8.0, sub.top + 4.0, sx + 12.0, sub.bottom - 4.0);
                    self.hits.push(BtnHit { id: CapBtn::Color(ci), rect: cr });
                    let c = pt(sx + 2.0, (sub.top + sub.bottom) * 0.5);
                    if self.annot.color_idx == ci {
                        if let Ok(ring) = rt.CreateSolidColorBrush(&pal.accent, None) {
                            rt.DrawEllipse(&D2D1_ELLIPSE { point: c, radiusX: 9.0, radiusY: 9.0 }, &ring, 1.6, None);
                        }
                    }
                    if let Ok(bsh) = rt.CreateSolidColorBrush(&rgba(hex, 1.0), None) {
                        rt.FillEllipse(&D2D1_ELLIPSE { point: c, radiusX: 6.5, radiusY: 6.5 }, &bsh);
                    }
                    sx += 24.0;
                }
            }
        }
    }

    unsafe fn draw_toolbar_icon(&self, rt: &ID2D1HwndRenderTarget, r: D2D_RECT_F, id: CapBtn, col: D2D1_COLOR_F) {
        let cx = (r.left + r.right) * 0.5;
        let cy = (r.top + r.bottom) * 0.5;
        let Ok(b) = rt.CreateSolidColorBrush(&col, None) else { return };
        match id {
            CapBtn::ToolRect => {
                rt.DrawRoundedRectangle(&rrect(d2d_rect(cx - 6.5, cy - 5.5, cx + 6.5, cy + 5.5), 1.5), &b, 1.6, Some(&self.stroke));
            }
            CapBtn::ToolArrow => {
                rt.DrawLine(pt(cx - 6.0, cy + 5.5), pt(cx + 5.5, cy - 5.5), &b, 1.6, Some(&self.stroke));
                rt.DrawLine(pt(cx + 0.5, cy - 5.5), pt(cx + 5.5, cy - 5.5), &b, 1.6, Some(&self.stroke));
                rt.DrawLine(pt(cx + 5.5, cy - 5.5), pt(cx + 5.5, cy - 0.5), &b, 1.6, Some(&self.stroke));
            }
            CapBtn::ToolHighlighter => {
                rt.DrawLine(pt(cx - 5.5, cy + 5.5), pt(cx + 4.5, cy - 4.5), &b, 3.2, Some(&self.stroke));
                rt.DrawLine(pt(cx - 6.5, cy + 6.5), pt(cx + 6.5, cy + 6.5), &b, 1.4, Some(&self.stroke));
            }
            CapBtn::ToolStep => {
                rt.DrawEllipse(&D2D1_ELLIPSE { point: pt(cx, cy), radiusX: 7.0, radiusY: 7.0 }, &b, 1.5, Some(&self.stroke));
                self.draw_txt(rt, "1", &self.fmt_step, d2d_rect(cx - 7.0, cy - 7.0, cx + 7.0, cy + 7.0), col);
            }
            CapBtn::ToolMosaic => {
                for gy in 0..2 {
                    for gx in 0..2 {
                        let rx = cx - 6.0 + gx as f32 * 6.0;
                        let ry = cy - 6.0 + gy as f32 * 6.0;
                        if (gx + gy) % 2 == 0 {
                            rt.FillRectangle(&d2d_rect(rx, ry, rx + 5.5, ry + 5.5), &b);
                        } else {
                            rt.DrawRectangle(&d2d_rect(rx + 0.5, ry + 0.5, rx + 5.0, ry + 5.0), &b, 1.2, None);
                        }
                    }
                }
            }
            CapBtn::ToolText => {
                rt.DrawLine(pt(cx - 5.5, cy - 5.5), pt(cx + 5.5, cy - 5.5), &b, 1.6, Some(&self.stroke));
                rt.DrawLine(pt(cx, cy - 5.5), pt(cx, cy + 6.0), &b, 1.6, Some(&self.stroke));
            }
            CapBtn::Undo => {
                rt.DrawLine(pt(cx - 5.5, cy - 1.0), pt(cx + 4.5, cy - 1.0), &b, 1.5, Some(&self.stroke));
                rt.DrawLine(pt(cx - 5.5, cy - 1.0), pt(cx - 2.0, cy - 4.5), &b, 1.5, Some(&self.stroke));
                rt.DrawLine(pt(cx - 5.5, cy - 1.0), pt(cx - 2.0, cy + 2.5), &b, 1.5, Some(&self.stroke));
                rt.DrawLine(pt(cx + 4.5, cy - 1.0), pt(cx + 4.5, cy + 4.5), &b, 1.5, Some(&self.stroke));
            }
            CapBtn::Redo => {
                rt.DrawLine(pt(cx - 4.5, cy - 1.0), pt(cx + 5.5, cy - 1.0), &b, 1.5, Some(&self.stroke));
                rt.DrawLine(pt(cx + 5.5, cy - 1.0), pt(cx + 2.0, cy - 4.5), &b, 1.5, Some(&self.stroke));
                rt.DrawLine(pt(cx + 5.5, cy - 1.0), pt(cx + 2.0, cy + 2.5), &b, 1.5, Some(&self.stroke));
                rt.DrawLine(pt(cx - 4.5, cy - 1.0), pt(cx - 4.5, cy + 4.5), &b, 1.5, Some(&self.stroke));
            }
            CapBtn::ScrollCap => {
                rt.DrawLine(pt(cx, cy - 6.0), pt(cx, cy + 6.0), &b, 1.5, Some(&self.stroke));
                rt.DrawLine(pt(cx - 3.5, cy + 2.5), pt(cx, cy + 6.0), &b, 1.5, Some(&self.stroke));
                rt.DrawLine(pt(cx + 3.5, cy + 2.5), pt(cx, cy + 6.0), &b, 1.5, Some(&self.stroke));
                rt.DrawLine(pt(cx - 5.0, cy - 6.0), pt(cx + 5.0, cy - 6.0), &b, 1.5, Some(&self.stroke));
            }
            CapBtn::Beautify => {
                rt.DrawRoundedRectangle(&rrect(d2d_rect(cx - 6.5, cy - 6.0, cx + 6.5, cy + 6.0), 3.0), &b, 1.5, Some(&self.stroke));
                rt.DrawRoundedRectangle(&rrect(d2d_rect(cx - 3.0, cy - 2.5, cx + 3.0, cy + 2.5), 1.2), &b, 1.3, Some(&self.stroke));
            }
            CapBtn::Ocr => {
                self.draw_txt(rt, "文", &self.fmt_step, d2d_rect(cx - 8.0, cy - 8.0, cx + 8.0, cy + 8.0), col);
            }
            CapBtn::PinSticky => {
                rt.DrawLine(pt(cx - 4.0, cy - 5.5), pt(cx + 4.0, cy - 5.5), &b, 1.5, Some(&self.stroke));
                rt.DrawLine(pt(cx - 5.0, cy + 1.0), pt(cx + 5.0, cy + 1.0), &b, 1.5, Some(&self.stroke));
                rt.DrawLine(pt(cx - 3.0, cy - 5.5), pt(cx - 4.0, cy + 1.0), &b, 1.4, Some(&self.stroke));
                rt.DrawLine(pt(cx + 3.0, cy - 5.5), pt(cx + 4.0, cy + 1.0), &b, 1.4, Some(&self.stroke));
                rt.DrawLine(pt(cx, cy + 1.0), pt(cx, cy + 6.5), &b, 1.5, Some(&self.stroke));
            }
            CapBtn::Save => {
                rt.DrawLine(pt(cx, cy - 5.5), pt(cx, cy + 3.0), &b, 1.5, Some(&self.stroke));
                rt.DrawLine(pt(cx - 3.5, cy - 0.5), pt(cx, cy + 3.0), &b, 1.5, Some(&self.stroke));
                rt.DrawLine(pt(cx + 3.5, cy - 0.5), pt(cx, cy + 3.0), &b, 1.5, Some(&self.stroke));
                rt.DrawLine(pt(cx - 5.5, cy + 6.0), pt(cx + 5.5, cy + 6.0), &b, 1.5, Some(&self.stroke));
            }
            CapBtn::Cancel => {
                rt.DrawLine(pt(cx - 4.5, cy - 4.5), pt(cx + 4.5, cy + 4.5), &b, 1.6, Some(&self.stroke));
                rt.DrawLine(pt(cx + 4.5, cy - 4.5), pt(cx - 4.5, cy + 4.5), &b, 1.6, Some(&self.stroke));
            }
            CapBtn::CopyOk => {
                rt.DrawLine(pt(cx - 5.0, cy + 0.5), pt(cx - 1.5, cy + 4.5), &b, 1.8, Some(&self.stroke));
                rt.DrawLine(pt(cx - 1.5, cy + 4.5), pt(cx + 5.5, cy - 4.0), &b, 1.8, Some(&self.stroke));
            }
            _ => {}
        }
    }

    unsafe fn draw_txt(
        &self,
        rt: &ID2D1HwndRenderTarget,
        text: &str,
        fmt: &IDWriteTextFormat,
        r: D2D_RECT_F,
        col: D2D1_COLOR_F,
    ) {
        if text.is_empty() {
            return;
        }
        let w = wide_slice(text);
        if let Ok(br) = rt.CreateSolidColorBrush(&col, None) {
            rt.DrawText(&w, fmt, &r, &br, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        }
    }
}

unsafe extern "system" fn capture_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut CaptureOverlayState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            st.render();
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let cur_id = if st.hovered_btn != CapBtn::None {
                IDC_HAND
            } else if matches!(st.drag, DragAction::MovingSel) {
                IDC_SIZEALL
            } else {
                IDC_CROSS
            };
            if let Ok(c) = LoadCursorW(None, cur_id) {
                SetCursor(Some(c));
            }
            LRESULT(1)
        }
        WM_MOUSEMOVE => {
            let x = loword_i16(lparam.0);
            let y = hiword_i16(lparam.0);
            st.cursor_x = x;
            st.cursor_y = y;

            match st.drag {
                DragAction::None => {
                    if !st.has_selection {
                        let full = SnapRect {
                            left: 0,
                            top: 0,
                            right: st.desktop.width as i32,
                            bottom: st.desktop.height as i32,
                            is_child: false,
                        };
                        st.hover_snap = pick_best_snap_rect(&st.snap_rects, x, y, full);
                    }
                    st.hovered_btn = st.hit_test_btn(x as f32, y as f32);
                }
                DragAction::Selecting => {
                    st.has_selection = true;
                    st.sel_x1 = x;
                    st.sel_y1 = y;
                }
                DragAction::MovingSel => {
                    let dx = x - st.drag_start.0;
                    let dy = y - st.drag_start.1;
                    let (ox0, oy0, ox1, oy1) = st.drag_orig_sel;
                    let sw = ox1 - ox0;
                    let sh = oy1 - oy0;
                    let nx0 = (ox0 + dx).clamp(0, st.desktop.width as i32 - sw);
                    let ny0 = (oy0 + dy).clamp(0, st.desktop.height as i32 - sh);
                    st.sel_x0 = nx0;
                    st.sel_y0 = ny0;
                    st.sel_x1 = nx0 + sw;
                    st.sel_y1 = ny0 + sh;
                }
                DragAction::Resizing(idx) => {
                    let (mut l, mut t, mut r, mut b) = st.drag_orig_sel;
                    match idx {
                        0 => { l = x; t = y; }
                        1 => { t = y; }
                        2 => { r = x; t = y; }
                        3 => { r = x; }
                        4 => { r = x; b = y; }
                        5 => { b = y; }
                        6 => { l = x; b = y; }
                        7 => { l = x; }
                        _ => {}
                    }
                    st.sel_x0 = l;
                    st.sel_y0 = t;
                    st.sel_x1 = r;
                    st.sel_y1 = b;
                }
                DragAction::Drawing => {
                    let (sx0, sy0, _, _) = st.normalized_sel();
                    let lx = (x - sx0) as f32;
                    let ly = (y - sy0) as f32;
                    if let Some(draft) = &mut st.annot.draft {
                        match draft {
                            AnnotShape::Rect { x1, y1, .. }
                            | AnnotShape::Arrow { x1, y1, .. }
                            | AnnotShape::Redact { x1, y1, .. } => {
                                *x1 = lx;
                                *y1 = ly;
                            }
                            AnnotShape::Highlighter { points, .. } => {
                                points.push((lx, ly));
                            }
                            _ => {}
                        }
                    }
                }
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = loword_i16(lparam.0);
            let y = hiword_i16(lparam.0);
            let btn = st.hit_test_btn(x as f32, y as f32);
            if btn != CapBtn::None {
                match btn {
                    CapBtn::ToolRect => st.annot.tool = AnnotTool::Rect,
                    CapBtn::ToolArrow => st.annot.tool = AnnotTool::Arrow,
                    CapBtn::ToolHighlighter => st.annot.tool = AnnotTool::Highlighter,
                    CapBtn::ToolStep => st.annot.tool = AnnotTool::StepNumber,
                    CapBtn::ToolMosaic => st.annot.tool = AnnotTool::Mosaic,
                    CapBtn::ToolText => st.annot.tool = AnnotTool::Text,
                    CapBtn::Undo => { st.annot.undo(); }
                    CapBtn::Redo => { st.annot.redo(); }
                    CapBtn::Color(ci) => st.annot.color_idx = ci,
                    CapBtn::Width(wi) => st.annot.width_idx = wi,
                    CapBtn::ToggleRedactKind => {
                        st.annot.redact_kind = match st.annot.redact_kind {
                            RedactKind::Mosaic => RedactKind::Blur,
                            RedactKind::Blur => RedactKind::Mosaic,
                        };
                    }
                    CapBtn::ScrollCap => { st.finish_start_scroll_capture(); return LRESULT(0); }
                    CapBtn::Beautify => { st.finish_beautify_copy(); return LRESULT(0); }
                    CapBtn::Ocr => { st.finish_ocr(); return LRESULT(0); }
                    CapBtn::PinSticky => { st.finish_pin_sticky(); return LRESULT(0); }
                    CapBtn::Save => { st.finish_save(); return LRESULT(0); }
                    CapBtn::CopyOk => { st.finish_copy(); return LRESULT(0); }
                    CapBtn::Cancel => { let _ = DestroyWindow(hwnd); return LRESULT(0); }
                    CapBtn::None => {}
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }

            if !st.has_selection {
                st.drag = DragAction::Selecting;
                st.sel_x0 = x;
                st.sel_y0 = y;
                st.sel_x1 = x;
                st.sel_y1 = y;
                st.drag_start = (x, y);
                SetCapture(hwnd);
                return LRESULT(0);
            }

            // 检查 8 控制点缩放
            for (i, hr) in st.handle_rects().iter().enumerate() {
                if (x as f32) >= hr.left - 3.0 && (x as f32) <= hr.right + 3.0 && (y as f32) >= hr.top - 3.0 && (y as f32) <= hr.bottom + 3.0 {
                    st.drag = DragAction::Resizing(i as u8);
                    st.drag_orig_sel = st.normalized_sel();
                    SetCapture(hwnd);
                    return LRESULT(0);
                }
            }

            let (sx0, sy0, sx1, sy1) = st.normalized_sel();
            if x >= sx0 && x <= sx1 && y >= sy0 && y <= sy1 {
                let lx = (x - sx0) as f32;
                let ly = (y - sy0) as f32;
                st.commit_typing_text();
                match st.annot.tool {
                    AnnotTool::None => {
                        st.drag = DragAction::MovingSel;
                        st.drag_start = (x, y);
                        st.drag_orig_sel = (sx0, sy0, sx1, sy1);
                        SetCapture(hwnd);
                    }
                    AnnotTool::StepNumber => {
                        st.annot.place_step_at(lx, ly);
                    }
                    AnnotTool::Text => {
                        st.typing_text = Some((lx, ly, String::new()));
                    }
                    AnnotTool::Rect => {
                        st.drag = DragAction::Drawing;
                        st.annot.draft = Some(AnnotShape::Rect {
                            x0: lx, y0: ly, x1: lx, y1: ly,
                            color: st.annot.active_color(),
                            stroke: st.annot.active_stroke(),
                        });
                        SetCapture(hwnd);
                    }
                    AnnotTool::Arrow => {
                        st.drag = DragAction::Drawing;
                        st.annot.draft = Some(AnnotShape::Arrow {
                            x0: lx, y0: ly, x1: lx, y1: ly,
                            color: st.annot.active_color(),
                            stroke: st.annot.active_stroke(),
                        });
                        SetCapture(hwnd);
                    }
                    AnnotTool::Highlighter => {
                        st.drag = DragAction::Drawing;
                        st.annot.draft = Some(AnnotShape::Highlighter {
                            points: vec![(lx, ly)],
                            color: st.annot.active_color(),
                            width: st.annot.active_stroke() * 5.0,
                        });
                        SetCapture(hwnd);
                    }
                    AnnotTool::Mosaic => {
                        st.drag = DragAction::Drawing;
                        st.annot.draft = Some(AnnotShape::Redact {
                            x0: lx, y0: ly, x1: lx, y1: ly,
                            kind: st.annot.redact_kind,
                        });
                        SetCapture(hwnd);
                    }
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let was = st.drag;
            st.drag = DragAction::None;
            let _ = ReleaseCapture();
            match was {
                DragAction::Selecting => {
                    let dx = (st.sel_x1 - st.sel_x0).abs();
                    let dy = (st.sel_y1 - st.sel_y0).abs();
                    if dx < 6 && dy < 6 {
                        // 单击未拖拽 -> 锁定当前磁吸窗口矩形！
                        st.sel_x0 = st.hover_snap.left;
                        st.sel_y0 = st.hover_snap.top;
                        st.sel_x1 = st.hover_snap.right;
                        st.sel_y1 = st.hover_snap.bottom;
                    }
                    st.has_selection = true;
                    if st.immediate_scroll_mode {
                        st.finish_start_scroll_capture();
                        return LRESULT(0);
                    }
                }
                DragAction::Drawing => {
                    if let Some(d) = st.annot.draft.take() {
                        st.annot.push_shape(d);
                    }
                }
                _ => {}
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            if st.has_selection && st.annot.tool == AnnotTool::None {
                st.finish_copy();
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            if st.has_selection {
                // 右键取消当前选区，重新磁吸；无选区时右键直接退出截图
                st.has_selection = false;
                st.annot.clear();
                st.typing_text = None;
                let _ = InvalidateRect(Some(hwnd), None, false);
            } else {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some((_, _, txt)) = &mut st.typing_text {
                if let Some(ch) = char::from_u32(wparam.0 as u32) {
                    if !ch.is_control() {
                        txt.push(ch);
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            let ctrl = key_down(VK_CONTROL.0 as i32);
            let shift = key_down(VK_SHIFT.0 as i32);

            if st.typing_text.is_some() {
                if vk == VK_RETURN.0 {
                    st.commit_typing_text();
                } else if vk == VK_ESCAPE.0 {
                    st.typing_text = None;
                } else if vk == VK_BACK.0 {
                    if let Some((_, _, t)) = &mut st.typing_text {
                        t.pop();
                    }
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }

            if vk == VK_ESCAPE.0 {
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
            if ctrl && vk == b'Z' as u16 {
                st.annot.undo();
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            if ctrl && vk == b'Y' as u16 {
                st.annot.redo();
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            if vk == VK_RETURN.0 || (ctrl && vk == b'C' as u16) {
                st.finish_copy();
                return LRESULT(0);
            }
            if ctrl && vk == b'S' as u16 {
                st.finish_save();
                return LRESULT(0);
            }
            if vk == b'C' as u16 {
                // 截屏中按 C 键直接复制当前光标色号并静默退出
                let px = st.cursor_x.clamp(0, st.desktop.width as i32 - 1) as u32;
                let py = st.cursor_y.clamp(0, st.desktop.height as i32 - 1) as u32;
                let idx = ((py * st.desktop.width + px) * 4) as usize;
                let hex = format!(
                    "#{:02X}{:02X}{:02X}",
                    st.desktop.data[idx + 2],
                    st.desktop.data[idx + 1],
                    st.desktop.data[idx]
                );
                copy_text_to_clipboard(&hex);
                st.notify_owner_toast(&format!("已复制屏幕色号 {hex}"));
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
            if st.has_selection {
                match vk {
                    x if x == b'T' as u16 => { st.finish_pin_sticky(); return LRESULT(0); }
                    x if x == b'B' as u16 => { st.finish_beautify_copy(); return LRESULT(0); }
                    x if x == b'O' as u16 => { st.finish_ocr(); return LRESULT(0); }
                    // 方向键 1px 像素微调（Shift+方向键微调右下边界尺寸）
                    x if x == VK_LEFT.0 => {
                        if shift { st.sel_x1 -= 1; } else { st.sel_x0 -= 1; st.sel_x1 -= 1; }
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                    x if x == VK_RIGHT.0 => {
                        if shift { st.sel_x1 += 1; } else { st.sel_x0 += 1; st.sel_x1 += 1; }
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                    x if x == VK_UP.0 => {
                        if shift { st.sel_y1 -= 1; } else { st.sel_y0 -= 1; st.sel_y1 -= 1; }
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                    x if x == VK_DOWN.0 => {
                        if shift { st.sel_y1 += 1; } else { st.sel_y0 += 1; st.sel_y1 += 1; }
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// MARK: - 2. 独立无边框置顶多贴图窗口（StickyWindow：支持同时并存多张）

struct StickyWindowState {
    owner_hwnd: HWND,
    hwnd: HWND,
    image: BgraBuffer,
    theme: ThemeMode,
    beautify_preset: BeautifyPreset,
    scale: f32,
    opacity: u8,
    dragging: bool,
    drag_start_screen: POINT,
    drag_orig_rect: RECT,
    ocr_result: Option<Arc<OcrResult>>,
    toast: Option<(String, Instant)>,

    d2d: ID2D1Factory,
    #[allow(dead_code)]
    dwrite: IDWriteFactory,
    rt: Option<ID2D1HwndRenderTarget>,
    bmp: Option<ID2D1Bitmap>,
    fmt_caption: IDWriteTextFormat,
}

const STICKY_MENU_COPY: usize = 7101;
const STICKY_MENU_BEAUTIFY: usize = 7102;
const STICKY_MENU_OCR: usize = 7103;
const STICKY_MENU_OPEN_MAIN: usize = 7104;
const STICKY_MENU_SAVE: usize = 7105;
const STICKY_MENU_CLOSE: usize = 7106;

pub fn spawn_sticky_window(
    owner_hwnd: HWND,
    image: BgraBuffer,
    screen_x: i32,
    screen_y: i32,
    theme: ThemeMode,
    beautify_preset: BeautifyPreset,
) -> Option<HWND> {
    let hinst = unsafe { GetModuleHandleW(None).ok()? };
    let cls = wide_z("DachuiStickyPinClass");
    let wc = WNDCLASSW {
        style: CS_DBLCLKS,
        lpfnWndProc: Some(sticky_wnd_proc),
        hInstance: hinst.into(),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: PCWSTR(cls.as_ptr()),
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&wc);
    }

    let w = (image.width as i32).max(80);
    let h = (image.height as i32).max(60);
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            PCWSTR(cls.as_ptr()),
            PCWSTR(wide_z("大锤贴图").as_ptr()),
            WS_POPUP | WS_VISIBLE,
            screen_x,
            screen_y,
            w,
            h,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .ok()?
    };

    unsafe {
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
    }
    apply_dwm_attributes(hwnd, theme.is_dark());

    let d2d: ID2D1Factory =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok()? };
    let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()? };
    let fam = wide_z("Microsoft YaHei UI");
    let loc = wide_z("zh-CN");
    let fmt_caption = unsafe {
        let tf = dwrite
            .CreateTextFormat(
                PCWSTR(fam.as_ptr()),
                None,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                12.0,
                PCWSTR(loc.as_ptr()),
            )
            .ok()?;
        let _ = tf.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
        let _ = tf.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        tf
    };

    let st = Box::new(StickyWindowState {
        owner_hwnd,
        hwnd,
        image,
        theme,
        beautify_preset,
        scale: 1.0,
        opacity: 255,
        dragging: false,
        drag_start_screen: POINT::default(),
        drag_orig_rect: RECT::default(),
        ocr_result: None,
        toast: None,
        d2d,
        dwrite,
        rt: None,
        bmp: None,
        fmt_caption,
    });

    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(st) as isize);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
    Some(hwnd)
}

impl StickyWindowState {
    fn show_toast(&mut self, msg: &str) {
        self.toast = Some((msg.to_string(), Instant::now()));
        unsafe {
            let _ = SetTimer(Some(self.hwnd), 77, 1900, None);
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn render(&mut self) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let w = (rc.right - rc.left).max(1) as u32;
        let h = (rc.bottom - rc.top).max(1) as u32;

        if self.rt.is_none() {
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let hp = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd: self.hwnd,
                pixelSize: D2D_SIZE_U { width: w, height: h },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            if let Ok(rt) = unsafe { self.d2d.CreateHwndRenderTarget(&props, &hp) } {
                let bp = D2D1_BITMAP_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                };
                if let Ok(bmp) = unsafe {
                    rt.CreateBitmap(
                        D2D_SIZE_U { width: self.image.width, height: self.image.height },
                        Some(self.image.data.as_ptr() as *const _),
                        self.image.width * 4,
                        &bp,
                    )
                } {
                    self.bmp = Some(bmp);
                }
                self.rt = Some(rt);
            }
        } else if let Some(rt) = &self.rt {
            let sz = unsafe { rt.GetPixelSize() };
            if sz.width != w || sz.height != h {
                unsafe {
                    let _ = rt.Resize(&D2D_SIZE_U { width: w, height: h });
                }
            }
        }

        let Some(rt) = self.rt.clone() else { return };
        let pal = palette(self.theme);
        let wf = w as f32;
        let hf = h as f32;

        unsafe {
            rt.BeginDraw();
            if let Some(bmp) = &self.bmp {
                rt.DrawBitmap(
                    bmp,
                    Some(&d2d_rect(0.0, 0.0, wf, hf)),
                    1.0,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }
            // 克制 1px 冰晶蓝细边框标识置顶贴图状态
            if let Ok(bd) = rt.CreateSolidColorBrush(&rgba(0x3AA2FF, 0.65), None) {
                rt.DrawRectangle(&d2d_rect(0.5, 0.5, wf - 0.5, hf - 0.5), &bd, 1.5, None);
            }
            // 若已识别 OCR，绘出轻高亮词框
            if let Some(ocr) = &self.ocr_result {
                let sx = wf / self.image.width.max(1) as f32;
                let sy = hf / self.image.height.max(1) as f32;
                if let (Ok(fill), Ok(line)) = (
                    rt.CreateSolidColorBrush(&rgba(0x3AA2FF, 0.18), None),
                    rt.CreateSolidColorBrush(&rgba(0x3AA2FF, 0.55), None),
                ) {
                    for l in &ocr.lines {
                        for wb in &l.words {
                            let wr = d2d_rect(wb.x * sx, wb.y * sy, (wb.x + wb.w) * sx, (wb.y + wb.h) * sy);
                            rt.FillRectangle(&wr, &fill);
                            rt.DrawRectangle(&wr, &line, 1.0, None);
                        }
                    }
                }
            }
            if let Some((msg, _)) = &self.toast {
                let tw = (msg.chars().count() as f32 * 11.0 + 28.0).min(wf - 16.0);
                let tr = d2d_rect((wf - tw) * 0.5, hf - 38.0, (wf + tw) * 0.5, hf - 10.0);
                if let Ok(bg) = rt.CreateSolidColorBrush(&pal.float_bg, None) {
                    rt.FillRoundedRectangle(&rrect(tr, RADIUS_BUTTON), &bg);
                }
                if let Ok(br) = rt.CreateSolidColorBrush(&pal.text_primary, None) {
                    let ws = wide_slice(msg);
                    rt.DrawText(&ws, &self.fmt_caption, &tr, &br, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                }
            }
            let _ = rt.EndDraw(None, None);
        }
    }

    fn run_ocr_copy(&mut self) {
        match recognize_bgra_offline(&self.image) {
            Ok(res) => {
                if res.full_text.is_empty() {
                    self.show_toast("未检测到文字");
                } else {
                    copy_text_to_clipboard(&res.full_text);
                    let cnt = res.full_text.chars().filter(|c| !c.is_whitespace()).count();
                    self.ocr_result = Some(Arc::new(res));
                    self.show_toast(&format!("OCR 已复制 {cnt} 字"));
                }
            }
            Err(e) => self.show_toast(&e),
        }
    }

    fn open_in_main(&self) {
        if self.owner_hwnd.0.is_null() {
            return;
        }
        let boxed = Box::into_raw(Box::new(self.image.clone()));
        unsafe {
            let _ = PostMessageW(
                Some(self.owner_hwnd),
                WM_APP_OPEN_IMAGE_BUF,
                WPARAM(boxed as usize),
                LPARAM(0),
            );
        }
    }
}

unsafe extern "system" fn sticky_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut StickyWindowState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            st.render();
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == 77 {
                st.toast = None;
                let _ = KillTimer(Some(hwnd), 77);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            st.dragging = true;
            let _ = GetCursorPos(&mut st.drag_start_screen);
            let _ = GetWindowRect(hwnd, &mut st.drag_orig_rect);
            SetCapture(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if st.dragging {
                let mut cur = POINT::default();
                let _ = GetCursorPos(&mut cur);
                let dx = cur.x - st.drag_start_screen.x;
                let dy = cur.y - st.drag_start_screen.y;
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    st.drag_orig_rect.left + dx,
                    st.drag_orig_rect.top + dy,
                    0,
                    0,
                    SWP_NOSIZE,
                );
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if st.dragging {
                st.dragging = false;
                let _ = ReleaseCapture();
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            st.open_in_main();
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = hiword_i16(wparam.0 as isize);
            if key_down(VK_CONTROL.0 as i32) {
                let next = (st.opacity as i16 + if delta > 0 { 18 } else { -18 }).clamp(77, 255) as u8;
                st.opacity = next;
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), next, LWA_ALPHA);
                st.show_toast(&format!("透明度 {}%", ((next as f32 / 255.0) * 100.0).round() as u32));
            } else {
                let factor = if delta > 0 { 1.10 } else { 0.91 };
                st.scale = (st.scale * factor).clamp(0.25, 4.0);
                let nw = ((st.image.width as f32 * st.scale).round() as i32).max(60);
                let nh = ((st.image.height as f32 * st.scale).round() as i32).max(40);
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, nw, nh, SWP_NOMOVE);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            if let Ok(hmenu) = CreatePopupMenu() {
                let items = [
                    (STICKY_MENU_COPY, "复制图像 (Ctrl+C)"),
                    (STICKY_MENU_BEAUTIFY, "一键套壳复制 (B)"),
                    (STICKY_MENU_OCR, "离线 OCR 提字 (O)"),
                    (STICKY_MENU_OPEN_MAIN, "在大锤看图主窗打开"),
                    (STICKY_MENU_SAVE, "另存为 PNG..."),
                ];
                for (id, label) in items {
                    let w = wide_z(label);
                    let _ = AppendMenuW(hmenu, MF_STRING, id, PCWSTR(w.as_ptr()));
                }
                let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                let cls = wide_z("关闭贴图 (Esc)");
                let _ = AppendMenuW(hmenu, MF_STRING, STICKY_MENU_CLOSE, PCWSTR(cls.as_ptr()));

                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let cmd = TrackPopupMenu(
                    hmenu,
                    TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RIGHTBUTTON | windows::Win32::UI::WindowsAndMessaging::TPM_RETURNCMD,
                    pt.x,
                    pt.y,
                    Some(0),
                    hwnd,
                    None,
                )
                .0 as usize;
                let _ = DestroyMenu(hmenu);
                match cmd {
                    STICKY_MENU_COPY => {
                        copy_bgra_image_to_clipboard(st.image.width, st.image.height, &st.image.data);
                        st.show_toast("已复制贴图");
                    }
                    STICKY_MENU_BEAUTIFY => {
                        let framed = beautify_frame(&st.image, st.beautify_preset);
                        copy_bgra_image_to_clipboard(framed.width, framed.height, &framed.data);
                        st.show_toast("已套壳并复制到剪贴板");
                    }
                    STICKY_MENU_OCR => st.run_ocr_copy(),
                    STICKY_MENU_OPEN_MAIN => st.open_in_main(),
                    STICKY_MENU_SAVE => {
                        if let Some(p) = save_file_dialog(hwnd, "保存贴图", "dachui_pin.png", &[("PNG 图像 (*.png)", "*.png")], "png") {
                            if let Ok(png) = st.image.encode_clean_png() {
                                let _ = std::fs::write(p, png);
                                st.show_toast("已保存 PNG");
                            }
                        }
                    }
                    STICKY_MENU_CLOSE => {
                        let _ = DestroyWindow(hwnd);
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if vk == VK_ESCAPE.0 {
                let _ = DestroyWindow(hwnd);
            } else if vk == b'C' as u16 && key_down(VK_CONTROL.0 as i32) {
                copy_bgra_image_to_clipboard(st.image.width, st.image.height, &st.image.data);
                st.show_toast("已复制贴图");
            } else if vk == b'O' as u16 {
                st.run_ocr_copy();
            } else if vk == b'B' as u16 {
                let framed = beautify_frame(&st.image, st.beautify_preset);
                copy_bgra_image_to_clipboard(framed.width, framed.height, &framed.data);
                st.show_toast("已套壳并复制");
            } else if vk == 0xDB {
                st.opacity = (st.opacity as i16 - 24).clamp(77, 255) as u8;
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), st.opacity, LWA_ALPHA);
            } else if vk == 0xDD {
                st.opacity = (st.opacity as i16 + 24).clamp(77, 255) as u8;
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), st.opacity, LWA_ALPHA);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// MARK: - 3. 滚动长截图侧边悬浮控制台（实时去重拼接 + 自动滚屏 / 手动滚轮）

struct ScrollCaptureState {
    owner_hwnd: HWND,
    hwnd: HWND,
    cap_x: i32,
    cap_y: i32,
    cap_w: i32,
    cap_h: i32,
    theme: ThemeMode,
    stitcher: Option<ScrollStitcher>,
    auto_scrolling: bool,
    no_change_ticks: u32,
    d2d: ID2D1Factory,
    #[allow(dead_code)]
    dwrite: IDWriteFactory,
    rt: Option<ID2D1HwndRenderTarget>,
    fmt_body: IDWriteTextFormat,
    fmt_mono: IDWriteTextFormat,
}

pub fn launch_scroll_capture(
    owner_hwnd: HWND,
    cap_x: i32,
    cap_y: i32,
    cap_w: i32,
    cap_h: i32,
    theme: ThemeMode,
    _beautify_preset: BeautifyPreset,
) {
    let Some(first) = capture_screen_rect(cap_x, cap_y, cap_w, cap_h) else {
        return;
    };
    let hinst = unsafe {
        let Ok(h) = GetModuleHandleW(None) else { return };
        h
    };
    let cls = wide_z("DachuiScrollCaptureBarClass");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(scroll_bar_wnd_proc),
        hInstance: hinst.into(),
        hCursor: unsafe { LoadCursorW(None, IDC_HAND).unwrap_or_default() },
        lpszClassName: PCWSTR(cls.as_ptr()),
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&wc);
    }

    let bar_w = 246;
    let bar_h = 152;
    let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
    let bar_x = if cap_x + cap_w + 14 + bar_w <= vx + vw {
        cap_x + cap_w + 14
    } else {
        (cap_x - bar_w - 14).max(vx + 10)
    };
    let bar_y = cap_y.max(20);

    let Ok(hwnd) = (unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            PCWSTR(cls.as_ptr()),
            PCWSTR(wide_z("大锤长截图").as_ptr()),
            WS_POPUP | WS_VISIBLE,
            bar_x,
            bar_y,
            bar_w,
            bar_h,
            None,
            None,
            Some(hinst.into()),
            None,
        )
    }) else {
        return;
    };
    apply_dwm_attributes(hwnd, theme.is_dark());

    let Ok(d2d) = (unsafe { D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }) else {
        return;
    };
    let Ok(dwrite) = (unsafe { DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED) }) else {
        return;
    };
    let fam_b = wide_z("Microsoft YaHei UI");
    let fam_m = wide_z("Consolas");
    let loc = wide_z("zh-CN");
    let Ok(fmt_body) = (unsafe {
        dwrite.CreateTextFormat(PCWSTR(fam_b.as_ptr()), None, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, 13.0, PCWSTR(loc.as_ptr()))
    }) else { return };
    let Ok(fmt_mono) = (unsafe {
        dwrite.CreateTextFormat(PCWSTR(fam_m.as_ptr()), None, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, 12.0, PCWSTR(loc.as_ptr()))
    }) else { return };
    unsafe {
        let _ = fmt_body.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
        let _ = fmt_body.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        let _ = fmt_mono.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
        let _ = fmt_mono.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
    }

    let st = Box::new(ScrollCaptureState {
        owner_hwnd,
        hwnd,
        cap_x,
        cap_y,
        cap_w,
        cap_h,
        theme,
        stitcher: Some(ScrollStitcher::new(&first)),
        auto_scrolling: false,
        no_change_ticks: 0,
        d2d,
        dwrite,
        rt: None,
        fmt_body,
        fmt_mono,
    });
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(st) as isize);
        let _ = SetTimer(Some(hwnd), 88, 220, None);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

impl ScrollCaptureState {
    fn sample_and_stitch(&mut self) {
        if let Some(frame) = capture_screen_rect(self.cap_x, self.cap_y, self.cap_w, self.cap_h) {
            if let Some(st) = &mut self.stitcher {
                let added = st.append_frame(&frame);
                if added > 0 {
                    self.no_change_ticks = 0;
                    unsafe {
                        let _ = InvalidateRect(Some(self.hwnd), None, false);
                    }
                } else if self.auto_scrolling {
                    self.no_change_ticks += 1;
                    if self.no_change_ticks >= 4 {
                        // 连续 4 次无新增高度 -> 已滚到底部，自动停止滚屏
                        self.auto_scrolling = false;
                        unsafe {
                            let _ = InvalidateRect(Some(self.hwnd), None, false);
                        }
                    }
                }
            }
        }
        if self.auto_scrolling {
            // 温和发送向下滚轮事件驱动下方窗口滚动
            let input = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: 0,
                        dy: 0,
                        mouseData: (-240i32) as u32,
                        dwFlags: MOUSEEVENTF_WHEEL,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            unsafe {
                let _ = SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
            }
        }
    }

    fn finish_and_deliver(&mut self) {
        if let Some(stitcher) = self.stitcher.take() {
            let final_buf = stitcher.into_buffer();
            copy_bgra_image_to_clipboard(final_buf.width, final_buf.height, &final_buf.data);
            if !self.owner_hwnd.0.is_null() {
                let boxed = Box::into_raw(Box::new(final_buf));
                unsafe {
                    let _ = PostMessageW(
                        Some(self.owner_hwnd),
                        WM_APP_OPEN_IMAGE_BUF,
                        WPARAM(boxed as usize),
                        LPARAM(0),
                    );
                }
            }
        }
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    fn render(&mut self) {
        let mut rc = RECT::default();
        unsafe { let _ = GetClientRect(self.hwnd, &mut rc); }
        let w = (rc.right - rc.left).max(1) as u32;
        let h = (rc.bottom - rc.top).max(1) as u32;
        if self.rt.is_none() {
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let hp = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd: self.hwnd,
                pixelSize: D2D_SIZE_U { width: w, height: h },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            self.rt = unsafe { self.d2d.CreateHwndRenderTarget(&props, &hp).ok() };
        }
        let Some(rt) = self.rt.clone() else { return };
        let pal = palette(self.theme);
        let wf = w as f32;
        let hf = h as f32;
        let (sw, sh, frames) = self
            .stitcher
            .as_ref()
            .map(|s| (s.width, s.height, s.frames_merged))
            .unwrap_or((0, 0, 0));

        unsafe {
            rt.BeginDraw();
            rt.Clear(Some(&pal.float_bg));
            if let Ok(bd) = rt.CreateSolidColorBrush(&pal.border_strong, None) {
                rt.DrawRectangle(&d2d_rect(0.5, 0.5, wf - 0.5, hf - 0.5), &bd, 1.0, None);
            }
            let title = wide_slice("滚动长截图 · 滚动鼠标自动拼接");
            let stats = wide_slice(&format!("{sw} × {sh} px · 已拼接 {frames} 帧"));
            if let Ok(tp) = rt.CreateSolidColorBrush(&pal.text_primary, None) {
                rt.DrawText(&title, &self.fmt_body, &d2d_rect(10.0, 12.0, wf - 10.0, 36.0), &tp, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            }
            if let Ok(ts) = rt.CreateSolidColorBrush(&pal.accent, None) {
                rt.DrawText(&stats, &self.fmt_mono, &d2d_rect(10.0, 38.0, wf - 10.0, 62.0), &ts, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            }

            // 按钮 1：自动滚屏
            let b_auto = d2d_rect(14.0, 72.0, wf - 14.0, 102.0);
            if let Ok(bg) = rt.CreateSolidColorBrush(&if self.auto_scrolling { pal.accent_soft } else { pal.subtle_bg }, None) {
                rt.FillRoundedRectangle(&rrect(b_auto, RADIUS_BUTTON), &bg);
            }
            let auto_lbl = wide_slice(if self.auto_scrolling { "停止自动滚屏" } else { "自动向下滚屏" });
            if let Ok(fg) = rt.CreateSolidColorBrush(&if self.auto_scrolling { pal.accent } else { pal.text_primary }, None) {
                rt.DrawText(&auto_lbl, &self.fmt_body, &b_auto, &fg, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            }

            // 按钮 2：取消 / 完成
            let b_cancel = d2d_rect(14.0, 110.0, wf * 0.5 - 5.0, 140.0);
            let b_done = d2d_rect(wf * 0.5 + 5.0, 110.0, wf - 14.0, 140.0);
            if let Ok(bg) = rt.CreateSolidColorBrush(&pal.subtle_bg, None) {
                rt.FillRoundedRectangle(&rrect(b_cancel, RADIUS_BUTTON), &bg);
            }
            if let Ok(bg) = rt.CreateSolidColorBrush(&pal.primary_btn_bg, None) {
                rt.FillRoundedRectangle(&rrect(b_done, RADIUS_BUTTON), &bg);
            }
            if let Ok(fg) = rt.CreateSolidColorBrush(&pal.text_primary, None) {
                rt.DrawText(&wide_slice("取消"), &self.fmt_body, &b_cancel, &fg, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            }
            if let Ok(fg) = rt.CreateSolidColorBrush(&pal.on_accent, None) {
                rt.DrawText(&wide_slice("完成并复制"), &self.fmt_body, &b_done, &fg, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            }
            let _ = rt.EndDraw(None, None);
        }
    }
}

unsafe extern "system" fn scroll_bar_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ScrollCaptureState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            st.render();
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == 88 {
                st.sample_and_stitch();
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = loword_i16(lparam.0) as f32;
            let y = hiword_i16(lparam.0) as f32;
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let wf = (rc.right - rc.left) as f32;
            if y >= 72.0 && y <= 102.0 {
                st.auto_scrolling = !st.auto_scrolling;
                st.no_change_ticks = 0;
                let _ = InvalidateRect(Some(hwnd), None, false);
            } else if y >= 110.0 && y <= 140.0 {
                if x < wf * 0.5 {
                    let _ = DestroyWindow(hwnd);
                } else {
                    st.finish_and_deliver();
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 {
                let _ = DestroyWindow(hwnd);
            } else if wparam.0 as u16 == VK_RETURN.0 {
                st.finish_and_deliver();
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), 88);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_picker_prefers_smallest_child_inside_frontmost_window() {
        let full = SnapRect { left: 0, top: 0, right: 1920, bottom: 1080, is_child: false };
        let rects = vec![
            SnapRect { left: 100, top: 100, right: 900, bottom: 700, is_child: false },
            SnapRect { left: 120, top: 140, right: 420, bottom: 300, is_child: true },
            SnapRect { left: 0, top: 0, right: 1920, bottom: 1080, is_child: false },
        ];
        // Inside child control -> snaps to child control
        let hit_child = pick_best_snap_rect(&rects, 200, 200, full);
        assert_eq!(hit_child, rects[1]);
        // Outside child but inside front window -> snaps to front window
        let hit_win = pick_best_snap_rect(&rects, 600, 500, full);
        assert_eq!(hit_win, rects[0]);
        // Outside all -> falls back to full desktop
        let hit_bg = pick_best_snap_rect(&rects, 1800, 50, full);
        assert_eq!(hit_bg, full);
    }
}
