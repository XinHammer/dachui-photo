//! 系统托盘、单实例互斥锁、全局热键、剪贴板读取、原生保存框与 OLE 文件拖出（DoDragDrop）

use crate::config::{HotkeyAction, HotkeyMap, KeyBinding};
use crate::imaging_ops::BgraBuffer;
use crate::win_ops::extract_embedded_icon;
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;
use windows::Win32::Foundation::{
    DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HGLOBAL, HWND,
    LPARAM, LRESULT, POINT, S_OK, WPARAM,
};
use windows::Win32::Graphics::Gdi::BITMAPINFOHEADER;
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, IDataObject,
};
use windows::Win32::System::DataExchange::{
    COPYDATASTRUCT, CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_COPY, DoDragDrop, IDropSource, IDropSource_Impl, OleInitialize,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::Dialogs::{
    GetSaveFileNameW, OFN_EXPLORER, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::Shell::{
    DragQueryFileW, HDROP, IShellFolder, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO,
    NIIF_NOSOUND, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, SHBindToParent,
    SHParseDisplayName, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallNextHookEx, CreatePopupMenu, DestroyMenu, FindWindowW, GetCursorPos, HHOOK,
    KBDLLHOOKSTRUCT, LLKHF_ALTDOWN, MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED,
    PostMessageW, RegisterWindowMessageW, SendMessageW, SetForegroundWindow, SetWindowsHookExW,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, TrackPopupMenu, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WM_APP, WM_COPYDATA, WM_KEYDOWN, WM_NULL, WM_SYSKEYDOWN,
};
use windows::core::{HRESULT, PCWSTR, PWSTR, implement};

pub const WM_TRAY_ICON: u32 = WM_APP + 30;
pub const WM_APP_HOTKEY_FALLBACK: u32 = WM_APP + 31;
pub const HOTKEY_CAPTURE_ID: i32 = 1;
pub const HOTKEY_SCROLL_ID: i32 = 2;
pub const SINGLE_INSTANCE_MUTEX: &str = r"Local\DachuiPhotoViewer_SingleInstance_v1";
pub const COPYDATA_OPEN_PATH: usize = 0x4443_5056; // "DCPV"

pub const TRAY_CMD_CAPTURE: usize = 9001;
pub const TRAY_CMD_SCROLL_CAPTURE: usize = 9002;
pub const TRAY_CMD_SHOW_MAIN: usize = 9003;
pub const TRAY_CMD_TOGGLE_AUTOSTART: usize = 9004;
pub const TRAY_CMD_OPEN_SETTINGS: usize = 9005;
pub const TRAY_CMD_EXIT: usize = 9006;

const CF_DIB_U32: u32 = 8;
const CF_HDROP_U32: u32 = 15;
const CF_DIBV5_U32: u32 = 17;

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

// MARK: - 单实例互斥锁与跨实例路径转发

pub struct SingleInstanceGuard {
    _handle: HANDLE,
}

impl SingleInstanceGuard {
    /// 尝试占领单实例锁；若已有实例运行，则把 target_path 通过 WM_COPYDATA 转发给已有主窗并返回 None
    pub fn try_acquire(target_path: Option<&Path>, main_class_name: &str) -> Option<Self> {
        let name = wide_z(SINGLE_INSTANCE_MUTEX);
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())).ok()? };
        let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if already {
            let cls = wide_z(main_class_name);
            if let Ok(existing) = unsafe { FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) } {
                if !existing.0.is_null() {
                    let payload_str = target_path
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let wide: Vec<u16> = payload_str.encode_utf16().chain(Some(0)).collect();
                    let cds = COPYDATASTRUCT {
                        dwData: COPYDATA_OPEN_PATH,
                        cbData: (wide.len() * 2) as u32,
                        lpData: wide.as_ptr() as *mut _,
                    };
                    unsafe {
                        let _ = SendMessageW(
                            existing,
                            WM_COPYDATA,
                            Some(WPARAM(0)),
                            Some(LPARAM(&cds as *const _ as isize)),
                        );
                    }
                }
            }
            return None;
        }
        Some(Self { _handle: handle })
    }
}

