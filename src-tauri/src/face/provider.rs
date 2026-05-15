// 人脸识别提供者接口
//
// 定义人脸检测和识别的统一接口
// 本地实现（InsightFace）和云端实现都实现此 trait
//
// 设计决策：
// - 使用 async trait，因为云端调用是异步的
// - 返回结构化的 FaceDetection，包含位置和特征向量
// - compare 方法用于比较两个人脸是否为同一人

use async_trait::async_trait;

/// 检测到的人脸信息
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FaceDetection {
    pub bbox: BBox,                       // 人脸框位置
    pub confidence: f32,                  // 检测置信度（0.0 ~ 1.0）
    pub embedding: Option<Vec<f32>>,      // 512 维特征向量（用于识别）
}

/// 人脸框位置（像素坐标）
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BBox {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// 人脸识别提供者 trait
///
/// 所有人脸识别后端（本地/云端）都实现此接口
/// Phase 3 实现本地版本，Phase 6 实现云端版本
#[async_trait]
pub trait FaceProvider: Send + Sync {
    /// 检测图片中所有人脸
    ///
    /// # 参数
    /// - image_path: 图片文件路径
    ///
    /// # 返回
    /// - 检测到的人脸列表（可能为空）
    async fn detect(&self, image_path: &str) -> Result<Vec<FaceDetection>, FaceError>;

    /// 提取人脸特征向量
    ///
    /// # 参数
    /// - image_path: 图片文件路径
    /// - face: 已检测到的人脸信息
    ///
    /// # 返回
    /// - 512 维浮点特征向量
    async fn extract_embedding(&self, image_path: &str, face: &FaceDetection) -> Result<Vec<f32>, FaceError>;

    /// 比较两个特征向量的相似度
    ///
    /// # 返回
    /// - 相似度分数（0.0 ~ 1.0），大于 0.6 通常认为是同一人
    fn compare(&self, emb1: &[f32], emb2: &[f32]) -> f32;
}

/// 人脸识别错误类型
#[derive(Debug, thiserror::Error)]
pub enum FaceError {
    #[error("图片加载失败: {0}")]
    ImageLoadError(String),

    #[error("检测失败: {0}")]
    DetectionError(String),

    #[error("特征提取失败: {0}")]
    EmbeddingError(String),

    #[error("服务不可用: {0}")]
    ServiceUnavailable(String),

    #[error("API Key 无效")]
    InvalidApiKey,

    #[error("未知错误: {0}")]
    Unknown(String),
}

impl From<ort::Error> for FaceError {
    fn from(err: ort::Error) -> Self {
        FaceError::Unknown(format!("ONNX Runtime 错误: {}", err))
    }
}
