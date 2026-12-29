<div align="center">
  <img src="assets/app-icon-1024.png" alt="大锤看图 Logo" width="112" height="112" />
  <h1>大锤看图 · Dachui Photo</h1>
  <p><strong>Windows 11 纯原生零延迟看图、磁吸截屏标注与离线 OCR 工具</strong></p>
  <p>Rust + Win32 + Direct2D + DirectWrite + WinRT · 零 Electron · 零 WebView · 零联网遥测</p>

  <p>
    <a href="https://github.com/XinHammer/dachui-photo/releases/latest"><img src="https://img.shields.io/badge/release-v1.0.0-1F7AE0?style=flat-square" alt="Release v1.0.0" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D4?style=flat-square" alt="Platform Windows x64" />
    <img src="https://img.shields.io/badge/Rust-1.85%2B%20(Edition%202024)-DEA584?style=flat-square" alt="Rust 1.85+" />
    <img src="https://img.shields.io/badge/cold%20start-29.1%20ms-2EA043?style=flat-square" alt="Cold Start 29.1 ms" />
    <img src="https://img.shields.io/badge/portable-1.57%20MB-6E7681?style=flat-square" alt="Portable 1.57 MB" />
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="MIT License" /></a>
  </p>

  <p>
    <strong>简体中文</strong> · <a href="README_EN.md">English</a> · <a href="https://xinhammer.cn">官方网站</a>
  </p>
</div>

---

## 为什么做「大锤看图」？

Windows 生态里并不缺看图、截屏或 OCR 工具，但往往要么被 Electron / 广告弹窗拖慢启动，要么要同时装三四个托盘常驻软件。**大锤看图** 用纯 Rust 原生直调 Win32 / Direct2D / DirectWrite / WinRT，把「极速看图 + 擂台挑图 + 磁吸截图标注 + 贴边预览滚动长截图 + 离线 OCR + 高颜值汇报套壳 + 全快捷键自定义」收敛进一个 **~3.30 MB 单文件可执行程序（便携包仅 1.57 MB）**，关闭窗口默认轻托盘常驻仅占约 15 MB 内存，100% 本地离线运行，零账号、零弹窗、零遥测。

## 硬核实测性能

以下数据均在 Windows 11 x64 真机环境下对 `v1.0.0` Release 产物实测所得：

| 核心指标 | 实测结果 | 说明 |
| --- | --- | --- |
| **安装后冷启动** | **29.1 ms** | 首版实测 41.2 ms，安装态热缓启动低至 29.1 ms |
| **50 次高速连切** | **4.48 ms / 张** | 后台异步邻图预解码 + LRU 缓存，切图零白屏 |
| **万张目录首图开图** | **33.1 ms** | 10,000 张图片目录异步增量枚举，首图即刻呈现 |
| **`/S` 静默安装** | **174.5 ms** | 纯原生自解压安装器，零 UAC 弹窗、秒级完成注册 |
| **便携版体积** | **1.57 MB** | `Portable.zip` 仅 1.57 MB（独立主程序 ~3.30 MB / 安装器 5.25 MB） |
| **运行时依赖与联网** | **0 Electron / 0 WebView / 0 遥测** | 纯原生 Win32 + Direct2D + WinRT，零外部运行库、零网络外发 |

## 核心特性

