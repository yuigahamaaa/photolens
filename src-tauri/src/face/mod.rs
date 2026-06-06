// 人脸识别模块
//
// 架构：
// - provider.rs: FaceProvider trait（接口定义）
// - inference.rs: ONNX Runtime 推理引擎（检测 + 特征提取）
// - pipeline.rs: 人脸处理管线（检测 → 聚类 → 分组）
// - model_manager.rs: 模型文件管理
// - local.rs: 本地实现封装
// - cloud.rs: 云端 API 实现（Phase 6）

pub mod provider;
pub mod inference;
pub mod pipeline;
pub mod model_manager;
pub mod local;
pub mod cloud;
pub mod appearance;
