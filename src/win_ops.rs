//! 纯原生 Windows OS 能力封装：
//! - 真 Windows 回收站（SHFileOperationW + FO_DELETE | FOF_ALLOWUNDO）
//! - 原生剪贴板位图写入（CF_DIB，直接粘贴进微信 / 飞书 / PPT）与文本写入（CF_UNICODETEXT）
//! - 原生文件打开 / 文件夹选择对话框
//! - 内嵌多层 .ico 应用图标加载与 Win11 DWM 圆角 / 深色标题栏适配

use std::path::PathBuf;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFOHEADER};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOS_FORCEFILESYSTEM,
    FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SHFILEOPSTRUCTW, SHFileOperationW,
    SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, HICON, ICON_BIG, ICON_SMALL, LR_DEFAULTCOLOR, SendMessageW,
    WM_SETICON,
};
use windows::core::PCWSTR;

const CF_DIB_U32: u32 = 8;
const CF_UNICODETEXT_U32: u32 = 13;

static EMBEDDED_ICO: &[u8] = include_bytes!("../assets/app-icon.ico");

/// 应用 Win11 原生圆角与深浅色框架属性
pub fn apply_dwm_attributes(hwnd: HWND, dark: bool) {
    unsafe {
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            std::mem::size_of_val(&corner) as u32,
        );
        let dark_val: i32 = if dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const _ as *const _,
            std::mem::size_of_val(&dark_val) as u32,
        );
    }
}

/// 从内嵌 .ico 提取指定尺寸图标句柄（供窗口与系统托盘复用）
pub fn extract_embedded_icon(target_size: i32) -> Option<HICON> {
    extract_ico_frame(EMBEDDED_ICO, target_size)
}

/// 从编译内嵌的多层 .ico 提取并绑定到窗口大/小图标（任务栏与 Alt+Tab 清晰锐利）
pub fn apply_embedded_window_icon(hwnd: HWND) {
    if let Some(hicon_big) = extract_ico_frame(EMBEDDED_ICO, 64) {
        unsafe {
            SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_BIG as usize)),
                Some(LPARAM(hicon_big.0 as isize)),
            );
        }
    }
    if let Some(hicon_small) = extract_ico_frame(EMBEDDED_ICO, 32) {
        unsafe {
            SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_SMALL as usize)),
                Some(LPARAM(hicon_small.0 as isize)),
            );
        }
    }
}

fn extract_ico_frame(ico: &[u8], target_size: i32) -> Option<HICON> {
    if ico.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    if count == 0 || ico.len() < 6 + count * 16 {
        return None;
    }
    let mut best_off = 0usize;
    let mut best_len = 0usize;
    let mut best_diff = i32::MAX;
    for i in 0..count {
        let e = 6 + i * 16;
        let w = if ico[e] == 0 { 256 } else { ico[e] as i32 };
        let sz = u32::from_le_bytes([ico[e + 8], ico[e + 9], ico[e + 10], ico[e + 11]]) as usize;
        let off = u32::from_le_bytes([ico[e + 12], ico[e + 13], ico[e + 14], ico[e + 15]]) as usize;
        let diff = (w - target_size).abs();
        if diff < best_diff && off + sz <= ico.len() {
            best_diff = diff;
            best_off = off;
            best_len = sz;
        }
    }
    if best_len == 0 {
        return None;
    }
    unsafe {
        CreateIconFromResourceEx(
            &ico[best_off..best_off + best_len],
            true,
            0x0003_0000,
            target_size,
            target_size,
            LR_DEFAULTCOLOR,
        )
        .ok()
    }
}

/// 真正调用 Windows 原生回收站 API 移入回收站（安全可恢复，零弹窗）
pub fn move_paths_to_recycle_bin(paths: &[PathBuf]) -> usize {
    if paths.is_empty() {
        return 0;
    }
    let mut existing = Vec::new();
    let mut double_null: Vec<u16> = Vec::new();
    for p in paths {
        if p.exists() {
            existing.push(p);
            double_null.extend(p.as_os_str().to_string_lossy().encode_utf16());
            double_null.push(0);
        }
    }
    if existing.is_empty() {
        return 0;
    }
    double_null.push(0); // SHFileOperationW requires double-null-terminated list

    let mut op = SHFILEOPSTRUCTW {
        hwnd: HWND::default(),
        wFunc: FO_DELETE,
        pFrom: PCWSTR(double_null.as_ptr()),
        pTo: PCWSTR::null(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI).0 as u16,
        fAnyOperationsAborted: false.into(),
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: PCWSTR::null(),
    };
    let rc = unsafe { SHFileOperationW(&mut op) };
    if rc == 0 { existing.len() } else { 0 }
}

