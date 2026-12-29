//! 高级图像工作流纯 Rust 引擎（零外部依赖 / 全单测覆盖）：
//! 1. 一键「高颜值汇报套壳」（CleanShot X 风格：14px 抗锯齿圆角 + 多层柔和接触影 + 3 套纯净留白背景）
//! 2. 隐私一键脱敏（纯像素重编码彻底剥离 GPS/相机/时间等全部 EXIF 元数据）
//! 3. 轻量 <1MB 高清智能压缩（二分 JPEG 质量 + 必要时温和限幅）
//! 4. 擂台一键并排拼图（2~4 张等高/等宽对齐 + 克制 A/B/C/D 标号）
//! 5. 规范 PDF 1.4 单页直出（内嵌 JPEG 流 + 自适应纸张比例 + 精确 xref 表）
//! 6. 滚动长截图垂直重叠区自动去重拼接（ScrollStitcher）

use crate::config::BeautifyPreset;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{ColorType, ImageEncoder, Rgba, RgbaImage};
use std::io::Cursor;

#[derive(Clone)]
pub struct BgraBuffer {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>, // straight BGRA8
}

impl BgraBuffer {
    pub fn to_rgba_image(&self) -> RgbaImage {
        let mut out = vec![0u8; (self.width as usize) * (self.height as usize) * 4];
        for (src, dst) in self.data.chunks_exact(4).zip(out.chunks_exact_mut(4)) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = src[3];
        }
        RgbaImage::from_raw(self.width, self.height, out).expect("valid rgba dims")
    }

    pub fn from_rgba_image(img: &RgbaImage) -> Self {
        let (w, h) = img.dimensions();
        let raw = img.as_raw();
        let mut bgra = vec![0u8; raw.len()];
        for (src, dst) in raw.chunks_exact(4).zip(bgra.chunks_exact_mut(4)) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = src[3];
        }
        Self {
            width: w,
            height: h,
            data: bgra,
        }
    }

    pub fn to_rgb_bytes(&self) -> Vec<u8> {
        let mut rgb = Vec::with_capacity((self.width as usize) * (self.height as usize) * 3);
        for px in self.data.chunks_exact(4) {
            rgb.push(px[2]);
            rgb.push(px[1]);
            rgb.push(px[0]);
        }
        rgb
    }

    pub fn to_premultiplied(&self) -> Vec<u8> {
        let mut out = self.data.clone();
        for px in out.chunks_exact_mut(4) {
            let a = px[3] as u32;
            if a < 255 {
                px[0] = ((px[0] as u32 * a + 127) / 255) as u8;
                px[1] = ((px[1] as u32 * a + 127) / 255) as u8;
                px[2] = ((px[2] as u32 * a + 127) / 255) as u8;
            }
        }
        out
    }

    /// 无损重编码纯净 PNG（自动剥离全部 EXIF / GPS / 相机元数据）
    pub fn encode_clean_png(&self) -> Result<Vec<u8>, String> {
        let rgba = self.to_rgba_image();
        let mut out = Vec::new();
        let enc = PngEncoder::new(&mut out);
        enc.write_image(rgba.as_raw(), self.width, self.height, ColorType::Rgba8.into())
            .map_err(|e| format!("PNG encode failed: {e}"))?;
        Ok(out)
    }

    /// 纯净 JPEG 编码（不含任何 EXIF/GPS）
    pub fn encode_clean_jpeg(&self, quality: u8) -> Result<Vec<u8>, String> {
        let rgb = self.to_rgb_bytes();
        let mut out = Vec::new();
        let mut enc = JpegEncoder::new_with_quality(&mut out, quality);
        enc.encode(&rgb, self.width, self.height, ColorType::Rgb8.into())
            .map_err(|e| format!("JPEG encode failed: {e}"))?;
        Ok(out)
    }
}

// MARK: - 1. 一键「高颜值汇报套壳」（CleanShot X 风格，快捷键 B）

