//! 纯原生 Direct2D + DirectWrite 高帧率渲染管线（零 WebView / 零 Emoji / 零外网 CDN）
#![allow(unsafe_op_in_unsafe_fn)]
//!
//! 严格对齐 XinHammer Windows Design System v6.1：
//! - 柔和深炭色（#111111）+ 浅色大气层渐变 #D4E7FF -> #EAF3FF -> #F7F9FC
//! - 40px 一体无边框标题栏 + Win11 原生右上 ─ □ ✕ 三键（46×40px，关闭悬停 #C42B1C）
//! - 100% 纯单色线性矢量图标（1.5–1.75px 圆头描边）
//! - 字体底线 >= 12px，等宽数值 tabular-nums，图片原画保持锐利 0px 直角

use crate::config::{BeautifyPreset, HotkeyAction};
use crate::engine::{CacheEntry, DecodedImage, ImageEngine};
use crate::exif::ImageMeta;
use crate::state::{AppState, CommandId, SettingsTab, WheelMode};
use crate::tray::GlobalHotkeyStatus;
use crate::theme::{
    CAPTION_BTN_WIDTH, CAPTION_RESERVED_RIGHT, COMMAND_PALETTE_WIDTH, FOCUS_RING_WIDTH,
    FONT_BODY_DIP, FONT_HERO_DIP, FONT_MIN_DIP, FONT_SECTION_DIP, FONT_TITLE_DIP, Palette,
    RADIUS_BUTTON, RADIUS_DRAWER, RADIUS_KEYCAP, RADIUS_WINDOW, SNAP_NARROW_WIDTH, TITLEBAR_HEIGHT,
    palette, rgba,
};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE,
    D2D1_ARC_SIZE_SMALL, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_BITMAP_PROPERTIES, D2D1_CAP_STYLE_ROUND,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_LINE_JOIN_ROUND, D2D1_PRESENT_OPTIONS_NONE,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
    D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE, D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory,
    ID2D1HwndRenderTarget, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TEXT_RANGE, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory, IDWriteFactory,
    IDWriteTextFormat, IDWriteTypography,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows::core::PCWSTR;
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitId {
    None,
    CaptionMinimize,
    CaptionMaximize,
    CaptionClose,
    TitleThemeBtn,
    TitleExifBtn,
    TitleSettingsBtn,
    TitlePaletteBtn,
    ExifResizeGrip,
    ExifCloseBtn,
    ExifCopyPathBtn,
    CapsulePrev,
    CapsuleNext,
    CapsuleZoomToggle,
    #[allow(dead_code)]
    CapsuleRotateCcw,
    CapsuleRotateCw,
    CapsuleFavorite,
    CapsuleArena,
    CapsulePin,
    CapsuleEyedropper,
    CapsuleExif,
    CapsuleDelete,
    EmptyOpenFile,
    EmptyOpenFolder,
    ToastUndo,
    ToastEmptyTrash,
    PaletteRow(usize),
    ContextMenuRow(usize),
    PinOpacityDown,
    PinOpacityUp,
    PinUnpin,
    PinClose,
    ArenaPickLeft,
    ArenaPickRight,
    OcrCopyAll,
    OcrClose,
    BeautifyPresetBtn(BeautifyPreset),
    BeautifyCopy,
    BeautifySave,
    BeautifyClose,
    SettingsBackdrop,
    SettingsClose,
    SettingsTabHotkeys,
    SettingsTabGeneral,
    SettingsHotkeyBtn(HotkeyAction),
    SettingsResetHotkeys,
    SettingsToggleAutostart,
    SettingsToggleCloseToTray,
    SettingsHideToTray,
    SettingsForceExit,
    SettingsThemeDark,
    SettingsThemeLight,
    SettingsWheelZoom,
    SettingsWheelNav,
    SettingsBeautify(BeautifyPreset),
    SettingsOpenDefaultApps,
}

#[derive(Debug, Clone, Copy)]
pub struct HitBox {
    pub id: HitId,
    pub rect: D2D_RECT_F,
    pub focusable: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct StageRects {
    pub stage: D2D_RECT_F,
    pub left_pane: D2D_RECT_F,
    pub right_pane: D2D_RECT_F,
}

/// 单个菜单项定义
#[derive(Debug, Clone, Copy)]
pub struct ContextAction {
    pub id: CommandId,
    pub label: &'static str,
    pub shortcut: &'static str,
    pub danger: bool,
    pub separator_before: bool,
}

pub const CONTEXT_ACTIONS: &[ContextAction] = &[
    ContextAction { id: CommandId::CopyImage, label: "复制图像", shortcut: "Ctrl+C", danger: false, separator_before: false },
    ContextAction { id: CommandId::ToggleEyedropper, label: "吸色取色", shortcut: "E", danger: false, separator_before: false },
    ContextAction { id: CommandId::ToggleArena, label: "擂台双图对比", shortcut: "C", danger: false, separator_before: true },
    ContextAction { id: CommandId::ToggleExif, label: "图像信息与 EXIF", shortcut: "I", danger: false, separator_before: false },
    ContextAction { id: CommandId::TogglePin, label: "桌面图钉置顶", shortcut: "P", danger: false, separator_before: false },
    ContextAction { id: CommandId::RotateCw, label: "顺时针旋转 90°", shortcut: "R", danger: false, separator_before: true },
    ContextAction { id: CommandId::ToggleFavorite, label: "收藏 / 取消收藏", shortcut: "F", danger: false, separator_before: false },
    ContextAction { id: CommandId::ToggleTheme, label: "切换深色 / 浅色", shortcut: "T", danger: false, separator_before: false },
    ContextAction { id: CommandId::OpenFile, label: "打开图片...", shortcut: "Ctrl+O", danger: false, separator_before: true },
    ContextAction { id: CommandId::OpenFolder, label: "打开文件夹...", shortcut: "Ctrl+Shift+O", danger: false, separator_before: false },
    ContextAction { id: CommandId::DeleteCurrent, label: "移出当前图", shortcut: "X", danger: true, separator_before: true },
];

pub struct Renderer {
    hwnd: HWND,
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    rt: Option<ID2D1HwndRenderTarget>,
    stroke_15: ID2D1StrokeStyle,
    stroke_175: ID2D1StrokeStyle,
    typography_tabular: Option<IDWriteTypography>,

    // DirectWrite 字体样式（全端严格 >= 12px）
    fmt_title: IDWriteTextFormat,
    fmt_body: IDWriteTextFormat,
    fmt_body_bold: IDWriteTextFormat,
    fmt_body_center: IDWriteTextFormat,
    fmt_caption: IDWriteTextFormat,
    fmt_caption_center: IDWriteTextFormat,
    fmt_mono: IDWriteTextFormat,
    fmt_mono_center: IDWriteTextFormat,
    fmt_mono_right: IDWriteTextFormat,
    fmt_hero: IDWriteTextFormat,
    fmt_section: IDWriteTextFormat,
    #[allow(dead_code)]
    fmt_wrap_body: IDWriteTextFormat,

    // GPU 位图缓存（最多保留 6 张热图）
    bitmaps: HashMap<PathBuf, ID2D1Bitmap>,
    bitmap_order: VecDeque<PathBuf>,

    // 当前帧布局与命中热区
    pub dpi_scale: f32,
    pub width_dip: f32,
    pub height_dip: f32,
    pub hits: Vec<HitBox>,
    pub stage_rects: StageRects,
    pub hovered_hit: HitId,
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

fn rect(l: f32, t: f32, r: f32, b: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: l, top: t, right: r, bottom: b }
}

fn rrect(r: D2D_RECT_F, rad: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad }
}

pub fn rect_contains(r: D2D_RECT_F, x: f32, y: f32) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

pub fn middle_truncate_path(path: &str, max_chars: usize) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= max_chars || max_chars < 10 {
        return path.to_string();
    }
    // 优先完整保留末尾文件名（含前置分隔符），再保留盘符/头部目录
    if let Some(sep_idx) = chars.iter().rposition(|&c| c == '\\' || c == '/') {
        let tail_len = chars.len() - sep_idx; // e.g. "\01_harbor_sunset.jpg"
        if tail_len + 4 <= max_chars {
            let keep_head = max_chars - 1 - tail_len;
            let mut out = String::with_capacity(max_chars + 4);
            for &c in &chars[..keep_head] {
                out.push(c);
            }
            out.push('…');
            for &c in &chars[sep_idx..] {
                out.push(c);
            }
            return out;
        }
    }
    let keep_head = (max_chars - 1) * 4 / 10;
    let keep_tail = max_chars - 1 - keep_head;
    let mut out = String::with_capacity(max_chars + 4);
    for &c in &chars[..keep_head] {
        out.push(c);
    }
    out.push('…');
    for &c in &chars[chars.len() - keep_tail..] {
        out.push(c);
    }
    out
}

unsafe fn pick_installed_font<'a>(dwrite: &IDWriteFactory, candidates: &[&'a str], fallback: &'a str) -> &'a str {
    let mut coll = None;
    if dwrite.GetSystemFontCollection(&mut coll, false).is_ok() {
        if let Some(c) = coll {
            for &name in candidates {
                let w = wide_z(name);
                let mut idx = 0u32;
                let mut exists = windows::core::BOOL(0);
                if c.FindFamilyName(PCWSTR(w.as_ptr()), &mut idx, &mut exists).is_ok() && exists.as_bool() {
                    return name;
                }
            }
        }
    }
    fallback
}

pub fn window_dpi_scale(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi >= 72 { dpi as f32 / 96.0 } else { 1.0 }
}

