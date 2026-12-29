# 参与贡献 · Contributing to Dachui Photo

感谢你对 **大锤看图（Dachui Photo Viewer）** 的关注！欢迎提交 Bug 报告、功能建议与 Pull Request。

Thank you for your interest in contributing to **Dachui Photo Viewer**! Bug reports, feature ideas, and pull requests are all welcome.

## 开发环境要求 / Prerequisites

- **操作系统 / OS**: Windows 10 (1903+) 或 Windows 11 (x64)
- **Rust 工具链 / Toolchain**: Rust `1.85+`（`edition = "2024"`）
- **原生 SDK**: Visual Studio Build Tools（含 Windows 10/11 SDK），或配置 `DACHUI_LLVM_BIN` 使用 GNU/LLVM 回退编译（`build.ps1` 会自动探测）

## 本地构建与测试 / Local Build & Test

```powershell
# 1. 运行全部单元测试（使用锁定依赖版本）
cargo test --locked --bin dachui-photo-viewer

# 2. 代码格式与静态检查
cargo fmt --check
cargo clippy --locked --bin dachui-photo-viewer

# 3. 构建 Release 主程序（同时输出至 dist/dachui-photo-viewer.exe）
powershell -ExecutionPolicy Bypass -File .\build.ps1 -Test -Release

# 4. 构建完整双轨发行包（主程序 + 原生双击安装器 + 便携版 ZIP + SHA256SUMS.txt）
powershell -ExecutionPolicy Bypass -File .\package-release.ps1
```

## 项目架构速览 / Architecture Overview

| 模块 | 职责说明 |
| --- | --- |
| `src/main.rs` | Win32 主窗口消息循环、全局快捷键与托盘联动、CLI 参数解析 |
| `src/state.rs` | 纯逻辑状态机（目录导航、缩放/旋转/收藏、擂台对比、撤销栈、命令面板），与 Win32 解耦便于单测 |
| `src/renderer.rs` | Direct2D + DirectWrite 高帧率无框渲染管线、浮控胶囊与 EXIF 抽屉 |
| `src/engine.rs` | 异步后台预解码与 LRU 缓存引擎 |
| `src/capture.rs` | 多屏 HiDPI 截屏覆盖层、窗口/控件磁吸、多贴图浮窗与滚动长截图 |
| `src/annotate.rs` | 6 件套矢量标注（矩形 / 箭头 / 荧光笔 / 序号 / 马赛克 / 文字）与位图烘焙 |
| `src/imaging_ops.rs` | 汇报套壳、去隐私 EXIF、智能 `<1MB` 二分压缩、A/B 拼图与单页 PDF 1.4 导出 |
| `src/ocr.rs` | Windows 11 原生离线 WinRT OCR 引擎封装 |
| `src/exif.rs` | 轻量原生 EXIF 元数据解析 |
| `src/assoc.rs` | 零 UAC（纯 HKCU）系统默认应用与右键菜单注册/清理 |
| `src/config.rs` | 轻量 `%AppData%\DachuiPhotoViewer\config.json` 配置与开机自启管理 |
| `src/theme.rs` | 深炭 / 冰晶蔚蓝双主题色彩 Token 与圆角排版常量 |
| `src/tray.rs` / `src/win_ops.rs` | 系统托盘、文件对话框、剪贴板与原生 OLE 文件拖拽 |
| `src/installer_main.rs` | 纯原生零 UAC 双击安装器（内嵌主程序，支持 `/S` 与 `/UNINSTALL`） |

## 提交规范 / PR & Commit Guidelines

1. **保持零外发与轻量化**：不引入 Electron/WebView、不引入任何网络遥测或后台联网代码，新增依赖前请先在 Issue 讨论并确认协议兼容 MIT License。
2. **纯逻辑优先补单测**：修改 `state.rs`、`annotate.rs`、`imaging_ops.rs`、`assoc.rs`、`exif.rs` 等模块时，请补充对应单元测试并确保 `cargo test --locked --bin dachui-photo-viewer` 100% 通过。
3. **Commit 风格**：推荐使用 Conventional Commits（如 `feat: ...`、`fix: ...`、`perf: ...`、`docs: ...`、`refactor: ...`）。
4. **隐私与脱敏**：提交代码、测试样例与截图时，请勿包含真实个人路径、真实桌面截图或敏感元数据。

## 反馈问题 / Reporting Issues

提交 Bug Issue 时建议附带：
- Windows 版本号与显示器 DPI 缩放比例（如 100% / 125% / 150%）
- 软件版本号（如 `v1.0.0`）与安装方式（安装器版 / 便携版）
- 复现步骤与预期行为

## License

通过向本仓库提交贡献，即表示你同意你的代码按照本项目的 [MIT License](LICENSE) 进行授权。