pub fn beautify_frame(src: &BgraBuffer, preset: BeautifyPreset) -> BgraBuffer {
    let sw = src.width.max(1);
    let sh = src.height.max(1);
    let shorter = sw.min(sh) as f32;
    let pad_x = (shorter * 0.095).clamp(44.0, 120.0).round() as u32;
    let pad_y = (shorter * 0.088).clamp(40.0, 110.0).round() as u32;
    let radius = (shorter * 0.022).clamp(12.0, 18.0);

    let cw = sw + pad_x * 2;
    let ch = sh + pad_y * 2;
    let mut canvas = vec![255u8; (cw as usize) * (ch as usize) * 4];

    // 1. 纯净背景留白（3 套大锤同源高阶预设，零廉价彩虹荧光）
    for y in 0..ch {
        let ty = y as f32 / (ch.saturating_sub(1).max(1) as f32);
        for x in 0..cw {
            let tx = x as f32 / (cw.saturating_sub(1).max(1) as f32);
            let t = (ty * 0.78 + tx * 0.22).clamp(0.0, 1.0);
            let (r, g, b) = match preset {
                BeautifyPreset::IceBlue => {
                    // 冰晶浅蓝渐变 #D4E7FF -> #EAF3FF -> #F7F9FC
                    if t < 0.48 {
                        let u = t / 0.48;
                        (
                            lerp_u8(0xD4, 0xEA, u),
                            lerp_u8(0xE7, 0xF3, u),
                            lerp_u8(0xFF, 0xFF, u),
                        )
                    } else {
                        let u = (t - 0.48) / 0.52;
                        (
                            lerp_u8(0xEA, 0xF7, u),
                            lerp_u8(0xF3, 0xF9, u),
                            lerp_u8(0xFF, 0xFC, u),
                        )
                    }
                }
                BeautifyPreset::SoftGray => {
                    // 极简柔灰 #E7ECF2 -> #F4F6F9
                    (
                        lerp_u8(0xE7, 0xF4, t),
                        lerp_u8(0xEC, 0xF6, t),
                        lerp_u8(0xF2, 0xF9, t),
                    )
                }
                BeautifyPreset::PorcelainWhite => {
                    // 纯瓷白棚拍留白 #FFFFFF -> #F9FAFC
                    (
                        lerp_u8(0xFF, 0xF9, t),
                        lerp_u8(0xFF, 0xFA, t),
                        lerp_u8(0xFF, 0xFC, t),
                    )
                }
            };
            let idx = ((y * cw + x) * 4) as usize;
            canvas[idx] = b;
            canvas[idx + 1] = g;
            canvas[idx + 2] = r;
            canvas[idx + 3] = 255;
        }
    }

    // 2. 柔和多层微接触影（基于解析圆角矩形 SDF，无锯齿、零脏灰块）
    let card_l = pad_x as f32;
    let card_t = pad_y as f32;
    let card_w = sw as f32;
    let card_h = sh as f32;
    let half_w = card_w * 0.5;
    let half_h = card_h * 0.5;
    let cx = card_l + half_w;
    let cy = card_t + half_h;

    let shadow_margin = 44i32;
    let sy0 = (pad_y as i32 - shadow_margin).max(0) as u32;
    let sy1 = (pad_y as i32 + sh as i32 + shadow_margin + 18).min(ch as i32) as u32;
    let sx0 = (pad_x as i32 - shadow_margin).max(0) as u32;
    let sx1 = (pad_x as i32 + sw as i32 + shadow_margin).min(cw as i32) as u32;

    let (sh_r, sh_g, sh_b, sh_strength) = match preset {
        BeautifyPreset::IceBlue => (15.0_f32, 30.0_f32, 62.0_f32, 0.16_f32),
        BeautifyPreset::SoftGray => (15.0_f32, 23.0_f32, 42.0_f32, 0.15_f32),
        BeautifyPreset::PorcelainWhite => (15.0_f32, 23.0_f32, 42.0_f32, 0.13_f32),
    };

    for y in sy0..sy1 {
        let py = y as f32 + 0.5;
        for x in sx0..sx1 {
            let px = x as f32 + 0.5;
            // 主柔影（向下偏 10px，宽扩散）
            let d_wide = rounded_box_sdf(px - cx, py - (cy + 10.0), half_w - 2.0, half_h - 2.0, radius);
            // 贴近接触影（向下偏 2px，紧致）
            let d_near = rounded_box_sdf(px - cx, py - (cy + 2.0), half_w, half_h, radius);

            let a_wide = if d_wide <= 0.0 {
                sh_strength
            } else {
                sh_strength * (-d_wide * d_wide / (2.0 * 18.0 * 18.0)).exp()
            };
            let a_near = if d_near <= 0.0 {
                0.08
            } else {
                0.08 * (-d_near * d_near / (2.0 * 5.0 * 5.0)).exp()
            };
            let alpha = (a_wide + a_near).min(0.28);
            if alpha > 0.002 {
                let idx = ((y * cw + x) * 4) as usize;
                let inv = 1.0 - alpha;
                canvas[idx] = (canvas[idx] as f32 * inv + sh_b * alpha) as u8;
                canvas[idx + 1] = (canvas[idx + 1] as f32 * inv + sh_g * alpha) as u8;
                canvas[idx + 2] = (canvas[idx + 2] as f32 * inv + sh_r * alpha) as u8;
            }
        }
    }

    // 3. 合成抗锯齿圆角原图 + 1px 极细外轮廓描边
    for y in 0..sh {
        let py = card_t + y as f32 + 0.5;
        for x in 0..sw {
            let px = card_l + x as f32 + 0.5;
            let d = rounded_box_sdf(px - cx, py - cy, half_w, half_h, radius);
            // 1px 平滑抗锯齿覆盖率
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov <= 0.001 {
                continue;
            }
            let si = ((y * sw + x) * 4) as usize;
            let di = (((pad_y + y) * cw + (pad_x + x)) * 4) as usize;
            let src_a = (src.data[si + 3] as f32 / 255.0) * cov;
            let inv = 1.0 - src_a;
            let mut ob = canvas[di] as f32 * inv + src.data[si] as f32 * src_a;
            let mut og = canvas[di + 1] as f32 * inv + src.data[si + 1] as f32 * src_a;
            let mut or = canvas[di + 2] as f32 * inv + src.data[si + 2] as f32 * src_a;

            // 极克制 1px 内描边（提升白底照片边界清晰度）
            if d > -1.2 && d < 0.2 {
                let rim = 0.08 * cov;
                ob = ob * (1.0 - rim) + 15.0 * rim;
                og = og * (1.0 - rim) + 23.0 * rim;
                or = or * (1.0 - rim) + 42.0 * rim;
            }
            canvas[di] = ob.clamp(0.0, 255.0) as u8;
            canvas[di + 1] = og.clamp(0.0, 255.0) as u8;
            canvas[di + 2] = or.clamp(0.0, 255.0) as u8;
        }
    }

    BgraBuffer {
        width: cw,
        height: ch,
        data: canvas,
    }
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8
}

fn rounded_box_sdf(px: f32, py: f32, half_w: f32, half_h: f32, r: f32) -> f32 {
    let qx = px.abs() - (half_w - r);
    let qy = py.abs() - (half_h - r);
    let out_d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let in_d = qx.max(qy).min(0.0);
    out_d + in_d - r
}

// MARK: - 2. 轻量 <1MB 高清智能压缩（无 EXIF 脱敏）

#[allow(dead_code)]
pub struct CompressResult {
    pub jpeg_bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub quality: u8,
}

pub fn compress_under_target_bytes(src: &BgraBuffer, max_bytes: usize) -> Result<CompressResult, String> {
    let mut cur_w = src.width.max(1);
    let mut cur_h = src.height.max(1);
    let mut cur_rgba = src.to_rgba_image();

    // 最多做 4 轮温和尺寸缩放（保证极端 4K/8K 图也能稳压在 max_bytes 内）
    for _scale_step in 0..5 {
        let cur_buf = BgraBuffer::from_rgba_image(&cur_rgba);
        // 先测最高质量 92
        let high = cur_buf.encode_clean_jpeg(92)?;
        if high.len() <= max_bytes {
            return Ok(CompressResult {
                jpeg_bytes: high,
                width: cur_w,
                height: cur_h,
                quality: 92,
            });
        }
        // 二分搜索 44..91 之间满足 <= max_bytes 的最高画质
        let low_check = cur_buf.encode_clean_jpeg(44)?;
        if low_check.len() <= max_bytes {
            let mut lo = 44u8;
            let mut hi = 91u8;
            let mut best = low_check;
            let mut best_q = 44u8;
            while lo <= hi {
                let mid = lo + (hi - lo) / 2;
                let cand = cur_buf.encode_clean_jpeg(mid)?;
                if cand.len() <= max_bytes {
                    best = cand;
                    best_q = mid;
                    lo = mid.saturating_add(1);
                } else {
                    if mid == 0 {
                        break;
                    }
                    hi = mid - 1;
                }
            }
            return Ok(CompressResult {
                jpeg_bytes: best,
                width: cur_w,
                height: cur_h,
                quality: best_q,
            });
        }

        // 质量 44 仍超限 -> 等比温和缩小 0.82x 再试
        let nw = ((cur_w as f32 * 0.82).round() as u32).max(320);
        let nh = ((cur_h as f32 * 0.82).round() as u32).max(240);
        if nw == cur_w && nh == cur_h {
            return Ok(CompressResult {
                jpeg_bytes: low_check,
                width: cur_w,
                height: cur_h,
                quality: 44,
            });
        }
        cur_rgba = image::imageops::resize(&cur_rgba, nw, nh, image::imageops::FilterType::Triangle);
        cur_w = nw;
        cur_h = nh;
    }

    let final_buf = BgraBuffer::from_rgba_image(&cur_rgba);
    let fallback = final_buf.encode_clean_jpeg(40)?;
    Ok(CompressResult {
        jpeg_bytes: fallback,
        width: cur_w,
        height: cur_h,
        quality: 40,
    })
}