/// 将文本（如吸色 #RRGGBB）写入 Windows 原生剪贴板
pub fn copy_text_to_clipboard(text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let ok = (|| -> Option<()> {
            EmptyClipboard().ok()?;
            let hmem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).ok()?;
            let dst = GlobalLock(hmem) as *mut u16;
            if dst.is_null() {
                return None;
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
            let _ = GlobalUnlock(hmem);
            SetClipboardData(CF_UNICODETEXT_U32, Some(HANDLE(hmem.0))).ok()?;
            Some(())
        })()
        .is_some();
        let _ = CloseClipboard();
        ok
    }
}

/// 将图像像素直接写入 Windows 原生剪贴板（32-bit bottom-up CF_DIB，完美兼容微信/飞书/PPT/画图）
pub fn copy_bgra_image_to_clipboard(width: u32, height: u32, bgra: &[u8]) -> bool {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || bgra.len() < w * h * 4 {
        return false;
    }
    let hdr_size = std::mem::size_of::<BITMAPINFOHEADER>();
    let row_bytes = w * 4;
    let img_bytes = row_bytes * h;
    let total = hdr_size + img_bytes;

    let hdr = BITMAPINFOHEADER {
        biSize: hdr_size as u32,
        biWidth: width as i32,
        biHeight: height as i32, // 正高度 bottom-up DIB，兼容性最广（含微信/飞书/Office）
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        biSizeImage: img_bytes as u32,
        ..Default::default()
    };

    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let ok = (|| -> Option<()> {
            EmptyClipboard().ok()?;
            let hmem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, total).ok()?;
            let dst = GlobalLock(hmem) as *mut u8;
            if dst.is_null() {
                return None;
            }
            std::ptr::copy_nonoverlapping(&hdr as *const _ as *const u8, dst, hdr_size);
            let pix_dst = dst.add(hdr_size);
            for y in 0..h {
                let src_row = &bgra[(h - 1 - y) * row_bytes..(h - y) * row_bytes];
                std::ptr::copy_nonoverlapping(src_row.as_ptr(), pix_dst.add(y * row_bytes), row_bytes);
            }
            let _ = GlobalUnlock(hmem);
            SetClipboardData(CF_DIB_U32, Some(HANDLE(hmem.0))).ok()?;
            Some(())
        })()
        .is_some();
        let _ = CloseClipboard();
        ok
    }
}

/// 打开单张本地图片对话框
pub fn open_image_file_dialog(owner: HWND) -> Option<PathBuf> {
    let filter: Vec<u16> =
        "图片文件 (*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif;*.tiff)\0*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif;*.tif;*.tiff;*.ico\0所有文件 (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect();
    let title: Vec<u16> = "打开图片 · 大锤看图\0".encode_utf16().collect();
    let mut buf = vec![0u16; 4096];

    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: windows::core::PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST,
        ..Default::default()
    };

    let ok = unsafe { GetOpenFileNameW(&mut ofn).as_bool() };
    if !ok {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    if len == 0 {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
}

/// 打开文件夹选择对话框（COM IFileOpenDialog + FOS_PICKFOLDERS）
pub fn open_folder_dialog(owner: HWND) -> Option<PathBuf> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let opts = dialog.GetOptions().ok()?;
        dialog
            .SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
            .ok()?;
        let title: Vec<u16> = "打开图片文件夹 · 大锤看图\0".encode_utf16().collect();
        let _ = dialog.SetTitle(PCWSTR(title.as_ptr()));
        dialog.Show(Some(owner)).ok()?;
        let item = dialog.GetResult().ok()?;
        let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0 as *const _));
        s.map(PathBuf::from)
    }
}
