//! 系统托盘、单实例互斥锁、全局热键、剪贴板读取、原生保存框与 OLE 文件拖出（DoDragDrop）

use crate::config::{HotkeyAction, HotkeyMap};
use crate::imaging_ops::BgraBuffer;
use crate::win_ops::extract_embedded_icon;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{
    DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HGLOBAL, HWND,
    LPARAM, POINT, S_OK, WPARAM,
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
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
use windows::Win32::UI::Shell::{
    DragQueryFileW, HDROP, IShellFolder, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW, SHBindToParent, SHParseDisplayName, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, FindWindowW, GetCursorPos, MF_CHECKED,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, PostMessageW, SendMessageW, SetForegroundWindow,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, TrackPopupMenu, WM_APP, WM_COPYDATA,
    WM_NULL,
};
use windows::core::{HRESULT, PCWSTR, PWSTR, implement};

pub const WM_TRAY_ICON: u32 = WM_APP + 30;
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

    pub fn install(&mut self, hotkeys: &HotkeyMap) {
        if self.active {
            self.update_tip(hotkeys);
            return;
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
        let cap = hotkeys.get(HotkeyAction::CaptureRegion).format_label();
        write_tip(&mut nid.szTip, &format!("大锤看图 · {cap} 截图"));
        let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() };
        self.active = ok;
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
        let cap = hotkeys.get(HotkeyAction::CaptureRegion).format_label();
        write_tip(&mut nid.szTip, &format!("大锤看图 · {cap} 截图"));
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

    pub fn show_context_menu(&self, hotkeys: &HotkeyMap, autostart: bool) {
        unsafe {
            let Ok(hmenu) = CreatePopupMenu() else { return };
            let cap_hk = hotkeys.get(HotkeyAction::CaptureRegion);
            let scr_hk = hotkeys.get(HotkeyAction::CaptureScroll);
            let cap_label = if cap_hk.is_bound() {
                wide_z(&format!("开始截图 ({})", cap_hk.format_label()))
            } else {
                wide_z("开始截图")
            };
            let scroll_label = if scr_hk.is_bound() {
                wide_z(&format!("滚动长截图 ({})", scr_hk.format_label()))
            } else {
                wide_z("滚动长截图")
            };
            let open_label = wide_z("打开大锤看图");
            let settings_label = wide_z("设置与快捷键…");
            let auto_label = wide_z("开机静默托盘自启");
            let exit_label = wide_z("退出");

            let _ = AppendMenuW(hmenu, MF_STRING, TRAY_CMD_CAPTURE, PCWSTR(cap_label.as_ptr()));
            let _ = AppendMenuW(hmenu, MF_STRING, TRAY_CMD_SCROLL_CAPTURE, PCWSTR(scroll_label.as_ptr()));
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(hmenu, MF_STRING, TRAY_CMD_SHOW_MAIN, PCWSTR(open_label.as_ptr()));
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

fn write_tip(dst: &mut [u16; 128], text: &str) {
    let encoded: Vec<u16> = text.encode_utf16().collect();
    let n = encoded.len().min(dst.len() - 1);
    dst[..n].copy_from_slice(&encoded[..n]);
    dst[n] = 0;
}

// MARK: - 全局截图热键注册（区域截图 + 滚动长截图双热键，被占用时不崩溃并回报状态）

pub fn register_global_hotkeys(hwnd: HWND, hotkeys: &HotkeyMap) -> (bool, bool) {
    unregister_global_hotkeys(hwnd);
    let region_ok = match hotkeys.get(HotkeyAction::CaptureRegion).win32_mods_and_vk() {
        Some((mods, vk)) => unsafe { RegisterHotKey(Some(hwnd), HOTKEY_CAPTURE_ID, mods, vk).is_ok() },
        None => true,
    };
    let scroll_ok = match hotkeys.get(HotkeyAction::CaptureScroll).win32_mods_and_vk() {
        Some((mods, vk)) => unsafe { RegisterHotKey(Some(hwnd), HOTKEY_SCROLL_ID, mods, vk).is_ok() },
        None => true,
    };
    (region_ok, scroll_ok)
}

pub fn unregister_global_hotkeys(hwnd: HWND) {
    unsafe {
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_CAPTURE_ID);
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_SCROLL_ID);
    }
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