- **无框极简画布 & 双主题**：柔和深炭色（`#111111`）与冰晶蔚蓝浅色即时切换（`T`）；鼠标静止 1 秒自动淡出浮控胶囊，专注画面本身；支持 720px 半屏自适应布局。
- **擂台双图同步对比（`C`）**：锁定当前图守擂，与候选图左右 **100% 同步缩放与平移**；按 `1` 留左淘汰右、按 `2` 留右淘汰左并自动补位，摄影/设计挑图效率拉满。
- **无确认弹窗 + 栈式 `Ctrl+Z` 撤销**：`X` / `Delete` 乐观移入待清理队列、`F` 收藏、`R` / `Shift+R` 顺逆时针旋转，全程零弹窗打断，随时多步 `Ctrl+Z` 撤回；按 `Ctrl+Shift+Delete` 一次性安全送入 Windows 回收站。
- **随处可进的极简设置面板、12 项快捷键直录与实时状态微标（`Ctrl+,`）**：支持从顶栏齿轮图标、`Ctrl+,`、`Ctrl+K` 命令面板及系统托盘菜单随时进入设置，提供「快捷键 / 常规」双页签；**2 项全局热键 + 10 项看图与工作流热键共 12 项快捷键**全部支持点击键帽**按键直录自定义**（`Esc` 取消录制、`Backspace` 清空绑定），内置冲突保护、一键恢复默认，改键即时生效并实时同步至命令面板、右键菜单与托盘提示；全局热键旁实时展示 **已生效 / 已智能接管 / 未生效** 状态微标；常规页签一站式管理**关闭窗口默认最小化至系统托盘**、开机静默托盘自启、深浅主题、滚轮缩放/切图、汇报套壳默认背景、Windows 默认应用设置直达以及**实时后台托盘状态卡片**（支持一键「最小化到托盘试试」与「彻底退出后台」）。
- **关闭窗口默认常驻托盘 + 双层全局热键智能接管**：关闭主窗口时默认最小化至右下角系统托盘并自动释放高清位图与 GPU 纹理缓存（后台常驻仅占约 **15 MB** 内存），内置 **`TaskbarCreated` 托盘自恢复**机制，Windows 资源管理器重启后自动恢复托盘图标；全局截图热键采用 **`RegisterHotKey` + 轻量 `WH_KEYBOARD_LL` 双层架构**，当 `Alt+A` / `Alt+S` 被微信、QQ 等其他软件占用时自动启用冲突智能接管，确保随时随地一按即截。
- **自带多屏磁吸截屏体系（默认 `Alt+A`）与实时预览滚动长截图（`Alt+S`）**：轻托盘常驻、多屏 Per-Monitor V2 HiDPI 冻结、窗口与子控件智能磁吸、7×7 放大镜实时取色（`C` 键复制 `#RRGGBB`）、**6 件套矢量标注**（矩形 / 箭头 / 荧光笔 / 递增序号 / 马赛克与模糊 / 文字）、一秒「截即贴图」（`T` 键支持同时置顶多张浮窗）；**`Alt+S` 滚动长截图**配备**贴边实时缩略图预览窗**（智能吸附选区右侧/左镜，边滚边长、随时暂停或一键完成并复制/贴图/另存）、基于 **`WDA_EXCLUDEFROMCAPTURE`** 的抓屏隐身机制（引导框与预览窗零自拍污染），内置**平滑滚动静止等帧**状态机、**防抢焦点定向滚轮**以及**高梯度双向防误拼引擎**（支持**延迟底部拼接**、**大顶底栏与右侧滚动条轨自适应屏蔽防黑块**、**`position:sticky` 随滚动画原地刷新零重复拼接**，实测 **0px 吸顶误差**，支持最高 24,000 px 长图）。
- **五大高频工作流神技**：
  - **`O` 离线 Win11 原生 OCR**：直调系统 WinRT `Windows.Media.Ocr`，0 MB 额外模型、零联网，中英文框选即复制。
  - **`B` 高颜值汇报套壳**：CleanShot 风格圆角 + 柔和接触影 + 3 套大锤纯净留白背景（冰晶浅蓝 / 极简柔灰 / 纯瓷白），按 `B` 循环切换、回车直拷。
  - **`Ctrl+V` 粘贴即看 & `Ctrl+左键拖拽` 原生 OLE 拖出**：零落盘打开剪贴板图片，按住 `Ctrl` 直接把当前图拖进微信、飞书、PPT 或浏览器。
  - **`Ctrl+K` 0ms 全键盘命令面板**：支持中文 / 拼音首字母 / 英文极速检索；内置「去隐私 EXIF 复制纯净图」（剥离 GPS、相机与拍摄时间）与「`<1MB` 智能二分压缩导出」。
  - **擂台并排拼图 & 单页 PDF 1.4 导出**：一键生成带 `A / B / C / D` 标号的等高并排对比图，或直接导出规范单页 PDF 插入论文与汇报。
- **广泛原生格式支持**：`.jpg`、`.jpeg`、`.png`、`.webp`、`.bmp`、`.gif`、`.tif`、`.tiff`、`.ico`。

## 实景界面画廊

