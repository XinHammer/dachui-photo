//! 零延迟异步看图引擎：
//! - 增量异步目录扫描（万级目录不阻塞首图秒开）
//! - 后台多线程预解码（当前图最高优先级 + 前后邻图预解码）
//! - 字节预算 LRU 内存缓存（默认 256 MB / 最多 16 张解码位图）
//! - 坏图/损坏文件体面兜底，绝不崩溃

use crate::exif::{ImageMeta, parse_exif_from_bytes};
use image::{ColorType, DynamicImage, GenericImageView, ImageFormat};
use parking_lot::{Condvar, Mutex};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::Instant;

/// 支持的本地常见图像扩展名
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff", "ico",
];

pub fn is_supported_image_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let lower = ext.to_ascii_lowercase();
    SUPPORTED_EXTENSIONS.contains(&lower.as_str())
}

/// 自然排序比较器（img2.jpg < img10.jpg）
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let mut ai = a.bytes().peekable();
    let mut bi = b.bytes().peekable();
    loop {
        match (ai.peek(), bi.peek()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(&ac), Some(&bc)) if ac.is_ascii_digit() && bc.is_ascii_digit() => {
                let mut an = 0u128;
                let mut alen = 0usize;
                while let Some(&d) = ai.peek() {
                    if d.is_ascii_digit() {
                        an = an.saturating_mul(10).saturating_add((d - b'0') as u128);
                        alen += 1;
                        ai.next();
                    } else {
                        break;
                    }
                }
                let mut bn = 0u128;
                let mut blen = 0usize;
                while let Some(&d) = bi.peek() {
                    if d.is_ascii_digit() {
                        bn = bn.saturating_mul(10).saturating_add((d - b'0') as u128);
                        blen += 1;
                        bi.next();
                    } else {
                        break;
                    }
                }
                if an != bn {
                    return an.cmp(&bn);
                }
                if alen != blen {
                    return alen.cmp(&blen);
                }
            }
            (Some(&ac), Some(&bc)) => {
                let al = ac.to_ascii_lowercase();
                let bl = bc.to_ascii_lowercase();
                if al != bl {
                    return al.cmp(&bl);
                }
                ai.next();
                bi.next();
            }
        }
    }
}

/// 解码后的图像像素数据（预乘 BGRA32 供 Direct2D 零拷贝上传）
#[derive(Clone)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    /// BGRA8 预乘 Alpha（Direct2D 原生格式 DXGI_FORMAT_B8G8R8A8_UNORM + PREMULTIPLIED）
    pub bgra_premul: Arc<Vec<u8>>,
    /// BGRA8 直通像素（用于剪贴板与吸色准确读值；无透明通道图与 bgra_premul 共享同一 Arc 零额外内存）
    pub bgra_straight: Arc<Vec<u8>>,
    pub meta: ImageMeta,
    #[allow(dead_code)]
    pub decode_ms: u32,
}

impl DecodedImage {
    pub fn byte_size(&self) -> usize {
        let a = self.bgra_premul.len();
        let b = if Arc::ptr_eq(&self.bgra_premul, &self.bgra_straight) {
            0
        } else {
            self.bgra_straight.len()
        };
        a + b
    }