impl Renderer {
    pub fn try_new(hwnd: HWND) -> Option<Self> {
        unsafe {
            let d2d: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok()?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?;

            let sp = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 10.0,
                ..Default::default()
            };
            let stroke_15 = d2d.CreateStrokeStyle(&sp, None).ok()?;
            let stroke_175 = d2d.CreateStrokeStyle(&sp, None).ok()?;

            let typography_tabular = dwrite.CreateTypography().ok().inspect(|t| {
                let _ = t.AddFontFeature(DWRITE_FONT_FEATURE {
                    nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                    parameter: 1,
                });
            });

            let make_fmt = |family: &str, weight, size: f32, align, palign, wrap: bool| -> Option<IDWriteTextFormat> {
                let fam = wide_z(family);
                let loc = wide_z("zh-CN");
                let fmt = dwrite
                    .CreateTextFormat(
                        PCWSTR(fam.as_ptr()),
                        None,
                        weight,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        size.max(FONT_MIN_DIP),
                        PCWSTR(loc.as_ptr()),
                    )
                    .ok()?;
                let _ = fmt.SetTextAlignment(align);
                let _ = fmt.SetParagraphAlignment(palign);
                if wrap {
                    let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
                } else {
                    let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    let trim = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    let _ = fmt.SetTrimming(&trim, None);
                }
                Some(fmt)
            };

            // 优先使用支持真实 600 SemiBold 连续字重轴的本机系统字体，彻底避免 YaHei 600 回退到 700 粗体
            let heading_font = pick_installed_font(
                &dwrite,
                &["Noto Sans SC", "Segoe UI Variable Display", "Microsoft YaHei UI"],
                "Microsoft YaHei UI",
            );
            let body_font = pick_installed_font(
                &dwrite,
                &["Segoe UI Variable Text", "Microsoft YaHei UI"],
                "Microsoft YaHei UI",
            );
            let mono_font = pick_installed_font(
                &dwrite,
                &["Cascadia Mono", "Consolas"],
                "Consolas",
            );

            let fmt_title = make_fmt(
                heading_font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                FONT_TITLE_DIP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?;
            let fmt_body = make_fmt(
                body_font,
                DWRITE_FONT_WEIGHT_REGULAR,
                FONT_BODY_DIP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?;
            let fmt_body_bold = make_fmt(
                heading_font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                FONT_BODY_DIP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?;
            let fmt_body_center = make_fmt(
                heading_font,
                DWRITE_FONT_WEIGHT_MEDIUM,
                FONT_BODY_DIP,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?;
            let fmt_caption = make_fmt(
                body_font,
                DWRITE_FONT_WEIGHT_REGULAR,
                FONT_MIN_DIP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?;
            let fmt_caption_center = make_fmt(
                heading_font,
                DWRITE_FONT_WEIGHT_MEDIUM,
                FONT_MIN_DIP,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?;
            let fmt_mono = make_fmt(
                mono_font,
                DWRITE_FONT_WEIGHT_REGULAR,
                FONT_MIN_DIP + 0.5,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?;
            let fmt_mono_center = make_fmt(
                mono_font,
                DWRITE_FONT_WEIGHT_MEDIUM,
                FONT_MIN_DIP,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?;
            let fmt_mono_right = make_fmt(
                mono_font,
                DWRITE_FONT_WEIGHT_REGULAR,
                FONT_MIN_DIP + 0.5,
                DWRITE_TEXT_ALIGNMENT_TRAILING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?;
            let fmt_hero = make_fmt(
                heading_font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                FONT_HERO_DIP,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?;
            let fmt_section = make_fmt(
                heading_font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                FONT_SECTION_DIP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?;
            let fmt_wrap_body = make_fmt(
                body_font,
                DWRITE_FONT_WEIGHT_REGULAR,
                FONT_MIN_DIP + 0.5,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                true,
            )?;

            Some(Self {
                hwnd,
                d2d,
                dwrite,
                rt: None,
                stroke_15,
                stroke_175,
                typography_tabular,
                fmt_title,
                fmt_body,
                fmt_body_bold,
                fmt_body_center,
                fmt_caption,
                fmt_caption_center,
                fmt_mono,
                fmt_mono_center,
                fmt_mono_right,
                fmt_hero,
                fmt_section,
                fmt_wrap_body,
                bitmaps: HashMap::new(),
                bitmap_order: VecDeque::new(),
                dpi_scale: window_dpi_scale(hwnd),
                width_dip: 1280.0,
                height_dip: 800.0,
                hits: Vec::new(),
                stage_rects: StageRects {
                    stage: rect(0.0, 0.0, 1280.0, 800.0),
                    left_pane: rect(0.0, 0.0, 640.0, 800.0),
                    right_pane: rect(640.0, 0.0, 1280.0, 800.0),
                },
                hovered_hit: HitId::None,
            })
        }
    }

    pub fn discard_resources(&mut self) {
        self.bitmaps.clear();
        self.bitmap_order.clear();
        self.rt = None;
    }

    /// 隐藏到后台托盘时释放全部 Direct2D 位图显存，仅保留轻巧窗口框架
    pub fn clear_bitmap_cache(&mut self) {
        self.bitmaps.clear();
        self.bitmap_order.clear();
    }

    fn ensure_rt(&mut self) -> Option<ID2D1HwndRenderTarget> {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        let w_px = (rc.right - rc.left).max(1) as u32;
        let h_px = (rc.bottom - rc.top).max(1) as u32;
        let scale = window_dpi_scale(self.hwnd);
        self.dpi_scale = scale;
        self.width_dip = w_px as f32 / scale;
        self.height_dip = h_px as f32 / scale;

        if let Some(rt) = &self.rt {
            let sz = unsafe { rt.GetPixelSize() };
            if sz.width != w_px || sz.height != h_px {
                unsafe {
                    let _ = rt.Resize(&D2D_SIZE_U { width: w_px, height: h_px });
                }
            }
            unsafe {
                rt.SetDpi(scale * 96.0, scale * 96.0);
            }
            return Some(rt.clone());
        }

        let props = D2D1_RENDER_TARGET_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: scale * 96.0,
            dpiY: scale * 96.0,
            ..Default::default()
        };
        let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd: self.hwnd,
            pixelSize: D2D_SIZE_U { width: w_px, height: h_px },
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        let rt = unsafe { self.d2d.CreateHwndRenderTarget(&props, &hwnd_props).ok()? };
        unsafe {
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
        }
        self.rt = Some(rt.clone());
        Some(rt)
    }

    fn get_or_upload_bitmap(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        path: &Path,
        img: &DecodedImage,
    ) -> Option<ID2D1Bitmap> {
        if let Some(bmp) = self.bitmaps.get(path) {
            return Some(bmp.clone());
        }
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        let bmp = unsafe {
            rt.CreateBitmap(
                D2D_SIZE_U {
                    width: img.width,
                    height: img.height,
                },
                Some(img.bgra_premul.as_ptr() as *const _),
                img.width * 4,
                &props,
            )
            .ok()?
        };
        if self.bitmap_order.len() >= 6 {
            if let Some(old) = self.bitmap_order.pop_front() {
                self.bitmaps.remove(&old);
            }
        }
        let pb = path.to_path_buf();
        self.bitmaps.insert(pb.clone(), bmp.clone());
        self.bitmap_order.push_back(pb);
        Some(bmp)
    }

    pub fn hit_test(&self, x_dip: f32, y_dip: f32) -> HitId {
        for hb in self.hits.iter().rev() {
            if rect_contains(hb.rect, x_dip, y_dip) {
                return hb.id;
            }
        }
        HitId::None
    }

    pub fn focusable_hits(&self) -> Vec<HitBox> {
        self.hits.iter().copied().filter(|h| h.focusable).collect()
    }

    /// 计算单图在给定视口内的渲染矩形（DIP）以及当前有效缩放倍率
    pub fn compute_image_layout(
        pane: D2D_RECT_F,
        img_w: u32,
        img_h: u32,
        rot_quarters: u8,
        fit_mode: bool,
        zoom: f32,
        pan_x: f32,
        pan_y: f32,
        pad_dip: f32,
    ) -> (D2D_RECT_F, f32) {
        let (rw, rh) = if rot_quarters % 2 == 1 {
            (img_h.max(1) as f32, img_w.max(1) as f32)
        } else {
            (img_w.max(1) as f32, img_h.max(1) as f32)
        };
        let pw = (pane.right - pane.left - pad_dip * 2.0).max(16.0);
        let ph = (pane.bottom - pane.top - pad_dip * 2.0).max(16.0);
        let fit_scale = (pw / rw).min(ph / rh).min(1.0_f32.max((pw / rw).min(ph / rh)));
        // 适应窗口：若图比窗口大则缩至贴合，若小图则按 100% 居中不糊，或者在极小窗下贴合
        let fit_zoom = (pw / rw).min(ph / rh).min(2.0);
        let eff_zoom = if fit_mode {
            if rw <= pw && rh <= ph { 1.0 } else { fit_zoom.min(fit_scale) }
        } else {
            zoom.clamp(0.05, 32.0)
        };
        let dw = rw * eff_zoom;
        let dh = rh * eff_zoom;
        let cx = (pane.left + pane.right) * 0.5 + pan_x;
        let cy = (pane.top + pane.bottom) * 0.5 + pan_y;
        (rect(cx - dw * 0.5, cy - dh * 0.5, cx + dw * 0.5, cy + dh * 0.5), eff_zoom)
    }

    pub fn render(&mut self, state: &AppState, engine: &ImageEngine, is_maximized: bool) {
        let Some(rt) = self.ensure_rt() else { return };
        let pal = palette(state.theme);
        let w = self.width_dip;
        let h = self.height_dip;
        self.hits.clear();

        let top_bar_h = if state.pin_mode { 0.0 } else { TITLEBAR_HEIGHT };
        let drawer_w = if state.exif_open && !state.pin_mode {
            // 半屏/窄屏下自动限宽，保证主舞台永不挤压变形、零横向溢出
            state.exif_width.min((w * 0.44).max(200.0))
        } else {
            0.0
        };
        let stage = rect(0.0, top_bar_h, (w - drawer_w).max(80.0), h);
        let mid_x = (stage.left + stage.right) * 0.5;
        self.stage_rects = StageRects {
            stage,
            left_pane: rect(stage.left, stage.top, mid_x - 1.0, stage.bottom),
            right_pane: rect(mid_x + 1.0, stage.top, stage.right, stage.bottom),
        };

        // 预先查出需绘制的图像，避免渲染中途借用冲突（套壳预览时优先展示套壳内存图）
        let cur_path = if state.beautify.active {
            state.beautify.virtual_path.clone().or_else(|| state.current_path().cloned())
        } else {
            state.current_path().cloned()
        };
        let cur_entry = cur_path.as_ref().and_then(|p| engine.get_cached(p));

        let arena_left_path = if state.arena_active {
            state.items.get(state.arena_defender).cloned()
        } else {
            None
        };
        let arena_right_path = if state.arena_active {
            state.items.get(state.arena_challenger).cloned()
        } else {
            None
        };
        let arena_left_entry = arena_left_path.as_ref().and_then(|p| engine.get_cached(p));
        let arena_right_entry = arena_right_path.as_ref().and_then(|p| engine.get_cached(p));

        // 上传所需 GPU 位图
        let cur_bmp = match (&cur_path, &cur_entry) {
            (Some(p), Some(CacheEntry::Ready(img))) => self.get_or_upload_bitmap(&rt, p, img),
            _ => None,
        };
        let left_bmp = match (&arena_left_path, &arena_left_entry) {
            (Some(p), Some(CacheEntry::Ready(img))) => self.get_or_upload_bitmap(&rt, p, img),
            _ => None,
        };
        let right_bmp = match (&arena_right_path, &arena_right_entry) {
            (Some(p), Some(CacheEntry::Ready(img))) => self.get_or_upload_bitmap(&rt, p, img),
            _ => None,
        };

        unsafe {
            rt.BeginDraw();
            rt.SetTransform(&Matrix3x2::identity());

            // 1. 主画布底色（深色纯中性 #111111；浅色顶部大气层柔和渐变 #D4E7FF -> #EAF3FF -> #F7F9FC）
            self.draw_canvas_background(&rt, &pal, w, h, top_bar_h);

            // 2. 主看图舞台（空态 / 擂台双图 / 单图 / 坏图兜底）
            let mut active_zoom_pct: u32 = 100;
            let mut active_meta: Option<ImageMeta> = None;

            if state.items.is_empty() {
                self.draw_empty_state(&rt, &pal, stage);
            } else if state.arena_active {
                let (z_pct, meta_l) = self.draw_arena_stage(
                    &rt,
                    &pal,
                    state,
                    arena_left_path.as_deref(),
                    arena_left_entry.as_ref(),
                    left_bmp.as_ref(),
                    arena_right_path.as_deref(),
                    arena_right_entry.as_ref(),
                    right_bmp.as_ref(),
                );
                active_zoom_pct = z_pct;
                active_meta = meta_l;
            } else if let Some(path) = cur_path.as_deref() {
                let (z_pct, meta) = self.draw_single_stage(
                    &rt,
                    &pal,
                    state,
                    stage,
                    path,
                    cur_entry.as_ref(),
                    cur_bmp.as_ref(),
                );
                active_zoom_pct = z_pct;
                active_meta = meta;
            }

            // 3. 40px 一体无边框标题栏（图钉模式下隐藏）
            if !state.pin_mode {
                self.draw_titlebar(&rt, &pal, state, w, is_maximized, active_meta.as_ref());
            } else {
                self.draw_pin_overlay(&rt, &pal, state, w);
            }

            // 4. 右侧可无级调宽 EXIF 信息抽屉（I 键）
            if state.exif_open && !state.pin_mode {
                let drawer_rect = rect(w - drawer_w, top_bar_h, w, h);
                let display_path = if state.arena_active {
                    arena_left_path.as_deref()
                } else {
                    cur_path.as_deref()
                };
                self.draw_exif_drawer(
                    &rt,
                    &pal,
                    state,
                    drawer_rect,
                    display_path,
                    active_meta.as_ref(),
                );
            }

            // 5. 极简悬浮底控胶囊（OCR / 套壳模式切换为各自极简专用底条，普通看图维持 1 秒淡出隐身胶囊）
            if state.ocr_overlay.is_some() && !state.pin_mode && !state.palette.open {
                self.draw_ocr_action_bar(&rt, &pal, state, stage);
            } else if state.beautify.active && !state.pin_mode && !state.palette.open {
                self.draw_beautify_bar(&rt, &pal, state, stage);
            } else if !state.items.is_empty()
                && !state.pin_mode
                && !state.palette.open
                && state.capsule_alpha > 0.02
            {
                self.draw_floating_capsule(
                    &rt,
                    &pal,
                    state,
                    stage,
                    active_zoom_pct,
                    cur_path.as_deref(),
                );
            }

            // 6. 底部撤销 / 轻反馈胶囊
            if let Some(toast) = &state.toast {
                self.draw_toast_capsule(&rt, &pal, state, stage, toast);
            }

            // 7. E 键吸色放大镜准星
            if state.eyedropper.active {
                self.draw_eyedropper_loupe(&rt, &pal, state, w, h);
            }

            // 8. 自定义实底右键菜单
            if state.context_menu.open {
                self.draw_context_menu(&rt, &pal, state, w, h);
            }

            // 9. Ctrl+K 0ms 命令面板
            if state.palette.open {
                self.draw_command_palette(&rt, &pal, state, w, h);
            }

            // 9.5 Ctrl+, / 顶栏齿轮 / 托盘 极简设置与全快捷键自定义浮层
            if state.settings.open {
                self.draw_settings_panel(&rt, &pal, state, w, h);
            }

            // 10. 2px 主题色 Tab 键盘焦点环
            if let Some(fidx) = state.focused_button {
                let focusables = self.focusable_hits();
                if let Some(hb) = focusables.get(fidx) {
                    if let Ok(br) = rt.CreateSolidColorBrush(&pal.accent, None) {
                        let fr = rect(
                            hb.rect.left - 2.0,
                            hb.rect.top - 2.0,
                            hb.rect.right + 2.0,
                            hb.rect.bottom + 2.0,
                        );
                        rt.DrawRoundedRectangle(&rrect(fr, RADIUS_BUTTON + 2.0), &br, FOCUS_RING_WIDTH, None);
                    }
                }
            }

            // 11. 图钉模式极淡 1px 轮廓边，方便分辨浮窗边界
            if state.pin_mode {
                if let Ok(br) = rt.CreateSolidColorBrush(&pal.border_strong, None) {
                    rt.DrawRectangle(&rect(0.5, 0.5, w - 0.5, h - 0.5), &br, 1.0, None);
                }
            }

            let hr = rt.EndDraw(None, None);
            if hr.is_err() {
                self.discard_resources();
            }
        }
    }

    unsafe fn draw_canvas_background(
        &self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        w: f32,
        h: f32,
        top_bar_h: f32,
    ) {
        if pal.is_dark {
            rt.Clear(Some(&pal.stage_bg));
        } else {
            // 浅色底层大气层柔和渐变 #D4E7FF -> #EAF3FF -> #F7F9FC（仅在顶部柔过渡，主舞台保持纯净清透）
            rt.Clear(Some(&pal.stage_bg));
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: pal.canvas_top },
                D2D1_GRADIENT_STOP { position: 0.24, color: pal.canvas_mid },
                D2D1_GRADIENT_STOP { position: 0.55, color: pal.canvas_bottom },
                D2D1_GRADIENT_STOP { position: 1.0, color: pal.canvas_bottom },
            ];
            if let Ok(stop_col) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
                let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: pt(w * 0.5, top_bar_h),
                    endPoint: pt(w * 0.5, h),
                };
                if let Ok(gbrush) = rt.CreateLinearGradientBrush(&props, None, &stop_col) {
                    rt.FillRectangle(&rect(0.0, top_bar_h, w, h), &gbrush);
                }
            }
        }
    }

    // MARK: - 40px 一体无边框标题栏

    unsafe fn draw_titlebar(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        state: &AppState,
        w: f32,
        is_maximized: bool,
        meta: Option<&ImageMeta>,
    ) {
        let bar = rect(0.0, 0.0, w, TITLEBAR_HEIGHT);
        if let Ok(bg) = rt.CreateSolidColorBrush(&pal.titlebar_bg, None) {
            rt.FillRectangle(&bar, &bg);
        }
        if let Ok(hl) = rt.CreateSolidColorBrush(&pal.hairline, None) {
            rt.DrawLine(pt(0.0, TITLEBAR_HEIGHT - 0.5), pt(w, TITLEBAR_HEIGHT - 0.5), &hl, 1.0, None);
        }

        // 1. 最左上角：纯瓷白微立体 Squircle（~28% 圆角比）应用图标 + 「大锤看图」
        let icon_r = rect(12.0, 9.0, 34.0, 31.0);
        self.draw_app_squircle_icon(rt, icon_r, pal.is_dark);

        let title_x = 42.0;
        let title_w = 66.0;
        self.draw_text(
            rt,
            "大锤看图",
            &self.fmt_title,
            rect(title_x, 0.0, title_x + title_w, TITLEBAR_HEIGHT),
            pal.text_primary,
        );

        // 2. 右侧预留 >= 152px 给 Win11 原生三键，左侧放置极简外观与信息快捷图标
        let caption_left = w - CAPTION_BTN_WIDTH * 3.0;
        let min_r = rect(caption_left, 0.0, caption_left + CAPTION_BTN_WIDTH, TITLEBAR_HEIGHT);
        let max_r = rect(min_r.right, 0.0, min_r.right + CAPTION_BTN_WIDTH, TITLEBAR_HEIGHT);
        let cls_r = rect(max_r.right, 0.0, w, TITLEBAR_HEIGHT);

        self.push_hit(HitId::CaptionMinimize, min_r, false);
        self.push_hit(HitId::CaptionMaximize, max_r, false);
        self.push_hit(HitId::CaptionClose, cls_r, false);

        // 右侧轻量操作按钮区（位于预留 152px 安全区以左）
        let mut cursor_right = w - CAPTION_RESERVED_RIGHT - 4.0;

        // 齿轮设置按钮（随处可进，0 图空态同样可点击，720px Snap 零溢出）
        let settings_btn = rect(cursor_right - 32.0, 5.0, cursor_right, 35.0);
        self.push_hit(HitId::TitleSettingsBtn, settings_btn, true);
        self.draw_icon_button(rt, pal, settings_btn, HitId::TitleSettingsBtn, state.settings.open, |s, r, col| {
            s.icon_settings(rt, r, col);
        });
        cursor_right -= 36.0;

        // EXIF 抽屉开关按钮
        let exif_btn = rect(cursor_right - 32.0, 5.0, cursor_right, 35.0);
        self.push_hit(HitId::TitleExifBtn, exif_btn, true);
        self.draw_icon_button(rt, pal, exif_btn, HitId::TitleExifBtn, state.exif_open, |s, r, col| {
            s.icon_info(rt, r, col);
        });
        cursor_right -= 36.0;

        // 深浅色切换按钮
        let theme_btn = rect(cursor_right - 32.0, 5.0, cursor_right, 35.0);
        self.push_hit(HitId::TitleThemeBtn, theme_btn, true);
        self.draw_icon_button(rt, pal, theme_btn, HitId::TitleThemeBtn, false, |s, r, col| {
            s.icon_theme(rt, r, col, pal.is_dark);
        });
        cursor_right -= 38.0;

        // Ctrl+K 命令面板胶囊按钮（宽屏 >= 640px 显示键帽，窄屏缩为纯搜索图标防溢出）
        if w >= SNAP_NARROW_WIDTH {
            let k_btn = rect(cursor_right - 74.0, 6.0, cursor_right, 34.0);
            self.push_hit(HitId::TitlePaletteBtn, k_btn, true);
            let hovered = self.hovered_hit == HitId::TitlePaletteBtn;
            let bg = if state.palette.open {
                pal.accent_soft
            } else if hovered {
                pal.subtle_hover
            } else {
                pal.subtle_bg
            };
            if let Ok(b) = rt.CreateSolidColorBrush(&bg, None) {
                rt.FillRoundedRectangle(&rrect(k_btn, RADIUS_BUTTON), &b);
            }
            if let Ok(bd) = rt.CreateSolidColorBrush(&pal.hairline, None) {
                rt.DrawRoundedRectangle(&rrect(k_btn, RADIUS_BUTTON), &bd, 1.0, None);
            }
            self.icon_search(rt, rect(k_btn.left + 8.0, k_btn.top + 6.0, k_btn.left + 22.0, k_btn.bottom - 6.0), pal.text_secondary);
            self.draw_text_tabular(
                rt,
                "Ctrl+K",
                &self.fmt_mono_center,
                rect(k_btn.left + 22.0, k_btn.top, k_btn.right - 4.0, k_btn.bottom),
                pal.text_secondary,
            );
            cursor_right -= 82.0;
        } else {
            let k_btn = rect(cursor_right - 32.0, 5.0, cursor_right, 35.0);
            self.push_hit(HitId::TitlePaletteBtn, k_btn, true);
            self.draw_icon_button(rt, pal, k_btn, HitId::TitlePaletteBtn, state.palette.open, |s, r, col| {
                s.icon_search(rt, r, col);
            });
            cursor_right -= 38.0;
        }

        // 3. 中间极简当前文件与序号（自动根据剩余宽度裁切，绝不与左右冲突）
        let meta_left = title_x + title_w + 10.0;
        let meta_right = (cursor_right - 10.0).max(meta_left);
        if meta_right - meta_left > 60.0 && !state.items.is_empty() {
            let file_label = if state.arena_active {
                format!(
                    "擂台对比 · {} 张候选中",
                    state.items.len()
                )
            } else {
                let idx_str = format!("{} / {}", state.current_index + 1, state.items.len());
                let name = state
                    .current_path()
                    .and_then(|p| p.file_name())
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let dims = meta
                    .filter(|m| m.width > 0 && m.height > 0)
                    .map(|m| format!(" · {}×{}", m.width, m.height))
                    .unwrap_or_default();
                if meta_right - meta_left < 220.0 {
                    format!("{idx_str} · {name}")
                } else {
                    format!("{idx_str} · {name}{dims}")
                }
            };
            self.draw_text(
                rt,
                &file_label,
                &self.fmt_caption,
                rect(meta_left, 0.0, meta_right, TITLEBAR_HEIGHT),
                pal.text_secondary,
            );
        }

        // 4. Win11 原生三键绘制（最小化 ─ / 最大化 □ / 关闭 ✕）
        self.draw_caption_button(rt, pal, min_r, HitId::CaptionMinimize, false, |rt, cx, cy, col| {
            if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
                rt.DrawLine(pt(cx - 5.0, cy), pt(cx + 5.0, cy), &b, 1.1, None);
            }
        });
        self.draw_caption_button(rt, pal, max_r, HitId::CaptionMaximize, false, |rt, cx, cy, col| {
            if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
                if is_maximized {
                    rt.DrawRectangle(&rect(cx - 5.0, cy - 3.0, cx + 3.0, cy + 5.0), &b, 1.1, None);
                    rt.DrawLine(pt(cx - 3.0, cy - 5.0), pt(cx + 5.0, cy - 5.0), &b, 1.1, None);
                    rt.DrawLine(pt(cx + 5.0, cy - 5.0), pt(cx + 5.0, cy + 3.0), &b, 1.1, None);
                } else {
                    rt.DrawRectangle(&rect(cx - 4.5, cy - 4.5, cx + 4.5, cy + 4.5), &b, 1.1, None);
                }
            }
        });
        self.draw_caption_button(rt, pal, cls_r, HitId::CaptionClose, true, |rt, cx, cy, col| {
            if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
                rt.DrawLine(pt(cx - 4.5, cy - 4.5), pt(cx + 4.5, cy + 4.5), &b, 1.15, Some(&self.stroke_15));
                rt.DrawLine(pt(cx + 4.5, cy - 4.5), pt(cx - 4.5, cy + 4.5), &b, 1.15, Some(&self.stroke_15));
            }
        });
    }

    unsafe fn draw_caption_button<F>(
        &self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        r: D2D_RECT_F,
        id: HitId,
        is_close: bool,
        draw_glyph: F,
    ) where
        F: FnOnce(&ID2D1HwndRenderTarget, f32, f32, D2D1_COLOR_F),
    {
        let hovered = self.hovered_hit == id;
        let glyph_col = if hovered && is_close {
            if let Ok(b) = rt.CreateSolidColorBrush(&pal.win_close_hover, None) {
                rt.FillRectangle(&r, &b);
            }
            rgba(0xFFFFFF, 1.0)
        } else {
            if hovered {
                if let Ok(b) = rt.CreateSolidColorBrush(&pal.hover_overlay, None) {
                    rt.FillRectangle(&r, &b);
                }
            }
            pal.text_primary
        };
        let cx = (r.left + r.right) * 0.5;
        let cy = (r.top + r.bottom) * 0.5;
        draw_glyph(rt, cx, cy, glyph_col);
    }

    /// 纯瓷白微立体 Squircle（~28% 圆角比）应用图标（与 assets/app-icon.ico 100% 同源）
    unsafe fn draw_app_squircle_icon(
        &self,
        rt: &ID2D1HwndRenderTarget,
        r: D2D_RECT_F,
        is_dark: bool,
    ) {
        let size = (r.right - r.left).min(r.bottom - r.top);
        let rad = size * 0.28;
        // 纯瓷白底板
        if let Ok(white) = rt.CreateSolidColorBrush(&rgba(0xFFFFFF, 1.0), None) {
            rt.FillRoundedRectangle(&rrect(r, rad), &white);
        }
        // 轻微边界描边
        let border_c = if is_dark { rgba(0xFFFFFF, 0.16) } else { rgba(0x0F172A, 0.12) };
        if let Ok(bd) = rt.CreateSolidColorBrush(&border_c, None) {
            rt.DrawRoundedRectangle(&rrect(r, rad), &bd, 0.8, None);
        }
        // 居中蓝金微缩镜头物件（~72% 占比）
        let pad = size * 0.14;
        let inner = rect(r.left + pad, r.top + pad, r.right - pad, r.bottom - pad);
        let irad = (inner.right - inner.left) * 0.26;
        if let Ok(blue) = rt.CreateSolidColorBrush(&rgba(0x1574EE, 1.0), None) {
            rt.FillRoundedRectangle(&rrect(inner, irad), &blue);
        }
        let cx = (r.left + r.right) * 0.5;
        let cy = (r.top + r.bottom) * 0.5;
        let lens_r = size * 0.20;
        if let Ok(dark_glass) = rt.CreateSolidColorBrush(&rgba(0x0F182A, 1.0), None) {
            rt.FillEllipse(&D2D1_ELLIPSE { point: pt(cx, cy), radiusX: lens_r, radiusY: lens_r }, &dark_glass);
        }
        if let Ok(gold) = rt.CreateSolidColorBrush(&rgba(0xF5D487, 1.0), None) {
            rt.DrawEllipse(&D2D1_ELLIPSE { point: pt(cx, cy), radiusX: lens_r, radiusY: lens_r }, &gold, 1.6, None);
            // 左上高光小点
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: pt(cx - lens_r * 0.35, cy - lens_r * 0.35),
                    radiusX: 1.3,
                    radiusY: 1.3,
                },
                &gold,
            );
        }
    }

