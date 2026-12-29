//! 离线 Windows 11 原生 OCR 引擎（Windows.Media.Ocr，0 MB 额外模型 / 零联网 / 毫秒级中英文识别）
//!
//! - 优先调用系统用户语言配置（支持 zh-Hans-CN 与 en-US）
//! - 返回精确图像像素坐标的词框与行框，支持原图直接框选划字复制与一键复制全文
//! - 若系统缺少 OCR 语言包，体面返回中文提示原因绝不崩溃

use crate::imaging_ops::BgraBuffer;
use std::time::Instant;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

#[derive(Debug, Clone)]
pub struct OcrWordBox {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone)]
pub struct OcrLineBox {
    #[allow(dead_code)]
    pub text: String,
    pub words: Vec<OcrWordBox>,
}

#[derive(Debug, Clone)]
pub struct OcrResult {
    pub full_text: String,
    pub lines: Vec<OcrLineBox>,
    pub elapsed_ms: u32,
}

impl OcrResult {
    /// 收集与给定图像像素矩形 (rx0, ry0, rx1, ry1) 相交的所有文字（按行序拼接，智能处理中英文空格）
    pub fn extract_text_in_rect(&self, rx0: f32, ry0: f32, rx1: f32, ry1: f32) -> String {
        let min_x = rx0.min(rx1);
        let max_x = rx0.max(rx1);
        let min_y = ry0.min(ry1);
        let max_y = ry0.max(ry1);

        let mut picked_lines: Vec<String> = Vec::new();
        for line in &self.lines {
            let mut words: Vec<&str> = Vec::new();
            for w in &line.words {
                let wx1 = w.x + w.w;
                let wy1 = w.y + w.h;
                if wx1 > min_x && w.x < max_x && wy1 > min_y && w.y < max_y {
                    words.push(&w.text);
                }
            }
            if !words.is_empty() {
                picked_lines.push(join_ocr_words(&words));
            }
        }
        picked_lines.join("\r\n")
    }
}

/// 智能拼接中英文 OCR 词条（中文之间去多余空格，英文单词之间保留单空格）
pub fn join_ocr_words(words: &[&str]) -> String {
    let mut out = String::new();
    for &w in words {
        let trimmed = w.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !out.is_empty() {
            let prev_c = out.chars().last().unwrap_or(' ');
            let next_c = trimmed.chars().next().unwrap_or(' ');
            if !(is_cjk(prev_c) && is_cjk(next_c)) {
                out.push(' ');
            }
        }
        out.push_str(trimmed);
    }
    out
}

fn is_cjk(c: char) -> bool {
    matches!(
        c as u32,
        0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3000..=0x303F | 0xFF00..=0xFFEF
    )
}