    /// 获取旋转后（0 / 1 / 2 / 3 个顺时针 90°）的逻辑宽高
    pub fn rotated_dimensions(&self, rot_quarters: u8) -> (u32, u32) {
        if rot_quarters % 2 == 1 {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }

    /// 读取旋转后逻辑坐标 (rx, ry) 处的原始 RGB 像素（用于吸色）
    pub fn sample_rgb_rotated(&self, rx: i32, ry: i32, rot_quarters: u8) -> Option<(u8, u8, u8)> {
        let (rw, rh) = self.rotated_dimensions(rot_quarters);
        if rx < 0 || ry < 0 || rx >= rw as i32 || ry >= rh as i32 {
            return None;
        }
        let (sx, sy) = match rot_quarters % 4 {
            0 => (rx as u32, ry as u32),
            1 => (ry as u32, self.height - 1 - rx as u32),
            2 => (self.width - 1 - rx as u32, self.height - 1 - ry as u32),
            _ => (self.width - 1 - ry as u32, rx as u32),
        };
        let idx = ((sy * self.width + sx) * 4) as usize;
        if idx + 3 >= self.bgra_straight.len() {
            return None;
        }
        let b = self.bgra_straight[idx];
        let g = self.bgra_straight[idx + 1];
        let r = self.bgra_straight[idx + 2];
        Some((r, g, b))
    }

    /// 导出应用旋转后的直通 BGRA32 缓冲（供 Ctrl+C 写入 Windows 剪贴板）
    pub fn export_rotated_bgra(&self, rot_quarters: u8) -> (u32, u32, Vec<u8>) {
        let rot = rot_quarters % 4;
        if rot == 0 {
            return (self.width, self.height, (*self.bgra_straight).clone());
        }
        let (rw, rh) = self.rotated_dimensions(rot);
        let mut out = vec![0u8; (rw as usize) * (rh as usize) * 4];
        let src = &self.bgra_straight;
        let sw = self.width as usize;
        let sh = self.height as usize;
        for y in 0..sh {
            for x in 0..sw {
                let (dx, dy) = match rot {
                    1 => (sh - 1 - y, x),
                    2 => (sw - 1 - x, sh - 1 - y),
                    _ => (y, sw - 1 - x),
                };
                let si = (y * sw + x) * 4;
                let di = (dy * (rw as usize) + dx) * 4;
                out[di..di + 4].copy_from_slice(&src[si..si + 4]);
            }
        }
        (rw, rh, out)
    }
}

#[derive(Clone)]
pub enum CacheEntry {
    Ready(Arc<DecodedImage>),
    Failed { meta: ImageMeta, reason: String },
}

impl CacheEntry {
    fn byte_size(&self) -> usize {
        match self {
            CacheEntry::Ready(img) => img.byte_size(),
            CacheEntry::Failed { .. } => 1024,
        }
    }
}

/// 字节预算 + 条数双限 LRU 缓存
pub struct ImageLruCache {
    max_bytes: usize,
    max_items: usize,
    total_bytes: usize,
    map: HashMap<PathBuf, CacheEntry>,
    order: VecDeque<PathBuf>,
}

impl ImageLruCache {
    pub fn new(max_bytes: usize, max_items: usize) -> Self {
        Self {
            max_bytes,
            max_items,
            total_bytes: 0,
            map: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub fn get(&mut self, path: &Path) -> Option<CacheEntry> {
        let entry = self.map.get(path)?.clone();
        self.touch(path);
        Some(entry)
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.map.contains_key(path)
    }

    pub fn insert(&mut self, path: PathBuf, entry: CacheEntry) {
        let new_sz = entry.byte_size();
        if let Some(old) = self.map.insert(path.clone(), entry) {
            self.total_bytes = self.total_bytes.saturating_sub(old.byte_size());
            self.order.retain(|p| p != &path);
        }
        self.total_bytes = self.total_bytes.saturating_add(new_sz);
        self.order.push_back(path);

        while (self.total_bytes > self.max_bytes && self.order.len() > 2)
            || self.order.len() > self.max_items
        {
            if let Some(evict) = self.order.pop_front() {
                if let Some(old) = self.map.remove(&evict) {
                    self.total_bytes = self.total_bytes.saturating_sub(old.byte_size());
                }
            } else {
                break;
            }
        }
    }

    #[allow(dead_code)]
    pub fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
        self.total_bytes = 0;
    }

    #[allow(dead_code)]
    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.map.len()
    }