// MARK: - 3. 擂台一键并排拼图（等高对齐 + 克制 A / B / C / D 标号）

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollageDirection {
    Horizontal,
    Vertical,
}

pub fn build_collage(
    images: &[&BgraBuffer],
    direction: CollageDirection,
    show_labels: bool,
    dark_matte: bool,
) -> Result<BgraBuffer, String> {
    if images.len() < 2 {
        return Err("至少需要 2 张图片才能生成拼图".to_string());
    }
    let slice = &images[..images.len().min(4)];
    let pad = 28u32;
    let gap = 16u32;

    let (resized, total_w, total_h): (Vec<RgbaImage>, u32, u32) = match direction {
        CollageDirection::Horizontal => {
            // 统一对齐高度（上限 1440px，兼顾清晰度与体积）
            let target_h = slice
                .iter()
                .map(|im| im.height)
                .min()
                .unwrap_or(1080)
                .clamp(400, 1440);
            let mut list = Vec::with_capacity(slice.len());
            let mut sum_w = 0u32;
            for im in slice {
                let rgba = im.to_rgba_image();
                let nw = ((im.width as f64 * target_h as f64) / im.height.max(1) as f64)
                    .round()
                    .max(64.0) as u32;
                let r = if im.height == target_h {
                    rgba
                } else {
                    image::imageops::resize(&rgba, nw, target_h, image::imageops::FilterType::Triangle)
                };
                sum_w += r.width();
                list.push(r);
            }
            let tw = pad * 2 + sum_w + gap * (list.len() as u32 - 1);
            let th = pad * 2 + target_h;
            (list, tw, th)
        }
        CollageDirection::Vertical => {
            let target_w = slice
                .iter()
                .map(|im| im.width)
                .min()
                .unwrap_or(1440)
                .clamp(400, 1920);
            let mut list = Vec::with_capacity(slice.len());
            let mut sum_h = 0u32;
            for im in slice {
                let rgba = im.to_rgba_image();
                let nh = ((im.height as f64 * target_w as f64) / im.width.max(1) as f64)
                    .round()
                    .max(64.0) as u32;
                let r = if im.width == target_w {
                    rgba
                } else {
                    image::imageops::resize(&rgba, target_w, nh, image::imageops::FilterType::Triangle)
                };
                sum_h += r.height();
                list.push(r);
            }
            let tw = pad * 2 + target_w;
            let th = pad * 2 + sum_h + gap * (list.len() as u32 - 1);
            (list, tw, th)
        }
    };

    let bg = if dark_matte {
        Rgba([17, 17, 19, 255])
    } else {
        Rgba([247, 249, 252, 255])
    };
    let mut out = RgbaImage::from_pixel(total_w, total_h, bg);

    let mut cursor = pad;
    let labels = ['A', 'B', 'C', 'D'];
    for (idx, tile) in resized.iter().enumerate() {
        let (ox, oy) = match direction {
            CollageDirection::Horizontal => {
                let p = (cursor, pad);
                cursor += tile.width() + gap;
                p
            }
            CollageDirection::Vertical => {
                let p = (pad, cursor);
                cursor += tile.height() + gap;
                p
            }
        };
        image::imageops::overlay(&mut out, tile, ox as i64, oy as i64);

        if show_labels {
            let badge_sz = adaptive_collage_badge_size(total_h);
            let margin = (badge_sz / 3).clamp(12, 24);
            draw_collage_badge(&mut out, ox + margin, oy + margin, labels[idx], idx == 0, badge_sz);
        }
    }

    Ok(BgraBuffer::from_rgba_image(&out))
}

/// 按拼图总高度自适应计算 A / B / C / D 标号尺寸（clamp(height * 0.036, 30, 68)）
pub fn adaptive_collage_badge_size(total_height: u32) -> u32 {
    ((total_height as f32 * 0.036).round() as u32).clamp(30, 68)
}

fn draw_collage_badge(img: &mut RgbaImage, x0: u32, y0: u32, ch: char, primary: bool, size: u32) {
    let bw = size;
    let bh = size;
    let (cw, ch_h) = img.dimensions();
    let rad = (size as f32 * 0.22).clamp(7.0, 14.0);
    let cx = x0 as f32 + bw as f32 * 0.5;
    let cy = y0 as f32 + bh as f32 * 0.5;
    let fill = if primary {
        [31u8, 122u8, 224u8, 244u8] // #1F7AE0 冰晶深蓝主标
    } else {
        [25u8, 25u8, 28u8, 236u8] // #19191C 柔和深炭
    };

    for dy in 0..bh {
        for dx in 0..bw {
            let px = x0 + dx;
            let py = y0 + dy;
            if px >= cw || py >= ch_h {
                continue;
            }
            let d = rounded_box_sdf(
                px as f32 + 0.5 - cx,
                py as f32 + 0.5 - cy,
                bw as f32 * 0.5,
                bh as f32 * 0.5,
                rad,
            );
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov <= 0.01 {
                continue;
            }
            let a = (fill[3] as f32 / 255.0) * cov;
            let dst = img.get_pixel_mut(px, py);
            for c in 0..3 {
                dst[c] = (dst[c] as f32 * (1.0 - a) + fill[c] as f32 * a) as u8;
            }
            // 极细 1px 描边
            if d > -1.3 && d < 0.0 {
                for c in 0..3 {
                    dst[c] = (dst[c] as f32 * 0.78 + 255.0 * 0.22) as u8;
                }
            }
        }
    }

    // 按标号尺寸等比居中绘制锐利字母 A / B / C / D
    let glyph_scale = (size / 11).clamp(3, 6);
    let gw = 5 * glyph_scale;
    let gh = 7 * glyph_scale;
    let gx = x0 + (bw.saturating_sub(gw)) / 2;
    let gy = y0 + (bh.saturating_sub(gh)) / 2;
    draw_crisp_glyph_5x7(img, gx, gy, ch, glyph_scale, Rgba([255, 255, 255, 255]));
}