/// 全局热键实时生效状态（直观展示在设置面板与托盘菜单中）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlobalHotkeyStatus {
    Unbound,
    /// Windows 原生 RegisterHotKey 注册成功
    Registered,
    /// 原生热键被微信/QQ 等占用，已通过轻量 WH_KEYBOARD_LL 自动接管覆盖
    HookFallback,
    /// 未能生效
    Failed,
}

impl GlobalHotkeyStatus {
    pub const fn short_label(self) -> &'static str {
        match self {
            GlobalHotkeyStatus::Unbound => "未设置",
            GlobalHotkeyStatus::Registered => "已生效",
            GlobalHotkeyStatus::HookFallback => "已智能接管",
            GlobalHotkeyStatus::Failed => "未生效",
        }
    }

    pub const fn is_active(self) -> bool {
        matches!(self, GlobalHotkeyStatus::Registered | GlobalHotkeyStatus::HookFallback)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlobalHotkeyStates {
    pub region: GlobalHotkeyStatus,
    pub scroll: GlobalHotkeyStatus,
}

impl Default for GlobalHotkeyStates {
    fn default() -> Self {
        Self {
            region: GlobalHotkeyStatus::Registered,
            scroll: GlobalHotkeyStatus::Registered,
        }
    }
}

impl GlobalHotkeyStates {
    pub fn of(self, act: HotkeyAction) -> Option<GlobalHotkeyStatus> {
        match act {
            HotkeyAction::CaptureRegion => Some(self.region),
            HotkeyAction::CaptureScroll => Some(self.scroll),
            _ => None,
        }
    }
}

/// 注册 Explorer 重启广播消息（资源管理器崩溃重启后自动恢复托盘图标）
pub fn register_taskbar_created_message() -> u32 {
    let msg_w = wide_z("TaskbarCreated");
    unsafe { RegisterWindowMessageW(PCWSTR(msg_w.as_ptr())) }
}

// MARK: - 系统托盘图标与右键极简菜单

pub struct TrayController {
    hwnd: HWND,
    active: bool,
}

impl TrayController {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            active: false,
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn install(&mut self, hotkeys: &HotkeyMap) -> bool {
        if self.active {
            self.update_tip(hotkeys);
            return true;
        }
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY_ICON,
            ..Default::default()
        };
        if let Some(ico) = extract_embedded_icon(32) {
            nid.hIcon = ico;
        }
        write_wide_buf(&mut nid.szTip, &format_tray_tip(hotkeys));
        let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() };
        self.active = ok;
        ok
    }

    pub fn reinstall_after_explorer_restart(&mut self, hotkeys: &HotkeyMap) -> bool {
        self.active = false;
        self.install(hotkeys)
    }

    pub fn update_tip(&self, hotkeys: &HotkeyMap) {
        if !self.active {
            return;
        }
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_TIP,
            ..Default::default()
        };
        write_wide_buf(&mut nid.szTip, &format_tray_tip(hotkeys));
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    /// 进程生命周期内首次隐藏到托盘时，发送克制 Windows 原生系统托盘气泡提示
    pub fn show_first_hide_balloon(&self, hotkeys: &HotkeyMap) {
        if !self.active {
            return;
        }
        let cap = hotkeys.get(HotkeyAction::CaptureRegion).format_label();
        let body = if hotkeys.get(HotkeyAction::CaptureRegion).is_bound() {
            format!("点击任务栏右下角托盘图标（或在 ^ 折叠区中）随时找回，按 {cap} 立即截屏")
        } else {
            "点击任务栏右下角托盘图标（或在 ^ 折叠区中）随时找回窗口或设置截屏热键".to_string()
        };
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_INFO,
            dwInfoFlags: NIIF_INFO | NIIF_NOSOUND,
            ..Default::default()
        };
        write_wide_buf(&mut nid.szInfoTitle, "大锤看图仍在后台运行");
        write_wide_buf(&mut nid.szInfo, &body);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    pub fn remove(&mut self) {
        if !self.active {
            return;
        }
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            ..Default::default()
        };
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
        self.active = false;
    }

    pub fn show_context_menu(
        &self,
        hotkeys: &HotkeyMap,
        states: GlobalHotkeyStates,
        autostart: bool,
    ) {
        unsafe {
            let Ok(hmenu) = CreatePopupMenu() else { return };
            let cap_hk = hotkeys.get(HotkeyAction::CaptureRegion);
            let scr_hk = hotkeys.get(HotkeyAction::CaptureScroll);

            let status_header = wide_z(&format!(
                "后台运行中 · 截图 {} ({})",
                cap_hk.format_label(),
                states.region.short_label()
            ));
            let open_label = wide_z("打开大锤看图");
            let cap_label = if cap_hk.is_bound() {
                wide_z(&format!("立即区域截图 ({})", cap_hk.format_label()))
            } else {
                wide_z("立即区域截图")
            };
            let scroll_label = if scr_hk.is_bound() {
                wide_z(&format!("滚动长截图 ({})", scr_hk.format_label()))
            } else {
                wide_z("滚动长截图")
            };
            let settings_label = wide_z("设置与快捷键…");
            let auto_label = wide_z("开机静默托盘自启");
            let exit_label = wide_z("彻底退出大锤看图");

            let _ = AppendMenuW(hmenu, MF_STRING | MF_GRAYED, 0, PCWSTR(status_header.as_ptr()));
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(hmenu, MF_STRING, TRAY_CMD_SHOW_MAIN, PCWSTR(open_label.as_ptr()));
            let _ = AppendMenuW(hmenu, MF_STRING, TRAY_CMD_CAPTURE, PCWSTR(cap_label.as_ptr()));
            let _ = AppendMenuW(hmenu, MF_STRING, TRAY_CMD_SCROLL_CAPTURE, PCWSTR(scroll_label.as_ptr()));
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(hmenu, MF_STRING, TRAY_CMD_OPEN_SETTINGS, PCWSTR(settings_label.as_ptr()));
            let _ = AppendMenuW(
                hmenu,
                MF_STRING | if autostart { MF_CHECKED } else { MF_UNCHECKED },
                TRAY_CMD_TOGGLE_AUTOSTART,
                PCWSTR(auto_label.as_ptr()),
            );
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(hmenu, MF_STRING, TRAY_CMD_EXIT, PCWSTR(exit_label.as_ptr()));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = TrackPopupMenu(
                hmenu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                Some(0),
                self.hwnd,
                None,
            );
            let _ = PostMessageW(Some(self.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(hmenu);
        }
    }
}

impl Drop for TrayController {
    fn drop(&mut self) {
        self.remove();
    }
}

fn format_tray_tip(hotkeys: &HotkeyMap) -> String {
    let cap = hotkeys.get(HotkeyAction::CaptureRegion).format_label();
    let scr = hotkeys.get(HotkeyAction::CaptureScroll).format_label();
    format!("大锤看图 · 后台运行中（截图 {cap} / 长截图 {scr}）")
}

fn write_wide_buf<const N: usize>(dst: &mut [u16; N], text: &str) {
    let encoded: Vec<u16> = text.encode_utf16().collect();
    let n = encoded.len().min(N - 1);
    dst[..n].copy_from_slice(&encoded[..n]);
    dst[n] = 0;
}

// MARK: - 双层全局热键引擎（RegisterHotKey 优先 + 微信/QQ 冲突时轻量 WH_KEYBOARD_LL 自动接管）

static HOOK_TARGET_HWND: AtomicUsize = AtomicUsize::new(0);
static HOOK_PAUSED: AtomicBool = AtomicBool::new(false);
static HOOK_FALLBACK_SLOTS: Mutex<[Option<(i32, KeyBinding)>; 2]> = Mutex::new([None, None]);
static HOOK_HANDLE: Mutex<isize> = Mutex::new(0);
static HOOK_LAST_FIRE: Mutex<Option<(i32, Instant)>> = Mutex::new(None);

/// 纯函数：判断一次低级键盘事件是否命中被接管的全局热键（供单元测试直接验证）
pub fn match_ll_keyboard_event(
    msg: u32,
    vk: u16,
    ctrl: bool,
    alt: bool,
    shift: bool,
    paused: bool,
    slots: &[Option<(i32, KeyBinding)>],
) -> Option<i32> {
    if paused || (msg != WM_KEYDOWN && msg != WM_SYSKEYDOWN) {
        return None;
    }
    for slot in slots.iter().flatten() {
        let (id, kb) = *slot;
        if kb.matches_input(ctrl, alt, shift, vk) {
            return Some(id);
        }
    }
    None
}

fn async_key_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

unsafe extern "system" fn ll_keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && !HOOK_PAUSED.load(Ordering::Relaxed) {
        let msg = wparam.0 as u32;
        if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
            let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
            let vk = kb.vkCode as u16;
            let alt = (kb.flags.0 & LLKHF_ALTDOWN.0) != 0 || async_key_down(VK_MENU.0 as i32);
            let ctrl = async_key_down(VK_CONTROL.0 as i32);
            let shift = async_key_down(VK_SHIFT.0 as i32);

            let matched = {
                let slots = HOOK_FALLBACK_SLOTS.lock();
                match_ll_keyboard_event(msg, vk, ctrl, alt, shift, false, &*slots)
            };
            if let Some(hotkey_id) = matched {
                // 250ms 防连击去抖（长按不重复弹多个截屏覆层）
                let should_fire = {
                    let mut last = HOOK_LAST_FIRE.lock();
                    let now = Instant::now();
                    let dup = last
                        .map(|(lid, ts)| lid == hotkey_id && now.duration_since(ts).as_millis() < 250)
                        .unwrap_or(false);
                    if !dup {
                        *last = Some((hotkey_id, now));
                    }
                    !dup
                };
                if should_fire {
                    let hwnd_raw = HOOK_TARGET_HWND.load(Ordering::Relaxed);
                    if hwnd_raw != 0 {
                        unsafe {
                            let _ = PostMessageW(
                                Some(HWND(hwnd_raw as *mut _)),
                                WM_APP_HOTKEY_FALLBACK,
                                WPARAM(hotkey_id as usize),
                                LPARAM(0),
                            );
                        }
                    }
                }
                // 拦截消费该按键，避免被冲突的微信/QQ 同时拉起第二个截图窗
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn uninstall_ll_keyboard_hook() {
    let mut h = HOOK_HANDLE.lock();
    if *h != 0 {
        unsafe {
            let _ = UnhookWindowsHookEx(HHOOK(*h as *mut _));
        }
        *h = 0;
    }
    *HOOK_FALLBACK_SLOTS.lock() = [None, None];
}

fn ensure_ll_keyboard_hook(hwnd: HWND) -> bool {
    HOOK_TARGET_HWND.store(hwnd.0 as usize, Ordering::Relaxed);
    let mut h = HOOK_HANDLE.lock();
    if *h != 0 {
        return true;
    }
    match unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_keyboard_proc), None, 0) } {
        Ok(hh) if !hh.0.is_null() => {
            *h = hh.0 as isize;
            true
        }
        _ => false,
    }
}