    fn touch(&mut self, path: &Path) {
        if let Some(pos) = self.order.iter().position(|p| p == path) {
            if let Some(item) = self.order.remove(pos) {
                self.order.push_back(item);
            }
        }
    }
}

/// 同步解码单张图像（纯 Rust + EXIF 自动旋转 + 内存安全检查）
pub fn decode_image_file(path: &Path) -> CacheEntry {
    let t0 = Instant::now();
    let mut meta = ImageMeta::from_path_basic(path);

    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(_) => {
            return CacheEntry::Failed {
                meta,
                reason: "无法读取此图片文件".to_string(),
            };
        }
    };

    if bytes.is_empty() {
        return CacheEntry::Failed {
            meta,
            reason: "文件内容为空，无法显示".to_string(),
        };
    }

    let exif = parse_exif_from_bytes(&bytes);
    let orientation = exif.orientation;
    meta.exif = exif;

    if let Ok(fmt) = image::guess_format(&bytes) {
        meta.format_label = format_name(fmt).to_string();
    }

    let decoded = match image::load_from_memory(&bytes) {
        Ok(img) => img,
        Err(_) => {
            // 尝试按扩展名兜底一次
            match image::open(path) {
                Ok(img) => img,
                Err(_) => {
                    return CacheEntry::Failed {
                        meta,
                        reason: "无法读取此图片，文件可能已损坏或格式不受支持".to_string(),
                    };
                }
            }
        }
    };

    meta.color_depth = color_type_label(decoded.color()).to_string();
    let oriented = apply_exif_orientation(decoded, orientation);
    let (w, h) = oriented.dimensions();
    if w == 0 || h == 0 {
        return CacheEntry::Failed {
            meta,
            reason: "图片尺寸无效".to_string(),
        };
    }

    // 超大图安全上限（防止恶意畸形头导致 OOM）：超过 8192 边长按高质量等比缩放显示
    let final_img = if w > 8192 || h > 8192 {
        oriented.resize(8192, 8192, image::imageops::FilterType::Triangle)
    } else {
        oriented
    };
    let (fw, fh) = final_img.dimensions();
    meta.width = w;
    meta.height = h;

    let rgba = final_img.to_rgba8();
    let raw = rgba.as_raw();
    let px_count = (fw as usize) * (fh as usize);
    let mut straight = vec![0u8; px_count * 4];
    let mut has_alpha = false;

    for i in 0..px_count {
        let si = i * 4;
        let r = raw[si];
        let g = raw[si + 1];
        let b = raw[si + 2];
        let a = raw[si + 3];
        if a != 255 {
            has_alpha = true;
        }
        straight[si] = b;
        straight[si + 1] = g;
        straight[si + 2] = r;
        straight[si + 3] = a;
    }

    let bgra_straight = Arc::new(straight);
    let bgra_premul = if !has_alpha {
        Arc::clone(&bgra_straight)
    } else {
        let mut premul = vec![0u8; px_count * 4];
        for i in 0..px_count {
            let si = i * 4;
            let a = bgra_straight[si + 3] as u32;
            premul[si] = ((bgra_straight[si] as u32 * a + 127) / 255) as u8;
            premul[si + 1] = ((bgra_straight[si + 1] as u32 * a + 127) / 255) as u8;
            premul[si + 2] = ((bgra_straight[si + 2] as u32 * a + 127) / 255) as u8;
            premul[si + 3] = a as u8;
        }
        Arc::new(premul)
    };

    CacheEntry::Ready(Arc::new(DecodedImage {
        width: fw,
        height: fh,
        bgra_premul,
        bgra_straight,
        meta,
        decode_ms: t0.elapsed().as_millis() as u32,
    }))
}

fn apply_exif_orientation(img: DynamicImage, orientation: u16) -> DynamicImage {
    match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

fn format_name(fmt: ImageFormat) -> &'static str {
    match fmt {
        ImageFormat::Png => "PNG",
        ImageFormat::Jpeg => "JPEG",
        ImageFormat::WebP => "WEBP",
        ImageFormat::Bmp => "BMP",
        ImageFormat::Gif => "GIF",
        ImageFormat::Tiff => "TIFF",
        ImageFormat::Ico => "ICO",
        _ => "IMAGE",
    }
}