    // MARK: - 主看图舞台（单图 / 擂台双图 / 空态 / 坏图）

    unsafe fn draw_single_stage(
        &self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        state: &AppState,
        stage: D2D_RECT_F,
        path: &Path,
        entry: Option<&CacheEntry>,
        bmp: Option<&ID2D1Bitmap>,
    ) -> (u32, Option<ImageMeta>) {
        match entry {
            Some(CacheEntry::Ready(img)) => {
                let rot = state.rotation_of(path);
                let pad = if state.pin_mode { 0.0 } else { 20.0 };
                let (dest, eff_zoom) = Self::compute_image_layout(
                    stage,
                    img.width,
                    img.height,
                    rot,
                    state.fit_mode,
                    state.zoom,
                    state.pan_x,
                    state.pan_y,
                    pad,
                );
                if let Some(b) = bmp {
                    self.draw_rotated_bitmap(rt, stage, b, dest, rot, eff_zoom, state.eyedropper.active);
                }
                // 离线 OCR 划字叠层（仅在开启 OCR 时渲染克制半透明词框与划字选框）
                if let Some(ocr_ov) = &state.ocr_overlay {
                    self.draw_ocr_word_boxes(rt, pal, stage, dest, eff_zoom, ocr_ov);
                }
                // 收藏状态在右上角展示极克制单色金星标记（无背景干扰）
                if state.is_favorite(path) && !state.pin_mode {
                    let sr = rect(stage.right - 44.0, stage.top + 16.0, stage.right - 16.0, stage.top + 44.0);
                    if let Ok(bg) = rt.CreateSolidColorBrush(&pal.float_bg, None) {
                        rt.FillRoundedRectangle(&rrect(sr, RADIUS_BUTTON), &bg);
                    }
                    if let Ok(hl) = rt.CreateSolidColorBrush(&pal.hairline, None) {
                        rt.DrawRoundedRectangle(&rrect(sr, RADIUS_BUTTON), &hl, 1.0, None);
                    }
                    self.icon_star(rt, rect(sr.left + 6.0, sr.top + 6.0, sr.right - 6.0, sr.bottom - 6.0), pal.warning, true);
                }
                ((eff_zoom * 100.0).round() as u32, Some(img.meta.clone()))
            }
            Some(CacheEntry::Failed { meta, reason }) => {
                self.draw_corrupt_placeholder(rt, pal, stage, &meta.file_name, reason);
                (100, Some(meta.clone()))
            }
            None => {
                // 正在异步解码极简克制提示
                self.draw_text(rt, "正在载入图像...", &self.fmt_body_center, stage, pal.text_muted);
                (100, Some(ImageMeta::from_path_basic(path)))
            }
        }
    }

    unsafe fn draw_arena_stage(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        state: &AppState,
        left_path: Option<&Path>,
        left_entry: Option<&CacheEntry>,
        left_bmp: Option<&ID2D1Bitmap>,
        right_path: Option<&Path>,
        right_entry: Option<&CacheEntry>,
        right_bmp: Option<&ID2D1Bitmap>,
    ) -> (u32, Option<ImageMeta>) {
        let lp = self.stage_rects.left_pane;
        let rp = self.stage_rects.right_pane;
        let st = self.stage_rects.stage;
        let mid_x = (st.left + st.right) * 0.5;

        // 1px 中性极细中线分割左右擂台
        if let Ok(hl) = rt.CreateSolidColorBrush(&pal.border_strong, None) {
            rt.DrawLine(pt(mid_x, st.top), pt(mid_x, st.bottom), &hl, 1.0, None);
        }

        let mut zoom_pct = 100u32;
        let mut left_meta = None;

        // 左侧守擂图
        if let Some(p) = left_path {
            match left_entry {
                Some(CacheEntry::Ready(img)) => {
                    let rot = state.rotation_of(p);
                    let (dest, ez) = Self::compute_image_layout(
                        lp,
                        img.width,
                        img.height,
                        rot,
                        state.fit_mode,
                        state.zoom,
                        state.pan_x,
                        state.pan_y,
                        18.0,
                    );
                    zoom_pct = (ez * 100.0).round() as u32;
                    left_meta = Some(img.meta.clone());
                    if let Some(b) = left_bmp {
                        self.draw_rotated_bitmap(rt, lp, b, dest, rot, ez, state.eyedropper.active);
                    }
                }
                Some(CacheEntry::Failed { meta, reason }) => {
                    left_meta = Some(meta.clone());
                    self.draw_corrupt_placeholder(rt, pal, lp, &meta.file_name, reason);
                }
                None => {
                    self.draw_text(rt, "正在载入...", &self.fmt_body_center, lp, pal.text_muted);
                }
            }
            let name = p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            self.draw_arena_badge(rt, pal, lp, "1", "守擂", &name, true, HitId::ArenaPickLeft);
        }

        // 右侧攻擂图（100% 同步缩放平移）
        if let Some(p) = right_path {
            match right_entry {
                Some(CacheEntry::Ready(img)) => {
                    let rot = state.rotation_of(p);
                    let (dest, ez) = Self::compute_image_layout(
                        rp,
                        img.width,
                        img.height,
                        rot,
                        state.fit_mode,
                        state.zoom,
                        state.pan_x,
                        state.pan_y,
                        18.0,
                    );
                    if let Some(b) = right_bmp {
                        self.draw_rotated_bitmap(rt, rp, b, dest, rot, ez, state.eyedropper.active);
                    }
                }
                Some(CacheEntry::Failed { meta, reason }) => {
                    self.draw_corrupt_placeholder(rt, pal, rp, &meta.file_name, reason);
                }
                None => {
                    self.draw_text(rt, "正在载入...", &self.fmt_body_center, rp, pal.text_muted);
                }
            }
            let name = p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            self.draw_arena_badge(rt, pal, rp, "2", "攻擂", &name, false, HitId::ArenaPickRight);
        }

        (zoom_pct, left_meta)
    }

    unsafe fn draw_arena_badge(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        pane: D2D_RECT_F,
        key: &str,
        role: &str,
        filename: &str,
        is_defender: bool,
        hit_id: HitId,
    ) {
        let max_w = (pane.right - pane.left - 32.0).clamp(150.0, 290.0);
        let pill = rect(pane.left + 16.0, pane.top + 14.0, pane.left + 16.0 + max_w, pane.top + 46.0);
        self.push_hit(hit_id, pill, true);

        let hovered = self.hovered_hit == hit_id;
        let bg = if hovered { pal.subtle_hover } else { pal.float_bg };
        if let Ok(b) = rt.CreateSolidColorBrush(&bg, None) {
            rt.FillRoundedRectangle(&rrect(pill, RADIUS_BUTTON + 2.0), &b);
        }
        let border_c = if is_defender { pal.accent } else { pal.border_strong };
        if let Ok(bd) = rt.CreateSolidColorBrush(&border_c, None) {
            rt.DrawRoundedRectangle(&rrect(pill, RADIUS_BUTTON + 2.0), &bd, 1.0, None);
        }

        // 键帽 [1] / [2]
        let kb = rect(pill.left + 6.0, pill.top + 6.0, pill.left + 26.0, pill.bottom - 6.0);
        let kb_bg = if is_defender { pal.primary_btn_bg } else { pal.subtle_bg };
        let kb_fg = if is_defender { pal.on_accent } else { pal.text_primary };
        if let Ok(b) = rt.CreateSolidColorBrush(&kb_bg, None) {
            rt.FillRoundedRectangle(&rrect(kb, RADIUS_KEYCAP), &b);
        }
        self.draw_text_tabular(rt, key, &self.fmt_mono_center, kb, kb_fg);

        // 角色标签
        let role_r = rect(kb.right + 8.0, pill.top, kb.right + 44.0, pill.bottom);
        self.draw_text(
            rt,
            role,
            &self.fmt_caption,
            role_r,
            if is_defender { pal.accent } else { pal.text_primary },
        );

        // 文件名
        let name_r = rect(role_r.right + 4.0, pill.top, pill.right - 10.0, pill.bottom);
        self.draw_text(rt, filename, &self.fmt_caption, name_r, pal.text_secondary);
    }