/// 录制新快捷键期间暂停低级键盘钩子拦截，防止自己截胡录制输入
pub fn set_ll_hook_paused(paused: bool) {
    HOOK_PAUSED.store(paused, Ordering::Relaxed);
}

pub fn register_global_hotkeys(hwnd: HWND, hotkeys: &HotkeyMap) -> GlobalHotkeyStates {
    unregister_global_hotkeys(hwnd);
    HOOK_PAUSED.store(false, Ordering::Relaxed);

    let mut fallback_slots: [Option<(i32, KeyBinding)>; 2] = [None, None];
    let mut need_hook = false;

    let reg_kb = hotkeys.get(HotkeyAction::CaptureRegion);
    let mut region_st = if let Some((mods, vk)) = reg_kb.win32_mods_and_vk() {
        if unsafe { RegisterHotKey(Some(hwnd), HOTKEY_CAPTURE_ID, mods, vk).is_ok() } {
            GlobalHotkeyStatus::Registered
        } else {
            fallback_slots[0] = Some((HOTKEY_CAPTURE_ID, reg_kb));
            need_hook = true;
            GlobalHotkeyStatus::Failed
        }
    } else {
        GlobalHotkeyStatus::Unbound
    };

    let scr_kb = hotkeys.get(HotkeyAction::CaptureScroll);
    let mut scroll_st = if let Some((mods, vk)) = scr_kb.win32_mods_and_vk() {
        if unsafe { RegisterHotKey(Some(hwnd), HOTKEY_SCROLL_ID, mods, vk).is_ok() } {
            GlobalHotkeyStatus::Registered
        } else {
            fallback_slots[1] = Some((HOTKEY_SCROLL_ID, scr_kb));
            need_hook = true;
            GlobalHotkeyStatus::Failed
        }
    } else {
        GlobalHotkeyStatus::Unbound
    };

    if need_hook {
        *HOOK_FALLBACK_SLOTS.lock() = fallback_slots;
        if ensure_ll_keyboard_hook(hwnd) {
            if fallback_slots[0].is_some() {
                region_st = GlobalHotkeyStatus::HookFallback;
            }
            if fallback_slots[1].is_some() {
                scroll_st = GlobalHotkeyStatus::HookFallback;
            }
        }
    }

    GlobalHotkeyStates {
        region: region_st,
        scroll: scroll_st,
    }
}