fn color_type_label(ct: ColorType) -> &'static str {
    match ct {
        ColorType::L8 => "8-bit 灰度",
        ColorType::La8 => "8-bit 灰度+Alpha",
        ColorType::Rgb8 => "24-bit RGB",
        ColorType::Rgba8 => "32-bit RGBA",
        ColorType::L16 => "16-bit 灰度",
        ColorType::La16 => "16-bit 灰度+Alpha",
        ColorType::Rgb16 => "48-bit RGB",
        ColorType::Rgba16 => "64-bit RGBA",
        ColorType::Rgb32F => "96-bit HDR RGB",
        ColorType::Rgba32F => "128-bit HDR RGBA",
        _ => "RGB",
    }
}

// MARK: - 异步优先预解码工作池

#[derive(Clone)]
struct DecodeJob {
    priority: u8, // 0 = 最高（当前主图/擂台双图），1 = 紧邻 +/-1，2 = +/-2
    generation: u64,
    path: PathBuf,
}

struct PoolShared {
    queue: Vec<DecodeJob>,
    in_flight: HashSet<PathBuf>,
    shutdown: bool,
}

pub struct ImageEngine {
    cache: Arc<Mutex<ImageLruCache>>,
    shared: Arc<(Mutex<PoolShared>, Condvar)>,
    generation: Arc<AtomicU64>,
    notify_cb: Arc<Mutex<Option<Box<dyn Fn() + Send + Sync>>>>,
    scan_cancel: Arc<Mutex<Arc<AtomicBool>>>,
}

impl ImageEngine {
    pub fn new(max_cache_bytes: usize, max_cache_items: usize) -> Self {
        let cache = Arc::new(Mutex::new(ImageLruCache::new(
            max_cache_bytes,
            max_cache_items,
        )));
        let shared = Arc::new((
            Mutex::new(PoolShared {
                queue: Vec::new(),
                in_flight: HashSet::new(),
                shutdown: false,
            }),
            Condvar::new(),
        ));
        let generation = Arc::new(AtomicU64::new(1));
        let notify_cb: Arc<Mutex<Option<Box<dyn Fn() + Send + Sync>>>> = Arc::new(Mutex::new(None));

        // 启动 2 个后台解码工作线程，兼顾多核预解码速度与 CPU 低占用
        for idx in 0..2 {
            let cache_c = Arc::clone(&cache);
            let shared_c = Arc::clone(&shared);
            let gen_c = Arc::clone(&generation);
            let cb_c = Arc::clone(&notify_cb);
            let _ = thread::Builder::new()
                .name(format!("dachui-decode-{idx}"))
                .spawn(move || {
                    loop {
                        let job = {
                            let (lock, cv) = &*shared_c;
                            let mut st = lock.lock();
                            while st.queue.is_empty() && !st.shutdown {
                                cv.wait(&mut st);
                            }
                            if st.shutdown {
                                break;
                            }
                            // 挑选最高优先级 + 最新代际任务
                            let mut best_idx = 0usize;
                            for (i, j) in st.queue.iter().enumerate() {
                                let b = &st.queue[best_idx];
                                if j.priority < b.priority
                                    || (j.priority == b.priority && j.generation > b.generation)
                                {
                                    best_idx = i;
                                }
                            }
                            let j = st.queue.swap_remove(best_idx);
                            st.in_flight.insert(j.path.clone());
                            j
                        };

                        // 跳过已过期低优先级任务（快速连按方向键时防无用解码积压）
                        let cur_gen = gen_c.load(Ordering::Relaxed);
                        if job.priority > 0 && job.generation + 2 < cur_gen {
                            let (lock, _) = &*shared_c;
                            lock.lock().in_flight.remove(&job.path);
                            continue;
                        }

                        let already_cached = cache_c.lock().contains(&job.path);
                        if !already_cached {
                            let entry = decode_image_file(&job.path);
                            cache_c.lock().insert(job.path.clone(), entry);
                        }

                        {
                            let (lock, _) = &*shared_c;
                            lock.lock().in_flight.remove(&job.path);
                        }

                        if let Some(cb) = cb_c.lock().as_ref() {
                            cb();
                        }
                    }
                });
        }

        Self {
            cache,
            shared,
            generation,
            notify_cb,
            scan_cancel: Arc::new(Mutex::new(Arc::new(AtomicBool::new(false)))),
        }
    }

