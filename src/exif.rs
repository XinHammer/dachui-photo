//! 零依赖、防崩溃的 EXIF 与图像元数据解析器（支持 JPEG APP1 / TIFF IFD / 基础文件信息）

use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Default)]
pub struct ImageExif {
    pub make: Option<String>,
    pub model: Option<String>,
    pub lens_model: Option<String>,
    pub focal_length: Option<String>,
    pub f_number: Option<String>,
    pub exposure_time: Option<String>,
    pub iso: Option<String>,
    pub date_taken: Option<String>,
    pub color_space: Option<String>,
    pub software: Option<String>,
    /// EXIF Orientation 1..=8
    pub orientation: u16,
}

#[derive(Debug, Clone, Default)]
pub struct ImageMeta {
    pub file_name: String,
    pub full_path: String,
    pub file_size_bytes: u64,
    pub modified_display: String,
    pub format_label: String,
    pub width: u32,
    pub height: u32,
    pub color_depth: String,
    pub exif: ImageExif,
}

impl ImageMeta {
    pub fn from_path_basic(path: &Path) -> Self {
        let file_name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let full_path = path.to_string_lossy().into_owned();
        let (file_size_bytes, modified_display) = match fs::metadata(path) {
            Ok(md) => {
                let sz = md.len();
                let mtime = md
                    .modified()
                    .ok()
                    .map(format_system_time)
                    .unwrap_or_else(|| "—".to_string());
                (sz, mtime)
            }
            Err(_) => (0, "—".to_string()),
        };
        let format_label = path
            .extension()
            .map(|e| e.to_string_lossy().to_uppercase())
            .unwrap_or_else(|| "未知".to_string());

        Self {
            file_name,
            full_path,
            file_size_bytes,
            modified_display,
            format_label,
            width: 0,
            height: 0,
            color_depth: "—".to_string(),
            exif: ImageExif {
                orientation: 1,
                ..Default::default()
            },
        }
    }

    pub fn human_file_size(&self) -> String {
        format_bytes(self.file_size_bytes)
    }

    pub fn megapixels(&self) -> String {
        if self.width == 0 || self.height == 0 {
            return "—".to_string();
        }
        let mp = (self.width as f64 * self.height as f64) / 1_000_000.0;
        if mp >= 0.1 {
            format!("{mp:.2} MP")
        } else {
            format!("{} px", self.width as u64 * self.height as u64)
        }
    }

    pub fn aspect_ratio(&self) -> String {
        if self.width == 0 || self.height == 0 {
            return "—".to_string();
        }
        let g = gcd(self.width, self.height);
        let rw = self.width / g;
        let rh = self.height / g;
        if rw <= 32 && rh <= 32 {
            format!("{rw}:{rh}")
        } else {
            let ratio = self.width as f64 / self.height as f64;
            format!("{ratio:.2}:1")
        }
    }
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a.max(1)
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    if bytes == 0 {
        "0 B".to_string()
    } else if (bytes as f64) < KB {
        format!("{bytes} B")
    } else if (bytes as f64) < MB {
        format!("{:.1} KB", bytes as f64 / KB)
    } else if (bytes as f64) < GB {
        format!("{:.2} MB", bytes as f64 / MB)
    } else {
        format!("{:.2} GB", bytes as f64 / GB)
    }
}

fn format_system_time(st: SystemTime) -> String {
    let secs = match st.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(_) => return "—".to_string(),
    };
    // 转换为东八区（UTC+8）可读时间 YYYY-MM-DD HH:MM
    let local = secs + 8 * 3600;
    let days = local.div_euclid(86400);
    let rem = local.rem_euclid(86400);
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02} {hh:02}:{mm:02}")
}

/// Howard Hinnant civil-from-days algorithm (zero-dep UTC calendar conversion)
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m as u32, d as u32)
}

/// 从原始图像字节解析 EXIF（绝不 panic，坏数据静默返回默认值）
pub fn parse_exif_from_bytes(data: &[u8]) -> ImageExif {
    let mut out = ImageExif {
        orientation: 1,
        ..Default::default()
    };

    if data.len() < 12 {
        return out;
    }

    // 1. JPEG: FF D8 ... 扫描 APP1 (FF E1) 含 "Exif\0\0"
    if data[0] == 0xFF && data[1] == 0xD8 {
        let mut pos = 2usize;
        while pos + 4 <= data.len() {
            if data[pos] != 0xFF {
                break;
            }
            while pos < data.len() && data[pos] == 0xFF {
                pos += 1;
            }
            if pos >= data.len() {
                break;
            }
            let marker = data[pos];
            pos += 1;
            // SOS (DA) or EOI (D9) -> stop scanning metadata
            if marker == 0xDA || marker == 0xD9 {
                break;
            }
            if pos + 2 > data.len() {
                break;
            }
            let seg_len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
            if seg_len < 2 || pos + seg_len > data.len() {
                break;
            }
            if marker == 0xE1 && seg_len >= 8 {
                let payload = &data[pos + 2..pos + seg_len];
                if payload.starts_with(b"Exif\0\0") {
                    parse_tiff_block(&payload[6..], &mut out);
                    break;
                }
            }
            pos += seg_len;
        }
        return out;
    }

    // 2. TIFF: "II*\0" 或 "MM\0*"
    if (data[0] == b'I' && data[1] == b'I' && data[2] == 0x2A && data[3] == 0x00)
        || (data[0] == b'M' && data[1] == b'M' && data[2] == 0x00 && data[3] == 0x2A)
    {
        parse_tiff_block(data, &mut out);
        return out;
    }

    // 3. PNG eXIf chunk
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        let mut pos = 8usize;
        while pos + 12 <= data.len() {
            let chunk_len = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
            let chunk_type = &data[pos + 4..pos + 8];
            let payload_start = pos + 8;
            let payload_end = payload_start.saturating_add(chunk_len);
            if payload_end + 4 > data.len() {
                break;
            }
            if chunk_type == b"eXIf" {
                parse_tiff_block(&data[payload_start..payload_end], &mut out);
                break;
            }
            if chunk_type == b"IDAT" || chunk_type == b"IEND" {
                break;
            }
            pos = payload_end + 4;
        }
    }

    out
}

