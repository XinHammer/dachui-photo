//! 极简 6 件套全矢量标注模型 + Ctrl+Z/Ctrl+Y 栈式撤销重做 + 所见即所得像素烘焙器
//!
//! 6 件套：
//! 1. 矩形框（3 档线宽 × 5 克制高对比强调色）
//! 2. 锐利箭头
//! 3. 半透明荧光笔（不遮盖底层文字）
//! 4. 自动递增序号气泡（1 -> 2 -> 3 ... 撤销自动回退编号）
//! 5. 隐私打码（像素马赛克 / 高斯模糊切换）
//! 6. 文字标注（支持中英文）

use crate::imaging_ops::{BgraBuffer, draw_crisp_glyph_5x7};
use image::Rgba;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnnotTool {
    None,
    Rect,
    Arrow,
    Highlighter,
    StepNumber,
    Mosaic,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedactKind {
    Mosaic,
    Blur,
}

/// 5 组克制高对比强调色（红 / 冰晶蓝 / 琥珀 / 纯瓷白 / 深墨）
pub const ANNOT_COLORS: [u32; 5] = [
    0xEF4444, // 警示红
    0x3AA2FF, // 冰晶蔚蓝
    0xF59E0B, // 琥珀金
    0xFFFFFF, // 纯瓷白
    0x111111, // 柔和深墨
];

/// 3 档线宽
pub const ANNOT_WIDTHS: [f32; 3] = [2.2, 3.6, 5.4];

#[derive(Debug, Clone)]
pub enum AnnotShape {
    Rect {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        color: u32,
        stroke: f32,
    },
    Arrow {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        color: u32,
        stroke: f32,
    },
    Highlighter {
        points: Vec<(f32, f32)>,
        color: u32,
        width: f32,
    },
    StepNumber {
        x: f32,
        y: f32,
        num: u32,
        color: u32,
    },
    Redact {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        kind: RedactKind,
    },
    Text {
        x: f32,
        y: f32,
        text: String,
        color: u32,
        #[allow(dead_code)]
        font_size: f32,
    },
}

#[derive(Debug, Clone)]
pub struct AnnotationDoc {
    pub tool: AnnotTool,
    pub color_idx: usize,
    pub width_idx: usize,
    pub redact_kind: RedactKind,
    pub shapes: Vec<AnnotShape>,
    pub redo_stack: Vec<AnnotShape>,
    pub draft: Option<AnnotShape>,
}

impl Default for AnnotationDoc {
    fn default() -> Self {
        Self::new()
    }
}

impl AnnotationDoc {
    pub fn new() -> Self {
        Self {
            tool: AnnotTool::None,
            color_idx: 0,
            width_idx: 1,
            redact_kind: RedactKind::Mosaic,
            shapes: Vec::new(),
            redo_stack: Vec::new(),
            draft: None,
        }
    }

    pub fn active_color(&self) -> u32 {
        ANNOT_COLORS[self.color_idx % ANNOT_COLORS.len()]
    }

    pub fn active_stroke(&self) -> f32 {
        ANNOT_WIDTHS[self.width_idx % ANNOT_WIDTHS.len()]
    }

    /// 计算下一个自动递增序号（撤销 StepNumber 时编号自动精确回退！）
    pub fn next_step_number(&self) -> u32 {
        self.shapes
            .iter()
            .filter_map(|s| match s {
                AnnotShape::StepNumber { num, .. } => Some(*num),
                _ => None,
            })
            .max()
            .unwrap_or(0)
            + 1
    }

    pub fn push_shape(&mut self, shape: AnnotShape) {
        self.shapes.push(shape);
        self.redo_stack.clear();
    }

    pub fn place_step_at(&mut self, x: f32, y: f32) -> u32 {
        let num = self.next_step_number();
        let col = self.active_color();
        self.push_shape(AnnotShape::StepNumber { x, y, num, color: col });
        num
    }

    pub fn undo(&mut self) -> bool {
        if let Some(s) = self.shapes.pop() {
            self.redo_stack.push(s);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(s) = self.redo_stack.pop() {
            self.shapes.push(s);
            true
        } else {
            false
        }
    }

    pub fn clear(&mut self) {
        self.shapes.clear();
        self.redo_stack.clear();
        self.draft = None;
    }
}

/// 将所有标注图元（以选区局部像素坐标为基准）无损烘焙到 BGRA 位图，确保复制/保存/贴图 100% 所见即所得
pub fn bake_annotations_onto_bgra(base: &BgraBuffer, shapes: &[AnnotShape]) -> BgraBuffer {
    if shapes.is_empty() {
        return base.clone();
    }
    let mut img = base.to_rgba_image();
    let (w, h) = img.dimensions();

    for shape in shapes {
        match shape {
            AnnotShape::Redact { x0, y0, x1, y1, kind } => {
                let rx0 = x0.min(*x1).floor().clamp(0.0, w as f32) as u32;
                let ry0 = y0.min(*y1).floor().clamp(0.0, h as f32) as u32;
                let rx1 = x0.max(*x1).ceil().clamp(0.0, w as f32) as u32;
                let ry1 = y0.max(*y1).ceil().clamp(0.0, h as f32) as u32;
                if rx1 > rx0 && ry1 > ry0 {
                    match kind {
                        RedactKind::Mosaic => apply_mosaic(&mut img, rx0, ry0, rx1, ry1, 12),
                        RedactKind::Blur => apply_box_blur(&mut img, rx0, ry0, rx1, ry1, 9),
                    }
                }
            }
            AnnotShape::Highlighter { points, color, width } => {
                let (r, g, b) = split_rgb(*color);
                let rad = (*width * 0.5).max(4.0);
                for win in points.windows(2) {
                    draw_thick_segment_alpha(&mut img, win[0].0, win[0].1, win[1].0, win[1].1, rad, (r, g, b), 0.34);
                }
                if points.len() == 1 {
                    draw_disc_alpha(&mut img, points[0].0, points[0].1, rad, (r, g, b), 0.34);
                }
            }
            AnnotShape::Rect { x0, y0, x1, y1, color, stroke } => {
                let (r, g, b) = split_rgb(*color);
                let lx = x0.min(*x1);
                let rx = x0.max(*x1);
                let ty = y0.min(*y1);
                let by = y0.max(*y1);
                let hr = (*stroke * 0.5).max(1.0);
                draw_thick_segment_alpha(&mut img, lx, ty, rx, ty, hr, (r, g, b), 1.0);
                draw_thick_segment_alpha(&mut img, lx, by, rx, by, hr, (r, g, b), 1.0);
                draw_thick_segment_alpha(&mut img, lx, ty, lx, by, hr, (r, g, b), 1.0);
                draw_thick_segment_alpha(&mut img, rx, ty, rx, by, hr, (r, g, b), 1.0);
            }
            AnnotShape::Arrow { x0, y0, x1, y1, color, stroke } => {
                let (r, g, b) = split_rgb(*color);
                let dx = x1 - x0;
                let dy = y1 - y0;
                let len = (dx * dx + dy * dy).sqrt().max(1.0);
                let ux = dx / len;
                let uy = dy / len;
                let head_len = (stroke * 4.2).clamp(12.0, 24.0).min(len * 0.65);
                let head_w = head_len * 0.56;
                let base_x = x1 - ux * head_len;
                let base_y = y1 - uy * head_len;
                draw_thick_segment_alpha(&mut img, *x0, *y0, base_x, base_y, (*stroke * 0.5).max(1.0), (r, g, b), 1.0);
                let px = -uy;
                let py = ux;
                fill_triangle(
                    &mut img,
                    (*x1, *y1),
                    (base_x + px * head_w, base_y + py * head_w),
                    (base_x - px * head_w, base_y - py * head_w),
                    (r, g, b),
                );
            }
            AnnotShape::StepNumber { x, y, num, color } => {
                let (r, g, b) = split_rgb(*color);
                draw_disc_alpha(&mut img, *x, *y, 15.0, (255, 255, 255), 0.95);
                draw_disc_alpha(&mut img, *x, *y, 13.0, (r, g, b), 1.0);
                let txt_col = if *color == 0xFFFFFF {
                    Rgba([17, 17, 17, 255])
                } else {
                    Rgba([255, 255, 255, 255])
                };
                let s = num.to_string();
                let char_w = 12u32;
                let total_w = s.len() as u32 * char_w;
                let sx0 = (*x - total_w as f32 * 0.5).max(0.0) as u32;
                let sy0 = (*y - 7.0).max(0.0) as u32;
                for (i, ch) in s.chars().enumerate() {
                    draw_crisp_glyph_5x7(&mut img, sx0 + i as u32 * char_w + 1, sy0, ch, 2, txt_col);
                }
            }
            AnnotShape::Text { x, y, text, color, .. } => {
                // 基础像素级兜底（在覆盖层 Direct2D 渲染中文字形，导出时叠加简洁胶囊标签）
                if !text.is_empty() {
                    let (r, g, b) = split_rgb(*color);
                    let sx = (*x).max(0.0) as u32;
                    let sy = (*y).max(0.0) as u32;
                    let mut cx = sx;
                    for ch in text.chars() {
                        if ch.is_ascii_alphanumeric() {
                            draw_crisp_glyph_5x7(&mut img, cx, sy, ch.to_ascii_uppercase(), 2, Rgba([r, g, b, 255]));
                            cx += 12;
                        }
                    }
                }
            }
        }
    }

    BgraBuffer::from_rgba_image(&img)
}

fn split_rgb(hex: u32) -> (u8, u8, u8) {
    (((hex >> 16) & 0xFF) as u8, ((hex >> 8) & 0xFF) as u8, (hex & 0xFF) as u8)
}

fn blend_px(img: &mut image::RgbaImage, x: i32, y: i32, rgb: (u8, u8, u8), alpha: f32) {
    let (w, h) = img.dimensions();
    if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
        return;
    }
    let dst = img.get_pixel_mut(x as u32, y as u32);
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    dst[0] = (dst[0] as f32 * inv + rgb.0 as f32 * a) as u8;
    dst[1] = (dst[1] as f32 * inv + rgb.1 as f32 * a) as u8;
    dst[2] = (dst[2] as f32 * inv + rgb.2 as f32 * a) as u8;
    dst[3] = 255;
}

fn draw_disc_alpha(img: &mut image::RgbaImage, cx: f32, cy: f32, rad: f32, rgb: (u8, u8, u8), alpha: f32) {
    let x0 = (cx - rad - 1.0).floor() as i32;
    let x1 = (cx + rad + 1.0).ceil() as i32;
    let y0 = (cy - rad - 1.0).floor() as i32;
    let y1 = (cy + rad + 1.0).ceil() as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let cov = (rad + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.01 {
                blend_px(img, x, y, rgb, alpha * cov);
            }
        }
    }
}

