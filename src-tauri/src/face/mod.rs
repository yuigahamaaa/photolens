// 人脸识别抽象层
//
// 设计为可插拔架构：
// - provider.rs: 定义 FaceProvider trait（接口）
// - local.rs: 本地 InsightFace 实现（Phase 3）
// - cloud.rs: 云端 API 实现（Phase 6，付费功能）
//
// 当前为预留模块，Phase 3 实现具体逻辑

pub mod provider;
pub mod local;
pub mod cloud;
