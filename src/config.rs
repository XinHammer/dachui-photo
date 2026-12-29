//! 轻量持久化配置、全快捷键按键绑定与开机自启管理（%AppData%\DachuiPhotoViewer\config.json，零外部 serde 依赖）

use crate::theme::ThemeMode;
use std::fs;
use std::path::{Path, PathBuf};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
};
use windows::core::PCWSTR;

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE_NAME: &str = "DachuiPhotoViewer";

// MARK: - 结构化快捷键绑定（支持任意 Ctrl/Alt/Shift + 主键及单键）

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyBinding {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Win32 Virtual-Key Code（0 表示未绑定）
    pub vk: u16,
}

impl KeyBinding {
    pub const fn new(ctrl: bool, alt: bool, shift: bool, vk: u16) -> Self {
        Self { ctrl, alt, shift, vk }
    }

    pub const fn key(vk: u16) -> Self {
        Self { ctrl: false, alt: false, shift: false, vk }
    }

    pub const fn unbound() -> Self {
        Self { ctrl: false, alt: false, shift: false, vk: 0 }
    }

    pub const fn is_bound(self) -> bool {
        self.vk != 0
    }

    /// 判断是否为纯修饰键（录制快捷键时忽略，等待主键按下）
    pub const fn is_modifier_vk(vk: u16) -> bool {
        matches!(
            vk,
            0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0..=0xA5
        )
    }

    /// 判断虚拟键码是否支持绑定与友好展示
    pub fn is_supported_vk(vk: u16) -> bool {
        vk_to_name(vk).is_some()
    }

    pub fn from_recorded(ctrl: bool, alt: bool, shift: bool, vk: u16) -> Option<Self> {
        if Self::is_modifier_vk(vk) || !Self::is_supported_vk(vk) {
            return None;
        }
        Some(Self { ctrl, alt, shift, vk })
    }

    pub fn format_label(self) -> String {
        if self.vk == 0 {
            return "未设置".to_string();
        }
        let mut parts = Vec::with_capacity(4);
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        let key_name = vk_to_name(self.vk).unwrap_or("?");
        parts.push(key_name);
        parts.join("+")
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("none")
            || trimmed == "未设置"
        {
            return Some(Self::unbound());
        }
        let mut ctrl = false;
        let mut alt = false;
        let mut shift = false;
        let mut main_vk: Option<u16> = None;

        for token in trimmed.split('+') {
            let t = token.trim();
            if t.is_empty() {
                continue;
            }
            if t.eq_ignore_ascii_case("ctrl") || t.eq_ignore_ascii_case("control") {
                ctrl = true;
            } else if t.eq_ignore_ascii_case("alt") {
                alt = true;
            } else if t.eq_ignore_ascii_case("shift") {
                shift = true;
            } else if let Some(vk) = name_to_vk(t) {
                main_vk = Some(vk);
            } else {
                return None;
            }
        }
        let vk = main_vk?;
        Some(Self { ctrl, alt, shift, vk })
    }

    pub fn win32_mods_and_vk(self) -> Option<(HOT_KEY_MODIFIERS, u32)> {
        if self.vk == 0 {
            return None;
        }
        let mut mods = MOD_NOREPEAT;
        if self.ctrl {
            mods |= MOD_CONTROL;
        }
        if self.alt {
            mods |= MOD_ALT;
        }
        if self.shift {
            mods |= MOD_SHIFT;
        }
        Some((mods, self.vk as u32))
    }

    pub fn matches_input(self, ctrl: bool, alt: bool, shift: bool, vk: u16) -> bool {
        self.vk != 0 && self.vk == vk && self.ctrl == ctrl && self.alt == alt && self.shift == shift
    }
}

