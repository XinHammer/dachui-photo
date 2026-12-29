//! Windows 11 纯原生默认看图软件与右键菜单注册模块（全 HKCU，零管理员权限 / 零 UAC）
//!
//! 注册内容：
//! - HKCU\Software\Classes\DachuiPhotoViewer.Image（ProgID、友好名、图标与 open 命令）
//! - HKCU\Software\Classes\Applications\dachui-photo-viewer.exe（FriendlyAppName & SupportedTypes）
//! - HKCU\Software\DachuiPhotoViewer\Capabilities + HKCU\Software\RegisteredApplications
//! - HKCU\Software\Classes\<ext>\OpenWithProgids
//! - HKCU\Software\Classes\SystemFileAssociations\image\shell\DachuiPhotoViewer（图片右键）
//! - HKCU\Software\Classes\Directory\shell\DachuiPhotoViewer（文件夹右键）
//! - SHChangeNotify(SHCNE_ASSOCCHANGED) 立即刷新资源管理器

use std::path::{Path, PathBuf};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, KEY_WRITE, REG_DWORD, REG_NONE,
    REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW,
    RegDeleteValueW, RegOpenKeyExW, RegSetValueExW,
};
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::PCWSTR;

pub const APP_REG_NAME: &str = "DachuiPhotoViewer";
pub const APP_VERSION: &str = "1.0.0";
pub const APP_PUBLISHER: &str = "XinHammer";
pub const PROG_ID: &str = "DachuiPhotoViewer.Image";
pub const EXE_APP_NAME: &str = "dachui-photo-viewer.exe";
pub const FRIENDLY_APP_NAME: &str = "大锤看图";
pub const FRIENDLY_TYPE_NAME: &str = "大锤看图图像";
pub const APP_DESCRIPTION: &str = "新大锤 Windows 纯原生高性能看图软件：零延迟预解码、擂台双图同步对比、无弹窗撤销、桌面图钉与离线 OCR。";
pub const CONTEXT_MENU_LABEL: &str = "用大锤看图打开";
pub const CAPABILITIES_REL_PATH: &str = r"Software\DachuiPhotoViewer\Capabilities";
pub const RUN_REL_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const UNINSTALL_REL_PATH: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\DachuiPhotoViewer";
pub const DEFAULT_APPS_URI: &str = "ms-settings:defaultapps?registeredAppUser=DachuiPhotoViewer";
pub const DEFAULT_APPS_FALLBACK_URI: &str = "ms-settings:defaultapps";

pub const REGISTERED_EXTENSIONS: &[&str] = &[
    ".jpg", ".jpeg", ".png", ".webp", ".bmp", ".gif", ".tif", ".tiff", ".ico",
];

/// 纯数据结构描述完整 HKCU 注册计划（便于单元测试 100% 校验路径与键值映射）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegEntryPlan {
    pub subkey: String,
    pub value_name: String,
    pub value_data: Option<String>, // None 表示 REG_NONE 空值（OpenWithProgids）
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct RegistrationPlan {
    pub exe_path: String,
    pub icon_value: String,
    pub open_command: String,
    pub entries: Vec<RegEntryPlan>,
}

/// 解析图标路径：优先使用同目录 app-icon.ico,0，否则回退至 exe 本身
pub fn resolve_icon_location(exe_path: &Path) -> String {
    if let Some(dir) = exe_path.parent() {
        let ico = dir.join("app-icon.ico");
        if ico.is_file() {
            return format!("{},0", ico.to_string_lossy());
        }
    }
    format!("{},0", exe_path.to_string_lossy())
}