pub fn unregister_global_hotkeys(hwnd: HWND) {
    unsafe {
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_CAPTURE_ID);
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_SCROLL_ID);
    }
    uninstall_ll_keyboard_hook();
}

// MARK: - 原生剪贴板读取（Ctrl+V 粘贴即看：支持 CF_HDROP 文件与 CF_DIB / CF_DIBV5 位图）

pub enum ClipboardContent {
    Image(BgraBuffer),
    Files(Vec<PathBuf>),
}

pub fn read_clipboard_image_or_files() -> Option<ClipboardContent> {
    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }
        let res = (|| -> Option<ClipboardContent> {
            // 1. 优先检查剪贴板文件列表（CF_HDROP）
            if IsClipboardFormatAvailable(CF_HDROP_U32).is_ok() {
                if let Ok(handle) = GetClipboardData(CF_HDROP_U32) {
                    let hdrop = HDROP(handle.0);
                    let cnt = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
                    let mut paths = Vec::new();
                    for i in 0..cnt {
                        let len = DragQueryFileW(hdrop, i, None) as usize;
                        if len > 0 {
                            let mut buf = vec![0u16; len + 1];
                            DragQueryFileW(hdrop, i, Some(&mut buf));
                            paths.push(PathBuf::from(String::from_utf16_lossy(&buf[..len])));
                        }
                    }
                    if !paths.is_empty() {
                        return Some(ClipboardContent::Files(paths));
                    }
                }
            }

            // 2. 读取 CF_DIB / CF_DIBV5 位图
            let fmt = if IsClipboardFormatAvailable(CF_DIB_U32).is_ok() {
                CF_DIB_U32
            } else if IsClipboardFormatAvailable(CF_DIBV5_U32).is_ok() {
                CF_DIBV5_U32
            } else {
                return None;
            };
            let handle = GetClipboardData(fmt).ok()?;
            let hglobal = HGLOBAL(handle.0);
            let total = GlobalSize(hglobal);
            if total < std::mem::size_of::<BITMAPINFOHEADER>() {
                return None;
            }
            let ptr = GlobalLock(hglobal) as *const u8;
            if ptr.is_null() {
                return None;
            }
            let parsed = parse_dib_bytes(std::slice::from_raw_parts(ptr, total));
            let _ = GlobalUnlock(hglobal);
            parsed.map(ClipboardContent::Image)
        })();
        let _ = CloseClipboard();
        res
    }
}

