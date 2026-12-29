//! 轻量持久化配置与开机自启管理（%AppData%\DachuiPhotoViewer\config.json，零外部 serde 依赖）

use crate::theme::ThemeMode;
use std::fs;
use std::path::{Path, PathBuf};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VK_F1,
};
use windows::core::PCWSTR;

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE_NAME: &str = "DachuiPhotoViewer";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyPreset {
    F1,
    AltA,
    CtrlShiftA,
}

impl HotkeyPreset {
    pub fn as_str(self) -> &'static str {
        match self {
            HotkeyPreset::F1 => "F1",
            HotkeyPreset::AltA => "Alt+A",
            HotkeyPreset::CtrlShiftA => "Ctrl+Shift+A",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "alt+a" | "alta" => HotkeyPreset::AltA,
            "ctrl+shift+a" | "ctrlshifta" => HotkeyPreset::CtrlShiftA,
            _ => HotkeyPreset::F1,
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            HotkeyPreset::F1 => HotkeyPreset::AltA,
            HotkeyPreset::AltA => HotkeyPreset::CtrlShiftA,
            HotkeyPreset::CtrlShiftA => HotkeyPreset::F1,
        }
    }

    pub fn win32_mods_and_vk(self) -> (HOT_KEY_MODIFIERS, u32) {
        match self {
            HotkeyPreset::F1 => (MOD_NOREPEAT, VK_F1.0 as u32),
            HotkeyPreset::AltA => (MOD_ALT | MOD_NOREPEAT, b'A' as u32),
            HotkeyPreset::CtrlShiftA => (MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, b'A' as u32),
        }
    }
}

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
    pub capture_hotkey: HotkeyPreset,
    pub theme: ThemeMode,
    pub beautify_preset: BeautifyPreset,
    pub autostart: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            capture_hotkey: HotkeyPreset::F1,
            theme: ThemeMode::Dark,
            beautify_preset: BeautifyPreset::IceBlue,
            autostart: false,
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
        format!(
            "{{\n  \"capture_hotkey\": \"{}\",\n  \"theme\": \"{}\",\n  \"beautify_preset\": \"{}\",\n  \"autostart\": {}\n}}\n",
            self.capture_hotkey.as_str(),
            theme_str,
            self.beautify_preset.as_str(),
            if self.autostart { "true" } else { "false" },
        )
    }

    pub fn from_json(text: &str) -> Self {
        let mut cfg = Self::default();
        if let Some(v) = extract_json_str(text, "capture_hotkey") {
            cfg.capture_hotkey = HotkeyPreset::from_str(&v);
        }
        if let Some(v) = extract_json_str(text, "theme") {
            cfg.theme = if v.eq_ignore_ascii_case("light") {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            };
        }
        if let Some(v) = extract_json_str(text, "beautify_preset") {
            cfg.beautify_preset = BeautifyPreset::from_str(&v);
        }
        if let Some(v) = extract_json_bool(text, "autostart") {
            cfg.autostart = v;
        }
        cfg
    }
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
    let body = &after[1..];
    let end = body.find('"')?;
    Some(body[..end].to_string())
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
    fn config_roundtrip_and_corrupt_fallback() {
        let tmp = std::env::temp_dir().join("dachui_cfg_test_roundtrip.json");
        let cfg = AppConfig {
            capture_hotkey: HotkeyPreset::AltA,
            theme: ThemeMode::Light,
            beautify_preset: BeautifyPreset::SoftGray,
            autostart: true,
        };
        cfg.save_to(&tmp).expect("save config");
        let loaded = AppConfig::load_from(&tmp);
        let _ = fs::remove_file(&tmp);
        assert_eq!(loaded, cfg);

        let fallback = AppConfig::from_json("NOT JSON {{{{");
        assert_eq!(fallback, AppConfig::default());
    }

    #[test]
    fn hotkey_presets_cycle_and_map_vks() {
        assert_eq!(HotkeyPreset::F1.cycle(), HotkeyPreset::AltA);
        assert_eq!(HotkeyPreset::AltA.cycle(), HotkeyPreset::CtrlShiftA);
        assert_eq!(HotkeyPreset::CtrlShiftA.cycle(), HotkeyPreset::F1);
        let (_, vk) = HotkeyPreset::AltA.win32_mods_and_vk();
        assert_eq!(vk, b'A' as u32);
    }
}
