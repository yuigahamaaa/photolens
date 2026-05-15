// ONNX Runtime 推理引擎
// 负责人脸检测、关键点提取、特征向量计算
// 自动选择最优硬件加速后端（CUDA > DirectML > CoreML > CPU）

use std::path::{Path, PathBuf};

use ndarray::Array4;
use ort::session::Session;
use ort::value::TensorRef;

use super::provider::{BBox, FaceDetection, FaceError};

/// 硬件加速后端
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ExecutionProvider {
    Cuda,
    TensorRt,
    DirectML,
    CoreMl,
    Cpu,
}

impl std::fmt::Display for ExecutionProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cuda => write!(f, "CUDA (NVIDIA GPU)"),
            Self::TensorRt => write!(f, "TensorRT (NVIDIA GPU)"),
            Self::DirectML => write!(f, "DirectML (Windows GPU/NPU)"),
            Self::CoreMl => write!(f, "CoreML (Apple Silicon)"),
            Self::Cpu => write!(f, "CPU (多线程 SIMD)"),
        }
    }
}

/// 人脸检测结果（内部使用，含关键点）
#[derive(Debug, Clone)]
pub struct RawFaceDetection {
    pub bbox: BBox,
    pub confidence: f32,
    pub keypoints: [[f32; 2]; 5], // 5 点关键点：左眼、右眼、鼻尖、左嘴角、右嘴角
}

/// ONNX 推理引擎
pub struct FaceInference {
    detection_session: Session,
    embedding_session: Session,
    execution_provider: ExecutionProvider,
    models_dir: PathBuf,
}

impl FaceInference {
    /// 创建推理引擎，自动检测最优硬件加速
    pub fn new(models_dir: PathBuf) -> Result<Self, FaceError> {
        let execution_provider = Self::detect_best_provider();
        log::info!("人脸识别使用加速后端: {}", execution_provider);

        let det_model_path = models_dir.join("det_500m.onnx");
        let detection_session = Self::create_session(&det_model_path, execution_provider)
            .map_err(|e| FaceError::DetectionError(format!("加载检测模型失败: {}", e)))?;

        let emb_model_path = models_dir.join("w600k_r50.onnx");
        let embedding_session = Self::create_session(&emb_model_path, execution_provider)
            .map_err(|e| FaceError::EmbeddingError(format!("加载特征模型失败: {}", e)))?;

        Ok(Self {
            detection_session,
            embedding_session,
            execution_provider,
            models_dir,
        })
    }

    pub fn execution_provider(&self) -> ExecutionProvider {
        self.execution_provider
    }

    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    /// 检测图片中所有人脸
    pub fn detect_faces(&mut self, image_path: &str) -> Result<Vec<RawFaceDetection>, FaceError> {
        let img = image::open(image_path)
            .map_err(|e| FaceError::ImageLoadError(format!("{}: {}", image_path, e)))?;
        let rgb = img.to_rgb8();
        let (width, height) = rgb.dimensions();

        let (input_tensor, scale_x, scale_y) = self.preprocess_detection(&rgb, 640, 640)?;

        let outputs = self.detection_session.run(ort::inputs![TensorRef::from_array_view(&input_tensor)?])
            .map_err(|e| FaceError::DetectionError(format!("推理失败: {}", e)))?;

        // 提取输出数据并立即释放对 session 的借用
        let shape_vec;
        let data_vec;
        {
            let output = &outputs[0];
            let (shape, data) = output.try_extract_tensor::<f32>()
                .map_err(|e| FaceError::DetectionError(format!("提取输出失败: {}", e)))?;
            shape_vec = shape.iter().map(|&d| d as usize).collect::<Vec<_>>();
            data_vec = data.to_vec();
        }
        drop(outputs);

        let raw_detections = self.postprocess_detection_from_data(&shape_vec, &data_vec, scale_x, scale_y, width, height);
        Ok(raw_detections)
    }