fn parse_dib_bytes(buf: &[u8]) -> Option<BgraBuffer> {
    if buf.len() < std::mem::size_of::<BITMAPINFOHEADER>() {
        return None;
    }
    let hdr = unsafe { *(buf.as_ptr() as *const BITMAPINFOHEADER) };
    let w = hdr.biWidth;
    let hs = hdr.biHeight;
    if w <= 0 || hs == 0 || w > 12000 || hs.abs() > 12000 {
        return None;
    }
    let w_u = w as usize;
    let h_u = hs.unsigned_abs() as usize;
    let top_down = hs < 0;
    let bpp = hdr.biBitCount;
    if bpp != 24 && bpp != 32 {
        return None;
    }
    let extra_masks = if hdr.biCompression == 3 && hdr.biSize == 40 { 12usize } else { 0usize };
    let off = (hdr.biSize as usize) + (hdr.biClrUsed as usize) * 4 + extra_masks;
    let bpp_bytes = (bpp / 8) as usize;
    let src_stride = (w_u * bpp_bytes + 3) & !3;
    if off + src_stride * h_u > buf.len() {
        return None;
    }
    let src = &buf[off..off + src_stride * h_u];
    let mut bgra = vec![255u8; w_u * h_u * 4];
    for y in 0..h_u {
        let sy = if top_down { y } else { h_u - 1 - y };
        let srow = &src[sy * src_stride..sy * src_stride + w_u * bpp_bytes];
        let drow = &mut bgra[y * w_u * 4..(y + 1) * w_u * 4];
        if bpp_bytes == 4 {
            drow.copy_from_slice(srow);
            // 某些应用写入的 32-bit DIB alpha 全 0，统一检视并修复为不透明
            let all_zero_alpha = drow.chunks_exact(4).all(|px| px[3] == 0);
            if all_zero_alpha {
                for px in drow.chunks_exact_mut(4) {
                    px[3] = 255;
                }
            }
        } else {
            for x in 0..w_u {
                drow[x * 4] = srow[x * 3];
                drow[x * 4 + 1] = srow[x * 3 + 1];
                drow[x * 4 + 2] = srow[x * 3 + 2];
                drow[x * 4 + 3] = 255;
            }
        }
    }
    Some(BgraBuffer {
        width: w_u as u32,
        height: h_u as u32,
        data: bgra,
    })
}