    unsafe fn draw_rotated_bitmap(
        &self,
        rt: &ID2D1HwndRenderTarget,
        clip_pane: D2D_RECT_F,
        bmp: &ID2D1Bitmap,
        dest: D2D_RECT_F,
        rot_quarters: u8,
        eff_zoom: f32,
        nearest_force: bool,
    ) {
        rt.PushAxisAlignedClip(&clip_pane, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        let interp = if nearest_force || eff_zoom >= 4.0 {
            D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR
        } else {
            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR
        };

        let rot = rot_quarters % 4;
        if rot == 0 {
            // 原画严格保持 0px 锐利直角
            rt.DrawBitmap(bmp, Some(&dest), 1.0, interp, None);
        } else {
            let cx = (dest.left + dest.right) * 0.5;
            let cy = (dest.top + dest.bottom) * 0.5;
            let dw = dest.right - dest.left;
            let dh = dest.bottom - dest.top;
            let (uw, uh) = if rot % 2 == 1 { (dh, dw) } else { (dw, dh) };
            let unrot = rect(cx - uw * 0.5, cy - uh * 0.5, cx + uw * 0.5, cy + uh * 0.5);
            let (c, s) = match rot {
                1 => (0.0_f32, 1.0_f32),
                2 => (-1.0_f32, 0.0_f32),
                _ => (0.0_f32, -1.0_f32),
            };
            let mat = Matrix3x2 {
                M11: c,
                M12: s,
                M21: -s,
                M22: c,
                M31: cx - cx * c + cy * s,
                M32: cy - cx * s - cy * c,
            };
            rt.SetTransform(&mat);
            rt.DrawBitmap(bmp, Some(&unrot), 1.0, interp, None);
            rt.SetTransform(&Matrix3x2::identity());
        }
        rt.PopAxisAlignedClip();
    }

    // MARK: - 空态画布 & 坏图体面兜底

    unsafe fn draw_empty_state(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        stage: D2D_RECT_F,
    ) {
        let cx = (stage.left + stage.right) * 0.5;
        let cy = (stage.top + stage.bottom) * 0.5 - 12.0;

        // 居中纯单色线性相框矢量图标（无多余外框套娃）
        self.icon_photo_large(rt, rect(cx - 28.0, cy - 86.0, cx + 28.0, cy - 30.0), pal.text_muted);

        self.draw_text(
            rt,
            "拖入图片或文件夹即可看图",
            &self.fmt_hero,
            rect(stage.left + 24.0, cy - 14.0, stage.right - 24.0, cy + 20.0),
            pal.text_primary,
        );
        self.draw_text(
            rt,
            "支持 PNG · JPG · WEBP · BMP · GIF · TIFF · 按 Ctrl+K 呼出全部快捷命令",
            &self.fmt_caption_center,
            rect(stage.left + 24.0, cy + 24.0, stage.right - 24.0, cy + 48.0),
            pal.text_secondary,
        );

        // 主行动按钮（冰晶蔚蓝）+ 次行动按钮（简洁实底灰槽）
        let btn_w = 124.0;
        let btn_h = 34.0;
        let gap = 12.0;
        let total_w = btn_w * 2.0 + gap;
        let b1 = rect(cx - total_w * 0.5, cy + 68.0, cx - total_w * 0.5 + btn_w, cy + 68.0 + btn_h);
        let b2 = rect(b1.right + gap, b1.top, b1.right + gap + btn_w, b1.bottom);

        self.push_hit(HitId::EmptyOpenFile, b1, true);
        self.push_hit(HitId::EmptyOpenFolder, b2, true);

        let b1_bg = if self.hovered_hit == HitId::EmptyOpenFile {
            pal.primary_btn_hover
        } else {
            pal.primary_btn_bg
        };
        if let Ok(b) = rt.CreateSolidColorBrush(&b1_bg, None) {
            rt.FillRoundedRectangle(&rrect(b1, RADIUS_BUTTON), &b);
        }
        self.draw_text(rt, "打开图片", &self.fmt_body_center, b1, pal.on_accent);

        let b2_bg = if self.hovered_hit == HitId::EmptyOpenFolder { pal.subtle_hover } else { pal.subtle_bg };
        if let Ok(b) = rt.CreateSolidColorBrush(&b2_bg, None) {
            rt.FillRoundedRectangle(&rrect(b2, RADIUS_BUTTON), &b);
        }
        if let Ok(bd) = rt.CreateSolidColorBrush(&pal.hairline, None) {
            rt.DrawRoundedRectangle(&rrect(b2, RADIUS_BUTTON), &bd, 1.0, None);
        }
        self.draw_text(rt, "打开文件夹", &self.fmt_body_center, b2, pal.text_primary);
    }

    unsafe fn draw_corrupt_placeholder(
        &self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        pane: D2D_RECT_F,
        filename: &str,
        reason: &str,
    ) {
        let cx = (pane.left + pane.right) * 0.5;
        let cy = (pane.top + pane.bottom) * 0.5;
        self.icon_broken_image(rt, rect(cx - 24.0, cy - 68.0, cx + 24.0, cy - 20.0), pal.text_muted);
        self.draw_text(
            rt,
            "无法读取此图片",
            &self.fmt_body_center,
            rect(pane.left + 20.0, cy - 8.0, pane.right - 20.0, cy + 18.0),
            pal.text_primary,
        );
        let sub = format!("{filename} · {reason}");
        self.draw_text(
            rt,
            &sub,
            &self.fmt_caption_center,
            rect(pane.left + 20.0, cy + 20.0, pane.right - 20.0, cy + 42.0),
            pal.text_secondary,
        );
        self.draw_text(
            rt,
            "按 ← / → 切换下一张 · 按 X 移出",
            &self.fmt_caption_center,
            rect(pane.left + 20.0, cy + 46.0, pane.right - 20.0, cy + 68.0),
            pal.text_muted,
        );
    }

    // MARK: - 离线 OCR 原图划字叠层与极简底条 / 高颜值套壳预设底条

    unsafe fn draw_ocr_word_boxes(
        &self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        stage: D2D_RECT_F,
        img_dest: D2D_RECT_F,
        eff_zoom: f32,
        ocr_ov: &crate::state::OcrOverlayState,
    ) {
        rt.PushAxisAlignedClip(&stage, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        let drag_norm = ocr_ov.drag_rect.map(|(x0, y0, x1, y1)| {
            (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1))
        });

        let fill_norm = rt.CreateSolidColorBrush(&rgba(0x3AA2FF, 0.14), None).ok();
        let fill_sel = rt.CreateSolidColorBrush(&rgba(0x3AA2FF, 0.36), None).ok();
        let bd_norm = rt.CreateSolidColorBrush(&rgba(0x3AA2FF, 0.48), None).ok();
        let bd_sel = rt.CreateSolidColorBrush(&pal.accent, None).ok();

        for line in &ocr_ov.result.lines {
            for wb in &line.words {
                let in_sel = drag_norm
                    .map(|(lx, ty, rx, by)| {
                        wb.x + wb.w >= lx && wb.x <= rx && wb.y + wb.h >= ty && wb.y <= by
                    })
                    .unwrap_or(false);
                let wr = rect(
                    img_dest.left + wb.x * eff_zoom,
                    img_dest.top + wb.y * eff_zoom,
                    img_dest.left + (wb.x + wb.w) * eff_zoom,
                    img_dest.top + (wb.y + wb.h) * eff_zoom,
                );
                if let Some(fb) = if in_sel { fill_sel.as_ref() } else { fill_norm.as_ref() } {
                    rt.FillRoundedRectangle(&rrect(wr, 2.0), fb);
                }
                if let Some(bb) = if in_sel { bd_sel.as_ref() } else { bd_norm.as_ref() } {
                    rt.DrawRoundedRectangle(&rrect(wr, 2.0), bb, if in_sel { 1.4 } else { 0.8 }, None);
                }
            }
        }

        if let Some((lx, ty, rx, by)) = drag_norm {
            let sr = rect(
                img_dest.left + lx * eff_zoom,
                img_dest.top + ty * eff_zoom,
                img_dest.left + rx * eff_zoom,
                img_dest.top + by * eff_zoom,
            );
            if let Ok(sf) = rt.CreateSolidColorBrush(&rgba(0x3AA2FF, 0.12), None) {
                rt.FillRectangle(&sr, &sf);
            }
            if let Ok(sb) = rt.CreateSolidColorBrush(&pal.accent, None) {
                rt.DrawRectangle(&sr, &sb, 1.5, None);
            }
        }
        rt.PopAxisAlignedClip();
    }

    unsafe fn draw_ocr_action_bar(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        state: &AppState,
        stage: D2D_RECT_F,
    ) {
        let Some(ocr_ov) = &state.ocr_overlay else { return };
        let lines_n = ocr_ov.result.lines.len();
        let ms = ocr_ov.result.elapsed_ms;
        let info = if ocr_ov.selected_text.is_empty() {
            format!("离线 OCR · 已识别 {lines_n} 行 ({ms}ms) · 拖拽划字即可复制")
        } else {
            let cnt = ocr_ov.selected_text.chars().filter(|c| !c.is_whitespace()).count();
            format!("已选中 {cnt} 字 · 松手或按 Ctrl+C 复制")
        };
        let sw = stage.right - stage.left;
        let text_w = self.measure_text_width(&info, &self.fmt_caption).clamp(180.0, (sw - 220.0).max(160.0));
        let copy_w = 104.0;
        let cls_w = 64.0;
        let total_w = (text_w + copy_w + cls_w + 42.0).min(sw - 24.0);
        let cx = (stage.left + stage.right) * 0.5;
        let bottom_off = if state.toast.is_some() { 68.0 } else { 20.0 };
        let r = rect(cx - total_w * 0.5, stage.bottom - bottom_off - 40.0, cx + total_w * 0.5, stage.bottom - bottom_off);

        if let Ok(bg) = rt.CreateSolidColorBrush(&pal.float_bg, None) {
            rt.FillRoundedRectangle(&rrect(r, RADIUS_DRAWER), &bg);
        }
        if let Ok(bd) = rt.CreateSolidColorBrush(&pal.border_strong, None) {
            rt.DrawRoundedRectangle(&rrect(r, RADIUS_DRAWER), &bd, 1.0, None);
        }

        let cls_r = rect(r.right - cls_w - 6.0, r.top + 5.0, r.right - 6.0, r.bottom - 5.0);
        let copy_r = rect(cls_r.left - copy_w - 6.0, r.top + 5.0, cls_r.left - 6.0, r.bottom - 5.0);
        self.push_hit(HitId::OcrCopyAll, copy_r, true);
        self.push_hit(HitId::OcrClose, cls_r, true);

        let cbg = if self.hovered_hit == HitId::OcrCopyAll { pal.primary_btn_hover } else { pal.primary_btn_bg };
        if let Ok(b) = rt.CreateSolidColorBrush(&cbg, None) {
            rt.FillRoundedRectangle(&rrect(copy_r, RADIUS_BUTTON), &b);
        }
        self.draw_text(rt, "复制全部文字", &self.fmt_caption_center, copy_r, pal.on_accent);

        let xbg = if self.hovered_hit == HitId::OcrClose { pal.subtle_hover } else { pal.subtle_bg };
        if let Ok(b) = rt.CreateSolidColorBrush(&xbg, None) {
            rt.FillRoundedRectangle(&rrect(cls_r, RADIUS_BUTTON), &b);
        }
        self.draw_text(rt, "退出", &self.fmt_caption_center, cls_r, pal.text_primary);

        self.draw_text(rt, &info, &self.fmt_caption, rect(r.left + 14.0, r.top, copy_r.left - 10.0, r.bottom), pal.text_primary);
    }

    unsafe fn draw_beautify_bar(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        state: &AppState,
        stage: D2D_RECT_F,
    ) {
        let presets = [
            BeautifyPreset::IceBlue,
            BeautifyPreset::SoftGray,
            BeautifyPreset::PorcelainWhite,
        ];
        let pw: f32 = 76.0;
        let copy_w: f32 = 88.0;
        let save_w: f32 = 82.0;
        let cls_w: f32 = 56.0;
        let total_w = (pw * 3.0 + copy_w + save_w + cls_w + 56.0).min(stage.right - stage.left - 24.0);
        let cx = (stage.left + stage.right) * 0.5;
        let bottom_off = if state.toast.is_some() { 68.0 } else { 20.0 };
        let r = rect(cx - total_w * 0.5, stage.bottom - bottom_off - 40.0, cx + total_w * 0.5, stage.bottom - bottom_off);

        if let Ok(bg) = rt.CreateSolidColorBrush(&pal.float_bg, None) {
            rt.FillRoundedRectangle(&rrect(r, RADIUS_DRAWER), &bg);
        }
        if let Ok(bd) = rt.CreateSolidColorBrush(&pal.border_strong, None) {
            rt.DrawRoundedRectangle(&rrect(r, RADIUS_DRAWER), &bd, 1.0, None);
        }

        let mut x = r.left + 8.0;
        for p in presets {
            let br = rect(x, r.top + 5.0, x + pw, r.bottom - 5.0);
            let hid = HitId::BeautifyPresetBtn(p);
            self.push_hit(hid, br, true);
            let active = state.beautify.preset == p;
            let bg = if active {
                pal.accent_soft
            } else if self.hovered_hit == hid {
                pal.hover_overlay
            } else {
                pal.subtle_bg
            };
            if let Ok(b) = rt.CreateSolidColorBrush(&bg, None) {
                rt.FillRoundedRectangle(&rrect(br, RADIUS_BUTTON), &b);
            }
            self.draw_text(rt, p.label(), &self.fmt_caption_center, br, if active { pal.accent } else { pal.text_primary });
            x += pw + 6.0;
        }

        x += 6.0;
        let copy_r = rect(x, r.top + 5.0, x + copy_w, r.bottom - 5.0);
        let save_r = rect(copy_r.right + 6.0, r.top + 5.0, copy_r.right + 6.0 + save_w, r.bottom - 5.0);
        let cls_r = rect(save_r.right + 6.0, r.top + 5.0, (save_r.right + 6.0 + cls_w).min(r.right - 6.0), r.bottom - 5.0);

        self.push_hit(HitId::BeautifyCopy, copy_r, true);
        self.push_hit(HitId::BeautifySave, save_r, true);
        self.push_hit(HitId::BeautifyClose, cls_r, true);

        let cbg = if self.hovered_hit == HitId::BeautifyCopy { pal.primary_btn_hover } else { pal.primary_btn_bg };
        if let Ok(b) = rt.CreateSolidColorBrush(&cbg, None) {
            rt.FillRoundedRectangle(&rrect(copy_r, RADIUS_BUTTON), &b);
        }
        self.draw_text(rt, "复制成图", &self.fmt_caption_center, copy_r, pal.on_accent);

        let sbg = if self.hovered_hit == HitId::BeautifySave { pal.subtle_hover } else { pal.subtle_bg };
        if let Ok(b) = rt.CreateSolidColorBrush(&sbg, None) {
            rt.FillRoundedRectangle(&rrect(save_r, RADIUS_BUTTON), &b);
        }
        self.draw_text(rt, "另存 PNG", &self.fmt_caption_center, save_r, pal.text_primary);

        let xbg = if self.hovered_hit == HitId::BeautifyClose { pal.subtle_hover } else { pal.subtle_bg };
        if let Ok(b) = rt.CreateSolidColorBrush(&xbg, None) {
            rt.FillRoundedRectangle(&rrect(cls_r, RADIUS_BUTTON), &b);
        }
        self.draw_text(rt, "退出", &self.fmt_caption_center, cls_r, pal.text_primary);
    }

    // MARK: - 极简悬浮底控胶囊（鼠标静止 1 秒自动淡出）

    unsafe fn draw_floating_capsule(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        state: &AppState,
        stage: D2D_RECT_F,
        zoom_pct: u32,
        cur_path: Option<&Path>,
    ) {
        let alpha = state.capsule_alpha.clamp(0.0, 1.0);
        let sw = stage.right - stage.left;
        let compact = sw < 680.0;
        let ultra_compact = sw < 500.0;

        // 动态计算胶囊总宽度，确保半屏/1/4 屏绝不溢出舞台
        let btn = 30.0;
        let gap = 4.0;
        let zoom_w = 54.0;
        let mut items: Vec<HitId> = vec![
            HitId::CapsulePrev,
            HitId::CapsuleNext,
            HitId::CapsuleZoomToggle,
        ];
        if !ultra_compact {
            items.push(HitId::CapsuleRotateCw);
            items.push(HitId::CapsuleFavorite);
        }
        items.push(HitId::CapsuleArena);
        if !compact {
            items.push(HitId::CapsulePin);
            items.push(HitId::CapsuleEyedropper);
        }
        items.push(HitId::CapsuleExif);
        items.push(HitId::CapsuleDelete);

        let mut content_w = 12.0; // left+right inner pad
        for id in &items {
            content_w += if *id == HitId::CapsuleZoomToggle { zoom_w } else { btn } + gap;
        }
        content_w -= gap;

        let cap_h = 40.0;
        let cx = (stage.left + stage.right) * 0.5;
        let bottom_offset = if state.toast.is_some() { 68.0 } else { 20.0 };
        let cap = rect(
            (cx - content_w * 0.5).max(stage.left + 10.0),
            stage.bottom - bottom_offset - cap_h,
            (cx + content_w * 0.5).min(stage.right - 10.0),
            stage.bottom - bottom_offset,
        );

        let mut bg_c = pal.float_bg;
        bg_c.a *= alpha;
        let mut bd_c = pal.border_strong;
        bd_c.a *= alpha;
        if let Ok(b) = rt.CreateSolidColorBrush(&bg_c, None) {
            rt.FillRoundedRectangle(&rrect(cap, RADIUS_DRAWER), &b);
        }
        if let Ok(bd) = rt.CreateSolidColorBrush(&bd_c, None) {
            rt.DrawRoundedRectangle(&rrect(cap, RADIUS_DRAWER), &bd, 1.0, None);
        }

        let is_fav = cur_path.map(|p| state.is_favorite(p)).unwrap_or(false);
        let mut x = cap.left + 6.0;
        for id in items {
            let iw = if id == HitId::CapsuleZoomToggle { zoom_w } else { btn };
            if x + iw > cap.right - 4.0 {
                break;
            }
            let r = rect(x, cap.top + 5.0, x + iw, cap.bottom - 5.0);
            if alpha > 0.2 {
                self.push_hit(id, r, true);
            }
            let active = match id {
                HitId::CapsuleArena => state.arena_active,
                HitId::CapsuleExif => state.exif_open,
                HitId::CapsuleEyedropper => state.eyedropper.active,
                HitId::CapsulePin => state.pin_mode,
                HitId::CapsuleFavorite => is_fav,
                _ => false,
            };
            let hovered = self.hovered_hit == id;
            let fill = if active {
                let mut c = pal.accent_soft;
                c.a *= alpha;
                Some(c)
            } else if hovered {
                let mut c = pal.hover_overlay;
                c.a *= alpha;
                Some(c)
            } else {
                None
            };
            if let Some(fc) = fill {
                if let Ok(b) = rt.CreateSolidColorBrush(&fc, None) {
                    rt.FillRoundedRectangle(&rrect(r, RADIUS_BUTTON), &b);
                }
            }

            let mut col = match id {
                HitId::CapsuleDelete if hovered => pal.danger,
                HitId::CapsuleFavorite if is_fav => pal.warning,
                _ if active => pal.accent,
                _ => pal.text_primary,
            };
            col.a *= alpha;

            let ir = rect(r.left + 7.0, r.top + 7.0, r.right - 7.0, r.bottom - 7.0);
            match id {
                HitId::CapsulePrev => self.icon_chevron_left(rt, ir, col),
                HitId::CapsuleNext => self.icon_chevron_right(rt, ir, col),
                HitId::CapsuleZoomToggle => {
                    let zstr = format!("{zoom_pct}%");
                    self.draw_text_tabular(rt, &zstr, &self.fmt_mono_center, r, col);
                }
                HitId::CapsuleRotateCw => self.icon_rotate_cw(rt, ir, col),
                HitId::CapsuleFavorite => self.icon_star(rt, ir, col, is_fav),
                HitId::CapsuleArena => self.icon_arena(rt, ir, col),
                HitId::CapsulePin => self.icon_pin(rt, ir, col),
                HitId::CapsuleEyedropper => self.icon_eyedropper(rt, ir, col),
                HitId::CapsuleExif => self.icon_info(rt, ir, col),
                HitId::CapsuleDelete => self.icon_trash(rt, ir, col),
                _ => {}
            }
            x += iw + gap;
        }
    }

    // MARK: - 右侧无级调宽 EXIF 信息抽屉（I 键）

    unsafe fn draw_exif_drawer(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        state: &AppState,
        r: D2D_RECT_F,
        path: Option<&Path>,
        meta: Option<&ImageMeta>,
    ) {
        if let Ok(bg) = rt.CreateSolidColorBrush(&pal.float_bg, None) {
            rt.FillRectangle(&r, &bg);
        }
        if let Ok(hl) = rt.CreateSolidColorBrush(&pal.hairline, None) {
            rt.DrawLine(pt(r.left + 0.5, r.top), pt(r.left + 0.5, r.bottom), &hl, 1.0, None);
        }

        // 左侧 6px 无级调宽拖拽热区
        self.push_hit(HitId::ExifResizeGrip, rect(r.left - 3.0, r.top, r.left + 5.0, r.bottom), false);

        // 底部严格预留 16px 呼吸留白，绝不让内容贴到窗口底边
        let clip_r = rect(r.left, r.top, r.right, (r.bottom - 16.0).max(r.top + 40.0));
        rt.PushAxisAlignedClip(&clip_r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

        let pad = 16.0;
        let inner_l = r.left + pad;
        let inner_r = r.right - pad;
        let mut y = r.top + 14.0 - state.exif_scroll;

        // 抽屉头
        self.draw_text(rt, "图像信息", &self.fmt_section, rect(inner_l, y, inner_r - 32.0, y + 24.0), pal.text_primary);
        let close_r = rect(inner_r - 28.0, y - 2.0, inner_r, y + 26.0);
        self.push_hit(HitId::ExifCloseBtn, close_r, true);
        self.draw_icon_button(rt, pal, close_r, HitId::ExifCloseBtn, false, |s, cr, col| {
            s.icon_close(rt, cr, col);
        });
        y += 32.0;

        let Some(m) = meta else {
            self.draw_text(rt, "当前未打开图像", &self.fmt_caption, rect(inner_l, y, inner_r, y + 22.0), pal.text_muted);
            rt.PopAxisAlignedClip();
            return;
        };

        // 文件名独立成行（清晰突出）
        self.draw_text(rt, "文件名", &self.fmt_caption, rect(inner_l, y, inner_r, y + 16.0), pal.text_muted);
        y += 17.0;
        self.draw_text(rt, &m.file_name, &self.fmt_body_bold, rect(inner_l, y, inner_r, y + 20.0), pal.text_primary);
        y += 26.0;

        // 1px 分割线
        self.draw_divider(rt, pal, inner_l, inner_r, y);
        y += 10.0;

        // 规格分区（键名与等宽数值独立清晰分行）
        self.draw_text(rt, "图像规格", &self.fmt_caption, rect(inner_l, y, inner_r, y + 16.0), pal.accent);
        y += 20.0;

        let res_str = if m.width > 0 && m.height > 0 {
            format!("{} × {} px", m.width, m.height)
        } else {
            "—".to_string()
        };
        let rot_str = path
            .map(|p| format!("{}°", state.rotation_of(p) as u16 * 90))
            .unwrap_or_else(|| "0°".to_string());
        let fav_str = path
            .map(|p| if state.is_favorite(p) { "已收藏" } else { "未收藏" })
            .unwrap_or("—");

        let spec_rows: [(&str, String); 5] = [
            ("分辨率 · 像素量", format!("{res_str} · {}", m.megapixels())),
            ("格式与色彩", format!("{} · {} · {}", m.format_label, m.color_depth, m.aspect_ratio())),
            ("文件体积", m.human_file_size()),
            ("修改时间", m.modified_display.clone()),
            ("视图状态", format!("旋转 {rot_str} · {fav_str}")),
        ];
        for (k, v) in &spec_rows {
            y = self.draw_exif_kv(rt, pal, inner_l, inner_r, y, k, v);
        }

        y += 4.0;
        self.draw_divider(rt, pal, inner_l, inner_r, y);
        y += 10.0;

        // EXIF 拍摄参数分区
        self.draw_text(rt, "拍摄参数 · EXIF", &self.fmt_caption, rect(inner_l, y, inner_r, y + 16.0), pal.accent);
        y += 20.0;

        let ex = &m.exif;
        let camera = match (&ex.make, &ex.model) {
            (Some(mk), Some(md)) if md.to_ascii_lowercase().starts_with(&mk.to_ascii_lowercase()) => md.clone(),
            (Some(mk), Some(md)) => format!("{mk} {md}"),
            (Some(mk), None) => mk.clone(),
            (None, Some(md)) => md.clone(),
            (None, None) => "无拍摄机型记录".to_string(),
        };
        let exposure_line = [
            ex.focal_length.as_deref(),
            ex.f_number.as_deref(),
            ex.exposure_time.as_deref(),
            ex.iso.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");

        let exif_rows: [(&str, String); 5] = [
            ("相机设备", camera),
            ("镜头型号", ex.lens_model.clone().unwrap_or_else(|| "—".to_string())),
            (
                "曝光组合",
                if exposure_line.is_empty() { "—".to_string() } else { exposure_line },
            ),
            ("拍摄时间", ex.date_taken.clone().unwrap_or_else(|| "—".to_string())),
            ("色彩空间", ex.color_space.clone().unwrap_or_else(|| "sRGB".to_string())),
        ];
        for (k, v) in &exif_rows {
            y = self.draw_exif_kv(rt, pal, inner_l, inner_r, y, k, v);
        }

        // 本地路径：单行中段省略 + 整行可点直接复制并轻提示 + 底部 >= 16px 呼吸留白
        y += 2.0;
        self.draw_divider(rt, pal, inner_l, inner_r, y);
        y += 10.0;
        self.draw_text(rt, "本地路径", &self.fmt_caption, rect(inner_l, y, inner_r - 56.0, y + 16.0), pal.text_muted);
        self.draw_text(rt, "点击复制", &self.fmt_caption, rect(inner_r - 52.0, y, inner_r, y + 16.0), pal.accent);
        y += 19.0;

        let path_box = rect(inner_l, y, inner_r, y + 32.0);
        self.push_hit(HitId::ExifCopyPathBtn, path_box, true);
        let pbg = if self.hovered_hit == HitId::ExifCopyPathBtn {
            pal.subtle_hover
        } else {
            pal.subtle_bg
        };
        if let Ok(b) = rt.CreateSolidColorBrush(&pbg, None) {
            rt.FillRoundedRectangle(&rrect(path_box, RADIUS_BUTTON), &b);
        }
        if let Ok(bd) = rt.CreateSolidColorBrush(&pal.hairline, None) {
            rt.DrawRoundedRectangle(&rrect(path_box, RADIUS_BUTTON), &bd, 1.0, None);
        }
        let max_path_chars = (((inner_r - inner_l - 20.0) / 7.2).floor() as usize).clamp(18, 46);
        let display_path = middle_truncate_path(&m.full_path, max_path_chars);
        self.draw_text_tabular(
            rt,
            &display_path,
            &self.fmt_mono,
            rect(path_box.left + 10.0, path_box.top, path_box.right - 10.0, path_box.bottom),
            pal.text_primary,
        );

        rt.PopAxisAlignedClip();
    }

    unsafe fn draw_exif_kv(
        &self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        l: f32,
        r: f32,
        y: f32,
        key: &str,
        val: &str,
    ) -> f32 {
        // 键名与数值独立换行，紧凑舒适、确保窄抽屉与常规窗高零裁切
        self.draw_text(rt, key, &self.fmt_caption, rect(l, y, r, y + 15.0), pal.text_muted);
        self.draw_text_tabular(rt, val, &self.fmt_mono, rect(l, y + 16.0, r, y + 32.0), pal.text_primary);
        y + 35.0
    }

    unsafe fn measure_text_width(&self, text: &str, fmt: &IDWriteTextFormat) -> f32 {
        let w = wide_slice(text);
        if let Ok(layout) = self.dwrite.CreateTextLayout(&w, fmt, 1200.0, 40.0) {
            let mut m = Default::default();
            if layout.GetMetrics(&mut m).is_ok() {
                return m.widthIncludingTrailingWhitespace.ceil();
            }
        }
        text.chars().count() as f32 * 9.0
    }

    // MARK: - 底部轻反馈 / 撤销胶囊

    unsafe fn draw_toast_capsule(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        state: &AppState,
        stage: D2D_RECT_F,
        toast: &crate::state::ToastState,
    ) {
        let sw = stage.right - stage.left;
        let trash_cnt = state.pending_trash.len();
        let show_undo = toast.can_undo && !state.undo_stack.is_empty();
        let show_trash = trash_cnt > 0;

        let measured_w = self.measure_text_width(&toast.message, &self.fmt_caption);
        let msg_w = measured_w.clamp(96.0, (sw - 196.0).max(110.0));
        let undo_w = if show_undo { 54.0 } else { 0.0 };
        let trash_label = format!("清空回收站({trash_cnt})");
        let trash_w = if show_trash { 108.0 } else { 0.0 };
        let mut total_w = 28.0 + msg_w;
        if show_undo {
            total_w += 10.0 + undo_w;
        }
        if show_trash {
            total_w += 6.0 + trash_w;
        }
        total_w = total_w.min(sw - 24.0);

        let cx = (stage.left + stage.right) * 0.5;
        let cap_h = 38.0;
        let r = rect(
            cx - total_w * 0.5,
            stage.bottom - 20.0 - cap_h,
            cx + total_w * 0.5,
            stage.bottom - 20.0,
        );

        if let Ok(bg) = rt.CreateSolidColorBrush(&pal.float_bg, None) {
            rt.FillRoundedRectangle(&rrect(r, RADIUS_DRAWER), &bg);
        }
        if let Ok(bd) = rt.CreateSolidColorBrush(&pal.border_strong, None) {
            rt.DrawRoundedRectangle(&rrect(r, RADIUS_DRAWER), &bd, 1.0, None);
        }

        let mut right_edge = r.right - 8.0;
        if show_trash {
            let tr = rect(right_edge - trash_w, r.top + 5.0, right_edge, r.bottom - 5.0);
            self.push_hit(HitId::ToastEmptyTrash, tr, true);
            let bg = if self.hovered_hit == HitId::ToastEmptyTrash {
                pal.danger
            } else {
                pal.danger_soft
            };
            let fg = if self.hovered_hit == HitId::ToastEmptyTrash {
                pal.on_accent
            } else {
                pal.danger
            };
            if let Ok(b) = rt.CreateSolidColorBrush(&bg, None) {
                rt.FillRoundedRectangle(&rrect(tr, RADIUS_BUTTON), &b);
            }
            self.draw_text(rt, &trash_label, &self.fmt_caption_center, tr, fg);
            right_edge = tr.left - 6.0;
        }

        if show_undo {
            let ur = rect(right_edge - undo_w, r.top + 5.0, right_edge, r.bottom - 5.0);
            self.push_hit(HitId::ToastUndo, ur, true);
            let bg = if self.hovered_hit == HitId::ToastUndo {
                pal.primary_btn_hover
            } else {
                pal.primary_btn_bg
            };
            if let Ok(b) = rt.CreateSolidColorBrush(&bg, None) {
                rt.FillRoundedRectangle(&rrect(ur, RADIUS_BUTTON), &b);
            }
            self.draw_text(rt, "撤销", &self.fmt_caption_center, ur, pal.on_accent);
            right_edge = ur.left - 8.0;
        }

        self.draw_text(
            rt,
            &toast.message,
            &self.fmt_caption,
            rect(r.left + 14.0, r.top, right_edge, r.bottom),
            pal.text_primary,
        );
    }

    // MARK: - Ctrl+K 0ms 瞬时命令面板

    unsafe fn draw_command_palette(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        state: &AppState,
        w: f32,
        h: f32,
    ) {
        // 轻遮罩
        if let Ok(scrim) = rt.CreateSolidColorBrush(&pal.modal_scrim, None) {
            rt.FillRectangle(&rect(0.0, 0.0, w, h), &scrim);
        }

        let pw = COMMAND_PALETTE_WIDTH.min(w - 32.0).max(280.0);
        let cmds = state.palette.filtered_commands();
        let max_rows = 7usize;
        let visible_rows = cmds.len().min(max_rows).max(1);
        let header_h = 50.0;
        let row_h = 46.0;
        let footer_h = 34.0;
        let ph = (header_h + visible_rows as f32 * row_h + 12.0 + footer_h).min(h - 64.0);
        let px = (w - pw) * 0.5;
        let py = (h * 0.14).clamp(48.0, (h - ph - 20.0).max(24.0));
        let box_r = rect(px, py, px + pw, py + ph);

        // 实底 + 1px 清晰描边（12px 利落圆角，零动画 0ms）
        if let Ok(bg) = rt.CreateSolidColorBrush(&pal.card_bg, None) {
            rt.FillRoundedRectangle(&rrect(box_r, RADIUS_WINDOW), &bg);
        }
        if let Ok(bd) = rt.CreateSolidColorBrush(&pal.border_strong, None) {
            rt.DrawRoundedRectangle(&rrect(box_r, RADIUS_WINDOW), &bd, 1.0, None);
        }

        // 搜索输入区
        self.icon_search(
            rt,
            rect(box_r.left + 16.0, box_r.top + 17.0, box_r.left + 32.0, box_r.top + 33.0),
            pal.accent,
        );
        let query_r = rect(box_r.left + 44.0, box_r.top, box_r.right - 72.0, box_r.top + header_h);
        if state.palette.query.is_empty() {
            self.draw_text(rt, "输入命令或拼音首字母，如 擂台 / EXIF / 吸色 / 置顶...", &self.fmt_body, query_r, pal.text_muted);
        } else {
            let with_caret = format!("{}|", state.palette.query);
            self.draw_text(rt, &with_caret, &self.fmt_body, query_r, pal.text_primary);
        }

        // 右上角 "0ms" 极简标
        let tag_r = rect(box_r.right - 64.0, box_r.top + 14.0, box_r.right - 14.0, box_r.top + 36.0);
        if let Ok(b) = rt.CreateSolidColorBrush(&pal.subtle_bg, None) {
            rt.FillRoundedRectangle(&rrect(tag_r, RADIUS_KEYCAP), &b);
        }
        self.draw_text_tabular(rt, "Esc", &self.fmt_mono_center, tag_r, pal.text_secondary);

        self.draw_divider(rt, pal, box_r.left, box_r.right, box_r.top + header_h);

        // 命令列表
        let list_top = box_r.top + header_h + 6.0;
        let list_bottom = box_r.bottom - footer_h;
        rt.PushAxisAlignedClip(&rect(box_r.left, list_top, box_r.right, list_bottom), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

        if cmds.is_empty() {
            self.draw_text(
                rt,
                "未找到匹配命令",
                &self.fmt_body_center,
                rect(box_r.left, list_top + 8.0, box_r.right, list_top + 42.0),
                pal.text_muted,
            );
        } else {
            // 随选中项平滑滚动窗口
            let sel = state.palette.selected.min(cmds.len().saturating_sub(1));
            let start = if sel >= max_rows { sel + 1 - max_rows } else { 0 };
            for (vi, (real_idx, cmd)) in cmds.iter().enumerate().skip(start).take(max_rows).enumerate() {
                let ry = list_top + vi as f32 * row_h;
                let row_r = rect(box_r.left + 8.0, ry + 2.0, box_r.right - 8.0, ry + row_h - 2.0);
                self.push_hit(HitId::PaletteRow(real_idx), row_r, false);

                let is_sel = real_idx == sel;
                let is_hov = self.hovered_hit == HitId::PaletteRow(real_idx);
                if is_sel || is_hov {
                    let bg = if is_sel { pal.accent_soft } else { pal.hover_overlay };
                    if let Ok(b) = rt.CreateSolidColorBrush(&bg, None) {
                        rt.FillRoundedRectangle(&rrect(row_r, RADIUS_BUTTON + 2.0), &b);
                    }
                    if is_sel {
                        // 左侧 3px 主题色竖指示条
                        if let Ok(ab) = rt.CreateSolidColorBrush(&pal.accent, None) {
                            let ind = rect(row_r.left + 2.0, row_r.top + 10.0, row_r.left + 5.0, row_r.bottom - 10.0);
                            rt.FillRoundedRectangle(&rrect(ind, 1.5), &ab);
                        }
                    }
                }

                // 快捷键帽（实时同步用户在设置里修改后的自定义快捷键）
                let live_shortcut = state.shortcut_for_command(cmd.id, cmd.shortcut);
                let text_l = row_r.left + 14.0;
                let text_r = if !live_shortcut.is_empty() {
                    let kbd_w = (live_shortcut.len() as f32 * 8.2 + 16.0).clamp(32.0, 126.0);
                    let kbd_r = rect(row_r.right - kbd_w - 8.0, row_r.top + 10.0, row_r.right - 8.0, row_r.bottom - 10.0);
                    if let Ok(b) = rt.CreateSolidColorBrush(&pal.subtle_bg, None) {
                        rt.FillRoundedRectangle(&rrect(kbd_r, RADIUS_KEYCAP), &b);
                    }
                    if let Ok(bd) = rt.CreateSolidColorBrush(&pal.hairline, None) {
                        rt.DrawRoundedRectangle(&rrect(kbd_r, RADIUS_KEYCAP), &bd, 1.0, None);
                    }
                    self.draw_text_tabular(rt, &live_shortcut, &self.fmt_mono_center, kbd_r, pal.text_secondary);
                    kbd_r.left - 10.0
                } else {
                    row_r.right - 14.0
                };

                // 主标题 + 副说明
                self.draw_text(
                    rt,
                    cmd.title,
                    &self.fmt_body_bold,
                    rect(text_l, row_r.top + 4.0, text_r, row_r.top + 22.0),
                    if is_sel { pal.accent } else { pal.text_primary },
                );
                self.draw_text(
                    rt,
                    cmd.subtitle,
                    &self.fmt_caption,
                    rect(text_l, row_r.top + 22.0, text_r, row_r.bottom - 3.0),
                    pal.text_secondary,
                );
            }
        }
        rt.PopAxisAlignedClip();

        // 底栏 12px 键位速查
        self.draw_divider(rt, pal, box_r.left, box_r.right, box_r.bottom - footer_h);
        self.draw_text(
            rt,
            "↑↓ 选择 · Enter 执行 · Esc 关闭",
            &self.fmt_caption,
            rect(box_r.left + 16.0, box_r.bottom - footer_h, box_r.right - 16.0, box_r.bottom),
            pal.text_muted,
        );
    }

    // MARK: - E 键吸色放大镜准星

    unsafe fn draw_eyedropper_loupe(
        &self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        state: &AppState,
        w: f32,
        h: f32,
    ) {
        let ed = &state.eyedropper;
        let cx = ed.cursor_x;
        let cy = ed.cursor_y;

        // 细准星
        if let Ok(b) = rt.CreateSolidColorBrush(&pal.accent, None) {
            rt.DrawLine(pt(cx - 10.0, cy), pt(cx - 3.0, cy), &b, 1.5, None);
            rt.DrawLine(pt(cx + 3.0, cy), pt(cx + 10.0, cy), &b, 1.5, None);
            rt.DrawLine(pt(cx, cy - 10.0), pt(cx, cy - 3.0), &b, 1.5, None);
            rt.DrawLine(pt(cx, cy + 3.0), pt(cx, cy + 10.0), &b, 1.5, None);
        }

        // 7x7 像素放大镜卡片（自动避让窗口边缘）
        let card_w = 148.0;
        let card_h = 178.0;
        let ox = if cx + 22.0 + card_w > w - 12.0 { cx - 22.0 - card_w } else { cx + 22.0 };
        let oy = if cy + 22.0 + card_h > h - 12.0 { cy - 22.0 - card_h } else { cy + 22.0 };
        let card = rect(ox.max(12.0), oy.max(12.0), ox.max(12.0) + card_w, oy.max(12.0) + card_h);

        if let Ok(bg) = rt.CreateSolidColorBrush(&pal.float_bg, None) {
            rt.FillRoundedRectangle(&rrect(card, RADIUS_DRAWER), &bg);
        }
        if let Ok(bd) = rt.CreateSolidColorBrush(&pal.border_strong, None) {
            rt.DrawRoundedRectangle(&rrect(card, RADIUS_DRAWER), &bd, 1.0, None);
        }

        // 7x7 像素网格 + 极细 0.5px 网格线，单像素边缘一目了然
        let cell = 16.0;
        let grid_l = card.left + (card_w - cell * 7.0) * 0.5;
        let grid_t = card.top + 10.0;
        let grid_line_col = if pal.is_dark { rgba(0xFFFFFF, 0.08) } else { rgba(0x0F172A, 0.10) };
        let grid_br = rt.CreateSolidColorBrush(&grid_line_col, None).ok();
        for gy in 0..7usize {
            for gx in 0..7usize {
                let idx = gy * 7 + gx;
                let col = ed
                    .loupe
                    .get(idx)
                    .copied()
                    .flatten()
                    .map(|(r, g, b)| D2D1_COLOR_F {
                        r: r as f32 / 255.0,
                        g: g as f32 / 255.0,
                        b: b as f32 / 255.0,
                        a: 1.0,
                    })
                    .unwrap_or(pal.subtle_bg);
                let cr = rect(
                    grid_l + gx as f32 * cell,
                    grid_t + gy as f32 * cell,
                    grid_l + (gx + 1) as f32 * cell,
                    grid_t + (gy + 1) as f32 * cell,
                );
                if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
                    rt.FillRectangle(&cr, &b);
                }
                if let Some(gb) = &grid_br {
                    rt.DrawRectangle(&cr, gb, 0.5, None);
                }
            }
        }
        // 中心采样像素高对比边框
        let center_r = rect(grid_l + 3.0 * cell, grid_t + 3.0 * cell, grid_l + 4.0 * cell, grid_t + 4.0 * cell);
        if let Ok(b) = rt.CreateSolidColorBrush(&pal.accent, None) {
            rt.DrawRectangle(&center_r, &b, 2.0, None);
        }

        // 色号与 RGB 读数
        let info_y = grid_t + cell * 7.0 + 8.0;
        if let Some((r, g, b)) = ed.sampled_rgb {
            let sw_r = rect(card.left + 12.0, info_y + 3.0, card.left + 32.0, info_y + 23.0);
            let sw_col = D2D1_COLOR_F { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 };
            if let Ok(br) = rt.CreateSolidColorBrush(&sw_col, None) {
                rt.FillRoundedRectangle(&rrect(sw_r, RADIUS_KEYCAP), &br);
            }
            if let Ok(bd) = rt.CreateSolidColorBrush(&pal.border_strong, None) {
                rt.DrawRoundedRectangle(&rrect(sw_r, RADIUS_KEYCAP), &bd, 1.0, None);
            }
            let hex_s = format!("#{r:02X}{g:02X}{b:02X}");
            let rgb_s = format!("{r}, {g}, {b}");
            self.draw_text_tabular(rt, &hex_s, &self.fmt_mono, rect(sw_r.right + 8.0, info_y - 2.0, card.right - 8.0, info_y + 18.0), pal.text_primary);
            self.draw_text_tabular(rt, &rgb_s, &self.fmt_mono, rect(sw_r.right + 8.0, info_y + 16.0, card.right - 8.0, info_y + 34.0), pal.text_secondary);
        } else {
            self.draw_text(rt, "移动至图像取色", &self.fmt_caption_center, rect(card.left, info_y + 6.0, card.right, info_y + 28.0), pal.text_muted);
        }
    }

    // MARK: - P 键图钉无框浮窗轻控制条

    unsafe fn draw_pin_overlay(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        state: &AppState,
        w: f32,
    ) {
        let pct = ((state.pin_opacity as f32 / 255.0) * 100.0).round() as u32;
        let pill_w = 186.0;
        let pill = rect((w - pill_w - 10.0).max(8.0), 10.0, w - 10.0, 42.0);
        if let Ok(bg) = rt.CreateSolidColorBrush(&pal.float_bg, None) {
            rt.FillRoundedRectangle(&rrect(pill, RADIUS_DRAWER), &bg);
        }
        if let Ok(bd) = rt.CreateSolidColorBrush(&pal.border_strong, None) {
            rt.DrawRoundedRectangle(&rrect(pill, RADIUS_DRAWER), &bd, 1.0, None);
        }

        // 左：置顶标签 + 透明度调节
        self.icon_pin(rt, rect(pill.left + 8.0, pill.top + 9.0, pill.left + 22.0, pill.bottom - 9.0), pal.accent);
        let pct_r = rect(pill.left + 24.0, pill.top, pill.left + 66.0, pill.bottom);
        self.draw_text_tabular(rt, &format!("{pct}%"), &self.fmt_mono_center, pct_r, pal.text_primary);

        let dn = rect(pill.left + 68.0, pill.top + 4.0, pill.left + 92.0, pill.bottom - 4.0);
        let up = rect(dn.right + 2.0, pill.top + 4.0, dn.right + 26.0, pill.bottom - 4.0);
        let unpin = rect(up.right + 4.0, pill.top + 4.0, up.right + 30.0, pill.bottom - 4.0);
        let cls = rect(unpin.right + 4.0, pill.top + 4.0, unpin.right + 28.0, pill.bottom - 4.0);

        self.push_hit(HitId::PinOpacityDown, dn, true);
        self.push_hit(HitId::PinOpacityUp, up, true);
        self.push_hit(HitId::PinUnpin, unpin, true);
        self.push_hit(HitId::PinClose, cls, true);

        self.draw_text_btn_small(rt, pal, dn, HitId::PinOpacityDown, "−");
        self.draw_text_btn_small(rt, pal, up, HitId::PinOpacityUp, "+");
        self.draw_text_btn_small(rt, pal, unpin, HitId::PinUnpin, "P");
        self.draw_icon_button(rt, pal, cls, HitId::PinClose, false, |s, cr, col| {
            s.icon_close(rt, cr, col);
        });
    }

    // MARK: - 自定义实底右键菜单

    unsafe fn draw_context_menu(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        state: &AppState,
        w: f32,
        h: f32,
    ) {
        let menu_w = 236.0;
        let row_h = 34.0;
        let mut total_h = 12.0;
        for act in CONTEXT_ACTIONS {
            if act.separator_before {
                total_h += 9.0;
            }
            total_h += row_h;
        }
        let mx = state.context_menu.x.min((w - menu_w - 8.0).max(8.0)).max(8.0);
        let my = state.context_menu.y.min((h - total_h - 8.0).max(8.0)).max(8.0);
        let mr = rect(mx, my, mx + menu_w, my + total_h);

        if let Ok(bg) = rt.CreateSolidColorBrush(&pal.float_bg, None) {
            rt.FillRoundedRectangle(&rrect(mr, RADIUS_DRAWER), &bg);
        }
        if let Ok(bd) = rt.CreateSolidColorBrush(&pal.border_strong, None) {
            rt.DrawRoundedRectangle(&rrect(mr, RADIUS_DRAWER), &bd, 1.0, None);
        }

        let mut y = mr.top + 6.0;
        for (idx, act) in CONTEXT_ACTIONS.iter().enumerate() {
            if act.separator_before {
                self.draw_divider(rt, pal, mr.left + 10.0, mr.right - 10.0, y + 4.0);
                y += 9.0;
            }
            let rr = rect(mr.left + 6.0, y, mr.right - 6.0, y + row_h);
            self.push_hit(HitId::ContextMenuRow(idx), rr, false);
            let hov = self.hovered_hit == HitId::ContextMenuRow(idx);
            if hov {
                let bg = if act.danger { pal.danger_soft } else { pal.hover_overlay };
                if let Ok(b) = rt.CreateSolidColorBrush(&bg, None) {
                    rt.FillRoundedRectangle(&rrect(rr, RADIUS_BUTTON), &b);
                }
            }
            let fg = if act.danger { pal.danger } else { pal.text_primary };
            let live_sc = state.shortcut_for_command(act.id, act.shortcut);
            self.draw_text(rt, act.label, &self.fmt_body, rect(rr.left + 12.0, rr.top, rr.right - 74.0, rr.bottom), fg);
            self.draw_text_tabular(
                rt,
                &live_sc,
                &self.fmt_mono_right,
                rect(rr.right - 84.0, rr.top, rr.right - 10.0, rr.bottom),
                if act.danger { pal.danger } else { pal.text_muted },
            );
            y += row_h;
        }
    }

    // MARK: - 极简设置与全快捷键自定义浮层（Ctrl+, / 顶栏齿轮 / 托盘菜单）

    pub fn settings_panel_geometry(w: f32, h: f32) -> (D2D_RECT_F, f32, f32) {
        let pw = (w - 40.0).clamp(360.0, 588.0);
        let ph = (h - 56.0).clamp(360.0, 640.0);
        let x = (w - pw) * 0.5;
        let y = ((h - ph) * 0.5).max(TITLEBAR_HEIGHT + 8.0);
        let box_r = rect(x, y, x + pw, y + ph);
        let body_h = (ph - 52.0 - 50.0).max(160.0);
        // 2 组标题 + 12 行热键内容总高度（1280×800@125% 一屏完整呈现全部 12 项且底部留白充裕，小窗自动支持滚轮滚动）
        let content_h = 10.0 + 20.0 + 2.0 * 34.0 + 14.0 + 20.0 + 10.0 * 32.0 + 14.0;
        let max_scroll = (content_h - body_h).max(0.0);
        (box_r, body_h, max_scroll)
    }

    unsafe fn draw_settings_panel(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        state: &AppState,
        w: f32,
        h: f32,
    ) {
        // 半透明压暗遮罩（点击面板外区域关闭设置）
        if let Ok(scrim) = rt.CreateSolidColorBrush(&pal.modal_scrim, None) {
            rt.FillRectangle(&rect(0.0, TITLEBAR_HEIGHT, w, h), &scrim);
        }
        self.push_hit(HitId::SettingsBackdrop, rect(0.0, TITLEBAR_HEIGHT, w, h), false);

        let (box_r, body_h, max_scroll) = Self::settings_panel_geometry(w, h);
        // 面板内点击不触发背景关闭
        self.push_hit(HitId::None, box_r, false);

        // 实底浮层（深色 #191919 / 浅色高不透明纯白，12px 利落圆角，1px 细描边）
        if let Ok(bg) = rt.CreateSolidColorBrush(&pal.card_bg, None) {
            rt.FillRoundedRectangle(&rrect(box_r, RADIUS_WINDOW), &bg);
        }
        if let Ok(bd) = rt.CreateSolidColorBrush(&pal.border_strong, None) {
            rt.DrawRoundedRectangle(&rrect(box_r, RADIUS_WINDOW), &bd, 1.0, None);
        }

        // 1. 顶部标题栏（52px）：左「设置」+ 中右两枚分段标签「快捷键 / 常规」+ 右「✕」
        let header_h = 52.0;
        let footer_h = 50.0;
        let pad_x = 22.0;

        self.draw_text(
            rt,
            "设置",
            &self.fmt_section,
            rect(box_r.left + pad_x, box_r.top, box_r.left + 110.0, box_r.top + header_h),
            pal.text_primary,
        );

        // 顶部两枚克制分段标签
        let seg_w = 152.0;
        let seg_h = 30.0;
        let seg_r = rect(
            box_r.right - 56.0 - seg_w,
            box_r.top + (header_h - seg_h) * 0.5,
            box_r.right - 56.0,
            box_r.top + (header_h + seg_h) * 0.5,
        );
        if let Ok(b) = rt.CreateSolidColorBrush(&pal.subtle_bg, None) {
            rt.FillRoundedRectangle(&rrect(seg_r, RADIUS_BUTTON), &b);
        }
        if let Ok(bd) = rt.CreateSolidColorBrush(&pal.hairline, None) {
            rt.DrawRoundedRectangle(&rrect(seg_r, RADIUS_BUTTON), &bd, 1.0, None);
        }
        let tab_w = (seg_w - 4.0) * 0.5;
        let t_hk = rect(seg_r.left + 2.0, seg_r.top + 2.0, seg_r.left + 2.0 + tab_w, seg_r.bottom - 2.0);
        let t_gn = rect(t_hk.right, seg_r.top + 2.0, seg_r.right - 2.0, seg_r.bottom - 2.0);
        self.push_hit(HitId::SettingsTabHotkeys, t_hk, true);
        self.push_hit(HitId::SettingsTabGeneral, t_gn, true);
        for (tab, tr, label, hid) in [
            (SettingsTab::Hotkeys, t_hk, "快捷键", HitId::SettingsTabHotkeys),
            (SettingsTab::General, t_gn, "常规", HitId::SettingsTabGeneral),
        ] {
            let active = state.settings.tab == tab;
            let hov = self.hovered_hit == hid;
            if active {
                if let Ok(b) = rt.CreateSolidColorBrush(&pal.primary_btn_bg, None) {
                    rt.FillRoundedRectangle(&rrect(tr, RADIUS_KEYCAP), &b);
                }
            } else if hov {
                if let Ok(b) = rt.CreateSolidColorBrush(&pal.hover_overlay, None) {
                    rt.FillRoundedRectangle(&rrect(tr, RADIUS_KEYCAP), &b);
                }
            }
            self.draw_text(
                rt,
                label,
                &self.fmt_caption_center,
                tr,
                if active { pal.on_accent } else { pal.text_secondary },
            );
        }

        // 右上角关闭 ✕
        let cls_r = rect(box_r.right - 44.0, box_r.top + 11.0, box_r.right - 12.0, box_r.top + 43.0);
        self.push_hit(HitId::SettingsClose, cls_r, true);
        self.draw_icon_button(rt, pal, cls_r, HitId::SettingsClose, false, |s, ir, col| {
            s.icon_close(rt, ir, col);
        });

        self.draw_divider(rt, pal, box_r.left, box_r.right, box_r.top + header_h);

        // 2. 主体内容区（带裁剪与平滑滚轮支持）
        let body_top = box_r.top + header_h;
        let body_bot = box_r.bottom - footer_h;
        rt.PushAxisAlignedClip(&rect(box_r.left, body_top, box_r.right, body_bot), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

        let inner_l = box_r.left + pad_x;
        let inner_r = box_r.right - pad_x;

        match state.settings.tab {
            SettingsTab::Hotkeys => {
                let scroll = state.settings.scroll.clamp(0.0, max_scroll);
                let mut y = body_top + 10.0 - scroll;

                // 分区 1：全局热键
                self.draw_text(
                    rt,
                    "全局热键 · 任意软件内即时生效",
                    &self.fmt_caption,
                    rect(inner_l, y, inner_r, y + 18.0),
                    pal.accent,
                );
                y += 20.0;

                for &act in HotkeyAction::GLOBAL {
                    y = self.draw_settings_hotkey_row(rt, pal, state, inner_l, inner_r, y, 34.0, act, body_top, body_bot);
                }

                y += 5.0;
                self.draw_divider(rt, pal, inner_l, inner_r, y);
                y += 9.0;

                // 分区 2：看图与工作流
                self.draw_text(
                    rt,
                    "看图与工作流 · 实时同步命令面板与右键菜单",
                    &self.fmt_caption,
                    rect(inner_l, y, inner_r, y + 18.0),
                    pal.accent,
                );
                y += 20.0;

                for &act in HotkeyAction::VIEWER {
                    y = self.draw_settings_hotkey_row(rt, pal, state, inner_l, inner_r, y, 32.0, act, body_top, body_bot);
                }

                // 轻细滚动指示条（仅内容溢出时展示）
                if max_scroll > 1.0 {
                    let track_t = body_top + 8.0;
                    let track_h = (body_h - 16.0).max(40.0);
                    let thumb_h = (track_h * (body_h / (body_h + max_scroll))).clamp(28.0, track_h);
                    let thumb_y = track_t + (track_h - thumb_h) * (scroll / max_scroll);
                    let tr = rect(box_r.right - 7.0, thumb_y, box_r.right - 3.5, thumb_y + thumb_h);
                    if let Ok(sb) = rt.CreateSolidColorBrush(&pal.border_strong, None) {
                        rt.FillRoundedRectangle(&rrect(tr, 2.0), &sb);
                    }
                }
            }
            SettingsTab::General => {
                let mut y = body_top + 10.0;
                let cap_str = state.config.hotkeys.get(HotkeyAction::CaptureRegion).format_label();

                // 1. 关闭窗口默认最小化到右下角托盘（默认开启）
                let r0 = rect(inner_l, y, inner_r, y + 48.0);
                self.draw_text(
                    rt,
                    "关闭窗口时最小化到右下角托盘",
                    &self.fmt_body_bold,
                    rect(r0.left, r0.top + 3.0, r0.right - 64.0, r0.top + 23.0),
                    pal.text_primary,
                );
                self.draw_text(
                    rt,
                    &format!("保持 {cap_str} 随时可用，后台释放画布仅占约 15 MB 内存"),
                    &self.fmt_caption,
                    rect(r0.left, r0.top + 24.0, r0.right - 64.0, r0.top + 42.0),
                    pal.text_secondary,
                );
                let sw0 = rect(r0.right - 44.0, r0.top + 12.0, r0.right, r0.top + 36.0);
                self.push_hit(HitId::SettingsToggleCloseToTray, sw0, true);
                self.draw_toggle_switch(
                    rt,
                    pal,
                    sw0,
                    state.config.close_to_tray,
                    self.hovered_hit == HitId::SettingsToggleCloseToTray,
                );
                y += 50.0;
                self.draw_divider(rt, pal, inner_l, inner_r, y);
                y += 8.0;

                // 2. 开机静默常驻托盘
                let r1 = rect(inner_l, y, inner_r, y + 46.0);
                self.draw_text(
                    rt,
                    "开机静默常驻托盘",
                    &self.fmt_body_bold,
                    rect(r1.left, r1.top + 3.0, r1.right - 64.0, r1.top + 22.0),
                    pal.text_primary,
                );
                self.draw_text(
                    rt,
                    &format!("开机自动后台常驻，随时按下 {cap_str} 秒截屏"),
                    &self.fmt_caption,
                    rect(r1.left, r1.top + 23.0, r1.right - 64.0, r1.top + 41.0),
                    pal.text_secondary,
                );
                let sw1 = rect(r1.right - 44.0, r1.top + 11.0, r1.right, r1.top + 35.0);
                self.push_hit(HitId::SettingsToggleAutostart, sw1, true);
                self.draw_toggle_switch(
                    rt,
                    pal,
                    sw1,
                    state.config.autostart,
                    self.hovered_hit == HitId::SettingsToggleAutostart,
                );
                y += 48.0;
                self.draw_divider(rt, pal, inner_l, inner_r, y);
                y += 9.0;

                // 3. 外观主题
                self.draw_text(rt, "外观主题", &self.fmt_body_bold, rect(inner_l, y, inner_l + 150.0, y + 30.0), pal.text_primary);
                let th_r = rect(inner_r - 200.0, y, inner_r, y + 30.0);
                self.draw_seg_pair(
                    rt,
                    pal,
                    th_r,
                    ("柔和深炭色", HitId::SettingsThemeDark, state.theme.is_dark()),
                    ("冰晶浅色", HitId::SettingsThemeLight, !state.theme.is_dark()),
                );
                y += 38.0;
                self.draw_divider(rt, pal, inner_l, inner_r, y);
                y += 9.0;

                // 4. 鼠标滚轮行为
                self.draw_text(rt, "鼠标滚轮行为", &self.fmt_body_bold, rect(inner_l, y, inner_l + 150.0, y + 30.0), pal.text_primary);
                let wh_r = rect(inner_r - 200.0, y, inner_r, y + 30.0);
                self.draw_seg_pair(
                    rt,
                    pal,
                    wh_r,
                    ("缩放画面", HitId::SettingsWheelZoom, state.wheel_mode == WheelMode::Zoom),
                    ("切换图片", HitId::SettingsWheelNav, state.wheel_mode == WheelMode::Navigate),
                );
                y += 38.0;
                self.draw_divider(rt, pal, inner_l, inner_r, y);
                y += 9.0;

                // 5. 汇报套壳默认背景
                self.draw_text(rt, "汇报套壳默认背景", &self.fmt_body_bold, rect(inner_l, y, inner_l + 160.0, y + 30.0), pal.text_primary);
                let presets = [BeautifyPreset::IceBlue, BeautifyPreset::SoftGray, BeautifyPreset::PorcelainWhite];
                let seg3_r = rect(inner_r - 246.0, y, inner_r, y + 30.0);
                if let Ok(b) = rt.CreateSolidColorBrush(&pal.subtle_bg, None) {
                    rt.FillRoundedRectangle(&rrect(seg3_r, RADIUS_BUTTON), &b);
                }
                if let Ok(bd) = rt.CreateSolidColorBrush(&pal.hairline, None) {
                    rt.DrawRoundedRectangle(&rrect(seg3_r, RADIUS_BUTTON), &bd, 1.0, None);
                }
                let bw = (seg3_r.right - seg3_r.left - 4.0) / 3.0;
                for (i, pr) in presets.iter().enumerate() {
                    let br = rect(seg3_r.left + 2.0 + i as f32 * bw, seg3_r.top + 2.0, seg3_r.left + 2.0 + (i + 1) as f32 * bw, seg3_r.bottom - 2.0);
                    let hid = HitId::SettingsBeautify(*pr);
                    self.push_hit(hid, br, true);
                    let active = state.config.beautify_preset == *pr;
                    let hov = self.hovered_hit == hid;
                    if active {
                        if let Ok(b) = rt.CreateSolidColorBrush(&pal.primary_btn_bg, None) {
                            rt.FillRoundedRectangle(&rrect(br, RADIUS_KEYCAP), &b);
                        }
                    } else if hov {
                        if let Ok(b) = rt.CreateSolidColorBrush(&pal.hover_overlay, None) {
                            rt.FillRoundedRectangle(&rrect(br, RADIUS_KEYCAP), &b);
                        }
                    }
                    self.draw_text(rt, pr.label(), &self.fmt_caption_center, br, if active { pal.on_accent } else { pal.text_secondary });
                }
                y += 38.0;
                self.draw_divider(rt, pal, inner_l, inner_r, y);
                y += 10.0;

                // 6. Windows 默认应用设置直达按钮
                self.draw_text(rt, "Windows 默认看图应用", &self.fmt_body_bold, rect(inner_l, y + 5.0, inner_l + 190.0, y + 25.0), pal.text_primary);
                let def_btn = rect(inner_r - 188.0, y, inner_r, y + 30.0);
                self.push_hit(HitId::SettingsOpenDefaultApps, def_btn, true);
                let d_bg = if self.hovered_hit == HitId::SettingsOpenDefaultApps {
                    pal.primary_btn_hover
                } else {
                    pal.primary_btn_bg
                };
                if let Ok(b) = rt.CreateSolidColorBrush(&d_bg, None) {
                    rt.FillRoundedRectangle(&rrect(def_btn, RADIUS_BUTTON), &b);
                }
                self.draw_text(rt, "打开 Windows 默认应用设置", &self.fmt_caption_center, def_btn, pal.on_accent);
                y += 42.0;

                // 7. 后台与托盘实时状态卡片（一眼看清后台在哪 + 一键试用最小化/彻底退出）
                let card_r = rect(inner_l, y, inner_r, y + 76.0);
                if let Ok(bg) = rt.CreateSolidColorBrush(&pal.subtle_bg, None) {
                    rt.FillRoundedRectangle(&rrect(card_r, RADIUS_BUTTON), &bg);
                }
                if let Ok(bd) = rt.CreateSolidColorBrush(&pal.hairline, None) {
                    rt.DrawRoundedRectangle(&rrect(card_r, RADIUS_BUTTON), &bd, 1.0, None);
                }
                let dot_col = if state.tray_installed { pal.success } else { pal.warning };
                if let Ok(db) = rt.CreateSolidColorBrush(&dot_col, None) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: pt(card_r.left + 16.0, card_r.top + 20.0), radiusX: 4.0, radiusY: 4.0 },
                        &db,
                    );
                }
                let tray_status_line = if state.tray_installed {
                    "后台托盘已运行 · 任务栏右下角（或点 ^ 展开）可见大锤图标"
                } else {
                    "当前为独立预览模式 · 正式启动后常驻任务栏右下角托盘"
                };
                self.draw_text(
                    rt,
                    tray_status_line,
                    &self.fmt_caption,
                    rect(card_r.left + 26.0, card_r.top + 9.0, card_r.right - 12.0, card_r.top + 31.0),
                    pal.text_primary,
                );

                // 底部两枚克制快捷动作：最小化到托盘试试 + 彻底退出后台
                let hide_r = rect(card_r.left + 14.0, card_r.top + 38.0, card_r.left + 158.0, card_r.top + 66.0);
                let exit_r = rect(hide_r.right + 10.0, card_r.top + 38.0, hide_r.right + 124.0, card_r.top + 66.0);
                self.push_hit(HitId::SettingsHideToTray, hide_r, true);
                self.push_hit(HitId::SettingsForceExit, exit_r, true);

                let h_bg = if self.hovered_hit == HitId::SettingsHideToTray { pal.hover_overlay } else { pal.card_bg };
                if let Ok(b) = rt.CreateSolidColorBrush(&h_bg, None) {
                    rt.FillRoundedRectangle(&rrect(hide_r, RADIUS_KEYCAP), &b);
                }
                if let Ok(bd) = rt.CreateSolidColorBrush(&pal.border_strong, None) {
                    rt.DrawRoundedRectangle(&rrect(hide_r, RADIUS_KEYCAP), &bd, 1.0, None);
                }
                self.draw_text(rt, "最小化到托盘试试", &self.fmt_caption_center, hide_r, pal.text_primary);

                let e_hov = self.hovered_hit == HitId::SettingsForceExit;
                let e_bg = if e_hov { pal.danger_soft } else { pal.card_bg };
                let e_bd = if e_hov { pal.danger } else { pal.hairline };
                let e_fg = if e_hov { pal.danger } else { pal.text_secondary };
                if let Ok(b) = rt.CreateSolidColorBrush(&e_bg, None) {
                    rt.FillRoundedRectangle(&rrect(exit_r, RADIUS_KEYCAP), &b);
                }
                if let Ok(bd) = rt.CreateSolidColorBrush(&e_bd, None) {
                    rt.DrawRoundedRectangle(&rrect(exit_r, RADIUS_KEYCAP), &bd, 1.0, None);
                }
                self.draw_text(rt, "彻底退出后台", &self.fmt_caption_center, exit_r, e_fg);
            }
        }

        rt.PopAxisAlignedClip();

        // 3. 底栏（52px）：状态反馈 + 克制「恢复默认快捷键」按钮
        self.draw_divider(rt, pal, box_r.left, box_r.right, body_bot);
        let reset_r = rect(inner_r - 122.0, body_bot + 10.0, inner_r, box_r.bottom - 10.0);
        self.push_hit(HitId::SettingsResetHotkeys, reset_r, true);
        let r_bg = if self.hovered_hit == HitId::SettingsResetHotkeys {
            pal.subtle_hover
        } else {
            pal.subtle_bg
        };
        if let Ok(b) = rt.CreateSolidColorBrush(&r_bg, None) {
            rt.FillRoundedRectangle(&rrect(reset_r, RADIUS_BUTTON), &b);
        }
        if let Ok(bd) = rt.CreateSolidColorBrush(&pal.hairline, None) {
            rt.DrawRoundedRectangle(&rrect(reset_r, RADIUS_BUTTON), &bd, 1.0, None);
        }
        self.draw_text(rt, "恢复默认快捷键", &self.fmt_caption_center, reset_r, pal.text_primary);

        let (foot_txt, foot_col) = if state.settings.recording.is_some() {
            ("直接按下新按键或组合键 · Esc 取消 · Backspace 清除".to_string(), pal.accent)
        } else if let Some((msg, is_err)) = &state.settings.status_msg {
            (msg.clone(), if *is_err { pal.danger } else { pal.accent })
        } else {
            ("所有更改即时生效并自动保存 · 点击任意键帽即可改键".to_string(), pal.text_muted)
        };
        self.draw_text(
            rt,
            &foot_txt,
            &self.fmt_caption,
            rect(inner_l, body_bot, reset_r.left - 12.0, box_r.bottom),
            foot_col,
        );
    }

    unsafe fn draw_settings_hotkey_row(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        state: &AppState,
        inner_l: f32,
        inner_r: f32,
        y: f32,
        row_h: f32,
        act: HotkeyAction,
        clip_top: f32,
        clip_bot: f32,
    ) -> f32 {
        let row_r = rect(inner_l, y, inner_r, y + row_h);
        let is_rec = state.settings.recording == Some(act);
        let hid = HitId::SettingsHotkeyBtn(act);
        let is_hov = self.hovered_hit == hid;

        if is_rec || is_hov {
            let bg = if is_rec { pal.accent_soft } else { pal.hover_overlay };
            if let Ok(b) = rt.CreateSolidColorBrush(&bg, None) {
                rt.FillRoundedRectangle(&rrect(rect(row_r.left - 6.0, row_r.top + 2.0, row_r.right + 6.0, row_r.bottom - 2.0), RADIUS_BUTTON), &b);
            }
        }

        let kb = state.config.hotkeys.get(act);
        let btn_text = if is_rec {
            "按下新按键…".to_string()
        } else {
            kb.format_label()
        };
        let btn_w = if is_rec {
            116.0
        } else {
            (btn_text.chars().count() as f32 * 8.4 + 24.0).clamp(52.0, 146.0)
        };
        let btn_h = (row_h - 7.0).clamp(24.0, 28.0);
        let btn_r = rect(row_r.right - btn_w, row_r.top + (row_h - btn_h) * 0.5, row_r.right, row_r.bottom - (row_h - btn_h) * 0.5);

        // 仅在可视裁剪区内注册可点击热区，避免滚出顶/底部的行拦截点击
        if btn_r.bottom > clip_top && btn_r.top < clip_bot {
            self.push_hit(hid, btn_r, true);
        }

        // 全局热键行右侧紧邻键帽展示实时生效状态微标（绿点 已生效 / 冰晶蓝 已智能接管 / 琥珀色 未生效）
        let mut label_right = btn_r.left - 12.0;
        if !is_rec {
            if let Some(st) = state.hotkey_states.of(act) {
                let (dot_col, txt_col, badge_w) = match st {
                    GlobalHotkeyStatus::Registered => (pal.success, pal.success, 56.0),
                    GlobalHotkeyStatus::HookFallback => (pal.accent, pal.accent, 80.0),
                    GlobalHotkeyStatus::Failed => (pal.warning, pal.warning, 56.0),
                    GlobalHotkeyStatus::Unbound => (pal.text_muted, pal.text_muted, 56.0),
                };
                let badge_r = rect(btn_r.left - badge_w - 10.0, row_r.top, btn_r.left - 10.0, row_r.bottom);
                let cy = (row_r.top + row_r.bottom) * 0.5;
                if let Ok(db) = rt.CreateSolidColorBrush(&dot_col, None) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE { point: pt(badge_r.left + 4.0, cy), radiusX: 3.2, radiusY: 3.2 },
                        &db,
                    );
                }
                self.draw_text(
                    rt,
                    st.short_label(),
                    &self.fmt_caption,
                    rect(badge_r.left + 12.0, badge_r.top, badge_r.right, badge_r.bottom),
                    txt_col,
                );
                label_right = badge_r.left - 8.0;
            }
        }