pub fn build_registration_plan(exe_path: &Path, icon_value: String) -> RegistrationPlan {
    let exe_str = exe_path.to_string_lossy().into_owned();
    let open_command = format!("\"{exe_str}\" \"%1\"");
    let mut entries = Vec::with_capacity(48);

    fn push_sz(entries: &mut Vec<RegEntryPlan>, subkey: &str, name: &str, val: &str) {
        entries.push(RegEntryPlan {
            subkey: subkey.to_string(),
            value_name: name.to_string(),
            value_data: Some(val.to_string()),
        });
    }

    // 1. ProgID: HKCU\Software\Classes\DachuiPhotoViewer.Image
    let prog_key = format!(r"Software\Classes\{PROG_ID}");
    push_sz(&mut entries, &prog_key, "", FRIENDLY_TYPE_NAME);
    push_sz(&mut entries, &prog_key, "FriendlyTypeName", FRIENDLY_TYPE_NAME);
    push_sz(&mut entries, &format!(r"{prog_key}\DefaultIcon"), "", &icon_value);
    push_sz(&mut entries, &format!(r"{prog_key}\shell\open\command"), "", &open_command);

    // 2. Applications\dachui-photo-viewer.exe
    let app_key = format!(r"Software\Classes\Applications\{EXE_APP_NAME}");
    push_sz(&mut entries, &app_key, "FriendlyAppName", FRIENDLY_APP_NAME);
    push_sz(&mut entries, &format!(r"{app_key}\DefaultIcon"), "", &icon_value);
    push_sz(&mut entries, &format!(r"{app_key}\shell\open\command"), "", &open_command);
    let supported_key = format!(r"{app_key}\SupportedTypes");
    for ext in REGISTERED_EXTENSIONS {
        push_sz(&mut entries, &supported_key, ext, "");
    }

    // 3. Capabilities + RegisteredApplications
    push_sz(&mut entries, CAPABILITIES_REL_PATH, "ApplicationName", FRIENDLY_APP_NAME);
    push_sz(&mut entries, CAPABILITIES_REL_PATH, "ApplicationDescription", APP_DESCRIPTION);
    push_sz(&mut entries, CAPABILITIES_REL_PATH, "ApplicationIcon", &icon_value);
    let assoc_key = format!(r"{CAPABILITIES_REL_PATH}\FileAssociations");
    for ext in REGISTERED_EXTENSIONS {
        push_sz(&mut entries, &assoc_key, ext, PROG_ID);
    }
    push_sz(&mut entries, r"Software\RegisteredApplications", APP_REG_NAME, CAPABILITIES_REL_PATH);

    // 4. OpenWithProgids for each image extension
    for ext in REGISTERED_EXTENSIONS {
        entries.push(RegEntryPlan {
            subkey: format!(r"Software\Classes\{ext}\OpenWithProgids"),
            value_name: PROG_ID.to_string(),
            value_data: None,
        });
    }

    // 5. 图片与文件夹右键菜单：「用大锤看图打开」
    let img_shell = format!(r"Software\Classes\SystemFileAssociations\image\shell\{APP_REG_NAME}");
    push_sz(&mut entries, &img_shell, "", CONTEXT_MENU_LABEL);
    push_sz(&mut entries, &img_shell, "Icon", &icon_value);
    push_sz(&mut entries, &format!(r"{img_shell}\command"), "", &open_command);

    let dir_shell = format!(r"Software\Classes\Directory\shell\{APP_REG_NAME}");
    push_sz(&mut entries, &dir_shell, "", CONTEXT_MENU_LABEL);
    push_sz(&mut entries, &dir_shell, "Icon", &icon_value);
    push_sz(&mut entries, &format!(r"{dir_shell}\command"), "", &open_command);

    RegistrationPlan {
        exe_path: exe_str,
        icon_value,
        open_command,
        entries,
    }
}

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn reg_set_value(subkey: &str, value_name: &str, value_data: Option<&str>) -> Result<(), String> {
    let sub_w = wide_z(subkey);
    let val_w = wide_z(value_name);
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
        return Err(format!("RegCreateKeyExW failed for {subkey}: {st:?}"));
    }

    let set_res = match value_data {
        Some(text) => {
            let data_w = wide_z(text);
            let bytes = unsafe {
                std::slice::from_raw_parts(data_w.as_ptr() as *const u8, data_w.len() * 2)
            };
            unsafe {
                RegSetValueExW(
                    hkey,
                    PCWSTR(val_w.as_ptr()),
                    Some(0),
                    REG_SZ,
                    Some(bytes),
                )
            }
        }
        None => unsafe {
            RegSetValueExW(
                hkey,
                PCWSTR(val_w.as_ptr()),
                Some(0),
                REG_NONE,
                Some(&[]),
            )
        },
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if set_res.is_err() {
        return Err(format!("RegSetValueExW failed for {subkey}\\{value_name}: {set_res:?}"));
    }
    Ok(())
}

