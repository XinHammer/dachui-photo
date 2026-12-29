//! XinHammer Windows Design System v6.1 桌面设计令牌

use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

impl ThemeMode {
    pub fn toggle(self) -> Self {
        match self {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
        }
    }

    pub fn is_dark(self) -> bool {
        matches!(self, ThemeMode::Dark)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    // 画布与标题栏
    pub stage_bg: D2D1_COLOR_F,
    pub canvas_top: D2D1_COLOR_F,
    pub canvas_mid: D2D1_COLOR_F,
    pub canvas_bottom: D2D1_COLOR_F,
    pub titlebar_bg: D2D1_COLOR_F,
    // 表面层级（高不透明度实底）
    pub card_bg: D2D1_COLOR_F,
    pub float_bg: D2D1_COLOR_F,
    pub subtle_bg: D2D1_COLOR_F,
    pub subtle_hover: D2D1_COLOR_F,
    pub hover_overlay: D2D1_COLOR_F,
    pub modal_scrim: D2D1_COLOR_F,
    // 描边与分割线
    pub hairline: D2D1_COLOR_F,
    pub border_strong: D2D1_COLOR_F,
    // 文字三阶
    pub text_primary: D2D1_COLOR_F,
    pub text_secondary: D2D1_COLOR_F,
    pub text_muted: D2D1_COLOR_F,
    // 主强调色（默认冰晶蔚蓝 royal_sapphire）
    pub accent: D2D1_COLOR_F,
    #[allow(dead_code)]
    pub accent_hover: D2D1_COLOR_F,
    pub accent_soft: D2D1_COLOR_F,
    // 实底主按钮色（深色压稳 #1F7AE0 配纯白字保证高对比度）
    pub primary_btn_bg: D2D1_COLOR_F,
    pub primary_btn_hover: D2D1_COLOR_F,
    pub on_accent: D2D1_COLOR_F,
    // 语义色（低饱和克制）
    #[allow(dead_code)]
    pub success: D2D1_COLOR_F,
    pub warning: D2D1_COLOR_F,
    pub danger: D2D1_COLOR_F,
    pub danger_soft: D2D1_COLOR_F,
    pub win_close_hover: D2D1_COLOR_F,
}

pub const fn rgba(hex: u32, alpha: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a: alpha,
    }
}