        self.draw_text(
            rt,
            act.label(),
            &self.fmt_body,
            rect(row_r.left, row_r.top, label_right, row_r.bottom),
            if is_rec { pal.accent } else { pal.text_primary },
        );

        let (kb_bg, kb_bd, kb_fg) = if is_rec {
            (pal.primary_btn_bg, pal.accent, pal.on_accent)
        } else if is_hov {
            (pal.subtle_hover, pal.accent, pal.text_primary)
        } else if !kb.is_bound() {
            (pal.subtle_bg, pal.hairline, pal.text_muted)
        } else {
            (pal.subtle_bg, pal.border_strong, pal.text_primary)
        };
        if let Ok(b) = rt.CreateSolidColorBrush(&kb_bg, None) {
            rt.FillRoundedRectangle(&rrect(btn_r, RADIUS_KEYCAP), &b);
        }
        if let Ok(bd) = rt.CreateSolidColorBrush(&kb_bd, None) {
            rt.DrawRoundedRectangle(&rrect(btn_r, RADIUS_KEYCAP), &bd, if is_rec { 1.5 } else { 1.0 }, None);
        }
        if is_rec || !kb.is_bound() {
            self.draw_text(rt, &btn_text, &self.fmt_caption_center, btn_r, kb_fg);
        } else {
            self.draw_text_tabular(rt, &btn_text, &self.fmt_mono_center, btn_r, kb_fg);
        }