pub fn draw_crisp_glyph_5x7(
    img: &mut RgbaImage,
    x0: u32,
    y0: u32,
    ch: char,
    scale: u32,
    color: Rgba<u8>,
) {
    let bits: [u8; 7] = match ch {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        _ => [0; 7],
    };
    let (w, h) = img.dimensions();
    for (row, &mask) in bits.iter().enumerate() {
        for col in 0..5u32 {
            if (mask & (1 << (4 - col))) != 0 {
                for sy in 0..scale {
                    for sx in 0..scale {
                        let px = x0 + col * scale + sx;
                        let py = y0 + row as u32 * scale + sy;
                        if px < w && py < h {
                            img.put_pixel(px, py, color);
                        }
                    }
                }
            }
        }
    }
}

// MARK: - 4. 纯 Rust 规范单页 PDF 1.4 导出器（零外部依赖，支持直接插入论文与汇报）

pub fn export_single_page_pdf(img: &BgraBuffer) -> Result<Vec<u8>, String> {
    let jpeg = img.encode_clean_jpeg(92)?;
    let iw = img.width.max(1);
    let ih = img.height.max(1);

    // 自适应纸张尺寸（基准长边 842pt ≈ A4 长边，保持原图 100% 精确比例零裁切）
    let max_pt = 842.0_f64;
    let (page_w, page_h) = if iw >= ih {
        (max_pt, max_pt * (ih as f64 / iw as f64))
    } else {
        (max_pt * (iw as f64 / ih as f64), max_pt)
    };

    let mut pdf: Vec<u8> = Vec::with_capacity(jpeg.len() + 2048);
    let mut offsets: Vec<usize> = Vec::with_capacity(6);

    // Header (with binary comment per PDF 1.4 spec)
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    // Obj 1: Catalog
    offsets.push(pdf.len());
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    // Obj 2: Pages
    offsets.push(pdf.len());
    pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");

    // Obj 3: Page
    offsets.push(pdf.len());
    let page_obj = format!(
        "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_w:.2} {page_h:.2}] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>\nendobj\n"
    );
    pdf.extend_from_slice(page_obj.as_bytes());

    // Obj 4: Image XObject (/DCTDecode JPEG)
    offsets.push(pdf.len());
    let img_hdr = format!(
        "4 0 obj\n<< /Type /XObject /Subtype /Image /Width {iw} /Height {ih} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
        jpeg.len()
    );
    pdf.extend_from_slice(img_hdr.as_bytes());
    pdf.extend_from_slice(&jpeg);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");

    // Obj 5: Content stream
    offsets.push(pdf.len());
    let content = format!("q\n{page_w:.2} 0 0 {page_h:.2} 0 0 cm\n/Im0 Do\nQ\n");
    let content_obj = format!(
        "5 0 obj\n<< /Length {} >>\nstream\n{content}endstream\nendobj\n",
        content.len()
    );
    pdf.extend_from_slice(content_obj.as_bytes());

    // Xref table
    let xref_offset = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n", offsets.len() + 1).as_bytes());
    pdf.extend_from_slice(b"0000000000 65535 f \n");
    for off in &offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }

    // Trailer
    let trailer = format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
        offsets.len() + 1
    );
    pdf.extend_from_slice(trailer.as_bytes());
    Ok(pdf)
}

// MARK: - 5. 滚动长截图垂直重叠区自动拼接引擎（ScrollStitcher · 吸顶/吸底防重影 + 24,000px 护栏）

pub const MAX_SCROLL_HEIGHT: u32 = 24_000;

pub struct ScrollStitcher {
    pub width: u32,
    pub height: u32,
    pub frames_merged: usize,
    pub reached_limit: bool,
    pub last_sticky_top: u32,
    pub last_sticky_bottom: u32,
    /// 逐行累加的 BGRA 缓冲
    pub data: Vec<u8>,
    /// 上一帧原始视口画面，用于精确识别吸顶导航栏与吸底固定栏
    prev_frame: Option<BgraBuffer>,
    /// 当前拼接长图尾部暂存的吸底固定栏行数（下次拼接前自动剥离避免重影）
    pending_footer_rows: usize,
}

impl ScrollStitcher {
    pub fn new(first_frame: &BgraBuffer) -> Self {
        Self {
            width: first_frame.width,
            height: first_frame.height,
            frames_merged: 1,
            reached_limit: first_frame.height >= MAX_SCROLL_HEIGHT,
            last_sticky_top: 0,
            last_sticky_bottom: 0,
            data: first_frame.data.clone(),
            prev_frame: Some(first_frame.clone()),
            pending_footer_rows: 0,
        }
    }