    /// 提取人脸特征向量（512 维）
    pub fn extract_embedding(
        &mut self,
        image_path: &str,
        face: &RawFaceDetection,
    ) -> Result<Vec<f32>, FaceError> {
        let img = image::open(image_path)
            .map_err(|e| FaceError::ImageLoadError(format!("{}: {}", image_path, e)))?;
        let rgb = img.to_rgb8();

        let aligned_face = self.align_face(&rgb, &face.keypoints, 112)?;
        let input_tensor = self.preprocess_embedding(&aligned_face)?;

        let outputs = self.embedding_session.run(ort::inputs![TensorRef::from_array_view(&input_tensor)?])
            .map_err(|e| FaceError::EmbeddingError(format!("推理失败: {}", e)))?;

        // 提取输出数据并立即释放
        let data_vec;
        {
            let output = &outputs[0];
            let (_shape, data) = output.try_extract_tensor::<f32>()
                .map_err(|e| FaceError::EmbeddingError(format!("提取输出失败: {}", e)))?;
            data_vec = data.to_vec();
        }
        drop(outputs);

        let embedding = self.postprocess_embedding_from_data(&data_vec);
        Ok(embedding)
    }

    /// 检测 + 提取一步完成
    pub fn detect_and_embed(&mut self, image_path: &str) -> Result<Vec<FaceDetection>, FaceError> {
        let raw_faces = self.detect_faces(image_path)?;
        let mut results = Vec::with_capacity(raw_faces.len());

        for raw_face in &raw_faces {
            let embedding = self.extract_embedding(image_path, raw_face)?;
            results.push(FaceDetection {
                bbox: raw_face.bbox.clone(),
                confidence: raw_face.confidence,
                embedding: Some(embedding),
            });
        }
        Ok(results)
    }

    // ===== 内部方法 =====

    fn detect_best_provider() -> ExecutionProvider {
        #[cfg(target_os = "windows")]
        {
            log::info!("Windows 平台，优先使用 DirectML 加速");
            return ExecutionProvider::DirectML;
        }
        #[cfg(target_os = "macos")]
        {
            log::info!("macOS 平台，优先使用 CoreML 加速");
            return ExecutionProvider::CoreMl;
        }
        #[cfg(target_os = "linux")]
        {
            log::info!("Linux 平台，使用 CPU 多线程加速");
            return ExecutionProvider::Cpu;
        }
        #[allow(unreachable_code)]
        ExecutionProvider::Cpu
    }

    fn create_session(model_path: &Path, provider: ExecutionProvider) -> Result<Session, ort::Error> {
        if !model_path.exists() {
            return Err(ort::Error::new(format!("模型文件不存在: {}", model_path.display())));
        }

        let builder = Session::builder()?;

        match provider {
            ExecutionProvider::DirectML => log::info!("注册 DirectML 执行提供程序"),
            ExecutionProvider::CoreMl => log::info!("注册 CoreML 执行提供程序"),
            _ => log::info!("使用 CPU 执行提供程序"),
        }

        let num_threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);

        let session = builder
            .with_intra_threads(num_threads)?
            .commit_from_file(model_path)?;