        y + row_h
    }

    unsafe fn draw_toggle_switch(
        &self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        r: D2D_RECT_F,
        on: bool,
        hovered: bool,
    ) {
        let rad = (r.bottom - r.top) * 0.5;
        let bg = if on {
            if hovered { pal.primary_btn_hover } else { pal.primary_btn_bg }
        } else if hovered {
            pal.subtle_hover
        } else {
            pal.subtle_bg
        };
        if let Ok(b) = rt.CreateSolidColorBrush(&bg, None) {
            rt.FillRoundedRectangle(&rrect(r, rad), &b);
        }
        if !on {
            if let Ok(bd) = rt.CreateSolidColorBrush(&pal.border_strong, None) {
                rt.DrawRoundedRectangle(&rrect(r, rad), &bd, 1.0, None);
            }
        }
        let cy = (r.top + r.bottom) * 0.5;
        let knob_r = rad - 3.5;
        let cx = if on { r.right - rad } else { r.left + rad };
        let knob_col = if on { pal.on_accent } else { pal.text_secondary };
        if let Ok(kb) = rt.CreateSolidColorBrush(&knob_col, None) {
            rt.FillEllipse(&D2D1_ELLIPSE { point: pt(cx, cy), radiusX: knob_r, radiusY: knob_r }, &kb);
        }
    }

    unsafe fn draw_seg_pair(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        r: D2D_RECT_F,
        left: (&str, HitId, bool),
        right: (&str, HitId, bool),
    ) {
        if let Ok(b) = rt.CreateSolidColorBrush(&pal.subtle_bg, None) {
            rt.FillRoundedRectangle(&rrect(r, RADIUS_BUTTON), &b);
        }
        if let Ok(bd) = rt.CreateSolidColorBrush(&pal.hairline, None) {
            rt.DrawRoundedRectangle(&rrect(r, RADIUS_BUTTON), &bd, 1.0, None);
        }
        let hw = (r.right - r.left - 4.0) * 0.5;
        let lr = rect(r.left + 2.0, r.top + 2.0, r.left + 2.0 + hw, r.bottom - 2.0);
        let rr = rect(lr.right, r.top + 2.0, r.right - 2.0, r.bottom - 2.0);
        for (item, br) in [(left, lr), (right, rr)] {
            let (label, hid, active) = item;
            self.push_hit(hid, br, true);
            let hov = self.hovered_hit == hid;
            if active {
                if let Ok(b) = rt.CreateSolidColorBrush(&pal.primary_btn_bg, None) {
                    rt.FillRoundedRectangle(&rrect(br, RADIUS_KEYCAP), &b);
                }
            } else if hov {
                if let Ok(b) = rt.CreateSolidColorBrush(&pal.hover_overlay, None) {
                    rt.FillRoundedRectangle(&rrect(br, RADIUS_KEYCAP), &b);
                }
            }
            self.draw_text(rt, label, &self.fmt_caption_center, br, if active { pal.on_accent } else { pal.text_secondary });
        }
    }

    // MARK: - 通用绘制助手

    fn push_hit(&mut self, id: HitId, r: D2D_RECT_F, focusable: bool) {
        self.hits.push(HitBox { id, rect: r, focusable });
    }

    unsafe fn draw_divider(&self, rt: &ID2D1HwndRenderTarget, pal: &Palette, l: f32, r: f32, y: f32) {
        if let Ok(hl) = rt.CreateSolidColorBrush(&pal.hairline, None) {
            rt.DrawLine(pt(l, y), pt(r, y), &hl, 1.0, None);
        }
    }

    unsafe fn draw_icon_button<F>(
        &self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        r: D2D_RECT_F,
        id: HitId,
        active: bool,
        draw_icon: F,
    ) where
        F: FnOnce(&Self, D2D_RECT_F, D2D1_COLOR_F),
    {
        let hovered = self.hovered_hit == id;
        if active {
            if let Ok(b) = rt.CreateSolidColorBrush(&pal.accent_soft, None) {
                rt.FillRoundedRectangle(&rrect(r, RADIUS_BUTTON), &b);
            }
        } else if hovered {
            if let Ok(b) = rt.CreateSolidColorBrush(&pal.hover_overlay, None) {
                rt.FillRoundedRectangle(&rrect(r, RADIUS_BUTTON), &b);
            }
        }
        let col = if active { pal.accent } else { pal.text_primary };
        let side = ((r.right - r.left).min(r.bottom - r.top) - 10.0).clamp(12.0, 16.0);
        let cx = (r.left + r.right) * 0.5;
        let cy = (r.top + r.bottom) * 0.5;
        let ir = rect(cx - side * 0.5, cy - side * 0.5, cx + side * 0.5, cy + side * 0.5);
        draw_icon(self, ir, col);
    }

    unsafe fn draw_text_btn_small(
        &self,
        rt: &ID2D1HwndRenderTarget,
        pal: &Palette,
        r: D2D_RECT_F,
        id: HitId,
        label: &str,
    ) {
        if self.hovered_hit == id {
            if let Ok(b) = rt.CreateSolidColorBrush(&pal.hover_overlay, None) {
                rt.FillRoundedRectangle(&rrect(r, RADIUS_BUTTON), &b);
            }
        }
        self.draw_text_tabular(rt, label, &self.fmt_mono_center, r, pal.text_primary);
    }

    unsafe fn draw_text(
        &self,
        rt: &ID2D1HwndRenderTarget,
        text: &str,
        fmt: &IDWriteTextFormat,
        r: D2D_RECT_F,
        color: D2D1_COLOR_F,
    ) {
        if text.is_empty() {
            return;
        }
        let w = wide_slice(text);
        if let Ok(br) = rt.CreateSolidColorBrush(&color, None) {
            rt.DrawText(&w, fmt, &r, &br, D2D1_DRAW_TEXT_OPTIONS_CLIP, windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL);
        }
    }

    unsafe fn draw_text_tabular(
        &self,
        rt: &ID2D1HwndRenderTarget,
        text: &str,
        fmt: &IDWriteTextFormat,
        r: D2D_RECT_F,
        color: D2D1_COLOR_F,
    ) {
        if text.is_empty() {
            return;
        }
        let w = wide_slice(text);
        let max_w = (r.right - r.left).max(1.0);
        let max_h = (r.bottom - r.top).max(1.0);
        if let Ok(layout) = self.dwrite.CreateTextLayout(&w, fmt, max_w, max_h) {
            if let Some(typo) = &self.typography_tabular {
                let _ = layout.SetTypography(
                    typo,
                    DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: w.len() as u32,
                    },
                );
            }
            if let Ok(br) = rt.CreateSolidColorBrush(&color, None) {
                rt.DrawTextLayout(pt(r.left, r.top), &layout, &br, D2D1_DRAW_TEXT_OPTIONS_CLIP);
            }
        } else {
            self.draw_text(rt, text, fmt, r, color);
        }
    }

    // MARK: - 100% 纯单色线性矢量图标库（1.5–1.75px，零 Emoji）

    unsafe fn icon_chevron_left(&self, rt: &ID2D1HwndRenderTarget, r: D2D_RECT_F, col: D2D1_COLOR_F) {
        if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
            let cx = (r.left + r.right) * 0.5;
            let cy = (r.top + r.bottom) * 0.5;
            rt.DrawLine(pt(cx + 2.5, cy - 5.0), pt(cx - 2.5, cy), &b, 1.6, Some(&self.stroke_15));
            rt.DrawLine(pt(cx - 2.5, cy), pt(cx + 2.5, cy + 5.0), &b, 1.6, Some(&self.stroke_15));
        }
    }

    unsafe fn icon_chevron_right(&self, rt: &ID2D1HwndRenderTarget, r: D2D_RECT_F, col: D2D1_COLOR_F) {
        if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
            let cx = (r.left + r.right) * 0.5;
            let cy = (r.top + r.bottom) * 0.5;
            rt.DrawLine(pt(cx - 2.5, cy - 5.0), pt(cx + 2.5, cy), &b, 1.6, Some(&self.stroke_15));
            rt.DrawLine(pt(cx + 2.5, cy), pt(cx - 2.5, cy + 5.0), &b, 1.6, Some(&self.stroke_15));
        }
    }

    unsafe fn icon_rotate_cw(&self, rt: &ID2D1HwndRenderTarget, r: D2D_RECT_F, col: D2D1_COLOR_F) {
        if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
            let cx = (r.left + r.right) * 0.5;
            let cy = (r.top + r.bottom) * 0.5;
            let rad = ((r.right - r.left).min(r.bottom - r.top) * 0.42).max(4.0);
            rt.DrawEllipse(&D2D1_ELLIPSE { point: pt(cx, cy), radiusX: rad, radiusY: rad }, &b, 1.5, Some(&self.stroke_15));
            // 顺时针箭头
            rt.DrawLine(pt(cx + rad - 2.5, cy - 3.5), pt(cx + rad + 1.5, cy - 0.5), &b, 1.5, Some(&self.stroke_15));
            rt.DrawLine(pt(cx + rad + 1.5, cy - 0.5), pt(cx + rad - 1.5, cy + 2.5), &b, 1.5, Some(&self.stroke_15));
        }
    }

    unsafe fn icon_star(&self, rt: &ID2D1HwndRenderTarget, r: D2D_RECT_F, col: D2D1_COLOR_F, filled: bool) {
        if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
            let cx = (r.left + r.right) * 0.5;
            let cy = (r.top + r.bottom) * 0.5;
            let ro = ((r.right - r.left).min(r.bottom - r.top) * 0.48).max(4.0);
            let ri = ro * 0.45;
            let mut pts = [Vector2::default(); 10];
            for i in 0..10 {
                let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                let rad = if i % 2 == 0 { ro } else { ri };
                pts[i] = pt(cx + rad * ang.cos(), cy + rad * ang.sin());
            }
            for i in 0..10 {
                rt.DrawLine(pts[i], pts[(i + 1) % 10], &b, if filled { 2.0 } else { 1.45 }, Some(&self.stroke_15));
            }
            if filled {
                rt.FillEllipse(&D2D1_ELLIPSE { point: pt(cx, cy), radiusX: ri * 0.95, radiusY: ri * 0.95 }, &b);
            }
        }
    }

    unsafe fn icon_arena(&self, rt: &ID2D1HwndRenderTarget, r: D2D_RECT_F, col: D2D1_COLOR_F) {
        if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
            let cx = (r.left + r.right) * 0.5;
            rt.DrawRoundedRectangle(&rrect(r, 2.5), &b, 1.5, Some(&self.stroke_15));
            rt.DrawLine(pt(cx, r.top), pt(cx, r.bottom), &b, 1.5, Some(&self.stroke_15));
        }
    }

    unsafe fn icon_pin(&self, rt: &ID2D1HwndRenderTarget, r: D2D_RECT_F, col: D2D1_COLOR_F) {
        if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
            let cx = (r.left + r.right) * 0.5;
            rt.DrawLine(pt(r.left + 3.0, r.top + 2.0), pt(r.right - 3.0, r.top + 2.0), &b, 1.5, Some(&self.stroke_15));
            rt.DrawLine(pt(r.left + 4.5, r.top + 2.0), pt(r.left + 3.5, r.top + 8.5), &b, 1.5, Some(&self.stroke_15));
            rt.DrawLine(pt(r.right - 4.5, r.top + 2.0), pt(r.right - 3.5, r.top + 8.5), &b, 1.5, Some(&self.stroke_15));
            rt.DrawLine(pt(r.left + 2.0, r.top + 8.5), pt(r.right - 2.0, r.top + 8.5), &b, 1.5, Some(&self.stroke_15));
            rt.DrawLine(pt(cx, r.top + 8.5), pt(cx, r.bottom - 1.0), &b, 1.5, Some(&self.stroke_15));
        }
    }

    unsafe fn icon_eyedropper(&self, rt: &ID2D1HwndRenderTarget, r: D2D_RECT_F, col: D2D1_COLOR_F) {
        if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
            // 清晰斜向吸管轮廓（橡胶滴头 + 护环 + 细尖管）
            let l = r.left;
            let t = r.top;
            let ri = r.right;
            let bo = r.bottom;
            // 右上橡胶滴头圆弧端
            rt.DrawEllipse(&D2D1_ELLIPSE { point: pt(ri - 3.6, t + 3.6), radiusX: 2.3, radiusY: 2.3 }, &b, 1.45, Some(&self.stroke_15));
            // 斜向护环
            rt.DrawLine(pt(ri - 7.8, t + 2.8), pt(ri - 2.8, t + 7.8), &b, 1.5, Some(&self.stroke_15));
            // 吸管双边管身与滴尖
            rt.DrawLine(pt(ri - 6.6, t + 4.8), pt(l + 3.0, bo - 4.8), &b, 1.4, Some(&self.stroke_15));
            rt.DrawLine(pt(ri - 4.8, t + 6.6), pt(l + 4.8, bo - 3.0), &b, 1.4, Some(&self.stroke_15));
            rt.DrawLine(pt(l + 3.0, bo - 4.8), pt(l + 1.4, bo - 1.4), &b, 1.4, Some(&self.stroke_15));
            rt.DrawLine(pt(l + 4.8, bo - 3.0), pt(l + 1.4, bo - 1.4), &b, 1.4, Some(&self.stroke_15));
        }
    }

    unsafe fn icon_info(&self, rt: &ID2D1HwndRenderTarget, r: D2D_RECT_F, col: D2D1_COLOR_F) {
        if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
            let cx = (r.left + r.right) * 0.5;
            let cy = (r.top + r.bottom) * 0.5;
            let rad = ((r.right - r.left).min(r.bottom - r.top) * 0.48).max(4.0);
            rt.DrawEllipse(&D2D1_ELLIPSE { point: pt(cx, cy), radiusX: rad, radiusY: rad }, &b, 1.5, Some(&self.stroke_15));
            rt.FillEllipse(&D2D1_ELLIPSE { point: pt(cx, cy - 3.0), radiusX: 1.0, radiusY: 1.0 }, &b);
            rt.DrawLine(pt(cx, cy - 0.5), pt(cx, cy + 3.8), &b, 1.6, Some(&self.stroke_15));
        }
    }

    unsafe fn icon_trash(&self, rt: &ID2D1HwndRenderTarget, r: D2D_RECT_F, col: D2D1_COLOR_F) {
        if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
            rt.DrawLine(pt(r.left + 1.5, r.top + 3.5), pt(r.right - 1.5, r.top + 3.5), &b, 1.5, Some(&self.stroke_15));
            rt.DrawLine(pt(r.left + 5.0, r.top + 1.5), pt(r.right - 5.0, r.top + 1.5), &b, 1.5, Some(&self.stroke_15));
            rt.DrawRoundedRectangle(
                &rrect(rect(r.left + 3.0, r.top + 3.5, r.right - 3.0, r.bottom - 1.0), 1.5),
                &b,
                1.5,
                Some(&self.stroke_15),
            );
            let cx = (r.left + r.right) * 0.5;
            rt.DrawLine(pt(cx - 1.8, r.top + 6.5), pt(cx - 1.8, r.bottom - 3.5), &b, 1.3, Some(&self.stroke_15));
            rt.DrawLine(pt(cx + 1.8, r.top + 6.5), pt(cx + 1.8, r.bottom - 3.5), &b, 1.3, Some(&self.stroke_15));
        }
    }

    unsafe fn icon_theme(&self, rt: &ID2D1HwndRenderTarget, r: D2D_RECT_F, col: D2D1_COLOR_F, is_dark: bool) {
        if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
            let cx = (r.left + r.right) * 0.5;
            let cy = (r.top + r.bottom) * 0.5;
            if is_dark {
                // 太阳图标（提示切换浅色）
                rt.DrawEllipse(&D2D1_ELLIPSE { point: pt(cx, cy), radiusX: 3.4, radiusY: 3.4 }, &b, 1.5, Some(&self.stroke_15));
                for i in 0..8 {
                    let ang = i as f32 * std::f32::consts::FRAC_PI_4;
                    rt.DrawLine(
                        pt(cx + 5.5 * ang.cos(), cy + 5.5 * ang.sin()),
                        pt(cx + 7.2 * ang.cos(), cy + 7.2 * ang.sin()),
                        &b,
                        1.4,
                        Some(&self.stroke_15),
                    );
                }
            } else {
                // 精致单色线性新月图标（双圆弧 PathGeometry，彻底告别圆内竖线）
                if let Ok(geo) = self.d2d.CreatePathGeometry() {
                    if let Ok(sink) = geo.Open() {
                        let start = pt(cx + 1.2, cy - 5.6);
                        let end = pt(cx + 5.6, cy + 1.8);
                        sink.BeginFigure(start, D2D1_FIGURE_BEGIN_HOLLOW);
                        sink.AddArc(&D2D1_ARC_SEGMENT {
                            point: end,
                            size: D2D_SIZE_F { width: 6.2, height: 6.2 },
                            rotationAngle: 0.0,
                            sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                            arcSize: D2D1_ARC_SIZE_LARGE,
                        });
                        sink.AddArc(&D2D1_ARC_SEGMENT {
                            point: start,
                            size: D2D_SIZE_F { width: 5.0, height: 5.0 },
                            rotationAngle: 0.0,
                            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                            arcSize: D2D1_ARC_SIZE_SMALL,
                        });
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        if sink.Close().is_ok() {
                            rt.DrawGeometry(&geo, &b, 1.5, Some(&self.stroke_15));
                        }
                    }
                }
            }
        }
    }

    unsafe fn icon_search(&self, rt: &ID2D1HwndRenderTarget, r: D2D_RECT_F, col: D2D1_COLOR_F) {
        if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
            let cx = r.left + (r.right - r.left) * 0.42;
            let cy = r.top + (r.bottom - r.top) * 0.42;
            let rad = ((r.right - r.left).min(r.bottom - r.top) * 0.34).max(3.5);
            rt.DrawEllipse(&D2D1_ELLIPSE { point: pt(cx, cy), radiusX: rad, radiusY: rad }, &b, 1.5, Some(&self.stroke_15));
            rt.DrawLine(pt(cx + rad * 0.72, cy + rad * 0.72), pt(r.right - 1.0, r.bottom - 1.0), &b, 1.6, Some(&self.stroke_15));
        }
    }

    unsafe fn icon_settings(&self, rt: &ID2D1HwndRenderTarget, r: D2D_RECT_F, col: D2D1_COLOR_F) {
        if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
            let cx = (r.left + r.right) * 0.5;
            let cy = (r.top + r.bottom) * 0.5;
            // 纯单色线性齿轮（内圆 + 外圈 + 8 齿，1.4px 圆头描边）
            rt.DrawEllipse(&D2D1_ELLIPSE { point: pt(cx, cy), radiusX: 2.3, radiusY: 2.3 }, &b, 1.4, Some(&self.stroke_15));
            rt.DrawEllipse(&D2D1_ELLIPSE { point: pt(cx, cy), radiusX: 5.0, radiusY: 5.0 }, &b, 1.4, Some(&self.stroke_15));
            for i in 0..8 {
                let ang = i as f32 * std::f32::consts::FRAC_PI_4;
                rt.DrawLine(
                    pt(cx + 5.1 * ang.cos(), cy + 5.1 * ang.sin()),
                    pt(cx + 7.1 * ang.cos(), cy + 7.1 * ang.sin()),
                    &b,
                    1.55,
                    Some(&self.stroke_15),
                );
            }
        }
    }

    unsafe fn icon_close(&self, rt: &ID2D1HwndRenderTarget, r: D2D_RECT_F, col: D2D1_COLOR_F) {
        if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
            rt.DrawLine(pt(r.left + 2.0, r.top + 2.0), pt(r.right - 2.0, r.bottom - 2.0), &b, 1.5, Some(&self.stroke_15));
            rt.DrawLine(pt(r.right - 2.0, r.top + 2.0), pt(r.left + 2.0, r.bottom - 2.0), &b, 1.5, Some(&self.stroke_15));
        }
    }

    unsafe fn icon_photo_large(&self, rt: &ID2D1HwndRenderTarget, r: D2D_RECT_F, col: D2D1_COLOR_F) {
        if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
            rt.DrawRoundedRectangle(&rrect(r, 8.0), &b, 1.75, Some(&self.stroke_175));
            let w = r.right - r.left;
            let h = r.bottom - r.top;
            rt.DrawEllipse(&D2D1_ELLIPSE { point: pt(r.left + w * 0.32, r.top + h * 0.34), radiusX: 4.5, radiusY: 4.5 }, &b, 1.6, Some(&self.stroke_175));
            rt.DrawLine(pt(r.left + 6.0, r.bottom - 12.0), pt(r.left + w * 0.40, r.top + h * 0.56), &b, 1.75, Some(&self.stroke_175));
            rt.DrawLine(pt(r.left + w * 0.40, r.top + h * 0.56), pt(r.left + w * 0.58, r.top + h * 0.72), &b, 1.75, Some(&self.stroke_175));
            rt.DrawLine(pt(r.left + w * 0.58, r.top + h * 0.72), pt(r.left + w * 0.74, r.top + h * 0.48), &b, 1.75, Some(&self.stroke_175));
            rt.DrawLine(pt(r.left + w * 0.74, r.top + h * 0.48), pt(r.right - 6.0, r.bottom - 10.0), &b, 1.75, Some(&self.stroke_175));
        }
    }

    unsafe fn icon_broken_image(&self, rt: &ID2D1HwndRenderTarget, r: D2D_RECT_F, col: D2D1_COLOR_F) {
        if let Ok(b) = rt.CreateSolidColorBrush(&col, None) {
            rt.DrawRoundedRectangle(&rrect(r, 7.0), &b, 1.75, Some(&self.stroke_175));
            let cx = (r.left + r.right) * 0.5;
            let cy = (r.top + r.bottom) * 0.5;
            rt.DrawLine(pt(cx - 8.0, cy - 8.0), pt(cx + 8.0, cy + 8.0), &b, 1.75, Some(&self.stroke_175));
            rt.DrawLine(pt(cx + 8.0, cy - 8.0), pt(cx - 8.0, cy + 8.0), &b, 1.75, Some(&self.stroke_175));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn middle_truncate_preserves_head_and_filename() {
        let p = r"C:\Users\Demo\Pictures\samples\collection_2026\01_harbor_sunset.jpg";
        let t = middle_truncate_path(p, 32);
        assert!(t.chars().count() <= 32);
        assert!(t.starts_with(r"C:\Users\"));
        assert!(t.contains('…'));
        assert!(t.ends_with("01_harbor_sunset.jpg"));
    }

    #[test]
    fn settings_panel_geometry_and_scroll_bounds_valid() {
        let (r_wide, body_wide, max_wide) = Renderer::settings_panel_geometry(1280.0, 800.0);
        assert!(r_wide.right - r_wide.left <= 588.0);
        assert!(r_wide.top >= TITLEBAR_HEIGHT + 8.0);
        assert!(body_wide >= 360.0);
        assert_eq!(max_wide, 0.0);

        let (r_small, _, max_small) = Renderer::settings_panel_geometry(720.0, 520.0);
        assert!(r_small.right <= 720.0);
        assert!(max_small > 0.0);
    }
}