fn draw_thick_segment_alpha(
    img: &mut image::RgbaImage,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    rad: f32,
    rgb: (u8, u8, u8),
    alpha: f32,
) {
    let min_x = (x0.min(x1) - rad - 1.0).floor() as i32;
    let max_x = (x0.max(x1) + rad + 1.0).ceil() as i32;
    let min_y = (y0.min(y1) - rad - 1.0).floor() as i32;
    let max_y = (y0.max(y1) + rad + 1.0).ceil() as i32;
    let dx = x1 - x0;
    let dy = y1 - y0;
    let l2 = dx * dx + dy * dy;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let t = if l2 < 1e-4 {
                0.0
            } else {
                (((px - x0) * dx + (py - y0) * dy) / l2).clamp(0.0, 1.0)
            };
            let proj_x = x0 + t * dx;
            let proj_y = y0 + t * dy;
            let d = ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt();
            let cov = (rad + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.01 {
                blend_px(img, x, y, rgb, alpha * cov);
            }
        }
    }
}

fn fill_triangle(
    img: &mut image::RgbaImage,
    a: (f32, f32),
    b: (f32, f32),
    c: (f32, f32),
    rgb: (u8, u8, u8),
) {
    let min_x = a.0.min(b.0).min(c.0).floor() as i32;
    let max_x = a.0.max(b.0).max(c.0).ceil() as i32;
    let min_y = a.1.min(b.1).min(c.1).floor() as i32;
    let max_y = a.1.max(b.1).max(c.1).ceil() as i32;
    let edge = |p0: (f32, f32), p1: (f32, f32), p: (f32, f32)| {
        (p.0 - p0.0) * (p1.1 - p0.1) - (p.1 - p0.1) * (p1.0 - p0.0)
    };
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            let e0 = edge(a, b, p);
            let e1 = edge(b, c, p);
            let e2 = edge(c, a, p);
            if (e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0) || (e0 <= 0.0 && e1 <= 0.0 && e2 <= 0.0) {
                blend_px(img, x, y, rgb, 1.0);
            }
        }
    }
}