fn parse_tiff_block(tiff: &[u8], out: &mut ImageExif) {
    if tiff.len() < 8 {
        return;
    }
    let le = match (tiff[0], tiff[1]) {
        (b'I', b'I') => true,
        (b'M', b'M') => false,
        _ => return,
    };
    if read_u16(tiff, 2, le) != Some(42) {
        return;
    }
    let Some(ifd0_off) = read_u32(tiff, 4, le).map(|v| v as usize) else {
        return;
    };
    let mut exif_ifd_off: Option<usize> = None;
    parse_ifd(tiff, ifd0_off, le, false, out, &mut exif_ifd_off);
    if let Some(sub) = exif_ifd_off {
        let mut dummy = None;
        parse_ifd(tiff, sub, le, true, out, &mut dummy);
    }
}

fn parse_ifd(
    tiff: &[u8],
    offset: usize,
    le: bool,
    is_exif_sub: bool,
    out: &mut ImageExif,
    exif_ifd_off: &mut Option<usize>,
) {
    let Some(count) = read_u16(tiff, offset, le).map(|v| v as usize) else {
        return;
    };
    // Guard against malformed huge IFD counts
    let count = count.min(256);
    for i in 0..count {
        let entry = offset + 2 + i * 12;
        if entry + 12 > tiff.len() {
            break;
        }
        let Some(tag) = read_u16(tiff, entry, le) else { continue };
        let Some(typ) = read_u16(tiff, entry + 2, le) else { continue };
        let Some(cnt) = read_u32(tiff, entry + 4, le).map(|v| v as usize) else { continue };

        if !is_exif_sub {
            match tag {
                0x010F => out.make = read_ascii(tiff, entry, typ, cnt, le),
                0x0110 => out.model = read_ascii(tiff, entry, typ, cnt, le),
                0x0112 => {
                    if let Some(v) = read_short_or_long(tiff, entry, typ, le) {
                        if (1..=8).contains(&v) {
                            out.orientation = v as u16;
                        }
                    }
                }
                0x0131 => out.software = read_ascii(tiff, entry, typ, cnt, le),
                0x0132 => {
                    if out.date_taken.is_none() {
                        out.date_taken = read_ascii(tiff, entry, typ, cnt, le).map(normalize_exif_date);
                    }
                }
                0x8769 => {
                    if let Some(sub) = read_short_or_long(tiff, entry, typ, le) {
                        *exif_ifd_off = Some(sub as usize);
                    }
                }
                _ => {}
            }
        } else {
            match tag {
                0x829A => {
                    if let Some((num, den)) = read_rational(tiff, entry, typ, le) {
                        if num > 0 && den > 0 {
                            if num >= den {
                                let s = num as f64 / den as f64;
                                out.exposure_time = Some(format!("{s:.1}s"));
                            } else {
                                let denom = (den as f64 / num as f64).round() as u64;
                                out.exposure_time = Some(format!("1/{denom}s"));
                            }
                        }
                    }
                }
                0x829D => {
                    if let Some((num, den)) = read_rational(tiff, entry, typ, le) {
                        if den > 0 {
                            let f = num as f64 / den as f64;
                            out.f_number = Some(format!("f/{f:.1}"));
                        }
                    }
                }
                0x8827 => {
                    if let Some(v) = read_short_or_long(tiff, entry, typ, le) {
                        out.iso = Some(format!("ISO {v}"));
                    }
                }
                0x9003 => {
                    out.date_taken = read_ascii(tiff, entry, typ, cnt, le).map(normalize_exif_date);
                }
                0x920A => {
                    if let Some((num, den)) = read_rational(tiff, entry, typ, le) {
                        if den > 0 {
                            let mm = num as f64 / den as f64;
                            if (mm - mm.round()).abs() < 0.05 {
                                out.focal_length = Some(format!("{} mm", mm.round() as u32));
                            } else {
                                out.focal_length = Some(format!("{mm:.1} mm"));
                            }
                        }
                    }
                }
                0xA001 => {
                    if let Some(v) = read_short_or_long(tiff, entry, typ, le) {
                        out.color_space = Some(match v {
                            1 => "sRGB".to_string(),
                            2 => "Adobe RGB".to_string(),
                            65535 => "Uncalibrated".to_string(),
                            _ => format!("Space {v}"),
                        });
                    }
                }
                0xA434 => {
                    out.lens_model = read_ascii(tiff, entry, typ, cnt, le);
                }
                _ => {}
            }
        }
    }
}