pub fn vk_to_name(vk: u16) -> Option<&'static str> {
    match vk {
        0x41 => Some("A"),
        0x42 => Some("B"),
        0x43 => Some("C"),
        0x44 => Some("D"),
        0x45 => Some("E"),
        0x46 => Some("F"),
        0x47 => Some("G"),
        0x48 => Some("H"),
        0x49 => Some("I"),
        0x4A => Some("J"),
        0x4B => Some("K"),
        0x4C => Some("L"),
        0x4D => Some("M"),
        0x4E => Some("N"),
        0x4F => Some("O"),
        0x50 => Some("P"),
        0x51 => Some("Q"),
        0x52 => Some("R"),
        0x53 => Some("S"),
        0x54 => Some("T"),
        0x55 => Some("U"),
        0x56 => Some("V"),
        0x57 => Some("W"),
        0x58 => Some("X"),
        0x59 => Some("Y"),
        0x5A => Some("Z"),
        0x30 => Some("0"),
        0x31 => Some("1"),
        0x32 => Some("2"),
        0x33 => Some("3"),
        0x34 => Some("4"),
        0x35 => Some("5"),
        0x36 => Some("6"),
        0x37 => Some("7"),
        0x38 => Some("8"),
        0x39 => Some("9"),
        0x70 => Some("F1"),
        0x71 => Some("F2"),
        0x72 => Some("F3"),
        0x73 => Some("F4"),
        0x74 => Some("F5"),
        0x75 => Some("F6"),
        0x76 => Some("F7"),
        0x77 => Some("F8"),
        0x78 => Some("F9"),
        0x79 => Some("F10"),
        0x7A => Some("F11"),
        0x7B => Some("F12"),
        0x2C => Some("PrintScreen"),
        0x20 => Some("Space"),
        0x2E => Some("Delete"),
        0x2D => Some("Insert"),
        0x24 => Some("Home"),
        0x23 => Some("End"),
        0x21 => Some("PageUp"),
        0x22 => Some("PageDown"),
        0xBC => Some(","),
        0xBE => Some("."),
        0xBF => Some("/"),
        0xBA => Some(";"),
        0xDE => Some("'"),
        0xDB => Some("["),
        0xDD => Some("]"),
        0xBD => Some("-"),
        0xBB => Some("="),
        0xC0 => Some("`"),
        0xDC => Some("\\"),
        _ => None,
    }
}

fn name_to_vk(name: &str) -> Option<u16> {
    let up = name.trim().to_ascii_uppercase();
    if up.len() == 1 {
        let b = up.as_bytes()[0];
        if b.is_ascii_uppercase() || b.is_ascii_digit() {
            return Some(b as u16);
        }
    }
    match up.as_str() {
        "F1" => Some(0x70),
        "F2" => Some(0x71),
        "F3" => Some(0x72),
        "F4" => Some(0x73),
        "F5" => Some(0x74),
        "F6" => Some(0x75),
        "F7" => Some(0x76),
        "F8" => Some(0x77),
        "F9" => Some(0x78),
        "F10" => Some(0x79),
        "F11" => Some(0x7A),
        "F12" => Some(0x7B),
        "PRINTSCREEN" | "PRTSC" | "SNAPSHOT" => Some(0x2C),
        "SPACE" => Some(0x20),
        "DELETE" | "DEL" => Some(0x2E),
        "INSERT" | "INS" => Some(0x2D),
        "HOME" => Some(0x24),
        "END" => Some(0x23),
        "PAGEUP" | "PGUP" => Some(0x21),
        "PAGEDOWN" | "PGDN" => Some(0x22),
        "," => Some(0xBC),
        "." => Some(0xBE),
        "/" => Some(0xBF),
        ";" => Some(0xBA),
        "'" => Some(0xDE),
        "[" => Some(0xDB),
        "]" => Some(0xDD),
        "-" => Some(0xBD),
        "=" => Some(0xBB),
        "`" => Some(0xC0),
        "\\" => Some(0xDC),
        _ => None,
    }
}

// MARK: - 12 项可自定义快捷键清单

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HotkeyAction {
    CaptureRegion,
    CaptureScroll,
    ToggleArena,
    RunOcr,
    ToggleBeautify,
    TogglePin,
    ToggleEyedropper,
    ToggleExif,
    ToggleFavorite,
    RotateCw,
    DeleteCurrent,
    ToggleTheme,
}