pub fn palette(mode: ThemeMode) -> Palette {
    match mode {
        ThemeMode::Dark => Palette {
            is_dark: true,
            // 柔和深炭色（#111111）+ 纯净中性暗底防色偏
            stage_bg: rgba(0x111111, 1.0),
            canvas_top: rgba(0x111111, 1.0),
            canvas_mid: rgba(0x111111, 1.0),
            canvas_bottom: rgba(0x101012, 1.0),
            titlebar_bg: rgba(0x151517, 1.0),
            card_bg: rgba(0x191919, 1.0),
            float_bg: rgba(0x1F1F1F, 0.98),
            subtle_bg: rgba(0x242424, 1.0),
            subtle_hover: rgba(0x2C2C2C, 1.0),
            hover_overlay: rgba(0xFFFFFF, 0.065),
            modal_scrim: rgba(0x000000, 0.54),
            hairline: rgba(0xFFFFFF, 0.08),
            border_strong: rgba(0xFFFFFF, 0.16),
            // 柔白三阶 90% / 52% / 34%
            text_primary: rgba(0xFFFFFF, 0.90),
            text_secondary: rgba(0xFFFFFF, 0.52),
            text_muted: rgba(0xFFFFFF, 0.34),
            // 冰晶蔚蓝深色态 #3AA2FF（实底主钮压稳 #1F7AE0 配纯白字）
            accent: rgba(0x3AA2FF, 1.0),
            accent_hover: rgba(0x5CB3FF, 1.0),
            accent_soft: rgba(0x3AA2FF, 0.20),
            primary_btn_bg: rgba(0x1F7AE0, 1.0),
            primary_btn_hover: rgba(0x2B87EE, 1.0),
            on_accent: rgba(0xFFFFFF, 1.0),
            success: rgba(0x22C55E, 1.0),
            warning: rgba(0xF59E0B, 1.0),
            danger: rgba(0xEF4444, 1.0),
            danger_soft: rgba(0xEF4444, 0.16),
            win_close_hover: rgba(0xC42B1C, 1.0),
        },
        ThemeMode::Light => Palette {
            is_dark: false,
            // 浅色底层大气层渐变 #D4E7FF -> #EAF3FF -> #F7F9FC + 纯净高不透明舞台
            stage_bg: rgba(0xF7F9FC, 1.0),
            canvas_top: rgba(0xD4E7FF, 1.0),
            canvas_mid: rgba(0xEAF3FF, 1.0),
            canvas_bottom: rgba(0xF7F9FC, 1.0),
            titlebar_bg: rgba(0xF4F8FD, 1.0),
            card_bg: rgba(0xFFFFFF, 1.0),
            float_bg: rgba(0xFFFFFF, 0.98),
            subtle_bg: rgba(0xEFF3F8, 1.0),
            subtle_hover: rgba(0xE6EDF5, 1.0),
            hover_overlay: rgba(0x0F172A, 0.05),
            modal_scrim: rgba(0x0F172A, 0.24),
            hairline: rgba(0x0F172A, 0.08),
            border_strong: rgba(0x0F172A, 0.16),
            // 浅色文字三阶 #0F172A / #525B6B / #8892A2
            text_primary: rgba(0x0F172A, 1.0),
            text_secondary: rgba(0x525B6B, 1.0),
            text_muted: rgba(0x8892A2, 1.0),
            // 冰晶蔚蓝浅色态 #1574EE
            accent: rgba(0x1574EE, 1.0),
            accent_hover: rgba(0x1162CC, 1.0),
            accent_soft: rgba(0x1574EE, 0.12),
            primary_btn_bg: rgba(0x1574EE, 1.0),
            primary_btn_hover: rgba(0x1162CC, 1.0),
            on_accent: rgba(0xFFFFFF, 1.0),
            success: rgba(0x15803D, 1.0),
            warning: rgba(0xD97706, 1.0),
            danger: rgba(0xDC2626, 1.0),
            danger_soft: rgba(0xDC2626, 0.12),
            win_close_hover: rgba(0xC42B1C, 1.0),
        },
    }
}

// 尺度常量（严格对齐 WINDOWS-SPEC.md v6.1）
pub const TITLEBAR_HEIGHT: f32 = 40.0;
pub const CAPTION_BTN_WIDTH: f32 = 46.0;
pub const CAPTION_RESERVED_RIGHT: f32 = 152.0; // >= 152px 防高 DPI 裁切
pub const RADIUS_WINDOW: f32 = 12.0;
pub const RADIUS_DRAWER: f32 = 10.0;
pub const RADIUS_BUTTON: f32 = 6.0;
pub const RADIUS_KEYCAP: f32 = 4.0;
pub const FONT_MIN_DIP: f32 = 12.0;
pub const FONT_BODY_DIP: f32 = 14.0;
pub const FONT_TITLE_DIP: f32 = 15.0;
pub const FONT_SECTION_DIP: f32 = 16.0;
pub const FONT_HERO_DIP: f32 = 22.0;
pub const FOCUS_RING_WIDTH: f32 = 2.0;
pub const COMMAND_PALETTE_WIDTH: f32 = 560.0;
pub const EXIF_DRAWER_DEFAULT_W: f32 = 288.0;
pub const EXIF_DRAWER_MIN_W: f32 = 220.0;
pub const EXIF_DRAWER_MAX_W: f32 = 420.0;
#[allow(dead_code)]
pub const SNAP_COMPACT_WIDTH: f32 = 1024.0;
pub const SNAP_NARROW_WIDTH: f32 = 640.0;