/// 调用 Windows 11 原生离线 WinRT OcrEngine 识别 BGRA 图像
pub fn recognize_bgra_offline(img: &BgraBuffer) -> Result<OcrResult, String> {
    if img.width == 0 || img.height == 0 {
        return Err("图像为空，无法识别".to_string());
    }
    let t0 = Instant::now();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    // 选择可用的 OCR 引擎：优先用户语言配置（含简体中文），否则降级首款已安装语言包
    let engine = match OcrEngine::TryCreateFromUserProfileLanguages() {
        Ok(e) => e,
        Err(_) => {
            let langs = OcrEngine::AvailableRecognizerLanguages()
                .map_err(|_| "当前系统未安装离线 OCR 语言包，请在 Windows 设置中添加中文或英语语言包".to_string())?;
            let mut chosen = None;
            let count = langs.Size().unwrap_or(0);
            for i in 0..count {
                if let Ok(lang) = langs.GetAt(i) {
                    let tag = lang.LanguageTag().map(|s| s.to_string()).unwrap_or_default();
                    if tag.to_ascii_lowercase().starts_with("zh") {
                        chosen = Some(lang);
                        break;
                    }
                    if chosen.is_none() {
                        chosen = Some(lang);
                    }
                }
            }
            let lang = chosen.ok_or_else(|| {
                "当前系统未安装离线 OCR 语言包，请在 Windows 设置中添加中文/英语语言包".to_string()
            })?;
            OcrEngine::TryCreateFromLanguage(&lang)
                .map_err(|_| "初始化 Windows 离线 OCR 引擎失败".to_string())?
        }
    };

    // Windows OcrEngine 单边上限约 2600px，超大图温和等比缩放并映射坐标回原图尺寸
    let max_dim = OcrEngine::MaxImageDimension().unwrap_or(2600).min(2600);
    let (work_buf, scale_back) = if img.width > max_dim || img.height > max_dim {
        let factor = (max_dim as f32 / img.width as f32).min(max_dim as f32 / img.height as f32);
        let nw = (img.width as f32 * factor).round().max(1.0) as u32;
        let nh = (img.height as f32 * factor).round().max(1.0) as u32;
        let resized = image::imageops::resize(
            &img.to_rgba_image(),
            nw,
            nh,
            image::imageops::FilterType::Triangle,
        );
        (BgraBuffer::from_rgba_image(&resized), 1.0 / factor)
    } else {
        (img.clone(), 1.0_f32)
    };

    let premul = work_buf.to_premultiplied();
    let writer = DataWriter::new().map_err(|e| format!("OCR 缓冲初始化失败: {e}"))?;
    writer
        .WriteBytes(&premul)
        .map_err(|e| format!("OCR 像素写入失败: {e}"))?;
    let ibuf = writer
        .DetachBuffer()
        .map_err(|e| format!("OCR 缓冲分离失败: {e}"))?;

    let sb = SoftwareBitmap::CreateCopyFromBuffer(
        &ibuf,
        BitmapPixelFormat::Bgra8,
        work_buf.width as i32,
        work_buf.height as i32,
    )
    .and_then(|b| {
        SoftwareBitmap::ConvertWithAlpha(&b, BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied)
            .or(Ok(b))
    })
    .map_err(|e| format!("OCR 位图构建失败: {e}"))?;

    let async_op = engine
        .RecognizeAsync(&sb)
        .map_err(|e| format!("OCR 识别调用失败: {e}"))?;
    let res = async_op
        .join()
        .map_err(|e| format!("OCR 识别等待失败: {e}"))?;

    let mut lines_out = Vec::new();
    let mut all_lines_text = Vec::new();
    if let Ok(lines) = res.Lines() {
        let lcnt = lines.Size().unwrap_or(0);
        for li in 0..lcnt {
            let Ok(line) = lines.GetAt(li) else { continue };
            let mut word_boxes = Vec::new();
            let mut word_strs = Vec::new();
            if let Ok(words) = line.Words() {
                let wcnt = words.Size().unwrap_or(0);
                for wi in 0..wcnt {
                    let Ok(word) = words.GetAt(wi) else { continue };
                    let text = word.Text().map(|s| s.to_string()).unwrap_or_default();
                    let rect = word.BoundingRect().unwrap_or_default();
                    if !text.is_empty() {
                        word_strs.push(text.clone());
                        word_boxes.push(OcrWordBox {
                            text,
                            x: rect.X * scale_back,
                            y: rect.Y * scale_back,
                            w: rect.Width * scale_back,
                            h: rect.Height * scale_back,
                        });
                    }
                }
            }
            let refs: Vec<&str> = word_strs.iter().map(|s| s.as_str()).collect();
            let joined = join_ocr_words(&refs);
            if !joined.is_empty() {
                all_lines_text.push(joined.clone());
                lines_out.push(OcrLineBox {
                    text: joined,
                    words: word_boxes,
                });
            }
        }
    }

    Ok(OcrResult {
        full_text: all_lines_text.join("\r\n"),
        lines: lines_out,
        elapsed_ms: t0.elapsed().as_millis() as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_words_formats_cjk_and_latin_cleanly() {
        assert_eq!(join_ocr_words(&["大", "锤", "看", "图"]), "大锤看图");
        assert_eq!(join_ocr_words(&["XinHammer", "Photo", "Viewer"]), "XinHammer Photo Viewer");
        assert_eq!(join_ocr_words(&["大", "锤", "Win11", "原", "生"]), "大锤 Win11 原生");
    }

    #[test]
    fn rect_selection_extracts_matching_words() {
        let ocr = OcrResult {
            full_text: "大锤看图\r\nHello World".to_string(),
            lines: vec![
                OcrLineBox {
                    text: "大锤看图".to_string(),
                    words: vec![
                        OcrWordBox { text: "大锤".into(), x: 10.0, y: 10.0, w: 40.0, h: 20.0 },
                        OcrWordBox { text: "看图".into(), x: 52.0, y: 10.0, w: 40.0, h: 20.0 },
                    ],
                },
                OcrLineBox {
                    text: "Hello World".to_string(),
                    words: vec![
                        OcrWordBox { text: "Hello".into(), x: 10.0, y: 50.0, w: 60.0, h: 20.0 },
                        OcrWordBox { text: "World".into(), x: 75.0, y: 50.0, w: 60.0, h: 20.0 },
                    ],
                },
            ],
            elapsed_ms: 12,
        };
        assert_eq!(ocr.extract_text_in_rect(0.0, 0.0, 100.0, 35.0), "大锤看图");
        assert_eq!(ocr.extract_text_in_rect(70.0, 45.0, 140.0, 75.0), "World");
    }

    #[test]
    fn empty_buffer_fails_gracefully_without_panic() {
        let empty = BgraBuffer { width: 0, height: 0, data: Vec::new() };
        assert!(recognize_bgra_offline(&empty).is_err());
    }
}
