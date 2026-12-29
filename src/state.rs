//! 应用核心状态机（100% 纯逻辑与 Win32 解耦，完整支持单元测试与极端边界压测）
//!
//! 包含：
//! - 单图/目录状态、缩放/平移、旋转、收藏
//! - `C` 键「擂台双图同步对比」挑图模式（1 留左淘汰右 / 2 留右淘汰左并补位）
//! - 无弹窗乐观淘汰 + 待清理回收站队列 + 栈式 `Ctrl+Z` 全局多步撤销
//! - `I` 键无级调宽 EXIF 抽屉、`E` 键吸色、`P` 键无框图钉置顶、`Ctrl+K` 0ms 命令面板
//! - 1 秒静止自动淡出隐身 UI + Tab 键盘焦点导航

use crate::config::{AppConfig, BeautifyPreset, HotkeyAction};
use crate::ocr::OcrResult;
use crate::theme::{EXIF_DRAWER_DEFAULT_W, EXIF_DRAWER_MAX_W, EXIF_DRAWER_MIN_W, ThemeMode};
use crate::tray::GlobalHotkeyStates;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WheelMode {
    Zoom,
    Navigate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandId {
    OpenFile,
    OpenFolder,
    ToggleArena,
    ToggleExif,
    ToggleEyedropper,
    TogglePin,
    CopyImage,
    ToggleTheme,
    FitOrActual,
    Zoom100,
    RotateCw,
    RotateCcw,
    ToggleFavorite,
    DeleteCurrent,
    Undo,
    EmptyTrash,
    ToggleWheelMode,
    SetDefaultApp,
    StartCapture,
    StartScrollCapture,
    RunOcr,
    ToggleBeautify,
    PasteClipboard,
    StripExifCopy,
    CompressUnder1Mb,
    BuildCollageCopy,
    ExportSinglePdf,
    OpenSettings,
    ToggleAutostart,
}

#[derive(Debug, Clone)]
pub struct CommandItem {
    pub id: CommandId,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub shortcut: &'static str,
    /// 搜索词（中文 + 拼音首字母 + 英文，支持极速检索）
    pub keywords: &'static str,
}

pub const ALL_COMMANDS: &[CommandItem] = &[
    CommandItem {
        id: CommandId::StartCapture,
        title: "开始区域截图与标注",
        subtitle: "多屏磁吸选区、6 件套矢量标注、截即贴图与取色",
        shortcut: "Alt+A",
        keywords: "capture screenshot snip jietu biaozhu 截图 截屏 标注 磁吸 alt jt jp",
    },
    CommandItem {
        id: CommandId::ToggleArena,
        title: "擂台双图同步对比",
        subtitle: "锁定当前图守擂，左右缩放平移 100% 同步",
        shortcut: "C",
        keywords: "compare arena leitai duibi 擂台 双图 对比 挑图 c lt db",
    },
    CommandItem {
        id: CommandId::RunOcr,
        title: "离线 OCR 识字（划字复制）",
        subtitle: "调用 Windows 11 原生离线引擎识别中英文并框选复制",
        shortcut: "O",
        keywords: "ocr text shizi tizi wenzi 识字 提字 文字 提取 离线 o sz tz",
    },
    CommandItem {
        id: CommandId::ToggleBeautify,
        title: "高颜值汇报套壳（CleanShot 风格）",
        subtitle: "自动圆角、柔和接触影与 3 套大锤纯净留白背景",
        shortcut: "B",
        keywords: "beautify frame mockup taoke meihua huibao 套壳 美化 汇报 阴影 圆角 b tk mh",
    },
    CommandItem {
        id: CommandId::ToggleExif,
        title: "切换图像信息与 EXIF 抽屉",
        subtitle: "展开或收起右侧无级调宽参数面板",
        shortcut: "I",
        keywords: "exif info meta 信息 参数 抽屉 拍摄 i xx cs",
    },
    CommandItem {
        id: CommandId::TogglePin,
        title: "桌面图钉置顶模式",
        subtitle: "切换无框始终置顶浮窗，支持滚轮缩放与透明度调节",
        shortcut: "P",
        keywords: "pin topmost tuding zhiding 图钉 置顶 无框 浮窗 p td zd",
    },
    CommandItem {
        id: CommandId::OpenSettings,
        title: "设置与快捷键自定义",
        subtitle: "按键直录修改全部截图与看图快捷键、主题、滚轮与托盘自启",
        shortcut: "Ctrl+,",
        keywords: "settings hotkey shortcut keybind config shezhi kuaijiejian rejian gaijian 设置 快捷键 热键 改键 配置 sz kj rj",
    },
    CommandItem {
        id: CommandId::ToggleEyedropper,
        title: "吸色取色准星",
        subtitle: "点击像素直接复制 #RRGGBB 色号",
        shortcut: "E",
        keywords: "eyedropper color picker xise quse 吸色 取色 色值 颜色 e xs qs",
    },
    CommandItem {
        id: CommandId::CopyImage,
        title: "复制当前图像到剪贴板",
        subtitle: "写入原生位图，可直接粘贴到微信 / 飞书 / PPT",
        shortcut: "Ctrl+C",
        keywords: "copy clipboard fuzhi jianqieban 复制 图像 剪贴板 c fz",
    },
    CommandItem {
        id: CommandId::ToggleTheme,
        title: "切换深色 / 浅色外观",
        subtitle: "柔和深炭色（#111111）与冰晶蔚蓝浅色即时切换",
        shortcut: "T",
        keywords: "theme dark light zhuti shense qianse 主题 深色 浅色 外观 t zt",
    },
    CommandItem {
        id: CommandId::FitOrActual,
        title: "适应窗口 / 100% 原图切换",
        subtitle: "在铺满视野与 1:1 像素之间切换",
        shortcut: "Space",
        keywords: "fit actual zoom 100 shiyin yuantu 适应 窗口 原图 缩放 space sy",
    },
    CommandItem {
        id: CommandId::RotateCw,
        title: "顺时针旋转 90°",
        subtitle: "即时无损视图旋转，支持 Ctrl+Z 撤销",
        shortcut: "R",
        keywords: "rotate cw xuanzhuan 旋转 顺时针 r xz",
    },
    CommandItem {
        id: CommandId::RotateCcw,
        title: "逆时针旋转 90°",
        subtitle: "即时无损视图旋转，支持 Ctrl+Z 撤销",
        shortcut: "Shift+R",
        keywords: "rotate ccw xuanzhuan 旋转 逆时针 r xz",
    },
    CommandItem {
        id: CommandId::ToggleFavorite,
        title: "收藏 / 取消收藏当前图",
        subtitle: "标记精选照片，无弹窗即时生效",
        shortcut: "F",
        keywords: "favorite star shoucang xingbiao 收藏 星标 标记 f sc",
    },
    CommandItem {
        id: CommandId::DeleteCurrent,
        title: "标废移出当前图",
        subtitle: "加入待清理队列，随时 Ctrl+Z 撤销",
        shortcut: "X",
        keywords: "delete remove trash taotai shanchu 标废 淘汰 删除 移出 x del sc",
    },
    CommandItem {
        id: CommandId::Undo,
        title: "撤销上一步操作",
        subtitle: "支持连续多步撤销淘汰、旋转与收藏",
        shortcut: "Ctrl+Z",
        keywords: "undo chexiao 撤销 恢复 回退 z cx",
    },
    CommandItem {
        id: CommandId::EmptyTrash,
        title: "立即移入 Windows 回收站",
        subtitle: "将待清理队列中的图片安全送入系统回收站",
        shortcut: "Ctrl+Shift+Del",
        keywords: "empty trash recycle bin qingkong huishouzhan 清空 回收站 清理 qk hsz",
    },
    CommandItem {
        id: CommandId::OpenFile,
        title: "打开图片文件",
        subtitle: "浏览本地 PNG / JPG / WEBP / BMP / GIF / TIFF",
        shortcut: "Ctrl+O",
        keywords: "open file dakai tupian 打开 图片 文件 o dk",
    },
    CommandItem {
        id: CommandId::OpenFolder,
        title: "打开文件夹",
        subtitle: "异步增量加载整个文件夹，支持万级目录秒开",
        shortcut: "Ctrl+Shift+O",
        keywords: "open folder dir dakai wenjianjia 打开 文件夹 目录 wjj",
    },
    CommandItem {
        id: CommandId::ToggleWheelMode,
        title: "切换滚轮行为（缩放 / 切图）",
        subtitle: "默认以光标为中心丝滑缩放，可切换为滚轮切图",
        shortcut: "W",
        keywords: "wheel scroll gunlun 滚轮 缩放 切图 w gl",
    },
    CommandItem {
        id: CommandId::StartScrollCapture,
        title: "滚动长截图（自动拼接）",
        subtitle: "锁定区域滚轮捕捉，自动去重无缝拼接长图",
        shortcut: "Alt+S",
        keywords: "scroll long capture changjietu gundong 长截图 滚动 拼接 cjt gd",
    },
    CommandItem {
        id: CommandId::PasteClipboard,
        title: "粘贴剪贴板图片即看",
        subtitle: "零落盘读取剪贴板位图或文件直接无框打开",
        shortcut: "Ctrl+V",
        keywords: "paste clipboard zhantie jianqieban 粘贴 剪贴板 v zt",
    },
    CommandItem {
        id: CommandId::StripExifCopy,
        title: "去隐私 EXIF 复制纯净图",
        subtitle: "彻底剥离 GPS 定位、相机型号与拍摄时间后写入剪贴板",
        shortcut: "",
        keywords: "privacy strip exif tuomin yinsi 隐私 脱敏 清除 去隐私元数据 ys tm",
    },
    CommandItem {
        id: CommandId::CompressUnder1Mb,
        title: "轻量 <1MB 高清压缩导出",
        subtitle: "智能二分画质压缩至 1MB 以内并保持高锐度",
        shortcut: "",
        keywords: "compress shrink 1mb yasuo xiaotu 压缩 小图 轻量化 1m ys xt",
    },
    CommandItem {
        id: CommandId::BuildCollageCopy,
        title: "擂台并排拼图（含 A / B 标号）",
        subtitle: "将当前对比或精选 2~4 张图等高对齐拼成高清对比图",
        shortcut: "",
        keywords: "collage stitch ab pintu duibi 拼图 并排 对比图 ab pt",
    },
    CommandItem {
        id: CommandId::ExportSinglePdf,
        title: "导出单页规范 PDF",
        subtitle: "自适应画面比例导出 PDF 1.4，直接插入论文与汇报",
        shortcut: "",
        keywords: "pdf export daochu lunwen 导出 论文 汇报 pdf dc",
    },
    CommandItem {
        id: CommandId::ToggleAutostart,
        title: "开关开机静默托盘自启",
        subtitle: "开机后台极轻常驻托盘，随时按下热键秒截屏",
        shortcut: "",
        keywords: "autostart startup tray kaiji ziqi tuopan 开机 自启 托盘 kj zq",
    },
    CommandItem {
        id: CommandId::SetDefaultApp,
        title: "设为 Windows 默认看图软件",
        subtitle: "注册系统默认应用与右键菜单，并打开 Windows 默认应用设置",
        shortcut: "",
        keywords: "default assoc register moren sheweimoren 默认 设为默认 关联 右键菜单 mr smr",
    },
];

#[derive(Debug, Clone)]
pub struct ArenaSnapshot {
    pub active: bool,
    pub defender_idx: usize,
    pub challenger_idx: usize,
}

#[derive(Debug, Clone)]
pub enum UndoAction {
    Remove {
        path: PathBuf,
        original_index: usize,
        prev_current_index: usize,
        prev_arena: Option<ArenaSnapshot>,
    },
    ToggleFavorite {
        path: PathBuf,
        prev_fav: bool,
    },
    Rotate {
        path: PathBuf,
        prev_quarters: u8,
    },
}

#[derive(Debug, Clone)]
pub struct ToastState {
    pub message: String,
    pub can_undo: bool,
    pub show_empty_trash: bool,
    pub created_at: Instant,
}

#[derive(Debug, Clone)]
pub struct PaletteState {
    pub open: bool,
    pub query: String,
    pub selected: usize,
}

impl Default for PaletteState {
    fn default() -> Self {
        Self {
            open: false,
            query: String::new(),
            selected: 0,
        }
    }
}

impl PaletteState {
    pub fn filtered_commands(&self) -> Vec<&'static CommandItem> {
        let q = self.query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return ALL_COMMANDS.iter().collect();
        }
        let tokens: Vec<&str> = q.split_whitespace().collect();
        let mut matched: Vec<(u8, &'static CommandItem)> = ALL_COMMANDS
            .iter()
            .filter_map(|cmd| {
                let title_l = cmd.title.to_ascii_lowercase();
                let hay = format!(
                    "{} {} {} {}",
                    title_l,
                    cmd.subtitle.to_ascii_lowercase(),
                    cmd.shortcut.to_ascii_lowercase(),
                    cmd.keywords.to_ascii_lowercase()
                );
                if !tokens.iter().all(|t| hay.contains(t)) {
                    return None;
                }
                // 标题直接命中优先排第一，其次关键词/副标题命中
                let rank = if tokens.iter().all(|t| title_l.contains(t)) { 0 } else { 1 };
                Some((rank, cmd))
            })
            .collect();
        matched.sort_by_key(|(rank, _)| *rank);
        matched.into_iter().map(|(_, cmd)| cmd).collect()
    }
}