// MARK: - 原生另存为对话框（PNG / JPG / PDF）

pub fn save_file_dialog(
    owner: HWND,
    title: &str,
    default_name: &str,
    filter_pairs: &[(&str, &str)],
    default_ext: &str,
) -> Option<PathBuf> {
    let mut filter_str = String::new();
    for (desc, pat) in filter_pairs {
        filter_str.push_str(desc);
        filter_str.push('\0');
        filter_str.push_str(pat);
        filter_str.push('\0');
    }
    filter_str.push('\0');
    let filter_w: Vec<u16> = filter_str.encode_utf16().collect();
    let title_w = wide_z(title);
    let ext_w = wide_z(default_ext);

    let mut buf = vec![0u16; 4096];
    let def_w: Vec<u16> = default_name.encode_utf16().collect();
    let copy_n = def_w.len().min(buf.len() - 1);
    buf[..copy_n].copy_from_slice(&def_w[..copy_n]);

    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter_w.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title_w.as_ptr()),
        lpstrDefExt: PCWSTR(ext_w.as_ptr()),
        Flags: OFN_EXPLORER | OFN_PATHMUSTEXIST | OFN_OVERWRITEPROMPT,
        ..Default::default()
    };

    if unsafe { GetSaveFileNameW(&mut ofn).as_bool() } {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        if len > 0 {
            return Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])));
        }
    }
    None
}

// MARK: - 原生 OLE 文件拖出（DoDragDrop -> 微信 / 飞书 / PPT / 网页上传框）

#[implement(IDropSource)]
struct SimpleDropSource;

impl IDropSource_Impl for SimpleDropSource_Impl {
    fn QueryContinueDrag(&self, escape_pressed: windows::core::BOOL, key_state: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape_pressed.as_bool() {
            return DRAGDROP_S_CANCEL;
        }
        if (key_state.0 & MK_LBUTTON.0) == 0 {
            return DRAGDROP_S_DROP;
        }
        S_OK
    }

    fn GiveFeedback(&self, _effect: DROPEFFECT) -> HRESULT {
        // DRAGDROP_S_USEDEFAULTCURSORS (0x00040102)
        HRESULT(0x0004_0102)
    }
}