fn reg_delete_tree_ignore_missing(subkey: &str) {
    let sub_w = wide_z(subkey);
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(sub_w.as_ptr()));
    }
}

fn reg_delete_value_ignore_missing(subkey: &str, value_name: &str) {
    let sub_w = wide_z(subkey);
    let val_w = wide_z(value_name);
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

pub fn notify_shell_assoc_changed() {
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
}

/// 将指定 exe 路径注册为当前用户的 Windows 默认看图候选应用与右键菜单
pub fn register_exe_for_current_user(exe_path: &Path) -> Result<(), String> {
    let canonical = exe_path
        .canonicalize()
        .map(strip_verbatim_prefix)
        .unwrap_or_else(|_| exe_path.to_path_buf());
    let icon = resolve_icon_location(&canonical);
    let plan = build_registration_plan(&canonical, icon);
    for ent in &plan.entries {
        reg_set_value(&ent.subkey, &ent.value_name, ent.value_data.as_deref())?;
    }
    notify_shell_assoc_changed();
    Ok(())
}

/// 注册当前正在运行的 exe
pub fn register_current_exe() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe failed: {e}"))?;
    register_exe_for_current_user(&exe)
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UninstallRegPlan {
    pub subkey: String,
    pub string_values: Vec<(String, String)>,
    pub dword_values: Vec<(String, u32)>,
}

/// 生成标准 Windows「设置 -> 应用 -> 已安装的应用」卸载注册表计划（零 UAC，写 HKCU）
#[allow(dead_code)]
pub fn build_uninstall_entry_plan(
    install_dir: &Path,
    uninstall_exe: &Path,
    icon_value: &str,
    estimated_kb: u32,
) -> UninstallRegPlan {
    let dir_str = install_dir.to_string_lossy().into_owned();
    let uninst_str = format!("\"{}\" /UNINSTALL", uninstall_exe.to_string_lossy());
    UninstallRegPlan {
        subkey: UNINSTALL_REL_PATH.to_string(),
        string_values: vec![
            ("DisplayName".to_string(), FRIENDLY_APP_NAME.to_string()),
            ("DisplayVersion".to_string(), APP_VERSION.to_string()),
            ("Publisher".to_string(), APP_PUBLISHER.to_string()),
            ("DisplayIcon".to_string(), icon_value.to_string()),
            ("InstallLocation".to_string(), dir_str),
            ("UninstallString".to_string(), uninst_str),
            ("URLInfoAbout".to_string(), "https://xinhammer.cn".to_string()),
        ],
        dword_values: vec![
            ("NoModify".to_string(), 1),
            ("NoRepair".to_string(), 1),
            ("EstimatedSize".to_string(), estimated_kb.max(1024)),
        ],
    }
}

#[allow(dead_code)]
fn reg_set_dword(subkey: &str, value_name: &str, data: u32) -> Result<(), String> {
    let sub_w = wide_z(subkey);
    let val_w = wide_z(value_name);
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
        return Err(format!("RegCreateKeyExW failed for {subkey}: {st:?}"));
    }
    let bytes = data.to_le_bytes();
    let set_res = unsafe {
        RegSetValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            Some(0),
            REG_DWORD,
            Some(&bytes),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if set_res.is_err() {
        return Err(format!("RegSetValueExW DWORD failed for {subkey}\\{value_name}: {set_res:?}"));
    }
    Ok(())
}

/// 写入当前用户标准 Windows 卸载注册表项（供 Setup 安装器与系统「已安装的应用」使用）
#[allow(dead_code)]
pub fn register_uninstall_entry(
    install_dir: &Path,
    uninstall_exe: &Path,
    icon_value: &str,
    estimated_kb: u32,
) -> Result<(), String> {
    let plan = build_uninstall_entry_plan(install_dir, uninstall_exe, icon_value, estimated_kb);
    for (k, v) in &plan.string_values {
        reg_set_value(&plan.subkey, k, Some(v))?;
    }
    for (k, v) in &plan.dword_values {
        reg_set_dword(&plan.subkey, k, *v)?;
    }
    Ok(())
}

/// 清理指定目录（若存在则静默递归删除，用于零残留卸载）
pub fn remove_dir_if_exists(dir: &Path) {
    if dir.exists() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// 返回卸载时需同步清理的全部用户数据/临时目录清单（%APPDATA%\DachuiPhotoViewer 与 %TEMP%\DachuiPhotoViewer）
pub fn user_residue_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        dirs.push(PathBuf::from(appdata).join(APP_REG_NAME));
    }
    dirs.push(std::env::temp_dir().join(APP_REG_NAME));
    dirs
}