> 以下全部截图均来自 `v1.0.0` 真机实拍（使用脱敏演示图集，无任何后期合成）。

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/01-dark-main.png" alt="深炭主界面" />
      <p align="center"><strong>柔和深炭主画布</strong>（默认主题 · 浮控胶囊自动隐身）</p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/02-light-main.png" alt="冰晶浅色主界面" />
      <p align="center"><strong>冰晶蔚蓝浅色主题</strong>（按 <code>T</code> 一键瞬切）</p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/12-settings-hotkeys.png" alt="设置界面快捷键页签与全局热键实时状态微标" />
      <p align="center"><strong>设置 · 12 项快捷键直录（<code>Ctrl+,</code>）</strong> · 实时展示 <code>已生效 / 已智能接管</code> 状态微标</p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/14-settings-general-tray.png" alt="设置界面常规与后台托盘控制页" />
      <p align="center"><strong>设置 · 常规与后台托盘控制</strong> · 关闭默认驻留托盘（~15 MB）与实时状态卡片</p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/06-arena-compare.png" alt="擂台双图同步对比" />
      <p align="center"><strong>擂台双图同步对比（<code>C</code>）</strong> · <code>1</code>/<code>2</code> 秒速挑图</p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/07-screenshot-annotate.png" alt="Alt+A 磁吸截屏与 6 件套标注" />
      <p align="center"><strong><code>Alt+A</code> 多屏截图标注</strong> · 6 件套矢量标注 + 7×7 放大镜取色</p>
    </td>
  </tr>
  <tr>
    <td colspan="2" align="center">
      <img src="docs/screenshots/13-scroll-capture-live-preview.png" alt="Alt+S 滚动长截图贴边实时预览窗与防重影拼接" width="82%" />
      <p align="center"><strong><code>Alt+S</code> 滚动长截图贴边实时预览窗</strong> · 平滑滚动静止等帧 + 延迟底部拼接/滚动条轨屏蔽防黑块 + sticky 随滚动画原地刷新零重复（0px 吸顶误差）</p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/08-beautify-frame.png" alt="高颜值汇报套壳" />
      <p align="center"><strong>高颜值汇报套壳（<code>B</code>）</strong> · 3 套纯净留白背景</p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/09-ocr-overlay.png" alt="离线 Win11 原生 OCR" />
      <p align="center"><strong>离线 Win11 原生 OCR（<code>O</code>）</strong> · 中英文框选即复制</p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/10-collage-ab.png" alt="擂台 A/B 并排拼图" />
      <p align="center"><strong>擂台并排拼图</strong> · 自动 A/B 标号 + 单页 PDF 导出</p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/03-exif-drawer-clean.png" alt="EXIF 参数抽屉" />
      <p align="center"><strong>无级调宽 EXIF 抽屉（<code>I</code>）</strong> · 相机/镜头/曝光参数</p>
    </td>
  </tr>
  <tr>
    <td colspan="2" align="center">
      <img src="docs/screenshots/04-ctrlk-palette.png" alt="Ctrl+K 命令面板" width="76%" />
      <p align="center"><strong><code>Ctrl+K</code> 0ms 命令面板</strong> · 实时同步自定义快捷键帽</p>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/11-installer-ui.png" alt="纯原生零 UAC 安装向导" />
      <p align="center"><strong>纯原生双击安装器（5.25 MB）</strong> · 零 UAC / 随时 <code>Alt+A</code> 截屏</p>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/05-snap-720px.png" alt="720px 半屏自适应布局" width="320" />
      <p align="center"><strong>720px 半屏自适应布局</strong> · 顶栏齿轮设置按钮零溢出</p>
    </td>
  </tr>
</table>

## 下载与安装