    pub fn set_notify_callback<F: Fn() + Send + Sync + 'static>(&self, f: F) {
        *self.notify_cb.lock() = Some(Box::new(f));
    }

    pub fn get_cached(&self, path: &Path) -> Option<CacheEntry> {
        self.cache.lock().get(path)
    }

    /// 隐藏到后台托盘时释放高清位图缓存，将常驻内存稳压在 ~15 MB
    pub fn clear_cache(&self) {
        self.cache.lock().clear();
    }

    /// 直接把内存中的 BGRA 图像注入缓存（用于 Ctrl+V 剪贴板粘贴、截图回传、拼图与套壳预览，零落盘）
    pub fn insert_memory_image(
        &self,
        virtual_path: PathBuf,
        width: u32,
        height: u32,
        straight_bgra: Vec<u8>,
        label: &str,
    ) -> Arc<DecodedImage> {
        let mut premul = straight_bgra.clone();
        let mut has_alpha = false;
        for px in premul.chunks_exact_mut(4) {
            let a = px[3] as u32;
            if a < 255 {
                has_alpha = true;
                px[0] = ((px[0] as u32 * a + 127) / 255) as u8;
                px[1] = ((px[1] as u32 * a + 127) / 255) as u8;
                px[2] = ((px[2] as u32 * a + 127) / 255) as u8;
            }
        }
        let straight_arc = Arc::new(straight_bgra);
        let premul_arc = if has_alpha {
            Arc::new(premul)
        } else {
            Arc::clone(&straight_arc)
        };
        let meta = ImageMeta {
            file_name: label.to_string(),
            full_path: virtual_path.to_string_lossy().into_owned(),
            file_size_bytes: (width as u64) * (height as u64) * 4,
            modified_display: "内存图像".to_string(),
            format_label: "PNG / 内存".to_string(),
            width,
            height,
            color_depth: "32-bit BGRA".to_string(),
            exif: Default::default(),
        };
        let decoded = Arc::new(DecodedImage {
            width,
            height,
            bgra_premul: premul_arc,
            bgra_straight: straight_arc,
            meta,
            decode_ms: 0,
        });
        self.cache
            .lock()
            .insert(virtual_path, CacheEntry::Ready(Arc::clone(&decoded)));
        decoded
    }

    /// 预热指定优先级路径列表（自动去重并推进代际号）
    pub fn schedule_prefetch(&self, prioritized: &[(PathBuf, u8)]) {
        let gen_id = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let cache = self.cache.lock();
        let (lock, cv) = &*self.shared;
        let mut st = lock.lock();
        // 清理旧代际低优先级排队项，保证切图 0 积压
        st.queue.retain(|j| j.priority == 0 && j.generation + 1 >= gen_id);
        for (path, prio) in prioritized {
            if cache.contains(path) || st.in_flight.contains(path) {
                continue;
            }
            if let Some(existing) = st.queue.iter_mut().find(|j| &j.path == path) {
                existing.priority = existing.priority.min(*prio);
                existing.generation = gen_id;
            } else {
                st.queue.push(DecodeJob {
                    priority: *prio,
                    generation: gen_id,
                    path: path.clone(),
                });
            }
        }
        cv.notify_all();
    }

    /// 异步增量目录扫描：不阻塞首图秒开，支持万级目录流畅加载
    pub fn start_directory_scan<F>(&self, dir: PathBuf, on_done: F)
    where
        F: FnOnce(Vec<PathBuf>, u32) + Send + 'static,
    {
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut guard = self.scan_cancel.lock();
            guard.store(true, Ordering::Relaxed);
            *guard = Arc::clone(&cancel);
        }

        let _ = thread::Builder::new()
            .name("dachui-dir-scan".to_string())
            .spawn(move || {
                let t0 = Instant::now();
                let mut entries: Vec<(String, PathBuf)> = Vec::with_capacity(256);
                if let Ok(rd) = fs::read_dir(&dir) {
                    for ent in rd.flatten() {
                        if cancel.load(Ordering::Relaxed) {
                            return;
                        }
                        let p = ent.path();
                        if is_supported_image_path(&p) {
                            let name = ent.file_name().to_string_lossy().into_owned();
                            entries.push((name, p));
                        }
                    }
                }
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                entries.sort_by(|a, b| natural_cmp(&a.0, &b.0));
                let paths: Vec<PathBuf> = entries.into_iter().map(|(_, p)| p).collect();
                let ms = t0.elapsed().as_millis() as u32;
                on_done(paths, ms);
            });
    }

    #[allow(dead_code)]
    pub fn cache_stats(&self) -> (usize, usize) {
        let c = self.cache.lock();
        (c.len(), c.total_bytes())
    }
}