impl HotkeyAction {
    pub const ALL: &'static [HotkeyAction] = &[
        HotkeyAction::CaptureRegion,
        HotkeyAction::CaptureScroll,
        HotkeyAction::ToggleArena,
        HotkeyAction::RunOcr,
        HotkeyAction::ToggleBeautify,
        HotkeyAction::TogglePin,
        HotkeyAction::ToggleEyedropper,
        HotkeyAction::ToggleExif,
        HotkeyAction::ToggleFavorite,
        HotkeyAction::RotateCw,
        HotkeyAction::DeleteCurrent,
        HotkeyAction::ToggleTheme,
    ];

    pub const GLOBAL: &'static [HotkeyAction] = &[
        HotkeyAction::CaptureRegion,
        HotkeyAction::CaptureScroll,
    ];

    pub const VIEWER: &'static [HotkeyAction] = &[
        HotkeyAction::ToggleArena,
        HotkeyAction::RunOcr,
        HotkeyAction::ToggleBeautify,
        HotkeyAction::TogglePin,
        HotkeyAction::ToggleEyedropper,
        HotkeyAction::ToggleExif,
        HotkeyAction::ToggleFavorite,
        HotkeyAction::RotateCw,
        HotkeyAction::DeleteCurrent,
        HotkeyAction::ToggleTheme,
    ];

    pub const fn is_global(self) -> bool {
        matches!(self, HotkeyAction::CaptureRegion | HotkeyAction::CaptureScroll)
    }

    pub const fn label(self) -> &'static str {
        match self {
            HotkeyAction::CaptureRegion => "区域截图与标注",
            HotkeyAction::CaptureScroll => "滚动长截图",
            HotkeyAction::ToggleArena => "擂台双图同步对比",
            HotkeyAction::RunOcr => "离线原生 OCR 识字",
            HotkeyAction::ToggleBeautify => "一键高颜值汇报套壳",
            HotkeyAction::TogglePin => "桌面图钉置顶",
            HotkeyAction::ToggleEyedropper => "吸色取色准星",
            HotkeyAction::ToggleExif => "图像信息与 EXIF 抽屉",
            HotkeyAction::ToggleFavorite => "收藏当前图",
            HotkeyAction::RotateCw => "顺时针旋转 90°",
            HotkeyAction::DeleteCurrent => "淘汰移出至待清理",
            HotkeyAction::ToggleTheme => "切换深色 / 浅色外观",
        }
    }

    pub const fn json_key(self) -> &'static str {
        match self {
            HotkeyAction::CaptureRegion => "hk_capture_region",
            HotkeyAction::CaptureScroll => "hk_capture_scroll",
            HotkeyAction::ToggleArena => "hk_toggle_arena",
            HotkeyAction::RunOcr => "hk_run_ocr",
            HotkeyAction::ToggleBeautify => "hk_toggle_beautify",
            HotkeyAction::TogglePin => "hk_toggle_pin",
            HotkeyAction::ToggleEyedropper => "hk_toggle_eyedropper",
            HotkeyAction::ToggleExif => "hk_toggle_exif",
            HotkeyAction::ToggleFavorite => "hk_toggle_favorite",
            HotkeyAction::RotateCw => "hk_rotate_cw",
            HotkeyAction::DeleteCurrent => "hk_delete_current",
            HotkeyAction::ToggleTheme => "hk_toggle_theme",
        }
    }

    pub const fn default_binding(self) -> KeyBinding {
        match self {
            HotkeyAction::CaptureRegion => KeyBinding::new(false, true, false, b'A' as u16),
            HotkeyAction::CaptureScroll => KeyBinding::new(false, true, false, b'S' as u16),
            HotkeyAction::ToggleArena => KeyBinding::key(b'C' as u16),
            HotkeyAction::RunOcr => KeyBinding::key(b'O' as u16),
            HotkeyAction::ToggleBeautify => KeyBinding::key(b'B' as u16),
            HotkeyAction::TogglePin => KeyBinding::key(b'P' as u16),
            HotkeyAction::ToggleEyedropper => KeyBinding::key(b'E' as u16),
            HotkeyAction::ToggleExif => KeyBinding::key(b'I' as u16),
            HotkeyAction::ToggleFavorite => KeyBinding::key(b'F' as u16),
            HotkeyAction::RotateCw => KeyBinding::key(b'R' as u16),
            HotkeyAction::DeleteCurrent => KeyBinding::key(b'X' as u16),
            HotkeyAction::ToggleTheme => KeyBinding::key(b'T' as u16),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyMap {
    pub capture_region: KeyBinding,
    pub capture_scroll: KeyBinding,
    pub toggle_arena: KeyBinding,
    pub run_ocr: KeyBinding,
    pub toggle_beautify: KeyBinding,
    pub toggle_pin: KeyBinding,
    pub toggle_eyedropper: KeyBinding,
    pub toggle_exif: KeyBinding,
    pub toggle_favorite: KeyBinding,
    pub rotate_cw: KeyBinding,
    pub delete_current: KeyBinding,
    pub toggle_theme: KeyBinding,
}

impl Default for HotkeyMap {
    fn default() -> Self {
        Self {
            capture_region: HotkeyAction::CaptureRegion.default_binding(),
            capture_scroll: HotkeyAction::CaptureScroll.default_binding(),
            toggle_arena: HotkeyAction::ToggleArena.default_binding(),
            run_ocr: HotkeyAction::RunOcr.default_binding(),
            toggle_beautify: HotkeyAction::ToggleBeautify.default_binding(),
            toggle_pin: HotkeyAction::TogglePin.default_binding(),
            toggle_eyedropper: HotkeyAction::ToggleEyedropper.default_binding(),
            toggle_exif: HotkeyAction::ToggleExif.default_binding(),
            toggle_favorite: HotkeyAction::ToggleFavorite.default_binding(),
            rotate_cw: HotkeyAction::RotateCw.default_binding(),
            delete_current: HotkeyAction::DeleteCurrent.default_binding(),
            toggle_theme: HotkeyAction::ToggleTheme.default_binding(),
        }
    }
}

impl HotkeyMap {
    pub fn get(&self, action: HotkeyAction) -> KeyBinding {
        match action {
            HotkeyAction::CaptureRegion => self.capture_region,
            HotkeyAction::CaptureScroll => self.capture_scroll,
            HotkeyAction::ToggleArena => self.toggle_arena,
            HotkeyAction::RunOcr => self.run_ocr,
            HotkeyAction::ToggleBeautify => self.toggle_beautify,
            HotkeyAction::TogglePin => self.toggle_pin,
            HotkeyAction::ToggleEyedropper => self.toggle_eyedropper,
            HotkeyAction::ToggleExif => self.toggle_exif,
            HotkeyAction::ToggleFavorite => self.toggle_favorite,
            HotkeyAction::RotateCw => self.rotate_cw,
            HotkeyAction::DeleteCurrent => self.delete_current,
            HotkeyAction::ToggleTheme => self.toggle_theme,
        }
    }

    fn set_raw(&mut self, action: HotkeyAction, binding: KeyBinding) {
        match action {
            HotkeyAction::CaptureRegion => self.capture_region = binding,
            HotkeyAction::CaptureScroll => self.capture_scroll = binding,
            HotkeyAction::ToggleArena => self.toggle_arena = binding,
            HotkeyAction::RunOcr => self.run_ocr = binding,
            HotkeyAction::ToggleBeautify => self.toggle_beautify = binding,
            HotkeyAction::TogglePin => self.toggle_pin = binding,
            HotkeyAction::ToggleEyedropper => self.toggle_eyedropper = binding,
            HotkeyAction::ToggleExif => self.toggle_exif = binding,
            HotkeyAction::ToggleFavorite => self.toggle_favorite = binding,
            HotkeyAction::RotateCw => self.rotate_cw = binding,
            HotkeyAction::DeleteCurrent => self.delete_current = binding,
            HotkeyAction::ToggleTheme => self.toggle_theme = binding,
        }
    }

    /// 冲突保护赋值：若该组合键已分配给其他功能则拒绝静默覆盖并返回冲突项
    pub fn set_checked(
        &mut self,
        action: HotkeyAction,
        binding: KeyBinding,
    ) -> Result<(), HotkeyAction> {
        if binding.is_bound() {
            for &other in HotkeyAction::ALL {
                if other != action && self.get(other) == binding {
                    return Err(other);
                }
            }
        }
        self.set_raw(action, binding);
        Ok(())
    }

    pub fn clear(&mut self, action: HotkeyAction) {
        self.set_raw(action, KeyBinding::unbound());
    }

    pub fn reset_defaults(&mut self) {
        *self = Self::default();
    }

    /// 匹配当前主窗按键对应的看图/工作流动作
    pub fn match_viewer_action(
        &self,
        ctrl: bool,
        alt: bool,
        shift: bool,
        vk: u16,
    ) -> Option<HotkeyAction> {
        for &act in HotkeyAction::VIEWER {
            if self.get(act).matches_input(ctrl, alt, shift, vk) {
                return Some(act);
            }
        }
        None
    }
}

// MARK: - 套壳背景预设与整体持久化配置

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeautifyPreset {
    IceBlue,
    SoftGray,
    PorcelainWhite,
}

impl BeautifyPreset {
    pub fn as_str(self) -> &'static str {
        match self {
            BeautifyPreset::IceBlue => "ice_blue",
            BeautifyPreset::SoftGray => "soft_gray",
            BeautifyPreset::PorcelainWhite => "porcelain_white",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            BeautifyPreset::IceBlue => "冰晶浅蓝",
            BeautifyPreset::SoftGray => "极简柔灰",
            BeautifyPreset::PorcelainWhite => "纯瓷白",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "soft_gray" | "gray" => BeautifyPreset::SoftGray,
            "porcelain_white" | "white" => BeautifyPreset::PorcelainWhite,
            _ => BeautifyPreset::IceBlue,
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            BeautifyPreset::IceBlue => BeautifyPreset::SoftGray,
            BeautifyPreset::SoftGray => BeautifyPreset::PorcelainWhite,
            BeautifyPreset::PorcelainWhite => BeautifyPreset::IceBlue,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppConfig {
    pub hotkeys: HotkeyMap,
    pub theme: ThemeMode,
    pub wheel_navigate: bool,
    pub beautify_preset: BeautifyPreset,
    pub autostart: bool,
    /// 点击关闭按钮时默认隐藏到系统托盘常驻后台（保持截图热键随时可用）
    pub close_to_tray: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            hotkeys: HotkeyMap::default(),
            theme: ThemeMode::Dark,
            wheel_navigate: false,
            beautify_preset: BeautifyPreset::IceBlue,
            autostart: false,
            close_to_tray: true,
        }
    }
}

impl AppConfig {
    pub fn default_path() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            PathBuf::from(appdata)
                .join("DachuiPhotoViewer")
                .join("config.json")
        } else {
            std::env::temp_dir()
                .join("DachuiPhotoViewer")
                .join("config.json")
        }
    }

    pub fn load() -> Self {
        Self::load_from(&Self::default_path())
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        Self::from_json(&raw)
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&Self::default_path())
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create config dir: {e}"))?;
        }
        fs::write(path, self.to_json()).map_err(|e| format!("write config: {e}"))
    }

    pub fn to_json(&self) -> String {
        let theme_str = if self.theme.is_dark() { "dark" } else { "light" };
        let mut out = String::from("{\n");
        out.push_str(&format!(
            "  \"capture_hotkey\": \"{}\",\n",
            escape_json(&self.hotkeys.capture_region.format_label())
        ));
        out.push_str(&format!("  \"theme\": \"{theme_str}\",\n"));
        out.push_str(&format!(
            "  \"wheel_navigate\": {},\n",
            if self.wheel_navigate { "true" } else { "false" }
        ));
        out.push_str(&format!(
            "  \"beautify_preset\": \"{}\",\n",
            self.beautify_preset.as_str()
        ));
        out.push_str(&format!(
            "  \"autostart\": {},\n",
            if self.autostart { "true" } else { "false" }
        ));
        out.push_str(&format!(
            "  \"close_to_tray\": {},\n",
            if self.close_to_tray { "true" } else { "false" }
        ));
        for (idx, &act) in HotkeyAction::ALL.iter().enumerate() {
            let val = if self.hotkeys.get(act).is_bound() {
                self.hotkeys.get(act).format_label()
            } else {
                "None".to_string()
            };
            let comma = if idx + 1 < HotkeyAction::ALL.len() { "," } else { "" };
            out.push_str(&format!(
                "  \"{}\": \"{}\"{comma}\n",
                act.json_key(),
                escape_json(&val)
            ));
        }
        out.push_str("}\n");
        out
    }

    pub fn from_json(text: &str) -> Self {
        let mut cfg = Self::default();
        if let Some(v) = extract_json_str(text, "theme") {
            cfg.theme = if v.eq_ignore_ascii_case("light") {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            };
        }
        if let Some(v) = extract_json_bool(text, "wheel_navigate") {
            cfg.wheel_navigate = v;
        }
        if let Some(v) = extract_json_str(text, "beautify_preset") {
            cfg.beautify_preset = BeautifyPreset::from_str(&v);
        }
        if let Some(v) = extract_json_bool(text, "autostart") {
            cfg.autostart = v;
        }
        if let Some(v) = extract_json_bool(text, "close_to_tray") {
            cfg.close_to_tray = v;
        }

        // 平滑兼容旧版仅保存 capture_hotkey 字段的配置
        let mut has_new_region = false;
        for &act in HotkeyAction::ALL {
            if let Some(raw) = extract_json_str(text, act.json_key()) {
                if let Some(kb) = KeyBinding::parse(&raw) {
                    cfg.hotkeys.set_raw(act, kb);
                    if act == HotkeyAction::CaptureRegion {
                        has_new_region = true;
                    }
                }
            }
        }
        if !has_new_region {
            if let Some(legacy) = extract_json_str(text, "capture_hotkey") {
                if let Some(kb) = KeyBinding::parse(&legacy) {
                    cfg.hotkeys.set_raw(HotkeyAction::CaptureRegion, kb);
                }
            }
        }
        cfg
    }
}