前往 [GitHub Releases](https://github.com/XinHammer/dachui-photo/releases/latest) 获取最新双轨发行包：

### 方式一：纯原生双击安装器（推荐 · 零 UAC）

1. 下载 `DachuiPhotoViewer-Setup-v1.0.0-win64.exe`（5.25 MB）并双击运行。
2. 默认安装至 `%LocalAppData%\Programs\DachuiPhotoViewer`（无需管理员权限），自动创建开始菜单快捷方式、可选开机静默常驻托盘与桌面快捷方式，并注册 Windows 11 默认应用与右键菜单。
3. 支持自动化静默命令行：
   ```powershell
   # 静默安装（零弹窗，实测 ~174.5 ms）
   .\DachuiPhotoViewer-Setup-v1.0.0-win64.exe /S

   # 零残留静默卸载（也可在 Windows「设置 → 应用 → 已安装的应用」直接卸载）
   "%LocalAppData%\Programs\DachuiPhotoViewer\uninstall.exe" /UNINSTALL
   ```

### 方式二：绿色免安装便携版

1. 下载 `DachuiPhotoViewer-Portable-v1.0.0-win64.zip`（1.57 MB）解压即用，双击 `dachui-photo-viewer.exe` 直接看图。
2. 如需将便携版注册为系统默认看图软件与右键菜单，可运行压缩包内附带的脚本：
   ```powershell
   # 注册当前用户默认应用与右键菜单（纯 HKCU，零 UAC）
   powershell -ExecutionPolicy Bypass -File .\install.ps1 -OpenSettings

   # 彻底零残留卸载（清理 HKCU 注册表、开机自启项、配置与临时缓存）
   powershell -ExecutionPolicy Bypass -File .\uninstall.ps1
   ```

### SHA256 校验（`v1.0.0`）

```powershell
Get-FileHash .\DachuiPhotoViewer-Setup-v1.0.0-win64.exe -Algorithm SHA256
Get-FileHash .\DachuiPhotoViewer-Portable-v1.0.0-win64.zip -Algorithm SHA256
```

| 发行文件 | 体积 | SHA256 |
| --- | --- | --- |
| `DachuiPhotoViewer-Setup-v1.0.0-win64.exe` | 5.25 MB | `0ddade851d1e83c566c1fde0421ddef4e4dce7e62a616e36b1318defe202c326` |
| `DachuiPhotoViewer-Portable-v1.0.0-win64.zip` | 1.57 MB | `03b4115cd16599dd1995b95601d62c29ee72e48b661b7174829de30fd2f896af` |

## 快捷键一览与自定义

> 按下 **`Ctrl+,`**、点击主窗顶栏右上角**齿轮图标**、在 `Ctrl+K` 搜索「设置 / 快捷键」，或右键点击系统托盘「设置与快捷键…」，均可随处打开设置面板。下表中标注 **（可自定义）** 的 **12 项快捷键**（2 项全局热键 + 10 项看图与工作流热键）均支持点击键帽**按键直录改键**、冲突保护、一键恢复默认并实时同步命令面板与右键菜单。

### 全局热键（任意软件内即时生效 · `RegisterHotKey` + `WH_KEYBOARD_LL` 冲突智能接管）

| 默认快捷键 | 功能 |
| --- | --- |
| `Alt+A` | 区域截图与 6 件套矢量标注（支持冲突智能接管与设置页实时状态微标，可自定义） |
| `Alt+S` | 滚动长截图（贴边实时预览窗 + 平滑滚动静止等帧 + 延迟底部拼接、大顶底栏与右侧滚动条轨屏蔽防黑块 + sticky 随滚动画原地刷新零重复拼接 + 冲突智能接管，可自定义） |

### 主窗口看图与工作流

| 默认快捷键 | 功能 |
| --- | --- |
| `Ctrl+,` | 随处打开 / 关闭极简设置与快捷键自定义面板 |
| `←` / `→` / `A` / `D` / `PgUp` / `PgDn` | 上一张 / 下一张 |
| `滚轮` / `Shift+滚轮` | 光标中心丝滑缩放 / 滚轮切图（按 `W` 或在设置中互换默认模式） |
| `Space` / `0` / `1` | 适应窗口与 100% 原图切换 / 跳转 100% |
| `C` | 进入或退出「擂台双图同步对比」（擂台内按 `1` 留左、`2` 留右）（可自定义） |
| `O` | 离线 Windows 11 原生 OCR 识字，框选文字即复制（可自定义） |
| `B` | 高颜值汇报套壳，激活态再按切换 3 套留白背景、`Enter` 复制（可自定义） |
| `P` | 无框桌面图钉置顶模式，`[` / `]` 或 `Ctrl+滚轮` 调节透明度（可自定义） |
| `E` | 吸色取色准星，点击像素复制 `#RRGGBB`（可自定义） |
| `I` | 展开 / 收起右侧无级调宽 EXIF 抽屉（可自定义） |
| `F` | 收藏 / 取消收藏当前图（可自定义） |
| `R` / `Shift+R` | 顺时针（可自定义）/ 逆时针旋转 90° |
| `X` / `Delete` | 淘汰移出至待清理队列，零确认弹窗（`X` 可自定义） |
| `T` | 切换柔和深炭色 / 冰晶浅色外观（可自定义） |
| `Ctrl+Z` / `Ctrl+Shift+Delete` | 连续多步撤销 / 将待清理队列移入 Windows 回收站 |
| `Ctrl+C` / `Ctrl+V` / `Ctrl+S` | 复制图像 / 粘贴剪贴板图片即看 / 另存 PNG |
| `Ctrl+左键拖拽` | 原生 OLE 拖出当前图直发微信 / 飞书 / PPT |
| `Ctrl+O` / `Ctrl+Shift+O` | 打开图片文件 / 打开文件夹 |
| `Ctrl+K` | 0ms 命令面板（含设置入口、去隐私 EXIF 复制、`<1MB` 压缩、并排拼图、单页 PDF 等） |
| `Esc` | 逐层退出设置 / 命令面板 / 覆盖态或关闭窗口 |

### 截屏覆盖层快捷键

| 快捷键 | 功能 |
| --- | --- |
| `Enter` / `Ctrl+C` | 复制选区（含标注）到剪贴板并退出 |
| `T` | 截即贴图：生成独立无边框置顶贴图浮窗（支持同时置顶多张） |
| `B` / `O` | 截屏直接套壳复制 / 截屏直接触发离线 OCR |
| `C` | 复制当前光标处 7×7 放大镜 `#RRGGBB` 色号并退出 |
| `Ctrl+S` | 将当前选区另存为 PNG |
| `Ctrl+Z` / `Ctrl+Y` | 撤销 / 重做矢量标注 |
| `方向键` / `Shift+方向键` | 1px 精准微调选区位置 / 尺寸 |
| `Esc` | 取消截屏 |

## 命令行参数（CLI）

```powershell
# 直接打开指定图片或文件夹
dachui-photo-viewer.exe "C:\Pictures\sample.jpg"

# 以浅色外观启动并自动展开 EXIF 抽屉
dachui-photo-viewer.exe --theme light --exif "C:\Pictures\sample.jpg"

# 静默常驻系统托盘（随时响应 Alt+A 区域截屏 / Alt+S 滚动长截图）
dachui-photo-viewer.exe --tray

# 启动后直接打开设置与快捷键面板
dachui-photo-viewer.exe --settings

# 注册 / 注销当前用户（HKCU）默认应用与右键菜单
dachui-photo-viewer.exe --register
dachui-photo-viewer.exe --unregister
```

常用参数：`--theme <dark|light>`、`--width <px>`、`--height <px>`、`--zoom <scale>`、`--exif`、`--arena`、`--pin`、`--eyedropper`、`--palette`、`--settings`、`--settings-general`、`--tray`、`--isolated`。

## 从源码构建

环境要求：**Windows 10/11 x64** + **Rust 1.85+** + **Visual Studio Build Tools（Windows SDK）**（或通过 `DACHUI_LLVM_BIN` 使用 LLVM/GNU 回退）。

```powershell
# 克隆仓库
git clone https://github.com/XinHammer/dachui-photo.git
cd dachui-photo

# 直接使用 Cargo 运行单测与 Release 编译
cargo test --locked --bin dachui-photo-viewer
cargo build --release --locked --bin dachui-photo-viewer

# 或使用项目脚本自动构建（含自动工具链探测，产物输出至 dist/）
powershell -ExecutionPolicy Bypass -File .\build.ps1 -Test -Release

# 一键打包完整双轨发行产物（Setup.exe + Portable.zip + SHA256SUMS.txt）
powershell -ExecutionPolicy Bypass -File .\package-release.ps1
```

## 隐私与离线承诺

- **零联网、零遥测**：主程序与安装器均不包含任何 HTTP 客户端、埋点统计、广告 SDK 或自动联网上报逻辑；所有看图、截屏、标注、EXIF 解析、压缩与 OCR 均 100% 在本机离线完成。
- **零 UAC 与零残留**：安装器与注册逻辑完全运行在当前用户空间（`%LocalAppData%` + `HKCU`），卸载后不遗留注册表键值、计划任务或隐藏目录。

## 开源协议

本项目基于 [MIT License](LICENSE) 开源；第三方依赖版权与协议声明详见 [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt)。

---

<div align="center">
  Made with ❤️ by <strong>大锤 · 新大锤创新（XinHammer）</strong> · <a href="https://xinhammer.cn">https://xinhammer.cn</a>
</div>