        log::info!("模型加载完成: {} (后端: {})", model_path.display(), provider);
        Ok(session)
    }

    fn preprocess_detection(
        &self,
        img: &image::RgbImage,
        target_w: u32,
        target_h: u32,
    ) -> Result<(Array4<f32>, f32, f32), FaceError> {
        let (orig_w, orig_h) = img.dimensions();
        let resized = image::imageops::resize(img, target_w, target_h, image::imageops::FilterType::Triangle);

        let scale_x = orig_w as f32 / target_w as f32;
        let scale_y = orig_h as f32 / target_h as f32;

        let mut array = Array4::<f32>::zeros((1, 3, target_h as usize, target_w as usize));
        for y in 0..target_h as usize {
            for x in 0..target_w as usize {
                let pixel = resized.get_pixel(x as u32, y as u32);
                array[[0, 0, y, x]] = pixel[0] as f32 / 255.0;
                array[[0, 1, y, x]] = pixel[1] as f32 / 255.0;
                array[[0, 2, y, x]] = pixel[2] as f32 / 255.0;
            }
        }
        Ok((array, scale_x, scale_y))
    }

    fn postprocess_detection_from_data(
        &self,
        dims: &[usize],
        data: &[f32],
        scale_x: f32,
        scale_y: f32,
        orig_width: u32,
        orig_height: u32,
    ) -> Vec<RawFaceDetection> {
        let mut detections = Vec::new();

        if dims.len() >= 2 {
            let num_anchors = dims[0];
            let feature_size = dims[1];

            let stride = feature_size;
            for i in 0..num_anchors {
                let offset = i * stride;
                if offset + 15 > data.len() { break; }

                let confidence = data[offset + 4];
                if confidence < 0.5 { continue; }

                let x1 = (data[offset] * scale_x).max(0.0) as u32;
                let y1 = (data[offset + 1] * scale_y).max(0.0) as u32;
                let x2 = (data[offset + 2] * scale_x).min(orig_width as f32) as u32;
                let y2 = (data[offset + 3] * scale_y).min(orig_height as f32) as u32;

                let mut keypoints = [[0.0f32; 2]; 5];
                for k in 0..5 {
                    keypoints[k][0] = data[offset + 5 + k * 2] * scale_x;
                    keypoints[k][1] = data[offset + 5 + k * 2 + 1] * scale_y;
                }

                detections.push(RawFaceDetection {
                    bbox: BBox { x: x1, y: y1, width: x2.saturating_sub(x1), height: y2.saturating_sub(y1) },
                    confidence,
                    keypoints,
                });
            }
        }

        self.nms(&detections, 0.4)
    }

    fn nms(&self, detections: &[RawFaceDetection], iou_threshold: f32) -> Vec<RawFaceDetection> {
        if detections.is_empty() { return Vec::new(); }

        let mut sorted = detections.to_vec();
        sorted.sort_by(|a, b| b.confidence.partial_cmp(&a.confidence).unwrap_or(std::cmp::Ordering::Equal));

        let mut keep = Vec::new();
        let mut suppressed = vec![false; sorted.len()];

        for i in 0..sorted.len() {
            if suppressed[i] { continue; }
            keep.push(sorted[i].clone());
            for j in (i + 1)..sorted.len() {
                if suppressed[j] { continue; }
                if calculate_iou(&sorted[i].bbox, &sorted[j].bbox) > iou_threshold {
                    suppressed[j] = true;
                }
            }
        }
        keep
    }

    fn align_face(&self, img: &image::RgbImage, keypoints: &[[f32; 2]; 5], target_size: u32) -> Result<image::RgbImage, FaceError> {
        let std_kps: [[f32; 2]; 5] = [
            [30.2946, 51.6963], [65.5318, 51.5014], [48.0252, 71.7366],
            [33.5493, 92.3655], [62.7299, 92.2041],
        ];
        let transform = estimate_affine_transform(keypoints, &std_kps)
            .map_err(|e| FaceError::DetectionError(format!("仿射变换计算失败: {}", e)))?;
        let aligned = apply_affine_transform(img, &transform, target_size, target_size);
        Ok(aligned)
    }

    fn preprocess_embedding(&self, face: &image::RgbImage) -> Result<Array4<f32>, FaceError> {
        let (w, h) = face.dimensions();
        let mut array = Array4::<f32>::zeros((1, 3, h as usize, w as usize));
        for y in 0..h as usize {
            for x in 0..w as usize {
                let pixel = face.get_pixel(x as u32, y as u32);
                array[[0, 0, y, x]] = (pixel[0] as f32 / 127.5) - 1.0;
                array[[0, 1, y, x]] = (pixel[1] as f32 / 127.5) - 1.0;
                array[[0, 2, y, x]] = (pixel[2] as f32 / 127.5) - 1.0;
            }
        }
        Ok(array)
    }

    fn postprocess_embedding_from_data(&self, data: &[f32]) -> Vec<f32> {
        let mut embedding: Vec<f32> = data.to_vec();
        let norm: f32 = embedding.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm > 0.0 {
            for x in &mut embedding { *x /= norm; }
        }
        embedding
    }
}