fn normalize_exif_date(s: String) -> String {
    // "2026:12:28 14:30:05" -> "2026-12-28 14:30:05"
    let bytes = s.as_bytes();
    if bytes.len() >= 10 && bytes[4] == b':' && bytes[7] == b':' {
        let mut chars: Vec<char> = s.chars().collect();
        if chars.len() >= 10 {
            chars[4] = '-';
            chars[7] = '-';
            return chars.into_iter().collect();
        }
    }
    s
}

fn read_u16(buf: &[u8], off: usize, le: bool) -> Option<u16> {
    if off + 2 > buf.len() {
        return None;
    }
    Some(if le {
        u16::from_le_bytes([buf[off], buf[off + 1]])
    } else {
        u16::from_be_bytes([buf[off], buf[off + 1]])
    })
}

fn read_u32(buf: &[u8], off: usize, le: bool) -> Option<u32> {
    if off + 4 > buf.len() {
        return None;
    }
    Some(if le {
        u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
    } else {
        u32::from_be_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
    })
}

fn read_short_or_long(tiff: &[u8], entry: usize, typ: u16, le: bool) -> Option<u32> {
    match typ {
        3 => read_u16(tiff, entry + 8, le).map(|v| v as u32),
        4 => read_u32(tiff, entry + 8, le),
        _ => None,
    }
}

fn read_rational(tiff: &[u8], entry: usize, typ: u16, le: bool) -> Option<(u32, u32)> {
    if typ != 5 && typ != 10 {
        return None;
    }
    let val_off = read_u32(tiff, entry + 8, le)? as usize;
    let num = read_u32(tiff, val_off, le)?;
    let den = read_u32(tiff, val_off + 4, le)?;
    Some((num, den))
}

fn read_ascii(tiff: &[u8], entry: usize, typ: u16, cnt: usize, le: bool) -> Option<String> {
    if typ != 2 || cnt == 0 || cnt > 512 {
        return None;
    }
    let slice = if cnt <= 4 {
        &tiff[entry + 8..entry + 8 + cnt]
    } else {
        let off = read_u32(tiff, entry + 8, le)? as usize;
        if off + cnt > tiff.len() {
            return None;
        }
        &tiff[off..off + cnt]
    };
    let trimmed = slice
        .iter()
        .copied()
        .take_while(|&b| b != 0)
        .collect::<Vec<u8>>();
    let s = String::from_utf8_lossy(&trimmed).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrupt_bytes_never_panic() {
        let garbage = vec![0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x02, 0x00];
        let ex = parse_exif_from_bytes(&garbage);
        assert_eq!(ex.orientation, 1);
        assert!(ex.make.is_none());
    }

    #[test]
    fn parses_minimal_jpeg_exif() {
        // Construct minimal valid JPEG + APP1 Exif (Little-Endian) with Make="Leica" & Orientation=6
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II");
        tiff.extend_from_slice(&42u16.to_le_bytes());
        tiff.extend_from_slice(&8u32.to_le_bytes()); // IFD0 offset = 8
        // IFD0: 2 entries
        tiff.extend_from_slice(&2u16.to_le_bytes());
        // Entry 1: Make (0x010F), ASCII (2), count 6, offset 8+2+24+4 = 38
        tiff.extend_from_slice(&0x010Fu16.to_le_bytes());
        tiff.extend_from_slice(&2u16.to_le_bytes());
        tiff.extend_from_slice(&6u32.to_le_bytes());
        tiff.extend_from_slice(&38u32.to_le_bytes());
        // Entry 2: Orientation (0x0112), SHORT (3), count 1, value 6
        tiff.extend_from_slice(&0x0112u16.to_le_bytes());
        tiff.extend_from_slice(&3u16.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&6u16.to_le_bytes());
        tiff.extend_from_slice(&0u16.to_le_bytes());
        // Next IFD = 0
        tiff.extend_from_slice(&0u32.to_le_bytes());
        // Data at offset 38
        tiff.extend_from_slice(b"Leica\0");

        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        let seg_len = (2 + 6 + tiff.len()) as u16;
        jpeg.extend_from_slice(&seg_len.to_be_bytes());
        jpeg.extend_from_slice(b"Exif\0\0");
        jpeg.extend_from_slice(&tiff);
        jpeg.extend_from_slice(&[0xFF, 0xD9]);

        let ex = parse_exif_from_bytes(&jpeg);
        assert_eq!(ex.make.as_deref(), Some("Leica"));
        assert_eq!(ex.orientation, 6);
    }
}