/// 清理当前用户下本软件全部 HKCU 注册表项与配置/临时目录并通知资源管理器刷新（100% 零残留）
pub fn unregister_current_user() {
    reg_delete_tree_ignore_missing(&format!(r"Software\Classes\{PROG_ID}"));
    reg_delete_tree_ignore_missing(&format!(r"Software\Classes\Applications\{EXE_APP_NAME}"));
    reg_delete_tree_ignore_missing(&format!(r"Software\{APP_REG_NAME}"));
    reg_delete_value_ignore_missing(r"Software\RegisteredApplications", APP_REG_NAME);
    for ext in REGISTERED_EXTENSIONS {
        reg_delete_value_ignore_missing(&format!(r"Software\Classes\{ext}\OpenWithProgids"), PROG_ID);
    }
    reg_delete_tree_ignore_missing(&format!(
        r"Software\Classes\SystemFileAssociations\image\shell\{APP_REG_NAME}"
    ));
    reg_delete_tree_ignore_missing(&format!(
        r"Software\Classes\Directory\shell\{APP_REG_NAME}"
    ));
    // 清理开机自启项与系统「已安装的应用」卸载项
    reg_delete_value_ignore_missing(RUN_REL_PATH, APP_REG_NAME);
    reg_delete_tree_ignore_missing(UNINSTALL_REL_PATH);
    // 清理 %APPDATA%\DachuiPhotoViewer 与 %TEMP%\DachuiPhotoViewer
    for dir in user_residue_dirs() {
        remove_dir_if_exists(&dir);
    }
    notify_shell_assoc_changed();
}

/// 打开 Windows 11 默认应用设置直达大锤看图页（失败时优雅回退到通用默认应用页）
pub fn open_default_apps_settings(hwnd: HWND) -> bool {
    if shell_open_uri(hwnd, DEFAULT_APPS_URI) {
        return true;
    }
    shell_open_uri(hwnd, DEFAULT_APPS_FALLBACK_URI)
}