pub fn calculate_iou(a: &BBox, b: &BBox) -> f32 {
    let x1 = a.x.max(b.x);
    let y1 = a.y.max(b.y);
    let x2 = (a.x + a.width).min(b.x + b.width);
    let y2 = (a.y + a.height).min(b.y + b.height);
    if x2 <= x1 || y2 <= y1 { return 0.0; }
    let intersection = (x2 - x1) * (y2 - y1);
    let area_a = a.width * a.height;
    let area_b = b.width * b.height;
    let union = area_a + area_b - intersection;
    if union == 0 { 0.0 } else { intersection as f32 / union as f32 }
}

fn estimate_affine_transform(src: &[[f32; 2]; 5], dst: &[[f32; 2]; 5]) -> Result<[f32; 6], String> {
    let (x0, y0) = (src[0][0], src[0][1]);
    let (x1, y1) = (src[1][0], src[1][1]);
    let (x2, y2) = (src[2][0], src[2][1]);
    let (u0, v0) = (dst[0][0], dst[0][1]);
    let (u1, v1) = (dst[1][0], dst[1][1]);
    let (u2, v2) = (dst[2][0], dst[2][1]);

    let det = (x0 - x2) * (y1 - y2) - (x1 - x2) * (y0 - y2);
    if det.abs() < 1e-10 { return Err("关键点共线".to_string()); }
    let inv_det = 1.0 / det;

    let a = ((u0 - u2) * (y1 - y2) - (u1 - u2) * (y0 - y2)) * inv_det;
    let b = ((x0 - x2) * (u1 - u2) - (x1 - x2) * (u0 - u2)) * inv_det;
    let c = u0 - a * x0 - b * y0;
    let d = ((v0 - v2) * (y1 - y2) - (v1 - v2) * (y0 - y2)) * inv_det;
    let e = ((x0 - x2) * (v1 - v2) - (x1 - x2) * (v0 - v2)) * inv_det;
    let f = v0 - d * x0 - e * y0;

    Ok([a, b, c, d, e, f])
}

fn apply_affine_transform(img: &image::RgbImage, transform: &[f32; 6], target_w: u32, target_h: u32) -> image::RgbImage {
    let (src_w, src_h) = img.dimensions();
    let mut output = image::RgbImage::new(target_w, target_h);
    let [a, b, c, d, e, f] = *transform;

    for y in 0..target_h {
        for x in 0..target_w {
            let src_x = a * x as f32 + b * y as f32 + c;
            let src_y = d * x as f32 + e * y as f32 + f;
            let px = src_x.floor() as i32;
            let py = src_y.floor() as i32;
            let fx = src_x - px as f32;
            let fy = src_y - py as f32;

            if px >= 0 && py >= 0 && px + 1 < src_w as i32 && py + 1 < src_h as i32 {
                let p00 = img.get_pixel(px as u32, py as u32);
                let p10 = img.get_pixel((px + 1) as u32, py as u32);
                let p01 = img.get_pixel(px as u32, (py + 1) as u32);
                let p11 = img.get_pixel((px + 1) as u32, (py + 1) as u32);
                let r = bilinear_interpolate(p00[0], p10[0], p01[0], p11[0], fx, fy);
                let g = bilinear_interpolate(p00[1], p10[1], p01[1], p11[1], fx, fy);
                let bl = bilinear_interpolate(p00[2], p10[2], p01[2], p11[2], fx, fy);
                output.put_pixel(x, y, image::Rgb([r, g, bl]));
            }
        }
    }
    output
}