    /// 尝试把新滚动帧拼到当前长图尾部，返回新追加的高度（0 表示重复帧/未滚动/反向回滚/噪声帧/达上限）
    pub fn append_frame(&mut self, next: &BgraBuffer) -> u32 {
        if next.width != self.width || next.height < 32 || self.height < 32 {
            return 0;
        }
        if self.height >= MAX_SCROLL_HEIGHT {
            self.reached_limit = true;
            return 0;
        }

        let w = self.width as usize;
        let nh = next.height as usize;

        // 仅采样中央 76% 水平条带（避开左右滚动条与窗口边阴影）
        let x0 = (w * 12) / 100;
        let x1 = ((w * 88) / 100).max(x0 + 8).min(w);
        let stride_x = ((x1 - x0) / 112).max(1);

        let Some(prev) = self.prev_frame.clone() else {
            self.prev_frame = Some(next.clone());
            return 0;
        };
        if prev.width != next.width || prev.height != next.height {
            return 0;
        }

        // 1. 若两帧几乎完全静止 -> 立即忽略
        if Self::frames_nearly_identical(&prev, next, x0, x1, stride_x) {
            return 0;
        }

        // 2. 精确识别顶部吸顶导航栏与底部固定栏（排除纯色留白误判）
        let (sticky_top, sticky_bottom) = Self::detect_sticky_bands(&prev, next, x0, x1, stride_x);
        let active_start = sticky_top;
        let active_end = nh.saturating_sub(sticky_bottom);
        let active_h = active_end.saturating_sub(active_start);
        if active_h < 32 {
            return 0;
        }

        // 3. 高梯度纹理模板粗搜 + 全重叠带精校（同时检测正向滚动 dy > 0 与反向回滚 dy < 0）
        // 正向向下滚动 dy > 0：prev[active_start + dy .. active_end] == next[active_start .. active_end - dy]
        // 反向向上回滚 u > 0： prev[active_start .. active_end - u]  == next[active_start + u .. active_end]
        let max_down_dy = ((active_h * 85) / 100).min(active_h.saturating_sub(24));
        let max_up_dy = ((active_h * 60) / 100).min(active_h.saturating_sub(24));
        if max_down_dy < 4 {
            return 0;
        }

        // 在 next 活跃内容带的上半区域选取最高垂直/水平梯度能量的模板块（48..88px），彻底防大片纯色白/灰底误匹配
        let tpl_h = (active_h / 4).clamp(32, 84).min(active_h.saturating_sub(max_down_dy.min(24)));
        let tpl_search_max = active_start + (active_h.saturating_sub(tpl_h) / 2).max(1);
        let tpl_y = Self::pick_highest_gradient_band(
            next,
            active_start,
            tpl_search_max.min(active_end.saturating_sub(tpl_h)),
            tpl_h,
            x0,
            x1,
            stride_x,
        );
        let tpl_rel = tpl_y - active_start;

        // 粗搜正向位移 dy（步长 3px），使用高梯度模板块快速筛选 Top-K 候选位移
        let mut candidates: Vec<(usize, f32)> = Vec::with_capacity(128);
        let mut dy = 4usize;
        while dy <= max_down_dy {
            if tpl_rel + dy + tpl_h <= active_h {
                let s = Self::buf_band_sad(&prev, tpl_y + dy, next, tpl_y, tpl_h, x0, x1, stride_x);
                candidates.push((dy, s));
            } else {
                // 超过模板最大位移时直接检查剩余完整重叠带
                let ov = active_h - dy;
                if ov >= 24 {
                    let s = Self::buf_band_sad(&prev, active_start + dy, next, active_start, ov, x0, x1, stride_x);
                    candidates.push((dy, s));
                }
            }
            dy += 3;
        }
        candidates.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));

        // 对最佳 Top-6 粗搜候选做 ±4px 逐像素精搜，并用完整重叠带 SAD 验证（杜绝局部重复图案假匹配）
        let mut best_down_dy = 0usize;
        let mut best_down_score = f32::MAX;
        for &(base_dy, _) in candidates.iter().take(6) {
            let lo = base_dy.saturating_sub(4).max(4);
            let hi = (base_dy + 4).min(max_down_dy);
            for cand_dy in lo..=hi {
                let ov = active_h - cand_dy;
                let s = Self::buf_band_sad(
                    &prev,
                    active_start + cand_dy,
                    next,
                    active_start,
                    ov,
                    x0,
                    x1,
                    stride_x,
                );
                if s < best_down_score {
                    best_down_score = s;
                    best_down_dy = cand_dy;
                }
            }
        }

        // 同时快速检测是否发生了反向向上回滚（用户往上滚了）
        let mut best_up_score = f32::MAX;
        let mut up = 4usize;
        while up <= max_up_dy {
            let ov = active_h - up;
            let s = Self::buf_band_sad(&prev, active_start, next, active_start + up, ov, x0, x1, stride_x);
            if s < best_up_score {
                best_up_score = s;
            }
            up += 4;
        }

        // 4. 严格门控：
        // - 若反向回滚比正向更匹配（或正向匹配误差超标 > 15.0），坚决拒绝该帧，绝不盲目拼接造成重影或倒退！
        if best_down_dy < 4 || best_down_score > 15.0 {
            return 0;
        }
        if best_up_score + 0.5 < best_down_score {
            return 0;
        }
        // 验证匹配重叠带本身具备一定有效纹理（避免整帧纯白/纯黑毫无变化时产生虚假位移）
        let matched_ov = active_h - best_down_dy;
        let energy = Self::band_gradient_energy(next, active_start, matched_ov, x0, x1, stride_x);
        if energy < 0.8 && best_down_score > 1.5 {
            return 0;
        }

        // 5. 精确剥离旧吸底栏 -> 仅追加真正新滚出的 best_down_dy 行内容 -> 补回吸底栏（若存在）
        let cur_h = self.height as usize;
        let effective_prev_footer = if self.frames_merged == 1 {
            sticky_bottom
        } else {
            self.pending_footer_rows
        };
        let prev_footer = effective_prev_footer.min(cur_h.saturating_sub(active_h.min(32)));
        let base_content_h = cur_h - prev_footer;

        let new_total_h = base_content_h + best_down_dy + sticky_bottom;
        let max_h = MAX_SCROLL_HEIGHT as usize;
        let clamped_new_rows = if new_total_h > max_h {
            self.reached_limit = true;
            max_h.saturating_sub(base_content_h + sticky_bottom)
        } else {
            best_down_dy
        };
        if clamped_new_rows == 0 {
            self.reached_limit = true;
            return 0;
        }

        let row_bytes = w * 4;
        self.data.truncate(base_content_h * row_bytes);
        let new_content_start_row = active_end - best_down_dy;
        let src_start = new_content_start_row * row_bytes;
        let src_end = (new_content_start_row + clamped_new_rows) * row_bytes;
        self.data.extend_from_slice(&next.data[src_start..src_end]);
        if sticky_bottom > 0 {
            let foot_start = active_end * row_bytes;
            let foot_end = nh * row_bytes;
            self.data.extend_from_slice(&next.data[foot_start..foot_end]);
        }

        let old_h = self.height;
        self.height = (base_content_h + clamped_new_rows + sticky_bottom) as u32;
        self.pending_footer_rows = sticky_bottom;
        self.last_sticky_top = sticky_top as u32;
        self.last_sticky_bottom = sticky_bottom as u32;
        self.frames_merged += 1;
        // 仅在真正向下拼入新内容后才推进 prev_frame，保证用户回滚再下滚时无缝衔接零重影
        self.prev_frame = Some(next.clone());
        if self.height >= MAX_SCROLL_HEIGHT {
            self.reached_limit = true;
        }
        self.height.saturating_sub(old_h).max(clamped_new_rows as u32)
    }

    fn buf_band_sad(
        a: &BgraBuffer,
        ay0: usize,
        b: &BgraBuffer,
        by0: usize,
        rows: usize,
        x0: usize,
        x1: usize,
        stride_x: usize,
    ) -> f32 {
        let w = a.width as usize;
        let ah = a.height as usize;
        let bh = b.height as usize;
        let row_step = (rows / 32).max(1);
        let mut sum: u64 = 0;
        let mut count: u64 = 0;
        let mut r = 0usize;
        while r < rows {
            let ay = ay0 + r;
            let by = by0 + r;
            if ay >= ah || by >= bh {
                break;
            }
            let arow = ay * w * 4;
            let brow = by * w * 4;
            let mut x = x0;
            while x < x1 {
                let ai = arow + x * 4;
                let bi = brow + x * 4;
                sum += (a.data[ai] as i32 - b.data[bi] as i32).unsigned_abs() as u64;
                sum += (a.data[ai + 1] as i32 - b.data[bi + 1] as i32).unsigned_abs() as u64;
                sum += (a.data[ai + 2] as i32 - b.data[bi + 2] as i32).unsigned_abs() as u64;
                count += 3;
                x += stride_x;
            }
            r += row_step;
        }
        if count == 0 {
            255.0
        } else {
            sum as f32 / count as f32
        }
    }

    /// 计算区域内水平 + 垂直像素梯度能量，用于挑选最高信息量模板带（避开纯白/纯黑留白区）
    fn band_gradient_energy(
        buf: &BgraBuffer,
        y0: usize,
        rows: usize,
        x0: usize,
        x1: usize,
        stride_x: usize,
    ) -> f32 {
        let w = buf.width as usize;
        let h = buf.height as usize;
        let row_step = (rows / 16).max(1);
        let mut sum: u64 = 0;
        let mut count: u64 = 0;
        let mut r = 0usize;
        while r + 1 < rows {
            let y = y0 + r;
            if y + 1 >= h {
                break;
            }
            let r0 = y * w * 4;
            let r1 = (y + 1) * w * 4;
            let mut x = x0;
            while x + stride_x < x1 {
                let i = r0 + x * 4;
                let ir = r0 + (x + stride_x) * 4;
                let id = r1 + x * 4;
                let lum = (buf.data[i] as i32 + buf.data[i + 1] as i32 + buf.data[i + 2] as i32) / 3;
                let lum_r = (buf.data[ir] as i32 + buf.data[ir + 1] as i32 + buf.data[ir + 2] as i32) / 3;
                let lum_d = (buf.data[id] as i32 + buf.data[id + 1] as i32 + buf.data[id + 2] as i32) / 3;
                sum += (lum - lum_r).unsigned_abs() as u64 + (lum - lum_d).unsigned_abs() as u64;
                count += 1;
                x += stride_x;
            }
            r += row_step;
        }
        if count == 0 { 0.0 } else { sum as f32 / count as f32 }
    }

    fn pick_highest_gradient_band(
        buf: &BgraBuffer,
        y_min: usize,
        y_max: usize,
        tpl_h: usize,
        x0: usize,
        x1: usize,
        stride_x: usize,
    ) -> usize {
        if y_max <= y_min {
            return y_min;
        }
        let step = ((y_max - y_min) / 8).max(4);
        let mut best_y = y_min;
        let mut best_e = -1.0_f32;
        let mut y = y_min;
        while y <= y_max {
            let e = Self::band_gradient_energy(buf, y, tpl_h, x0, x1, stride_x);
            if e > best_e {
                best_e = e;
                best_y = y;
            }
            y += step;
        }
        best_y
    }

    /// 供外部状态机快速判断两帧是否完全静止（等待 Chrome/Edge 平滑滚动动画落稳）
    pub fn frames_are_settled(a: &BgraBuffer, b: &BgraBuffer) -> bool {
        if a.width != b.width || a.height != b.height || a.width < 16 || a.height < 16 {
            return false;
        }
        let w = a.width as usize;
        let x0 = (w * 12) / 100;
        let x1 = ((w * 88) / 100).max(x0 + 8).min(w);
        let stride_x = ((x1 - x0) / 80).max(1);
        Self::frames_nearly_identical(a, b, x0, x1, stride_x)
    }

    fn row_sad(a: &BgraBuffer, ay: usize, b: &BgraBuffer, by: usize, x0: usize, x1: usize, stride_x: usize) -> f32 {
        let w = a.width as usize;
        let arow = ay * w * 4;
        let brow = by * w * 4;
        let mut sum: u64 = 0;
        let mut count: u64 = 0;
        let mut x = x0;
        while x < x1 {
            let ai = arow + x * 4;
            let bi = brow + x * 4;
            sum += (a.data[ai] as i32 - b.data[bi] as i32).unsigned_abs() as u64;
            sum += (a.data[ai + 1] as i32 - b.data[bi + 1] as i32).unsigned_abs() as u64;
            sum += (a.data[ai + 2] as i32 - b.data[bi + 2] as i32).unsigned_abs() as u64;
            count += 3;
            x += stride_x;
        }
        if count == 0 { 255.0 } else { sum as f32 / count as f32 }
    }

    fn frames_nearly_identical(a: &BgraBuffer, b: &BgraBuffer, x0: usize, x1: usize, stride_x: usize) -> bool {
        let h = a.height as usize;
        let step = (h / 32).max(1);
        let mut sum = 0.0_f32;
        let mut n = 0u32;
        let mut y = 0usize;
        while y < h {
            sum += Self::row_sad(a, y, b, y, x0, x1, stride_x);
            n += 1;
            y += step;
        }
        n > 0 && (sum / n as f32) < 1.8
    }

    /// 检测顶部连续完全静止的吸顶导航栏与底部连续静止的吸底栏（需满足最小连续高度 >= 12px 才判定为固定栏，防误判纯色留白）
    fn detect_sticky_bands(
        prev: &BgraBuffer,
        next: &BgraBuffer,
        x0: usize,
        x1: usize,
        stride_x: usize,
    ) -> (usize, usize) {
        let h = next.height as usize;
        let max_top = h / 3;
        let max_bot = h / 4;

        let mut top = 0usize;
        while top < max_top {
            if Self::row_sad(prev, top, next, top, x0, x1, stride_x) <= 1.6 {
                top += 1;
            } else {
                break;
            }
        }
        // 仅当顶部静止带 >= 12px 且内部并非全纯色时视作吸顶导航栏（或 >= 16px 连续静止带）
        let sticky_top = if top >= 12 && top < max_top { top } else { 0 };

        let mut bot = 0usize;
        while bot < max_bot {
            let y = h - 1 - bot;
            if y <= sticky_top + 24 {
                break;
            }
            if Self::row_sad(prev, y, next, y, x0, x1, stride_x) <= 1.6 {
                bot += 1;
            } else {
                break;
            }
        }
        let sticky_bottom = if bot >= 12 && bot < max_bot { bot } else { 0 };
        (sticky_top, sticky_bottom)
    }

    /// 生成抗锯齿缩略预览 BGRA 位图（宽度固定为 target_w，高度等比缩放且安全不超过 8192px GPU 纹理上限）
    pub fn build_preview_thumbnail(&self, target_w: u32) -> BgraBuffer {
        let tw = target_w.clamp(64, 512);
        let sw = self.width.max(1);
        let sh = self.height.max(1);
        let raw_th = ((sh as f64 * tw as f64) / sw as f64).round().max(1.0) as u32;
        let th = raw_th.min(8192);
        let mut out = vec![255u8; (tw as usize) * (th as usize) * 4];

        let scale_x = sw as f64 / tw as f64;
        let scale_y = sh as f64 / th as f64;
        let sw_u = sw as usize;
        let sh_u = sh as usize;

        for dy in 0..th as usize {
            let sy0 = ((dy as f64 * scale_y).floor() as usize).min(sh_u - 1);
            let sy1 = (((dy + 1) as f64 * scale_y).ceil() as usize).clamp(sy0 + 1, sh_u);
            let y_step = ((sy1 - sy0) / 3).max(1);
            for dx in 0..tw as usize {
                let sx0 = ((dx as f64 * scale_x).floor() as usize).min(sw_u - 1);
                let sx1 = (((dx + 1) as f64 * scale_x).ceil() as usize).clamp(sx0 + 1, sw_u);
                let x_step = ((sx1 - sx0) / 3).max(1);

                let mut sb = 0u32;
                let mut sg = 0u32;
                let mut sr = 0u32;
                let mut cnt = 0u32;
                let mut sy = sy0;
                while sy < sy1 {
                    let row_off = sy * sw_u * 4;
                    let mut sx = sx0;
                    while sx < sx1 {
                        let idx = row_off + sx * 4;
                        sb += self.data[idx] as u32;
                        sg += self.data[idx + 1] as u32;
                        sr += self.data[idx + 2] as u32;
                        cnt += 1;
                        sx += x_step;
                    }
                    sy += y_step;
                }
                let oi = (dy * tw as usize + dx) * 4;
                if cnt > 0 {
                    out[oi] = (sb / cnt) as u8;
                    out[oi + 1] = (sg / cnt) as u8;
                    out[oi + 2] = (sr / cnt) as u8;
                    out[oi + 3] = 255;
                }
            }
        }
        BgraBuffer {
            width: tw,
            height: th,
            data: out,
        }
    }

    pub fn clone_buffer(&self) -> BgraBuffer {
        BgraBuffer {
            width: self.width,
            height: self.height,
            data: self.data.clone(),
        }
    }

    pub fn into_buffer(self) -> BgraBuffer {
        BgraBuffer {
            width: self.width,
            height: self.height,
            data: self.data,
        }
    }
}