fn shell_open_uri(hwnd: HWND, uri: &str) -> bool {
    let verb = wide_z("open");
    let target = wide_z(uri);
    let res = unsafe {
        ShellExecuteW(
            Some(hwnd),
            PCWSTR(verb.as_ptr()),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    (res.0 as isize) > 32
}

fn strip_verbatim_prefix(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_plan_covers_all_required_hkcu_keys_and_extensions() {
        let exe = PathBuf::from(r"C:\Users\Demo\AppData\Local\Programs\DachuiPhotoViewer\dachui-photo-viewer.exe");
        let icon = r"C:\Users\Demo\AppData\Local\Programs\DachuiPhotoViewer\app-icon.ico,0".to_string();
        let plan = build_registration_plan(&exe, icon.clone());

        assert_eq!(
            plan.open_command,
            r#""C:\Users\Demo\AppData\Local\Programs\DachuiPhotoViewer\dachui-photo-viewer.exe" "%1""#
        );

        let has_entry = |sub: &str, name: &str, data: Option<&str>| {
            plan.entries.iter().any(|e| {
                e.subkey == sub
                    && e.value_name == name
                    && e.value_data.as_deref() == data
            })
        };

        assert!(has_entry(r"Software\Classes\DachuiPhotoViewer.Image", "", Some("大锤看图图像")));
        assert!(has_entry(r"Software\Classes\DachuiPhotoViewer.Image\DefaultIcon", "", Some(&icon)));
        assert!(has_entry(
            r"Software\Classes\DachuiPhotoViewer.Image\shell\open\command",
            "",
            Some(&plan.open_command)
        ));
        assert!(has_entry(
            r"Software\Classes\Applications\dachui-photo-viewer.exe",
            "FriendlyAppName",
            Some("大锤看图")
        ));
        assert!(has_entry(
            r"Software\RegisteredApplications",
            "DachuiPhotoViewer",
            Some(r"Software\DachuiPhotoViewer\Capabilities")
        ));
        assert!(has_entry(
            r"Software\DachuiPhotoViewer\Capabilities",
            "ApplicationName",
            Some("大锤看图")
        ));
        assert!(has_entry(
            r"Software\Classes\SystemFileAssociations\image\shell\DachuiPhotoViewer",
            "",
            Some("用大锤看图打开")
        ));
        assert!(has_entry(
            r"Software\Classes\Directory\shell\DachuiPhotoViewer",
            "",
            Some("用大锤看图打开")
        ));

        for ext in REGISTERED_EXTENSIONS {
            assert!(
                has_entry(r"Software\DachuiPhotoViewer\Capabilities\FileAssociations", ext, Some(PROG_ID)),
                "missing FileAssociations for {ext}"
            );
            assert!(
                has_entry(r"Software\Classes\Applications\dachui-photo-viewer.exe\SupportedTypes", ext, Some("")),
                "missing SupportedTypes for {ext}"
            );
            assert!(
                has_entry(&format!(r"Software\Classes\{ext}\OpenWithProgids"), PROG_ID, None),
                "missing OpenWithProgids for {ext}"
            );
        }
    }

    #[test]
    fn strip_verbatim_removes_unc_prefix() {
        let p = strip_verbatim_prefix(PathBuf::from(r"\\?\C:\Programs\dachui-photo-viewer.exe"));
        assert_eq!(p, PathBuf::from(r"C:\Programs\dachui-photo-viewer.exe"));
    }

    #[test]
    fn uninstall_entry_plan_and_sandbox_residue_cleanup_work() {
        let dir = PathBuf::from(r"C:\Users\Demo\AppData\Local\Programs\DachuiPhotoViewer");
        let uninst = dir.join("uninstall.exe");
        let icon = format!("{},0", dir.join("app-icon.ico").display());
        let plan = build_uninstall_entry_plan(&dir, &uninst, &icon, 3400);

        assert_eq!(plan.subkey, UNINSTALL_REL_PATH);
        let str_val = |k: &str| {
            plan.string_values
                .iter()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(str_val("DisplayName"), Some("大锤看图"));
        assert_eq!(str_val("DisplayVersion"), Some("1.0.0"));
        assert_eq!(str_val("Publisher"), Some("XinHammer"));
        assert_eq!(
            str_val("UninstallString"),
            Some(r#""C:\Users\Demo\AppData\Local\Programs\DachuiPhotoViewer\uninstall.exe" /UNINSTALL"#)
        );
        assert!(plan.dword_values.contains(&("NoModify".to_string(), 1)));
        assert!(plan.dword_values.contains(&("NoRepair".to_string(), 1)));

        // Verify sandbox residue directory cleanup leaves zero files behind
        let sandbox = std::env::temp_dir().join("dachui_uninstall_sandbox_test");
        let nested = sandbox.join("sub");
        let _ = std::fs::create_dir_all(&nested);
        let _ = std::fs::write(nested.join("config.json"), b"{}");
        assert!(nested.join("config.json").exists());
        remove_dir_if_exists(&sandbox);
        assert!(!sandbox.exists());
    }
}
