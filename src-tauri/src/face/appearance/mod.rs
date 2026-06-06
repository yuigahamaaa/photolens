// 人物外观识别模块（Phase 1）
//
// 核心思路：造型组（Appearance Group）优先，人脸作为辅助证据
//
// Phase 1 实现：
// - detector.rs: 人物区域检测（基于人脸 bbox 扩展 + 无脸回退）
// - color_histogram.rs: 颜色直方图外观特征提取
// - pipeline.rs: 外观聚类管线
//
// Phase 2 升级：
// - 替换 detector 为 YOLOv8n 人物检测
// - 替换 color_histogram 为 OSNet 深度外观特征

pub mod detector;
pub mod color_histogram;
pub mod pipeline;