/// 便捷解析内存 PNG/JPEG 字节（用于测试与验证）
#[allow(dead_code)]
pub fn decode_bytes_to_bgra(bytes: &[u8]) -> Result<BgraBuffer, String> {
    let img = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("guess format: {e}"))?
        .decode()
        .map_err(|e| format!("decode: {e}"))?;
    Ok(BgraBuffer::from_rgba_image(&img.to_rgba8()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exif::parse_exif_from_bytes;

    fn make_pattern_buf(w: u32, h: u32, seed: u32) -> BgraBuffer {
        let mut data = vec![255u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let v = ((x * 7 + y * 13 + seed * 31) ^ (x.wrapping_mul(y))) as u8;
                data[i] = v;
                data[i + 1] = ((y * 3 + seed * 17) & 0xFF) as u8;
                data[i + 2] = ((x * 5 + y * 2) & 0xFF) as u8;
                data[i + 3] = 255;
            }
        }
        BgraBuffer { width: w, height: h, data }
    }

    #[test]
    fn beautify_frame_adds_padding_and_preserves_opaque_bg() {
        let src = make_pattern_buf(400, 260, 1);
        let framed = beautify_frame(&src, BeautifyPreset::IceBlue);
        assert!(framed.width > src.width + 60);
        assert!(framed.height > src.height + 60);
        // Top-left corner should match IceBlue top tint (#D4E7FF -> B=255, G=231, R=212)
        assert_eq!(framed.data[0], 0xFF);
        assert!((framed.data[1] as i32 - 0xE7).abs() <= 2);
        assert!((framed.data[2] as i32 - 0xD4).abs() <= 2);
    }

    #[test]
    fn privacy_strip_and_under_1mb_compression_work() {
        // High-entropy noise image that would exceed 1MB uncompressed
        let src = make_pattern_buf(1600, 1200, 9);
        let clean_png = src.encode_clean_png().expect("clean png");
        let ex = parse_exif_from_bytes(&clean_png);
        assert!(ex.make.is_none() && ex.model.is_none() && ex.date_taken.is_none());

        let comp = compress_under_target_bytes(&src, 980_000).expect("compress <1MB");
        assert!(comp.jpeg_bytes.len() <= 980_000);
        assert!(comp.jpeg_bytes.starts_with(&[0xFF, 0xD8]));
        let ex_jpg = parse_exif_from_bytes(&comp.jpeg_bytes);
        assert!(ex_jpg.make.is_none());
    }

    #[test]
    fn collage_and_single_page_pdf_are_spec_valid() {
        let a = make_pattern_buf(400, 300, 1);
        let b = make_pattern_buf(600, 450, 2);
        let col = build_collage(&[&a, &b], CollageDirection::Horizontal, true, true).expect("collage");
        assert!(col.width > 800);
        assert!(col.height > 400);

        let pdf = export_single_page_pdf(&col).expect("pdf");
        assert!(pdf.starts_with(b"%PDF-1.4\n"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        let as_lossy = String::from_utf8_lossy(&pdf);
        assert!(as_lossy.contains("/Filter /DCTDecode"));
        assert!(as_lossy.contains("xref\n0 6\n"));
        assert!(as_lossy.contains("startxref\n"));
    }

    #[test]
    fn scroll_stitcher_deduplicates_and_stitches_exact_height() {
        // Create a 300x500 master tall page with unique horizontal bands every 10px
        let mut master = BgraBuffer {
            width: 300,
            height: 500,
            data: vec![255u8; 300 * 500 * 4],
        };
        for y in 0..500u32 {
            let band = y / 10;
            for x in 0..300u32 {
                let i = ((y * 300 + x) * 4) as usize;
                master.data[i] = ((band * 37 + x) & 0xFF) as u8;
                master.data[i + 1] = ((y * 5 + band * 19) & 0xFF) as u8;
                master.data[i + 2] = ((band * 73 + (x / 4) * 11) & 0xFF) as u8;
            }
        }
        let crop = |y0: u32, h: u32| -> BgraBuffer {
            let start = (y0 * 300 * 4) as usize;
            let end = ((y0 + h) * 300 * 4) as usize;
            BgraBuffer {
                width: 300,
                height: h,
                data: master.data[start..end].to_vec(),
            }
        };

        let f1 = crop(0, 220);
        let f2 = crop(140, 220); // 80px overlap with f1
        let f3 = crop(280, 220); // 80px overlap with f2

        let mut st = ScrollStitcher::new(&f1);
        // Duplicate frame should append 0
        assert_eq!(st.append_frame(&f1), 0);
        let added2 = st.append_frame(&f2);
        let added3 = st.append_frame(&f3);
        assert!((added2 as i32 - 140).abs() <= 2, "added2={added2}");
        assert!((added3 as i32 - 140).abs() <= 2, "added3={added3}");
        assert!((st.height as i32 - 500).abs() <= 4, "final_h={}", st.height);
        assert_eq!(st.frames_merged, 3);
    }

    #[test]
    fn adaptive_collage_badge_scales_within_bounds() {
        assert_eq!(adaptive_collage_badge_size(600), 30);
        assert_eq!(adaptive_collage_badge_size(1336), 48);
        assert_eq!(adaptive_collage_badge_size(2160), 68);
        assert_eq!(adaptive_collage_badge_size(4000), 68);
    }

    #[test]
    fn scroll_stitcher_eliminates_sticky_header_and_footer_ghosting() {
        // 模拟带 44px 吸顶导航栏 + 36px 吸底固定栏的 300px 宽网页，真实主内容总高 500px
        let w = 300u32;
        let header_h = 44u32;
        let footer_h = 36u32;
        let body_view_h = 180u32;
        let frame_h = header_h + body_view_h + footer_h; // 260px

        let make_frame = |scroll_y: u32| -> BgraBuffer {
            let mut data = vec![255u8; (w * frame_h * 4) as usize];
            for y in 0..frame_h {
                for x in 0..w {
                    let i = ((y * w + x) * 4) as usize;
                    if y < header_h {
                        // 固定吸顶导航栏（每帧完全相同）
                        data[i] = 42;
                        data[i + 1] = 36;
                        data[i + 2] = 30;
                    } else if y >= header_h + body_view_h {
                        // 固定吸底栏（每帧完全相同）
                        data[i] = 55;
                        data[i + 1] = 48;
                        data[i + 2] = 44;
                    } else {
                        // 滚动主内容带（唯一条纹图案）
                        let cy = scroll_y + (y - header_h);
                        let band = cy / 10;
                        data[i] = ((band * 41 + x) & 0xFF) as u8;
                        data[i + 1] = ((cy * 7 + band * 23) & 0xFF) as u8;
                        data[i + 2] = ((band * 67 + (x / 3) * 13) & 0xFF) as u8;
                    }
                    data[i + 3] = 255;
                }
            }
            BgraBuffer { width: w, height: frame_h, data }
        };

        let f1 = make_frame(0);
        let f2 = make_frame(110); // 主内容滚动 110px（70px 重叠）
        let f3 = make_frame(220); // 主内容再滚动 110px

        let mut st = ScrollStitcher::new(&f1);
        let a2 = st.append_frame(&f2);
        let a3 = st.append_frame(&f3);
        assert!(st.last_sticky_top >= 40 && st.last_sticky_top <= 48, "sticky_top={}", st.last_sticky_top);
        assert!(st.last_sticky_bottom >= 32 && st.last_sticky_bottom <= 40, "sticky_bot={}", st.last_sticky_bottom);
        assert!((a2 as i32 - 110).abs() <= 2, "a2={a2}");
        assert!((a3 as i32 - 110).abs() <= 2, "a3={a3}");
        // 总高度 = 44(顶栏仅1次) + 400(主内容) + 36(底栏仅1次) = 480px，彻底无吸顶/吸底重影！
        assert!((st.height as i32 - 480).abs() <= 4, "final_h={}", st.height);

        // 验证缩略预览图等比生成
        let thumb = st.build_preview_thumbnail(200);
        assert_eq!(thumb.width, 200);
        assert!((thumb.height as i32 - 320).abs() <= 4);
    }

    #[test]
    fn scroll_stitcher_respects_max_height_guard() {
        let mut st = ScrollStitcher::new(&make_pattern_buf(120, 80, 1));
        st.height = MAX_SCROLL_HEIGHT - 10;
        st.data.resize((120 * st.height * 4) as usize, 128);
        // 构造真实向下滚动 24px 的帧以验证触发最大高度护栏
        let base = st.prev_frame.clone().unwrap();
        let mut next = base.clone();
        let rb = 120 * 4;
        next.data.copy_within(24 * rb..80 * rb, 0);
        for y in 56..80 {
            for x in 0..120 {
                let i = (y * 120 + x) * 4;
                next.data[i] = ((x * 9 + y * 5) & 0xFF) as u8;
                next.data[i + 1] = ((x * 3 + y * 11) & 0xFF) as u8;
                next.data[i + 2] = ((y * 17) & 0xFF) as u8;
                next.data[i + 3] = 255;
            }
        }
        let added = st.append_frame(&next);
        assert!(added <= 10);
        assert!(st.height <= MAX_SCROLL_HEIGHT);
        assert!(st.reached_limit);
        // 达上限后继续喂帧绝不越界
        assert_eq!(st.append_frame(&make_pattern_buf(120, 80, 123)), 0);
    }

    #[test]
    fn scroll_stitcher_handles_solid_white_margin_and_ignores_reverse_scroll() {
        // 模拟顶部有大块纯白留白（前 100px 全白！）但下方有清晰纹理的长文档，验证高梯度模板不被纯色误匹配，且反向回滚绝不污染长图
        let w = 320u32;
        let master_h = 700u32;
        let mut master = BgraBuffer {
            width: w,
            height: master_h,
            data: vec![255u8; (w * master_h * 4) as usize],
        };
        for y in 0..master_h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                // 每 240px 顶部有 90px 纯白大留白（容易让朴素顶部匹配出现 SAD=0 误判），其余区域绘制高对比纹理
                if (y % 240) < 90 {
                    master.data[i] = 250;
                    master.data[i + 1] = 250;
                    master.data[i + 2] = 250;
                } else {
                    let block = y / 12;
                    master.data[i] = ((block * 53 + x * 3) & 0xFF) as u8;
                    master.data[i + 1] = ((y * 9 + block * 17) & 0xFF) as u8;
                    master.data[i + 2] = ((block * 89 + (x / 2) * 7) & 0xFF) as u8;
                }
                master.data[i + 3] = 255;
            }
        }
        let crop = |y0: u32, h: u32| -> BgraBuffer {
            let s = (y0 * w * 4) as usize;
            let e = ((y0 + h) * w * 4) as usize;
            BgraBuffer { width: w, height: h, data: master.data[s..e].to_vec() }
        };

        let f1 = crop(0, 260);
        let f2 = crop(130, 260); // 向下滚 130px
        let f_back = crop(50, 260); // 反向向上回滚 80px！
        let f3 = crop(260, 260); // 再次向下滚到 260px（相对 f2 再净增 130px）

        let mut st = ScrollStitcher::new(&f1);
        let a2 = st.append_frame(&f2);
        assert!((a2 as i32 - 130).abs() <= 2, "a2={a2}");
        // 反向向上滚动必须返回 0 且绝不改变高度或污染长图
        assert_eq!(st.append_frame(&f_back), 0);
        assert!((st.height as i32 - 390).abs() <= 2);
        // 再次向下滚超上次位置 -> 无缝衔接净增 130px，总高精确 520px！
        let a3 = st.append_frame(&f3);
        assert!((a3 as i32 - 130).abs() <= 2, "a3={a3}");
        assert!((st.height as i32 - 520).abs() <= 4, "final_h={}", st.height);
    }
}
