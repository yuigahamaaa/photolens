# PhotoLens

跨平台摄影师图片管理工具，集成 RAW 解码、人脸识别与造型分组、版本链管理。

## 技术栈

- **前端**：React 19 + TypeScript + Ant Design + Zustand
- **后端**：Rust + Tauri 2.x
- **数据库**：SQLite（WAL 模式 + r2d2 连接池，最大 8 连接）
- **AI 推理**：ONNX Runtime（Windows 用 DirectML、macOS 用 CoreML 加速）
- **RAW 解码**：rawler

## 主要功能

- 照片导入与扫描（本地文件夹，支持递归）
- RAW 格式预览（RAW 文件预生成预览图，走 Tauri asset 协议流式传输）
- 人脸检测、识别与聚类
- 造型（Appearance）分组与项目拆分
- 照片版本链管理
- 缩略图按需生成
- CLI 命令行（AI Agent 集成）
- HTTP API 服务（带 Token 鉴权，供 Agent 调用）

## 平台支持

Windows、macOS、Linux。

## 开发

### 环境要求

- Node.js
- Rust（rustup，1.77.2+）
- 系统依赖见 [Tauri 官方文档](https://tauri.app/start/prerequisites/)

### 启动开发服务

```bash
npm install
npm run tauri dev
```

### 构建发布包

```bash
npm run tauri build
```

### 运行测试

```bash
# Rust 测试
cd src-tauri && cargo test --lib

# 前端类型检查
npm run typecheck
```

## 数据库约定

- WAL 日志模式，`synchronous=NORMAL`
- `busy_timeout=5000`，`foreign_keys=ON`，`cache_size=-64MB`
- 通过 `r2d2` 连接池管理连接（`max_size=8`），替代全局互斥锁
- 统一使用 `get_conn` 辅助函数获取连接

## 许可证

[MIT](./LICENSE)
