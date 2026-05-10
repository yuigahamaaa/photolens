// 本地人脸识别实现
// 使用 InsightFace + ONNX Runtime 通过 Python sidecar 进行人脸检测
//
// 通信协议：JSON over stdin/stdout
// Python sidecar 进程由 Rust 启动和管理
//
// 当前为预留模块，Phase 3 实现完整逻辑

// Phase 3 实现时会包含：
// - Python sidecar 进程管理
// - JSON 协议序列化/反序列化
// - 人脸检测和特征提取
// - 自动聚类分组