#[derive(Debug, Clone)]
pub struct EyedropperState {
    pub active: bool,
    pub cursor_x: f32,
    pub cursor_y: f32,
    pub sampled_rgb: Option<(u8, u8, u8)>,
    pub sampled_pixel: Option<(i32, i32)>,
    /// 7x7 放大镜邻域像素（行优先）
    pub loupe: Vec<Option<(u8, u8, u8)>>,
}

impl Default for EyedropperState {
    fn default() -> Self {
        Self {
            active: false,
            cursor_x: 0.0,
            cursor_y: 0.0,
            sampled_rgb: None,
            sampled_pixel: None,
            loupe: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ContextMenuState {
    pub open: bool,
    pub x: f32,
    pub y: f32,
}

impl Default for ContextMenuState {
    fn default() -> Self {
        Self {
            open: false,
            x: 0.0,
            y: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct OcrOverlayState {
    pub result: Arc<OcrResult>,
    /// 拖拽框选划字的图像像素坐标
    pub drag_rect: Option<(f32, f32, f32, f32)>,
    pub selected_text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Hotkeys,
    General,
}

#[derive(Debug, Clone)]
pub struct SettingsState {
    pub open: bool,
    pub tab: SettingsTab,
    pub recording: Option<HotkeyAction>,
    pub scroll: f32,
    pub status_msg: Option<(String, bool)>,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            open: false,
            tab: SettingsTab::Hotkeys,
            recording: None,
            scroll: 0.0,
            status_msg: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BeautifyState {
    pub active: bool,
    pub preset: BeautifyPreset,
    pub virtual_path: Option<PathBuf>,
}

impl Default for BeautifyState {
    fn default() -> Self {
        Self {
            active: false,
            preset: BeautifyPreset::IceBlue,
            virtual_path: None,
        }
    }
}

pub struct AppState {
    pub config: AppConfig,
    pub theme: ThemeMode,
    pub items: Vec<PathBuf>,
    pub current_index: usize,
    pub pending_trash: Vec<PathBuf>,
    pub pending_trash_set: HashSet<PathBuf>,
    pub favorites: HashSet<PathBuf>,
    pub rotations: HashMap<PathBuf, u8>,
    pub undo_stack: Vec<UndoAction>,

    // 视图缩放与平移（zoom == 0.0 表示 Fit-to-Window 自适应；>0 表示绝对倍率）
    pub fit_mode: bool,
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub wheel_mode: WheelMode,

    // C 键擂台双图同步对比
    pub arena_active: bool,
    pub arena_defender: usize,
    pub arena_challenger: usize,

    // I 键右侧无级调宽 EXIF 抽屉
    pub exif_open: bool,
    pub exif_width: f32,
    pub exif_scroll: f32,

    // P 键桌面图钉置顶
    pub pin_mode: bool,
    pub pin_opacity: u8, // 77..=255 (30%..100%)

    // E 键吸色
    pub eyedropper: EyedropperState,

    // Ctrl+K 命令面板
    pub palette: PaletteState,

    // Ctrl+, 极简设置与快捷键自定义面板
    pub settings: SettingsState,

    // 右键菜单
    pub context_menu: ContextMenuState,

    // 底部轻反馈 / 撤销胶囊
    pub toast: Option<ToastState>,

    // 隐身 UI：鼠标静止 1 秒自动淡出浮控胶囊
    pub last_pointer_activity: Instant,
    pub hover_controls: bool,
    pub force_hide_capsule: bool,
    pub capsule_alpha: f32,

    // 扫描状态
    pub scanning_dir: bool,
    pub last_scan_count: usize,
    pub last_scan_ms: u32,

    // Tab 键盘焦点
    pub focused_button: Option<usize>,

    // 离线 OCR 划字叠层
    pub ocr_overlay: Option<OcrOverlayState>,
    pub ocr_running: bool,

    // 高颜值套壳预览（B 键）
    pub beautify: BeautifyState,

    // 全局热键实时状态与后台托盘运行状态（供设置面板与托盘菜单直观展示）
    pub hotkey_states: GlobalHotkeyStates,
    pub tray_installed: bool,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    pub fn new() -> Self {
        let cfg = AppConfig::load();
        let theme = cfg.theme;
        let bp = cfg.beautify_preset;
        let wheel_mode = if cfg.wheel_navigate {
            WheelMode::Navigate
        } else {
            WheelMode::Zoom
        };
        Self {
            config: cfg,
            theme,
            items: Vec::new(),
            current_index: 0,
            pending_trash: Vec::new(),
            pending_trash_set: HashSet::new(),
            favorites: HashSet::new(),
            rotations: HashMap::new(),
            undo_stack: Vec::new(),
            fit_mode: true,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            wheel_mode,
            arena_active: false,
            arena_defender: 0,
            arena_challenger: 0,
            exif_open: false,
            exif_width: EXIF_DRAWER_DEFAULT_W,
            exif_scroll: 0.0,
            pin_mode: false,
            pin_opacity: 255,
            eyedropper: EyedropperState::default(),
            palette: PaletteState::default(),
            settings: SettingsState::default(),
            context_menu: ContextMenuState::default(),
            toast: None,
            last_pointer_activity: Instant::now(),
            hover_controls: false,
            force_hide_capsule: false,
            capsule_alpha: 1.0,
            scanning_dir: false,
            last_scan_count: 0,
            last_scan_ms: 0,
            focused_button: None,
            ocr_overlay: None,
            ocr_running: false,
            beautify: BeautifyState {
                active: false,
                preset: bp,
                virtual_path: None,
            },
            hotkey_states: GlobalHotkeyStates::default(),
            tray_installed: false,
        }
    }

    /// 根据当前用户自定义快捷键实时返回命令面板/右键菜单展示的键帽文本
    pub fn shortcut_for_command(&self, id: CommandId, fallback: &str) -> String {
        let mapped = match id {
            CommandId::StartCapture => Some(HotkeyAction::CaptureRegion),
            CommandId::StartScrollCapture => Some(HotkeyAction::CaptureScroll),
            CommandId::ToggleArena => Some(HotkeyAction::ToggleArena),
            CommandId::RunOcr => Some(HotkeyAction::RunOcr),
            CommandId::ToggleBeautify => Some(HotkeyAction::ToggleBeautify),
            CommandId::TogglePin => Some(HotkeyAction::TogglePin),
            CommandId::ToggleEyedropper => Some(HotkeyAction::ToggleEyedropper),
            CommandId::ToggleExif => Some(HotkeyAction::ToggleExif),
            CommandId::ToggleFavorite => Some(HotkeyAction::ToggleFavorite),
            CommandId::RotateCw => Some(HotkeyAction::RotateCw),
            CommandId::DeleteCurrent => Some(HotkeyAction::DeleteCurrent),
            CommandId::ToggleTheme => Some(HotkeyAction::ToggleTheme),
            _ => None,
        };
        if let Some(act) = mapped {
            let kb = self.config.hotkeys.get(act);
            if kb.is_bound() {
                kb.format_label()
            } else {
                String::new()
            }
        } else {
            fallback.to_string()
        }
    }

    pub fn scroll_settings(&mut self, delta_y: f32, max_scroll: f32) {
        self.settings.scroll = (self.settings.scroll + delta_y).clamp(0.0, max_scroll.max(0.0));
    }

    pub fn current_path(&self) -> Option<&PathBuf> {
        self.items.get(self.current_index)
    }

    pub fn is_favorite(&self, path: &Path) -> bool {
        self.favorites.contains(path)
    }

    pub fn rotation_of(&self, path: &Path) -> u8 {
        self.rotations.get(path).copied().unwrap_or(0) % 4
    }

    pub fn set_items(&mut self, paths: Vec<PathBuf>, select_path: Option<&Path>) {
        // 过滤掉仍在待清理队列中的路径
        let filtered: Vec<PathBuf> = paths
            .into_iter()
            .filter(|p| !self.pending_trash_set.contains(p))
            .collect();
        self.items = filtered;
        if let Some(target) = select_path {
            if let Some(pos) = self.items.iter().position(|p| p == target) {
                self.current_index = pos;
            } else {
                self.current_index = 0;
            }
        } else if self.current_index >= self.items.len() {
            self.current_index = self.items.len().saturating_sub(1);
        }
        self.reset_view();
        if self.items.len() < 2 {
            self.arena_active = false;
        }
    }

    /// 目录异步扫描完成并合并，保持当前正在看的照片零跳动
    pub fn merge_scanned_items(&mut self, scanned: Vec<PathBuf>, elapsed_ms: u32) {
        self.scanning_dir = false;
        self.last_scan_count = scanned.len();
        self.last_scan_ms = elapsed_ms;
        let current = self.current_path().cloned();
        // 若当前已切到剪贴板/截图/拼图/套壳等纯内存视图，切勿被延迟到达的旧目录扫描覆盖
        if current
            .as_ref()
            .and_then(|p| p.to_str())
            .map(|s| s.starts_with("memory://"))
            .unwrap_or(false)
            || self.beautify.active
        {
            return;
        }
        let filtered: Vec<PathBuf> = scanned
            .into_iter()
            .filter(|p| !self.pending_trash_set.contains(p))
            .collect();
        if filtered.is_empty() && current.is_some() {
            return;
        }
        self.items = filtered;
        if let Some(cur) = current {
            if let Some(pos) = self.items.iter().position(|p| *p == cur) {
                self.current_index = pos;
            } else {
                self.current_index = 0;
            }
        } else {
            self.current_index = 0;
        }
        if self.arena_active {
            if self.items.len() < 2 {
                self.arena_active = false;
            } else {
                self.arena_defender = self.arena_defender.min(self.items.len() - 1);
                if self.arena_challenger >= self.items.len()
                    || self.arena_challenger == self.arena_defender
                {
                    self.arena_challenger = (self.arena_defender + 1) % self.items.len();
                }
            }
        }
    }

    pub fn reset_view(&mut self) {
        self.fit_mode = true;
        self.zoom = 1.0;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.ocr_overlay = None;
        self.beautify.active = false;
        self.beautify.virtual_path = None;
    }

    pub fn next_image(&mut self) -> bool {
        if self.items.len() <= 1 {
            return false;
        }
        if self.arena_active {
            return self.arena_step_challenger(1);
        }
        self.current_index = (self.current_index + 1) % self.items.len();
        self.reset_view();
        true
    }

    pub fn prev_image(&mut self) -> bool {
        if self.items.len() <= 1 {
            return false;
        }
        if self.arena_active {
            return self.arena_step_challenger(-1);
        }
        self.current_index = if self.current_index == 0 {
            self.items.len() - 1
        } else {
            self.current_index - 1
        };
        self.reset_view();
        true
    }

    // MARK: - C 键擂台双图同步对比

    pub fn toggle_arena(&mut self) {
        if self.arena_active {
            self.arena_active = false;
            self.current_index = self.arena_defender.min(self.items.len().saturating_sub(1));
            self.show_toast("已退出擂台对比", false);
            return;
        }
        if self.items.len() < 2 {
            self.show_toast("至少需要 2 张图片才能开启擂台对比", false);
            return;
        }
        self.arena_active = true;
        self.arena_defender = self.current_index;
        self.arena_challenger = (self.current_index + 1) % self.items.len();
        self.reset_view();
        self.show_toast("擂台双图对比 · 1 留左 · 2 留右 · 缩放平移 100% 同步", false);
    }

    pub fn arena_step_challenger(&mut self, delta: isize) -> bool {
        if !self.arena_active || self.items.len() < 2 {
            return false;
        }
        let n = self.items.len() as isize;
        let mut next = (self.arena_challenger as isize + delta).rem_euclid(n) as usize;
        if next == self.arena_defender {
            next = (next as isize + delta).rem_euclid(n) as usize;
        }
        if next == self.arena_challenger {
            return false;
        }
        self.arena_challenger = next;
        true
    }

    /// 擂台按 `1`：留左守擂图，淘汰右攻擂图，自动补位下一张
    pub fn arena_keep_left(&mut self) -> bool {
        if !self.arena_active || self.items.len() < 2 {
            return false;
        }
        let snap = ArenaSnapshot {
            active: true,
            defender_idx: self.arena_defender,
            challenger_idx: self.arena_challenger,
        };
        let elim_idx = self.arena_challenger;
        let path = self.items.remove(elim_idx);
        self.pending_trash.push(path.clone());
        self.pending_trash_set.insert(path.clone());
        self.undo_stack.push(UndoAction::Remove {
            path,
            original_index: elim_idx,
            prev_current_index: self.current_index,
            prev_arena: Some(snap),
        });

        // 修正守擂索引
        if elim_idx < self.arena_defender {
            self.arena_defender -= 1;
        }
        self.current_index = self.arena_defender;

        if self.items.len() < 2 {
            self.arena_active = false;
            self.show_toast("已淘汰右图，擂台决出唯一胜者 · Ctrl+Z 撤销", true);
        } else {
            // 无缝补位下一张攻擂图
            let mut next_ch = elim_idx % self.items.len();
            if next_ch == self.arena_defender {
                next_ch = (self.arena_defender + 1) % self.items.len();
            }
            self.arena_challenger = next_ch;
            self.show_toast("留左淘汰右 · Ctrl+Z 撤销", true);
        }
        true
    }

    /// 擂台按 `2`：留右攻擂图（晋升守擂），淘汰左守擂图，自动补位下一张
    pub fn arena_keep_right(&mut self) -> bool {
        if !self.arena_active || self.items.len() < 2 {
            return false;
        }
        let snap = ArenaSnapshot {
            active: true,
            defender_idx: self.arena_defender,
            challenger_idx: self.arena_challenger,
        };
        let elim_idx = self.arena_defender;
        let winner_old_idx = self.arena_challenger;
        let path = self.items.remove(elim_idx);
        self.pending_trash.push(path.clone());
        self.pending_trash_set.insert(path.clone());
        self.undo_stack.push(UndoAction::Remove {
            path,
            original_index: elim_idx,
            prev_current_index: self.current_index,
            prev_arena: Some(snap),
        });

        // 攻擂胜出晋升为新守擂图
        self.arena_defender = if winner_old_idx > elim_idx {
            winner_old_idx - 1
        } else {
            winner_old_idx
        };
        self.current_index = self.arena_defender;

        if self.items.len() < 2 {
            self.arena_active = false;
            self.show_toast("已淘汰左图，擂台决出唯一胜者 · Ctrl+Z 撤销", true);
        } else {
            let next_ch = (self.arena_defender + 1) % self.items.len();
            self.arena_challenger = next_ch;
            self.show_toast("留右淘汰左 · Ctrl+Z 撤销", true);
        }
        true
    }

    // MARK: - 无弹窗乐观操作 + 栈式 Ctrl+Z 撤销

    pub fn remove_current_optimistic(&mut self) -> bool {
        if self.items.is_empty() {
            return false;
        }
        if self.arena_active {
            // 擂台模式下按 X 默认淘汰当前攻擂图（同留左）
            return self.arena_keep_left();
        }
        let idx = self.current_index;
        let path = self.items.remove(idx);
        self.pending_trash.push(path.clone());
        self.pending_trash_set.insert(path.clone());
        self.undo_stack.push(UndoAction::Remove {
            path,
            original_index: idx,
            prev_current_index: idx,
            prev_arena: None,
        });
        if self.items.is_empty() {
            self.current_index = 0;
        } else if self.current_index >= self.items.len() {
            self.current_index = self.items.len() - 1;
        }
        self.reset_view();
        self.show_toast("已移出 · Ctrl+Z 撤销", true);
        true
    }

    pub fn toggle_favorite_current(&mut self) -> bool {
        let Some(path) = self.current_path().cloned() else {
            return false;
        };
        let prev = self.favorites.contains(&path);
        if prev {
            self.favorites.remove(&path);
            self.show_toast("已取消收藏 · Ctrl+Z 撤销", true);
        } else {
            self.favorites.insert(path.clone());
            self.show_toast("已收藏 · Ctrl+Z 撤销", true);
        }
        self.undo_stack.push(UndoAction::ToggleFavorite {
            path,
            prev_fav: prev,
        });
        true
    }

    pub fn rotate_current(&mut self, delta: i8) -> bool {
        let Some(path) = self.current_path().cloned() else {
            return false;
        };
        let prev = self.rotation_of(&path);
        let next = ((prev as i8 + delta).rem_euclid(4)) as u8;
        if next == 0 {
            self.rotations.remove(&path);
        } else {
            self.rotations.insert(path.clone(), next);
        }
        self.undo_stack.push(UndoAction::Rotate {
            path,
            prev_quarters: prev,
        });
        let deg = next as u16 * 90;
        self.show_toast(&format!("已旋转至 {deg}° · Ctrl+Z 撤销"), true);
        true
    }

    pub fn undo(&mut self) -> bool {
        let Some(action) = self.undo_stack.pop() else {
            self.show_toast("没有可撤销的操作", false);
            return false;
        };
        match action {
            UndoAction::Remove {
                path,
                original_index,
                prev_current_index,
                prev_arena,
            } => {
                // 从待清理队列移除（若尚未真正清空）
                if let Some(pos) = self.pending_trash.iter().rposition(|p| p == &path) {
                    self.pending_trash.remove(pos);
                }
                self.pending_trash_set.remove(&path);
                let insert_at = original_index.min(self.items.len());
                self.items.insert(insert_at, path);
                self.current_index = prev_current_index.min(self.items.len().saturating_sub(1));
                if let Some(ar) = prev_arena {
                    if self.items.len() >= 2 {
                        self.arena_active = ar.active;
                        self.arena_defender = ar.defender_idx.min(self.items.len() - 1);
                        self.arena_challenger = ar.challenger_idx.min(self.items.len() - 1);
                    }
                }
                self.show_toast("已撤销移出", false);
            }
            UndoAction::ToggleFavorite { path, prev_fav } => {
                if prev_fav {
                    self.favorites.insert(path);
                } else {
                    self.favorites.remove(&path);
                }
                self.show_toast("已撤销收藏变更", false);
            }
            UndoAction::Rotate {
                path,
                prev_quarters,
            } => {
                if prev_quarters == 0 {
                    self.rotations.remove(&path);
                } else {
                    self.rotations.insert(path, prev_quarters);
                }
                self.show_toast("已撤销旋转", false);
            }
        }
        true
    }

    /// 取出当前待移入回收站的文件列表，并清理不可再撤回的 Remove 历史
    pub fn take_pending_trash(&mut self) -> Vec<PathBuf> {
        let out = std::mem::take(&mut self.pending_trash);
        self.pending_trash_set.clear();
        // 已物理送入回收站的文件不可再靠内存撤销插回
        self.undo_stack
            .retain(|act| !matches!(act, UndoAction::Remove { .. }));
        out
    }

    // MARK: - 抽屉 / 面板 / 图钉 / 吸色 / Toast

    pub fn set_exif_width(&mut self, w: f32) {
        self.exif_width = w.clamp(EXIF_DRAWER_MIN_W, EXIF_DRAWER_MAX_W);
    }

    pub fn adjust_pin_opacity(&mut self, delta: i16) {
        let next = (self.pin_opacity as i16 + delta).clamp(77, 255) as u8;
        self.pin_opacity = next;
        let pct = ((next as f32 / 255.0) * 100.0).round() as u32;
        self.show_toast(&format!("图钉透明度 {pct}%"), false);
    }

    pub fn show_toast(&mut self, msg: &str, can_undo: bool) {
        self.toast = Some(ToastState {
            message: msg.to_string(),
            can_undo,
            show_empty_trash: !self.pending_trash.is_empty(),
            created_at: Instant::now(),
        });
    }

    pub fn touch_pointer(&mut self) {
        self.last_pointer_activity = Instant::now();
        self.force_hide_capsule = false;
    }

    /// 每帧更新隐身 UI 淡出与 Toast 自动收起，返回是否需要继续重绘
    pub fn tick_animations(&mut self, now: Instant) -> bool {
        let mut need_redraw = false;

        // 1. 浮控胶囊 1 秒静止淡出逻辑
        let keep_visible = self.items.is_empty()
            || self.hover_controls
            || self.palette.open
            || self.context_menu.open
            || self.eyedropper.active
            || self.focused_button.is_some();

        let idle_ms = now.saturating_duration_since(self.last_pointer_activity).as_millis();
        let target_alpha = if self.force_hide_capsule {
            0.0
        } else if keep_visible || idle_ms < 1000 {
            1.0
        } else {
            0.0
        };

        let diff = target_alpha - self.capsule_alpha;
        if diff.abs() > 0.01 {
            self.capsule_alpha += diff * 0.24;
            if (target_alpha - self.capsule_alpha).abs() <= 0.015 {
                self.capsule_alpha = target_alpha;
            }
            need_redraw = true;
        }

        // 2. Toast 1.8s 自动淡出（待清理撤销时给足 3.2s，悬停不收起）
        if let Some(t) = &self.toast {
            let ttl = if t.can_undo || t.show_empty_trash {
                Duration::from_millis(3400)
            } else {
                Duration::from_millis(1800)
            };
            if !self.hover_controls && now.saturating_duration_since(t.created_at) >= ttl {
                self.toast = None;
                need_redraw = true;
            }
        }

        need_redraw
    }

    /// 计算需要预解码的优先级路径列表
    pub fn prefetch_targets(&self) -> Vec<(PathBuf, u8)> {
        let mut out = Vec::with_capacity(6);
        if self.items.is_empty() {
            return out;
        }
        if self.arena_active {
            if let Some(p) = self.items.get(self.arena_defender) {
                out.push((p.clone(), 0));
            }
            if let Some(p) = self.items.get(self.arena_challenger) {
                out.push((p.clone(), 0));
            }
            let n = self.items.len();
            if n > 2 {
                let next = (self.arena_challenger + 1) % n;
                if next != self.arena_defender {
                    out.push((self.items[next].clone(), 1));
                }
                let prev = (self.arena_challenger + n - 1) % n;
                if prev != self.arena_defender && prev != next {
                    out.push((self.items[prev].clone(), 1));
                }
            }
            return out;
        }
        let n = self.items.len();
        let cur = self.current_index;
        out.push((self.items[cur].clone(), 0));
        if n > 1 {
            out.push((self.items[(cur + 1) % n].clone(), 1));
            out.push((self.items[(cur + n - 1) % n].clone(), 1));
        }
        if n > 3 {
            out.push((self.items[(cur + 2) % n].clone(), 2));
            out.push((self.items[(cur + n - 2) % n].clone(), 2));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_paths(n: usize) -> Vec<PathBuf> {
        (0..n).map(|i| PathBuf::from(format!("photo_{i:04}.jpg"))).collect()
    }

    #[test]
    fn arena_keep_left_and_right_with_full_undo() {
        let mut st = AppState::new();
        st.set_items(sample_paths(4), None);
        st.toggle_arena();
        assert!(st.arena_active);
        assert_eq!(st.arena_defender, 0);
        assert_eq!(st.arena_challenger, 1);

        // Press 1: keep photo_0000, eliminate photo_0001 -> challenger becomes photo_0002
        assert!(st.arena_keep_left());
        assert_eq!(st.items.len(), 3);
        assert_eq!(st.pending_trash.len(), 1);
        assert_eq!(st.items[st.arena_defender], PathBuf::from("photo_0000.jpg"));
        assert_eq!(st.items[st.arena_challenger], PathBuf::from("photo_0002.jpg"));

        // Press 2: keep photo_0002 (becomes defender), eliminate photo_0000 -> challenger becomes photo_0003
        assert!(st.arena_keep_right());
        assert_eq!(st.items.len(), 2);
        assert_eq!(st.pending_trash.len(), 2);
        assert_eq!(st.items[st.arena_defender], PathBuf::from("photo_0002.jpg"));
        assert_eq!(st.items[st.arena_challenger], PathBuf::from("photo_0003.jpg"));

        // Undo twice restores original 4 items and defender/challenger!
        assert!(st.undo());
        assert_eq!(st.items.len(), 3);
        assert_eq!(st.pending_trash.len(), 1);
        assert!(st.undo());
        assert_eq!(st.items.len(), 4);
        assert_eq!(st.pending_trash.len(), 0);
        assert_eq!(st.arena_defender, 0);
        assert_eq!(st.arena_challenger, 1);
    }

    #[test]
    fn rapid_delete_and_undo_stress_1000_ops() {
        let mut st = AppState::new();
        st.set_items(sample_paths(200), None);
        let original = st.items.clone();

        for i in 0..500 {
            if i % 3 == 0 {
                st.next_image();
            }
            if i % 5 == 0 {
                st.rotate_current(1);
            }
            if i % 7 == 0 {
                st.toggle_favorite_current();
            }
            if !st.items.is_empty() {
                st.remove_current_optimistic();
            }
        }
        // Undo everything back to exact original state
        while !st.undo_stack.is_empty() {
            assert!(st.undo());
        }
        assert_eq!(st.items, original);
        assert!(st.pending_trash.is_empty());
        assert!(st.favorites.is_empty());
        assert!(st.rotations.is_empty());
    }

    #[test]
    fn command_palette_chinese_pinyin_and_english_search() {
        let mut p = PaletteState::default();
        p.query = "leitai".to_string();
        assert!(p.filtered_commands().iter().any(|c| c.id == CommandId::ToggleArena));
        p.query = "吸色".to_string();
        assert!(p.filtered_commands().iter().any(|c| c.id == CommandId::ToggleEyedropper));
        p.query = "exif".to_string();
        assert!(p.filtered_commands().iter().any(|c| c.id == CommandId::ToggleExif));
        p.query = "zhiding".to_string();
        assert!(p.filtered_commands().iter().any(|c| c.id == CommandId::TogglePin));
        for q in ["默认", "mr", "smr", "default", "assoc"] {
            p.query = q.to_string();
            let list = p.filtered_commands();
            assert!(
                list.iter().any(|c| c.id == CommandId::SetDefaultApp),
                "expected SetDefaultApp match for query {q}"
            );
            if q == "默认" {
                assert_eq!(list[0].id, CommandId::SetDefaultApp);
            }
        }
        for (q, expected) in [
            ("ocr", CommandId::RunOcr),
            ("套壳", CommandId::ToggleBeautify),
            ("压缩", CommandId::CompressUnder1Mb),
            ("隐私", CommandId::StripExifCopy),
            ("拼图", CommandId::BuildCollageCopy),
            ("pdf", CommandId::ExportSinglePdf),
            ("长截图", CommandId::StartScrollCapture),
            ("设置", CommandId::OpenSettings),
            ("快捷键", CommandId::OpenSettings),
            ("热键", CommandId::OpenSettings),
            ("settings", CommandId::OpenSettings),
            ("hotkey", CommandId::OpenSettings),
        ] {
            p.query = q.to_string();
            assert!(
                p.filtered_commands().iter().any(|c| c.id == expected),
                "expected {expected:?} match for {q}"
            );
        }
    }

    #[test]
    fn settings_live_shortcut_sync_and_scroll_clamp() {
        let mut st = AppState::new();
        st.config.hotkeys.reset_defaults();
        assert_eq!(st.shortcut_for_command(CommandId::StartCapture, "F1"), "Alt+A");
        assert_eq!(st.shortcut_for_command(CommandId::StartScrollCapture, ""), "Alt+S");

        // 修改快捷键后，命令面板展示应实时同步更新
        st.config
            .hotkeys
            .set_checked(
                HotkeyAction::ToggleArena,
                crate::config::KeyBinding::parse("Ctrl+Shift+C").unwrap(),
            )
            .unwrap();
        assert_eq!(
            st.shortcut_for_command(CommandId::ToggleArena, "C"),
            "Ctrl+Shift+C"
        );

        st.scroll_settings(999.0, 180.0);
        assert_eq!(st.settings.scroll, 180.0);
        st.scroll_settings(-500.0, 180.0);
        assert_eq!(st.settings.scroll, 0.0);
    }

    #[test]
    fn memory_image_not_clobbered_by_late_dir_scan() {
        let mut st = AppState::new();
        let mem = PathBuf::from("memory://dachui/collage_1.png");
        st.set_items(vec![mem.clone()], Some(&mem));
        st.merge_scanned_items(sample_paths(5), 12);
        assert_eq!(st.items.len(), 1);
        assert_eq!(st.current_path(), Some(&mem));
    }
}
