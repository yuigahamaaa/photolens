# PhotoLens 开发环境配置

TRIGGER when: 用户问到开发环境配置、换电脑搭建环境、如何安装依赖、环境报错等问题时触发
SKIP: 与环境配置无关的问题

## 项目概述

PhotoLens 是一个跨平台摄影师图片管理工具，技术栈：
- **前端**: React + TypeScript + Ant Design + Zustand
- **后端**: Rust (Tauri v2)
- **数据库**: SQLite (rusqlite bundled)
- **Python**: 人脸识别 sidecar (insightface)

## 环境要求

### 必需工具

| 工具 | 最低版本 | 安装方式 | 用途 |
|------|---------|---------|------|
| Node.js | >= 18.x | https://nodejs.org/ | 前端构建 |
| npm | >= 9.x | 随 Node.js 安装 | 包管理 |
| Rust | latest stable | https://rustup.rs/ | Tauri 后端编译 |
| Cargo | 随 Rust 安装 | rustup 自带 | Rust 包管理 |
| Python | >= 3.10 | https://python.org/ | 人脸识别 sidecar |
| pip | 随 Python 安装 | Python 自带 | Python 包管理 |

### 可选工具

| 工具 | 用途 |
|------|------|
| Git | 版本控制 |
| VS Code + rust-analyzer | Rust 开发 |
| VS Code + Tauri 插件 | Tauri 开发辅助 |

## 快速搭建步骤

### 1. 安装 Rust

```bash
# Windows: 下载 rustup-init.exe 运行
# 或者命令行：
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# 验证
rustc --version
cargo --version
```

### 2. 安装 Tauri 系统依赖

**Windows:**
- 安装 Microsoft Visual Studio 2022 Build Tools（**必须包含 C++ 桌面开发工作负载**）
  ```bash
  winget install Microsoft.VisualStudio.2022.BuildTools
  ```
  安装时选择「使用 C++ 的桌面开发」工作负载
- 安装 WebView2（Windows 10/11 自带）
- Rust 工具链必须使用 **MSVC** 版本（`stable-x86_64-pc-windows-msvc`）
  ```bash
  rustup default stable-x86_64-pc-windows-msvc
  ```

**macOS:**
```bash
xcode-select --install
```

**Linux (Ubuntu/Debian):**
```bash
sudo apt update
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget \
  file libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

### 3. 初始化项目

```bash
cd h:/code/photoManager

# 安装前端依赖
npm install

# 安装 Python 人脸识别依赖
cd python
pip install -r requirements.txt
cd ..
```

### 4. 运行开发模式

```bash
# 启动 Tauri 开发模式（自动编译 Rust + 启动前端热更新）
npm run tauri dev
```

### 5. 构建发布版

```bash
npm run tauri build
```

## 项目依赖说明

### Rust 依赖 (Cargo.toml)
- `tauri` - 桌面框架
- `serde` / `serde_json` - JSON 序列化
- `rusqlite` + `bundled` - SQLite（bundled 版本，无需额外安装 SQLite）
- `rawler` - RAW 照片解码
- `image` - 图片处理/缩略图（注意：版本需与 rawler 兼容，当前使用 0.24）
- `kamadak-exif` - EXIF 元数据读取
- `blake3` - 文件哈希
- `tokio` - 异步运行时
- `walkdir` - 目录遍历
- `trash` - 回收站
- `reqwest` - HTTP 客户端（NAS/云端）
- `keyring` - 系统密钥链
- `dirs` - 跨平台目录获取（用户主目录、数据目录等）
- `async-trait` - 异步 trait 支持（人脸识别接口）
- `winreg` - Windows 注册表访问（查询已安装程序，仅 Windows）

### 核心模块说明

#### app_finder 模块 (src/core/app_finder.rs)
跨平台查询系统中已安装的应用程序，用于"用其他软件打开"功能。
- **Windows**: 通过注册表查询（`HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall`）
- **macOS**: 通过 `/Applications` 目录查询
- **Linux**: 通过 `.desktop` 文件查询

API:
- `search_app(name)` - 按名称搜索已安装应用
- `find_app_path(name)` - 查找应用的可执行文件路径
- `list_all_apps()` - 获取所有已安装应用列表

特点：
- 运行时动态查询，不硬编码
- 进程生命周期内缓存（OnceLock）
- 支持中英文名称匹配

### React 依赖 (package.json)
- `react` / `react-dom` - UI 框架
- `react-router-dom` - 路由
- `antd` / `@ant-design/icons` - UI 组件库
- `zustand` - 状态管理
- `@tauri-apps/api` - Tauri 前端 API
- `react-virtuoso` - 虚拟滚动
- `dayjs` - 日期处理

### Python 依赖 (requirements.txt)
- `insightface` - 人脸识别
- `onnxruntime` - ONNX 推理引擎
- `opencv-python-headless` - 图像处理
- `numpy` - 数值计算

## NAS 备份

代码备份路径：`\\192.168.50.7\code\photoLens\`
每个 Phase 完成后备份一次。

## 常见问题

### Rust 编译慢
- 确保使用 `cargo build --release` 构建发布版
- 开发时用 `npm run tauri dev` 会自动增量编译

### SQLite 编译失败
- 使用 `rusqlite` 的 `bundled` 特性，无需额外安装 SQLite
- 如遇到编译错误，确保已安装 VS Build Tools 2022（含 C++ 工作负载）
- Rust 工具链必须使用 MSVC 版本（`stable-x86_64-pc-windows-msvc`）

### Python sidecar 启动失败
- 检查 Python 是否在 PATH 中
- 检查 pip 依赖是否安装完整：`pip install -r python/requirements.txt`

## 调试技巧

### 查看 Rust 日志
Tauri 应用运行时，Rust 端的日志会输出到终端（运行 `npm run tauri dev` 的窗口）。
使用 `log::info!()`, `log::error!()` 等宏输出调试信息。

### 常用调试命令
```bash
# 编译检查（不运行）
cd src-tauri && cargo check

# 运行开发模式（查看日志）
npm run tauri dev

# 清理重新编译
cd src-tauri && cargo clean && cargo build
```

### Windows 隐藏命令行窗口
```rust
use std::os::windows::process::CommandExt;
const CREATE_NO_WINDOW: u32 = 0x08000000;

std::process::Command::new("cmd")
    .args(["/C", "start", "", "filepath"])
    .creation_flags(CREATE_NO_WINDOW)
    .spawn()?;
```

### Tauri WebView2 报错
- Windows 10/11 通常自带 WebView2
- 如缺失，从 https://developer.microsoft.com/en-us/microsoft-edge/webview2/ 下载安装