/// 将本地临时文件通过 Windows 原生 Shell IDataObject + OLE DoDragDrop 拖出到任意目标应用
pub fn start_ole_file_drag(hwnd: HWND, file_path: &Path) -> bool {
    if !file_path.exists() {
        return false;
    }
    unsafe {
        let _ = OleInitialize(None);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

        let canonical = file_path.canonicalize().unwrap_or_else(|_| file_path.to_path_buf());
        let raw_s = canonical.to_string_lossy();
        let clean_s = raw_s.strip_prefix(r"\\?\").unwrap_or(&raw_s);
        let path_w = wide_z(clean_s);

        let mut pidl_abs = std::ptr::null_mut();
        if SHParseDisplayName(PCWSTR(path_w.as_ptr()), None, &mut pidl_abs, 0, None).is_err()
            || pidl_abs.is_null()
        {
            return false;
        }

        let mut child_pidl = std::ptr::null_mut();
        let parent_res: windows::core::Result<IShellFolder> =
            SHBindToParent(pidl_abs, Some(&mut child_pidl));
        let ok = match parent_res {
            Ok(folder) if !child_pidl.is_null() => {
                let child_arr = [child_pidl as *const _];
                if let Ok(data_obj) = folder.GetUIObjectOf::<IDataObject>(hwnd, &child_arr, None) {
                    let drop_src: IDropSource = SimpleDropSource.into();
                    let mut effect = DROPEFFECT(0);
                    let _ = DoDragDrop(&data_obj, &drop_src, DROPEFFECT_COPY, &mut effect);
                    true
                } else {
                    false
                }
            }
            _ => false,
        };
        CoTaskMemFree(Some(pidl_abs as *const _));
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ll_keyboard_hook_matches_alt_a_and_respects_recording_pause() {
        let alt_a = KeyBinding::new(false, true, false, b'A' as u16);
        let alt_s = KeyBinding::new(false, true, false, b'S' as u16);
        let slots = [
            Some((HOTKEY_CAPTURE_ID, alt_a)),
            Some((HOTKEY_SCROLL_ID, alt_s)),
        ];

        // 正常按下 Alt+A（WM_SYSKEYDOWN）命中区域截图接管
        assert_eq!(
            match_ll_keyboard_event(WM_SYSKEYDOWN, b'A' as u16, false, true, false, false, &slots),
            Some(HOTKEY_CAPTURE_ID)
        );
        // 正常按下 Alt+S 命中滚动长截图接管
        assert_eq!(
            match_ll_keyboard_event(WM_SYSKEYDOWN, b'S' as u16, false, true, false, false, &slots),
            Some(HOTKEY_SCROLL_ID)
        );
        // 单独按 A 或 Ctrl+Alt+A 绝不误触发
        assert_eq!(
            match_ll_keyboard_event(WM_KEYDOWN, b'A' as u16, false, false, false, false, &slots),
            None
        );
        assert_eq!(
            match_ll_keyboard_event(WM_SYSKEYDOWN, b'A' as u16, true, true, false, false, &slots),
            None
        );
        // 录制新快捷键暂停态必须放行，绝不截胡
        assert_eq!(
            match_ll_keyboard_event(WM_SYSKEYDOWN, b'A' as u16, false, true, false, true, &slots),
            None
        );
    }

    #[test]
    fn global_hotkey_status_labels_and_active_flags() {
        assert_eq!(GlobalHotkeyStatus::Registered.short_label(), "已生效");
        assert!(GlobalHotkeyStatus::Registered.is_active());
        assert_eq!(GlobalHotkeyStatus::HookFallback.short_label(), "已智能接管");
        assert!(GlobalHotkeyStatus::HookFallback.is_active());
        assert_eq!(GlobalHotkeyStatus::Failed.short_label(), "未生效");
        assert!(!GlobalHotkeyStatus::Failed.is_active());
        assert_eq!(GlobalHotkeyStatus::Unbound.short_label(), "未设置");
        assert!(!GlobalHotkeyStatus::Unbound.is_active());
    }
}