fn escape_json(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn extract_json_str(src: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let pos = src.find(&needle)? + needle.len();
    let rest = &src[pos..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if !after.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut chars = after[1..].chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else if c == '"' {
            return Some(out);
        } else {
            out.push(c);
        }
    }
    None
}

fn extract_json_bool(src: &str, key: &str) -> Option<bool> {
    let needle = format!("\"{key}\"");
    let pos = src.find(&needle)? + needle.len();
    let rest = &src[pos..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if after.starts_with("true") {
        Some(true)
    } else if after.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// 写入或移除当前用户开机静默托盘自启项（HKCU\Software\Microsoft\Windows\CurrentVersion\Run）
pub fn apply_autostart_registry(enabled: bool) -> Result<(), String> {
    if enabled {
        let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
        let exe_s = exe.to_string_lossy();
        let clean = exe_s.strip_prefix(r"\\?\").unwrap_or(&exe_s);
        let cmd = format!("\"{clean}\" --tray");

        let sub_w = wide_z(RUN_SUBKEY);
        let name_w = wide_z(RUN_VALUE_NAME);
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
            return Err(format!("RegCreateKeyExW Run failed: {st:?}"));
        }
        let bytes = unsafe {
            std::slice::from_raw_parts(data_w.as_ptr() as *const u8, data_w.len() * 2)
        };
        let res = unsafe {
            RegSetValueExW(hkey, PCWSTR(name_w.as_ptr()), Some(0), REG_SZ, Some(bytes))
        };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if res.is_err() {
            return Err(format!("RegSetValueExW Run failed: {res:?}"));
        }
        Ok(())
    } else {
        let sub_w = wide_z(RUN_SUBKEY);
        let name_w = wide_z(RUN_VALUE_NAME);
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
                let _ = RegDeleteValueW(hkey, PCWSTR(name_w.as_ptr()));
                let _ = RegCloseKey(hkey);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_capture_hotkey_is_alt_a_and_scroll_is_alt_s() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.hotkeys.capture_region.format_label(), "Alt+A");
        assert_eq!(cfg.hotkeys.capture_scroll.format_label(), "Alt+S");
        let (mods, vk) = cfg.hotkeys.capture_region.win32_mods_and_vk().unwrap();
        assert_eq!(mods, MOD_ALT | MOD_NOREPEAT);
        assert_eq!(vk, b'A' as u32);
    }

    #[test]
    fn config_roundtrip_legacy_compat_and_corrupt_fallback() {
        let tmp = std::env::temp_dir().join("dachui_cfg_test_roundtrip_v2.json");
        let mut cfg = AppConfig {
            hotkeys: HotkeyMap::default(),
            theme: ThemeMode::Light,
            wheel_navigate: true,
            beautify_preset: BeautifyPreset::SoftGray,
            autostart: true,
            close_to_tray: false,
        };
        cfg.hotkeys
            .set_checked(
                HotkeyAction::CaptureRegion,
                KeyBinding::parse("Ctrl+Shift+Q").unwrap(),
            )
            .unwrap();
        cfg.hotkeys
            .set_checked(HotkeyAction::ToggleArena, KeyBinding::parse("V").unwrap())
            .unwrap();
        cfg.hotkeys.clear(HotkeyAction::ToggleTheme);

        cfg.save_to(&tmp).expect("save config");
        let loaded = AppConfig::load_from(&tmp);
        let _ = fs::remove_file(&tmp);
        assert_eq!(loaded, cfg);

        // 平滑兼容旧版仅含 capture_hotkey 的 config.json（close_to_tray 默认升级为 true）
        let legacy = AppConfig::from_json("{\n  \"capture_hotkey\": \"Ctrl+Shift+A\",\n  \"theme\": \"light\"\n}");
        assert_eq!(legacy.hotkeys.capture_region.format_label(), "Ctrl+Shift+A");
        assert_eq!(legacy.hotkeys.capture_scroll.format_label(), "Alt+S");
        assert_eq!(legacy.theme, ThemeMode::Light);
        assert!(legacy.close_to_tray);

        // 损坏文件回退至出厂默认（Alt+A + close_to_tray=true）
        let fallback = AppConfig::from_json("NOT JSON {{{{");
        assert_eq!(fallback, AppConfig::default());
        assert!(fallback.close_to_tray);
    }

    #[test]
    fn hotkey_conflict_detection_and_reset_defaults() {
        let mut hm = HotkeyMap::default();
        // 尝试把 OCR 改成已分配给「擂台双图同步对比」的 C -> 必须拒绝并回报冲突项
        let err = hm
            .set_checked(HotkeyAction::RunOcr, KeyBinding::key(b'C' as u16))
            .unwrap_err();
        assert_eq!(err, HotkeyAction::ToggleArena);
        assert_eq!(hm.get(HotkeyAction::RunOcr).format_label(), "O");

        // 合法修改与实时分发匹配
        hm.set_checked(HotkeyAction::RunOcr, KeyBinding::new(false, true, false, b'O' as u16))
            .unwrap();
        assert_eq!(
            hm.match_viewer_action(false, true, false, b'O' as u16),
            Some(HotkeyAction::RunOcr)
        );
        assert_eq!(hm.match_viewer_action(false, false, false, b'O' as u16), None);

        // 恢复默认后截图回到 Alt+A，OCR 回到 O
        hm.reset_defaults();
        assert_eq!(hm.capture_region.format_label(), "Alt+A");
        assert_eq!(hm.run_ocr.format_label(), "O");
    }
}