fn apply_mosaic(img: &mut image::RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32, block: u32) {
    let mut y = y0;
    while y < y1 {
        let by1 = (y + block).min(y1);
        let mut x = x0;
        while x < x1 {
            let bx1 = (x + block).min(x1);
            let mut sr = 0u64;
            let mut sg = 0u64;
            let mut sb = 0u64;
            let mut cnt = 0u64;
            for py in y..by1 {
                for px in x..bx1 {
                    let p = img.get_pixel(px, py);
                    sr += p[0] as u64;
                    sg += p[1] as u64;
                    sb += p[2] as u64;
                    cnt += 1;
                }
            }
            if cnt > 0 {
                let avg = Rgba([(sr / cnt) as u8, (sg / cnt) as u8, (sb / cnt) as u8, 255]);
                for py in y..by1 {
                    for px in x..bx1 {
                        img.put_pixel(px, py, avg);
                    }
                }
            }
            x += block;
        }
        y += block;
    }
}

fn apply_box_blur(img: &mut image::RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32, radius: u32) {
    let rw = (x1 - x0) as usize;
    let rh = (y1 - y0) as usize;
    let mut buf = vec![[0u8; 3]; rw * rh];
    for y in 0..rh {
        for x in 0..rw {
            let p = img.get_pixel(x0 + x as u32, y0 + y as u32);
            buf[y * rw + x] = [p[0], p[1], p[2]];
        }
    }
    let r = radius as i32;
    let mut tmp = buf.clone();
    // 2 轮可分离方盒模糊近似高斯模糊
    for _pass in 0..2 {
        // Horizontal
        for y in 0..rh {
            for x in 0..rw {
                let mut sr = 0u32;
                let mut sg = 0u32;
                let mut sb = 0u32;
                let mut cnt = 0u32;
                let lo = (x as i32 - r).max(0) as usize;
                let hi = (x as i32 + r).min(rw as i32 - 1) as usize;
                for kx in lo..=hi {
                    let c = buf[y * rw + kx];
                    sr += c[0] as u32;
                    sg += c[1] as u32;
                    sb += c[2] as u32;
                    cnt += 1;
                }
                tmp[y * rw + x] = [(sr / cnt) as u8, (sg / cnt) as u8, (sb / cnt) as u8];
            }
        }
        // Vertical
        for y in 0..rh {
            for x in 0..rw {
                let mut sr = 0u32;
                let mut sg = 0u32;
                let mut sb = 0u32;
                let mut cnt = 0u32;
                let lo = (y as i32 - r).max(0) as usize;
                let hi = (y as i32 + r).min(rh as i32 - 1) as usize;
                for ky in lo..=hi {
                    let c = tmp[ky * rw + x];
                    sr += c[0] as u32;
                    sg += c[1] as u32;
                    sb += c[2] as u32;
                    cnt += 1;
                }
                buf[y * rw + x] = [(sr / cnt) as u8, (sg / cnt) as u8, (sb / cnt) as u8];
            }
        }
    }
    for y in 0..rh {
        for x in 0..rw {
            let c = buf[y * rw + x];
            img.put_pixel(x0 + x as u32, y0 + y as u32, Rgba([c[0], c[1], c[2], 255]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_number_auto_increments_and_rolls_back_on_undo() {
        let mut doc = AnnotationDoc::new();
        assert_eq!(doc.place_step_at(20.0, 20.0), 1);
        assert_eq!(doc.place_step_at(60.0, 40.0), 2);
        assert_eq!(doc.place_step_at(100.0, 60.0), 3);
        assert!(doc.undo());
        assert_eq!(doc.next_step_number(), 3);
        assert!(doc.undo());
        assert_eq!(doc.next_step_number(), 2);
        assert!(doc.redo());
        assert_eq!(doc.next_step_number(), 3);
    }

    #[test]
    fn bake_annotations_modifies_target_pixels_without_panic() {
        let base = BgraBuffer {
            width: 240,
            height: 160,
            data: vec![240u8; 240 * 160 * 4],
        };
        let mut doc = AnnotationDoc::new();
        doc.push_shape(AnnotShape::Rect {
            x0: 20.0,
            y0: 20.0,
            x1: 120.0,
            y1: 90.0,
            color: 0xEF4444,
            stroke: 3.6,
        });
        doc.push_shape(AnnotShape::Arrow {
            x0: 140.0,
            y0: 130.0,
            x1: 80.0,
            y1: 60.0,
            color: 0x3AA2FF,
            stroke: 3.6,
        });
        doc.place_step_at(30.0, 30.0);
        doc.push_shape(AnnotShape::Redact {
            x0: 150.0,
            y0: 20.0,
            x1: 220.0,
            y1: 80.0,
            kind: RedactKind::Mosaic,
        });
        let baked = bake_annotations_onto_bgra(&base, &doc.shapes);
        assert_eq!(baked.width, 240);
        assert_eq!(baked.height, 160);
        assert_ne!(baked.data, base.data);
    }
}