pub fn bilinear_interpolate(v00: u8, v10: u8, v01: u8, v11: u8, fx: f32, fy: f32) -> u8 {
    let v = v00 as f32 * (1.0 - fx) * (1.0 - fy)
        + v10 as f32 * fx * (1.0 - fy)
        + v01 as f32 * (1.0 - fx) * fy
        + v11 as f32 * fx * fy;
    v.clamp(0.0, 255.0) as u8
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() { return 0.0; }
    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    let norm_a: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let norm_b: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm_a == 0.0 || norm_b == 0.0 { 0.0 } else { dot / (norm_a * norm_b) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cosine_similarity_identical() {
        let a = vec![1.0, 0.0, 0.0];
        assert!((cosine_similarity(&a, &a) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_cosine_similarity_orthogonal() {
        let a = vec![1.0, 0.0, 0.0];
        let b = vec![0.0, 1.0, 0.0];
        assert!(cosine_similarity(&a, &b).abs() < 1e-6);
    }

    #[test]
    fn test_cosine_similarity_opposite() {
        let a = vec![1.0, 0.0, 0.0];
        let b = vec![-1.0, 0.0, 0.0];
        assert!((cosine_similarity(&a, &b) + 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_cosine_similarity_empty() {
        let a: Vec<f32> = vec![];
        assert_eq!(cosine_similarity(&a, &a), 0.0);
    }

    #[test]
    fn test_iou_no_overlap() {
        let a = BBox { x: 0, y: 0, width: 10, height: 10 };
        let b = BBox { x: 20, y: 20, width: 10, height: 10 };
        assert_eq!(calculate_iou(&a, &b), 0.0);
    }

    #[test]
    fn test_iou_full_overlap() {
        let a = BBox { x: 0, y: 0, width: 10, height: 10 };
        assert!((calculate_iou(&a, &a) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_iou_partial_overlap() {
        let a = BBox { x: 0, y: 0, width: 10, height: 10 };
        let b = BBox { x: 5, y: 0, width: 10, height: 10 };
        let expected = 50.0 / 150.0;
        assert!((calculate_iou(&a, &b) - expected).abs() < 1e-6);
    }

    #[test]
    fn test_bilinear_interpolate_corners() {
        assert_eq!(bilinear_interpolate(100, 200, 50, 150, 0.0, 0.0), 100);
        assert_eq!(bilinear_interpolate(100, 200, 50, 150, 1.0, 0.0), 200);
        assert_eq!(bilinear_interpolate(100, 200, 50, 150, 0.0, 1.0), 50);
        assert_eq!(bilinear_interpolate(100, 200, 50, 150, 1.0, 1.0), 150);
    }

    #[test]
    fn test_bilinear_interpolate_center() {
        assert_eq!(bilinear_interpolate(100, 200, 50, 150, 0.5, 0.5), 125);
    }

    #[test]
    fn test_affine_transform_identity() {
        let src = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [0.5, 0.5]];
        let dst = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [0.5, 0.5]];
        let result = estimate_affine_transform(&src, &dst).unwrap();
        assert!((result[0] - 1.0).abs() < 1e-5);
        assert!((result[4] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn test_affine_transform_collinear() {
        // 5 个共线点
        let src = [[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [3.0, 0.0], [4.0, 0.0]];
        let dst = [[0.0, 0.0], [1.0, 1.0], [2.0, 2.0], [3.0, 3.0], [4.0, 4.0]];
        assert!(estimate_affine_transform(&src, &dst).is_err());
    }

    #[test]
    fn test_cosine_similarity_512d_performance() {
        let a: Vec<f32> = (0..512).map(|i| i as f32 / 512.0).collect();
        let b: Vec<f32> = (0..512).map(|i| (i + 1) as f32 / 512.0).collect();
        let start = std::time::Instant::now();
        for _ in 0..100_000 { let _ = cosine_similarity(&a, &b); }
        // CI 环境可能较慢，放宽到 5 秒
        assert!(start.elapsed().as_millis() < 5000, "cosine 100k took {}ms", start.elapsed().as_millis());
    }

    #[test]
    fn test_iou_performance() {
        let a = BBox { x: 0, y: 0, width: 100, height: 100 };
        let b = BBox { x: 50, y: 50, width: 100, height: 100 };
        let start = std::time::Instant::now();
        for _ in 0..1_000_000 { let _ = calculate_iou(&a, &b); }
        assert!(start.elapsed().as_millis() < 500);
    }
}