impl Drop for ImageEngine {
    fn drop(&mut self) {
        self.scan_cancel.lock().store(true, Ordering::Relaxed);
        let (lock, cv) = &*self.shared;
        lock.lock().shutdown = true;
        cv.notify_all();
    }
}

/// 同步扫描目录（用于命令行直接打开空目录判定与单测基准）
pub fn scan_directory_sync(dir: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if is_supported_image_path(&p) {
                let name = ent.file_name().to_string_lossy().into_owned();
                entries.push((name, p));
            }
        }
    }
    entries.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    entries.into_iter().map(|(_, p)| p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;

    #[test]
    fn natural_sort_orders_numbers_correctly() {
        assert_eq!(natural_cmp("img2.jpg", "img10.jpg"), Ordering::Less);
        assert_eq!(natural_cmp("IMG_001.png", "img_2.png"), Ordering::Less);
        assert_eq!(natural_cmp("a100.webp", "a20.webp"), Ordering::Greater);
    }

    #[test]
    fn lru_cache_respects_byte_budget() {
        let mut lru = ImageLruCache::new(1024 * 1024, 16);
        for i in 0..8 {
            let p = PathBuf::from(format!("img_{i}.png"));
            let data = Arc::new(vec![255u8; 400_000]); // 400KB each
            let img = Arc::new(DecodedImage {
                width: 100,
                height: 1000,
                bgra_premul: Arc::clone(&data),
                bgra_straight: data,
                meta: ImageMeta::default(),
                decode_ms: 1,
            });
            lru.insert(p, CacheEntry::Ready(img));
        }
        assert!(lru.total_bytes() <= 1024 * 1024 || lru.len() <= 2);
        assert!(lru.len() <= 3);
    }

    #[test]
    fn corrupt_image_returns_failed_gracefully() {
        let tmp = std::env::temp_dir().join("dachui_test_corrupt_unit.jpg");
        let _ = fs::write(&tmp, b"NOT A REAL JPEG DATA 1234567890");
        let res = decode_image_file(&tmp);
        let _ = fs::remove_file(&tmp);
        match res {
            CacheEntry::Failed { reason, .. } => assert!(reason.contains("无法读取")),
            CacheEntry::Ready(_) => panic!("expected Failed on corrupt jpg"),
        }
    }
}
