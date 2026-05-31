// ONNX Runtime 推理引擎
// SCRFD 多尺度人脸检测 + ArcFace 特征提取
// 自动选择最优硬件加速后端

use std::path::{Path, PathBuf};

use ndarray::Array4;
use ort::session::Session;
use ort::value::TensorRef;

use super::provider::{BBox, FaceDetection, FaceError};

/// 硬件加速后端
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ExecutionProvider {
    DirectMlNpu,   // AMD NPU (XDNA) via DirectML
    DirectMlGpu,   // AMD/Intel GPU via DirectML
    Cuda,           // NVIDIA GPU
    TensorRt,       // NVIDIA GPU (optimized)
    CoreMl,         // Apple Silicon
    Cpu,            // CPU 多线程
}

impl std::fmt::Display for ExecutionProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DirectMlNpu => write!(f, "DirectML NPU (AMD XDNA)"),
            Self::DirectMlGpu => write!(f, "DirectML GPU (AMD Radeon)"),
            Self::Cuda => write!(f, "CUDA (NVIDIA GPU)"),
            Self::TensorRt => write!(f, "TensorRT (NVIDIA GPU)"),
            Self::CoreMl => write!(f, "CoreML (Apple Silicon)"),
            Self::Cpu => write!(f, "CPU (16 线程 SIMD)"),
        }
    }
}

/// 人脸检测结果（内部使用，含关键点）
#[derive(Debug, Clone)]
pub struct RawFaceDetection {
    pub bbox: BBox,
    pub confidence: f32,
    pub keypoints: [[f32; 2]; 5],
}

/// ONNX 推理引擎
pub struct FaceInference {
    detection_session: Session,
    embedding_session: Session,
    execution_provider: ExecutionProvider,
}

impl FaceInference {
    pub fn new(models_dir: PathBuf) -> Result<Self, FaceError> {
        let execution_provider = Self::detect_best_provider();
        log::info!("人脸识别使用加速后端: {}", execution_provider);

        let det_path = models_dir.join("det_10g.onnx");
        let detection_session = Self::create_session(&det_path)
            .map_err(|e| FaceError::DetectionError(format!("加载检测模型失败: {}", e)))?;

        let emb_path = models_dir.join("w600k_r50.onnx");
        let embedding_session = Self::create_session(&emb_path)
            .map_err(|e| FaceError::EmbeddingError(format!("加载特征模型失败: {}", e)))?;

        Ok(Self { detection_session, embedding_session, execution_provider })
    }

    pub fn execution_provider(&self) -> ExecutionProvider { self.execution_provider }

    /// 检测图片中所有人脸
    pub fn detect_faces(&mut self, image_path: &str) -> Result<Vec<RawFaceDetection>, FaceError> {
        let img = image::open(image_path)
            .map_err(|e| FaceError::ImageLoadError(format!("{}: {}", image_path, e)))?;
        let rgb = img.to_rgb8();
        let (orig_w, orig_h) = rgb.dimensions();

        // 使用 640x640 输入
        let input_size = 640u32;
        let resized = image::imageops::resize(&rgb, input_size, input_size, image::imageops::FilterType::Triangle);
        let scale_x = orig_w as f32 / input_size as f32;
        let scale_y = orig_h as f32 / input_size as f32;

        // BGR + 均值减法预处理
        let input_tensor = self.preprocess_bgr_mean(&resized, input_size);

        let outputs = self.detection_session
            .run(ort::inputs![TensorRef::from_array_view(&input_tensor)?])
            .map_err(|e| FaceError::DetectionError(format!("推理失败: {}", e)))?;

        // 提取所有输出数据
        let mut out_data: Vec<(Vec<usize>, Vec<f32>)> = Vec::new();
        for i in 0..9 {
            let (shape, data) = outputs[i].try_extract_tensor::<f32>()
                .map_err(|e| FaceError::DetectionError(format!("提取输出{}失败: {}", i, e)))?;
            let dims: Vec<usize> = shape.iter().map(|&d| d as usize).collect();
            out_data.push((dims, data.to_vec()));
        }
        drop(outputs);

        // SCRFD 多尺度输出: [scores_x3, bboxes_x3, kps_x3]
        // strides: 8, 16, 32; 每个位置 2 个 anchor
        let strides = [8usize, 16, 32];
        let anchors_per_pos = 2usize;
        let conf_threshold = 0.35f32;
        let min_face_size = 10u32;

        let mut all_detections = Vec::new();

        for si in 0..3 {
            let stride = strides[si];
            let scores = &out_data[si].1;     // [N, 1]
            let bboxes = &out_data[si + 3].1; // [N, 4]
            let kps = &out_data[si + 6].1;    // [N, 10]

            let feat_h = input_size as usize / stride;
            let feat_w = input_size as usize / stride;
            let num_positions = feat_h * feat_w;

            // 生成 anchor 中心: 每个位置 2 个 anchor
            for pos in 0..num_positions {
                let gy = pos / feat_w;
                let gx = pos % feat_w;
                let cx = (gx as f32 + 0.5) * stride as f32;
                let cy = (gy as f32 + 0.5) * stride as f32;

                for a in 0..anchors_per_pos {
                    let idx = pos * anchors_per_pos + a;
                    if idx >= scores.len() { break; }

                    let score = scores[idx];
                    if score < conf_threshold { continue; }

                    let off = idx * 4;
                    if off + 4 > bboxes.len() { break; }
                    let dx1 = bboxes[off];
                    let dy1 = bboxes[off + 1];
                    let dx2 = bboxes[off + 2];
                    let dy2 = bboxes[off + 3];

                    // 在 640x640 坐标系下计算 bbox
                    let bx1 = (cx - dx1 * stride as f32).max(0.0);
                    let by1 = (cy - dy1 * stride as f32).max(0.0);
                    let bx2 = (cx + dx2 * stride as f32).min(input_size as f32);
                    let by2 = (cy + dy2 * stride as f32).min(input_size as f32);

                    // 过滤太小的检测（在 640 坐标系下判断）
                    let face_w_640 = bx2 - bx1;
                    let face_h_640 = by2 - by1;
                    if face_w_640 < min_face_size as f32 || face_h_640 < min_face_size as f32 { continue; }

                    // 映射回原图坐标
                    let x1 = (bx1 * scale_x) as u32;
                    let y1 = (by1 * scale_y) as u32;
                    let x2 = (bx2 * scale_x).min(orig_w as f32) as u32;
                    let y2 = (by2 * scale_y).min(orig_h as f32) as u32;

                    let koff = idx * 10;
                    let mut keypoints = [[0.0f32; 2]; 5];
                    if koff + 10 <= kps.len() {
                        for k in 0..5 {
                            keypoints[k][0] = (cx + kps[koff + k * 2] * stride as f32) * scale_x;
                            keypoints[k][1] = (cy + kps[koff + k * 2 + 1] * stride as f32) * scale_y;
                        }
                    }

                    all_detections.push(RawFaceDetection {
                        bbox: BBox { x: x1, y: y1, width: x2.saturating_sub(x1), height: y2.saturating_sub(y1) },
                        confidence: score,
                        keypoints,
                    });
                }
            }
        }

        let result = self.nms(&all_detections, 0.4);
        log::info!("检测到 {} 张人脸 (原始 {} 个候选)", result.len(), all_detections.len());
        Ok(result)
    }

    /// 提取人脸特征向量（512 维）
    pub fn extract_embedding(&mut self, image_path: &str, face: &RawFaceDetection) -> Result<Vec<f32>, FaceError> {
        let img = image::open(image_path)
            .map_err(|e| FaceError::ImageLoadError(format!("{}: {}", image_path, e)))?;
        let rgb = img.to_rgb8();

        let aligned = self.align_face(&rgb, &face.keypoints, 112)?;
        let input_tensor = self.preprocess_embedding_norm(&aligned);

        let outputs = self.embedding_session
            .run(ort::inputs![TensorRef::from_array_view(&input_tensor)?])
            .map_err(|e| FaceError::EmbeddingError(format!("推理失败: {}", e)))?;

        let (_shape, data) = outputs[0].try_extract_tensor::<f32>()
            .map_err(|e| FaceError::EmbeddingError(format!("提取输出失败: {}", e)))?;
        let mut embedding: Vec<f32> = data.to_vec();
        drop(outputs);

        // L2 归一化
        let norm: f32 = embedding.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm > 0.0 { for x in &mut embedding { *x /= norm; } }
        Ok(embedding)
    }

    /// 检测 + 提取一步完成（共享已加载的图片，避免重复 IO）
    pub fn detect_and_embed(&mut self, image_path: &str) -> Result<Vec<FaceDetection>, FaceError> {
        let img = image::open(image_path)
            .map_err(|e| FaceError::ImageLoadError(format!("{}: {}", image_path, e)))?;
        let rgb = img.to_rgb8();
        let (orig_w, orig_h) = rgb.dimensions();

        let input_size = 640u32;
        let resized = image::imageops::resize(&rgb, input_size, input_size, image::imageops::FilterType::Triangle);
        let scale_x = orig_w as f32 / input_size as f32;
        let scale_y = orig_h as f32 / input_size as f32;

        let input_tensor = self.preprocess_bgr_mean(&resized, input_size);

        let outputs = self.detection_session
            .run(ort::inputs![TensorRef::from_array_view(&input_tensor)?])
            .map_err(|e| FaceError::DetectionError(format!("推理失败: {}", e)))?;

        let mut out_data: Vec<(Vec<usize>, Vec<f32>)> = Vec::new();
        for i in 0..9 {
            let (shape, data) = outputs[i].try_extract_tensor::<f32>()
                .map_err(|e| FaceError::DetectionError(format!("提取输出{}失败: {}", i, e)))?;
            let dims: Vec<usize> = shape.iter().map(|&d| d as usize).collect();
            out_data.push((dims, data.to_vec()));
        }
        drop(outputs);

        let strides = [8usize, 16, 32];
        let anchors_per_pos = 2usize;
        let conf_threshold = 0.35f32;
        let min_face_size = 10u32;

        let mut all_detections = Vec::new();

        for si in 0..3 {
            let stride = strides[si];
            let scores = &out_data[si].1;
            let bboxes = &out_data[si + 3].1;
            let kps = &out_data[si + 6].1;

            let feat_h = input_size as usize / stride;
            let feat_w = input_size as usize / stride;
            let num_positions = feat_h * feat_w;

            for pos in 0..num_positions {
                let gy = pos / feat_w;
                let gx = pos % feat_w;
                let cx = (gx as f32 + 0.5) * stride as f32;
                let cy = (gy as f32 + 0.5) * stride as f32;

                for a in 0..anchors_per_pos {
                    let idx = pos * anchors_per_pos + a;
                    if idx >= scores.len() { break; }

                    let score = scores[idx];
                    if score < conf_threshold { continue; }

                    let off = idx * 4;
                    if off + 4 > bboxes.len() { break; }
                    let dx1 = bboxes[off];
                    let dy1 = bboxes[off + 1];
                    let dx2 = bboxes[off + 2];
                    let dy2 = bboxes[off + 3];

                    let x1 = ((cx - dx1 * stride as f32) * scale_x).max(0.0) as u32;
                    let y1 = ((cy - dy1 * stride as f32) * scale_y).max(0.0) as u32;
                    let x2 = ((cx + dx2 * stride as f32) * scale_x).min(orig_w as f32) as u32;
                    let y2 = ((cy + dy2 * stride as f32) * scale_y).min(orig_h as f32) as u32;

                    let face_w = x2.saturating_sub(x1);
                    let face_h = y2.saturating_sub(y1);
                    let scaled_min = (min_face_size as f32 * scale_x) as u32;
                    if face_w < scaled_min || face_h < scaled_min { continue; }

                    let koff = idx * 10;
                    let mut keypoints = [[0.0f32; 2]; 5];
                    if koff + 10 <= kps.len() {
                        for k in 0..5 {
                            keypoints[k][0] = (cx + kps[koff + k * 2] * stride as f32) * scale_x;
                            keypoints[k][1] = (cy + kps[koff + k * 2 + 1] * stride as f32) * scale_y;
                        }
                    }

                    all_detections.push(RawFaceDetection {
                        bbox: BBox { x: x1, y: y1, width: x2.saturating_sub(x1), height: y2.saturating_sub(y1) },
                        confidence: score,
                        keypoints,
                    });
                }
            }
        }

        let raw_faces = self.nms(&all_detections, 0.4);
        log::info!("检测到 {} 张人脸 (原始 {} 个候选)", raw_faces.len(), all_detections.len());

        // 人脸质量评估 + 提取 embedding
        let mut results = Vec::with_capacity(raw_faces.len());
        for face in &raw_faces {
            let quality = self.assess_face_quality(&rgb, face);
            if quality < 0.3 {
                log::debug!("跳过低质量人脸 (quality={:.2}, conf={:.2})", quality, face.confidence);
                continue;
            }
            let embedding = self.extract_embedding_from_image(&rgb, face)?;
            results.push(FaceDetection {
                bbox: face.bbox.clone(),
                confidence: face.confidence,
                embedding: Some(embedding),
            });
        }
        log::info!("通过质量评估: {}/{} 张人脸", results.len(), raw_faces.len());
        Ok(results)
    }

    /// 从已加载的图片提取特征向量（避免重复 IO）
    fn extract_embedding_from_image(&mut self, rgb: &image::RgbImage, face: &RawFaceDetection) -> Result<Vec<f32>, FaceError> {
        let aligned = self.align_face(rgb, &face.keypoints, 112)?;
        let input_tensor = self.preprocess_embedding_norm(&aligned);

        let outputs = self.embedding_session
            .run(ort::inputs![TensorRef::from_array_view(&input_tensor)?])
            .map_err(|e| FaceError::EmbeddingError(format!("推理失败: {}", e)))?;

        let (_shape, data) = outputs[0].try_extract_tensor::<f32>()
            .map_err(|e| FaceError::EmbeddingError(format!("提取输出失败: {}", e)))?;
        let mut embedding: Vec<f32> = data.to_vec();
        drop(outputs);

        let norm: f32 = embedding.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm > 0.0 { for x in &mut embedding { *x /= norm; } }
        Ok(embedding)
    }

    // ===== 内部方法 =====

    fn detect_best_provider() -> ExecutionProvider {
        #[cfg(target_os = "windows")] { return ExecutionProvider::DirectMlNpu; }
        #[cfg(target_os = "macos")] { return ExecutionProvider::CoreMl; }
        #[cfg(target_os = "linux")] { return ExecutionProvider::Cpu; }
        #[allow(unreachable_code)]
        ExecutionProvider::Cpu
    }

    fn create_session(model_path: &Path) -> Result<Session, ort::Error> {
        if !model_path.exists() {
            return Err(ort::Error::new(format!("模型文件不存在: {}", model_path.display())));
        }
        let num_threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(16);

        let session = Self::try_build_session(model_path, num_threads)
            .map_err(|e| ort::Error::new(format!("所有执行提供程序都失败: {}", e)))?;

        Ok(session)
    }

    fn try_build_session(model_path: &Path, num_threads: usize) -> Result<Session, String> {
        use ort::ep;

        // 尝试 1: DirectML NPU（AMD XDNA）
        log::info!("尝试 DirectML NPU 加速...");
        let result = Session::builder()
            .map_err(|e| e.to_string())?
            .with_execution_providers([
                ep::DirectML::default()
                    .with_device_filter(ep::directml::DeviceFilter::Npu)
                    .with_performance_preference(ep::directml::PerformancePreference::HighPerformance)
                    .build()
            ])
            .map_err(|e| e.to_string())?
            .with_intra_threads(num_threads)
            .map_err(|e| e.to_string())?
            .commit_from_file(model_path);
        match result {
            Ok(session) => {
                log::info!("✓ 使用 DirectML NPU 加速");
                return Ok(session);
            }
            Err(e) => log::warn!("DirectML NPU 不可用: {}", e),
        }

        // 尝试 2: DirectML GPU（AMD Radeon 780M）
        log::info!("尝试 DirectML GPU 加速...");
        let result = Session::builder()
            .map_err(|e| e.to_string())?
            .with_execution_providers([
                ep::DirectML::default()
                    .with_device_filter(ep::directml::DeviceFilter::Gpu)
                    .with_performance_preference(ep::directml::PerformancePreference::HighPerformance)
                    .build()
            ])
            .map_err(|e| e.to_string())?
            .with_intra_threads(num_threads)
            .map_err(|e| e.to_string())?
            .commit_from_file(model_path);
        match result {
            Ok(session) => {
                log::info!("✓ 使用 DirectML GPU 加速");
                return Ok(session);
            }
            Err(e) => log::warn!("DirectML GPU 不可用: {}", e),
        }

        // 尝试 3: CPU（多线程）
        log::info!("回退到 CPU 模式 ({} 线程)...", num_threads);
        let session = Session::builder()
            .map_err(|e| e.to_string())?
            .with_intra_threads(num_threads)
            .map_err(|e| e.to_string())?
            .commit_from_file(model_path)
            .map_err(|e| e.to_string())?;
        log::info!("✓ 使用 CPU 加速 ({} 线程)", num_threads);
        Ok(session)
    }

    /// BGR + 均值减法预处理（SCRFD 标准）- 使用 rayon 并行化
    fn preprocess_bgr_mean(&self, img: &image::RgbImage, size: u32) -> Array4<f32> {
        use rayon::prelude::*;
        let s = size as usize;
        let raw = img.as_raw(); // 连续 RGB 数据
        let mut data = vec![0.0f32; 3 * s * s];

        // 并行处理每一行
        data.par_chunks_mut(3 * s)
            .enumerate()
            .for_each(|(y, row)| {
                for x in 0..s {
                    let src_idx = (y * s + x) * 3;
                    let r = raw[src_idx] as f32;
                    let g = raw[src_idx + 1] as f32;
                    let b = raw[src_idx + 2] as f32;
                    // BGR 通道分离 + 减均值
                    row[x] = b - 104.0;           // B channel
                    row[s + x] = g - 117.0;       // G channel
                    row[2 * s + x] = r - 123.0;   // R channel
                }
            });

        Array4::from_shape_vec((1, 3, s, s), data).unwrap()
    }

    /// 归一化预处理（ArcFace 标准）- 使用 rayon 并行化
    fn preprocess_embedding_norm(&self, img: &image::RgbImage) -> Array4<f32> {
        use rayon::prelude::*;
        let w = img.width() as usize;
        let h = img.height() as usize;
        let raw = img.as_raw();
        let mut data = vec![0.0f32; 3 * h * w];

        data.par_chunks_mut(3 * w)
            .enumerate()
            .for_each(|(y, row)| {
                for x in 0..w {
                    let src_idx = (y * w + x) * 3;
                    row[x] = (raw[src_idx] as f32 / 127.5) - 1.0;
                    row[w + x] = (raw[src_idx + 1] as f32 / 127.5) - 1.0;
                    row[2 * w + x] = (raw[src_idx + 2] as f32 / 127.5) - 1.0;
                }
            });

        Array4::from_shape_vec((1, 3, h, w), data).unwrap()
    }

    fn nms(&self, dets: &[RawFaceDetection], iou_thresh: f32) -> Vec<RawFaceDetection> {
        if dets.is_empty() { return Vec::new(); }
        let mut sorted = dets.to_vec();
        sorted.sort_by(|a, b| b.confidence.partial_cmp(&a.confidence).unwrap_or(std::cmp::Ordering::Equal));
        let mut keep = Vec::new();
        let mut suppressed = vec![false; sorted.len()];
        for i in 0..sorted.len() {
            if suppressed[i] { continue; }
            keep.push(sorted[i].clone());
            for j in (i + 1)..sorted.len() {
                if suppressed[j] { continue; }
                if calculate_iou(&sorted[i].bbox, &sorted[j].bbox) > iou_thresh {
                    suppressed[j] = true;
                }
            }
        }
        keep
    }

    fn align_face(&self, img: &image::RgbImage, kps: &[[f32; 2]; 5], size: u32) -> Result<image::RgbImage, FaceError> {
        let std_kps: [[f32; 2]; 5] = [
            [30.2946, 51.6963], [65.5318, 51.5014], [48.0252, 71.7366],
            [33.5493, 92.3655], [62.7299, 92.2041],
        ];
        let transform = estimate_affine_transform(kps, &std_kps)
            .map_err(|e| FaceError::DetectionError(format!("仿射变换失败: {}", e)))?;
        Ok(apply_affine_transform(img, &transform, size, size))
    }

    /// 人脸质量评估（0.0 ~ 1.0）
    ///
    /// 综合考虑：
    /// - 人脸区域大小（越大越清晰）
    /// - 检测置信度
    /// - 关键点对称性（左右眼距离鼻子的距离比）
    fn assess_face_quality(&self, img: &image::RgbImage, face: &RawFaceDetection) -> f32 {
        let (iw, ih) = img.dimensions();
        let area_ratio = (face.bbox.width as f32 * face.bbox.height as f32) / (iw as f32 * ih as f32);
        let size_score = (area_ratio * 100.0).min(1.0);

        let conf_score = face.confidence;

        let left_eye = &face.keypoints[0];
        let right_eye = &face.keypoints[1];
        let nose = &face.keypoints[2];
        let d_left = ((left_eye[0] - nose[0]).powi(2) + (left_eye[1] - nose[1]).powi(2)).sqrt();
        let d_right = ((right_eye[0] - nose[0]).powi(2) + (right_eye[1] - nose[1]).powi(2)).sqrt();
        let symmetry = if d_left.max(d_right) > 0.0 {
            1.0 - (d_left - d_right).abs() / d_left.max(d_right).max(1.0)
        } else {
            0.5
        };

        // 加权：大小 40% + 置信度 40% + 对称性 20%
        size_score * 0.4 + conf_score * 0.4 + symmetry * 0.2
    }
}

pub fn calculate_iou(a: &BBox, b: &BBox) -> f32 {
    let x1 = a.x.max(b.x); let y1 = a.y.max(b.y);
    let x2 = (a.x + a.width).min(b.x + b.width);
    let y2 = (a.y + a.height).min(b.y + b.height);
    if x2 <= x1 || y2 <= y1 { return 0.0; }
    let inter = (x2 - x1) * (y2 - y1);
    let union = a.width * a.height + b.width * b.height - inter;
    if union == 0 { 0.0 } else { inter as f32 / union as f32 }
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
    let inv = 1.0 / det;
    Ok([
        ((u0 - u2) * (y1 - y2) - (u1 - u2) * (y0 - y2)) * inv,
        ((x0 - x2) * (u1 - u2) - (x1 - x2) * (u0 - u2)) * inv,
        u0 - ((u0 - u2) * (y1 - y2) - (u1 - u2) * (y0 - y2)) * inv * x0 - ((x0 - x2) * (u1 - u2) - (x1 - x2) * (u0 - u2)) * inv * y0,
        ((v0 - v2) * (y1 - y2) - (v1 - v2) * (y0 - y2)) * inv,
        ((x0 - x2) * (v1 - v2) - (x1 - x2) * (v0 - v2)) * inv,
        v0 - ((v0 - v2) * (y1 - y2) - (v1 - v2) * (y0 - y2)) * inv * x0 - ((x0 - x2) * (v1 - v2) - (x1 - x2) * (v0 - v2)) * inv * y0,
    ])
}

fn apply_affine_transform(img: &image::RgbImage, t: &[f32; 6], tw: u32, th: u32) -> image::RgbImage {
    let (sw, sh) = img.dimensions();
    let mut out = image::RgbImage::new(tw, th);
    for y in 0..th {
        for x in 0..tw {
            let sx = t[0] * x as f32 + t[1] * y as f32 + t[2];
            let sy = t[3] * x as f32 + t[4] * y as f32 + t[5];
            let px = sx.floor() as i32; let py = sy.floor() as i32;
            let fx = sx - px as f32; let fy = sy - py as f32;
            if px >= 0 && py >= 0 && px + 1 < sw as i32 && py + 1 < sh as i32 {
                let p00 = img.get_pixel(px as u32, py as u32);
                let p10 = img.get_pixel((px + 1) as u32, py as u32);
                let p01 = img.get_pixel(px as u32, (py + 1) as u32);
                let p11 = img.get_pixel((px + 1) as u32, (py + 1) as u32);
                let r = bilerp(p00[0], p10[0], p01[0], p11[0], fx, fy);
                let g = bilerp(p00[1], p10[1], p01[1], p11[1], fx, fy);
                let b = bilerp(p00[2], p10[2], p01[2], p11[2], fx, fy);
                out.put_pixel(x, y, image::Rgb([r, g, b]));
            }
        }
    }
    out
}

fn bilerp(v00: u8, v10: u8, v01: u8, v11: u8, fx: f32, fy: f32) -> u8 {
    (v00 as f32 * (1.0 - fx) * (1.0 - fy) + v10 as f32 * fx * (1.0 - fy) +
     v01 as f32 * (1.0 - fx) * fy + v11 as f32 * fx * fy).clamp(0.0, 255.0) as u8
}

/// 余弦相似度（已 L2 归一化时等价于内积）
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() { return 0.0; }
    // 分块处理，帮助编译器自动向量化（SIMD）
    let mut dot = 0.0f32;
    let mut na = 0.0f32;
    let mut nb = 0.0f32;
    let chunks = a.len() / 8;
    for i in 0..chunks {
        let base = i * 8;
        for j in 0..8 {
            let ai = a[base + j];
            let bi = b[base + j];
            dot += ai * bi;
            na += ai * ai;
            nb += bi * bi;
        }
    }
    for i in (chunks * 8)..a.len() {
        let ai = a[i];
        let bi = b[i];
        dot += ai * bi;
        na += ai * ai;
        nb += bi * bi;
    }
    let denom = na.sqrt() * nb.sqrt();
    if denom == 0.0 { 0.0 } else { dot / denom }
}

/// 快速内积相似度（仅适用于已 L2 归一化的向量）
/// 避免重复计算 norm，比 cosine_similarity 快约 2x
pub fn dot_similarity_normalized(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() { return 0.0; }
    let mut dot = 0.0f32;
    let chunks = a.len() / 8;
    for i in 0..chunks {
        let base = i * 8;
        for j in 0..8 {
            dot += a[base + j] * b[base + j];
        }
    }
    for i in (chunks * 8)..a.len() {
        dot += a[i] * b[i];
    }
    dot
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cosine_similarity() {
        let a = vec![1.0, 0.0, 0.0];
        assert!((cosine_similarity(&a, &a) - 1.0).abs() < 1e-6);
        let b = vec![0.0, 1.0, 0.0];
        assert!(cosine_similarity(&a, &b).abs() < 1e-6);
    }

    #[test]
    fn test_iou() {
        let a = BBox { x: 0, y: 0, width: 10, height: 10 };
        assert!((calculate_iou(&a, &a) - 1.0).abs() < 1e-6);
        let b = BBox { x: 20, y: 20, width: 10, height: 10 };
        assert_eq!(calculate_iou(&a, &b), 0.0);
    }

    #[test]
    fn test_affine_transform() {
        let src = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [0.5, 0.5]];
        let dst = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [0.5, 0.5]];
        let r = estimate_affine_transform(&src, &dst).unwrap();
        assert!((r[0] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn test_cosine_performance() {
        let a: Vec<f32> = (0..512).map(|i| i as f32 / 512.0).collect();
        let b: Vec<f32> = (0..512).map(|i| (i + 1) as f32 / 512.0).collect();
        let t = std::time::Instant::now();
        for _ in 0..100_000 { let _ = cosine_similarity(&a, &b); }
        assert!(t.elapsed().as_millis() < 5000);
    }

    #[test]
    fn test_iou_performance() {
        let a = BBox { x: 0, y: 0, width: 100, height: 100 };
        let b = BBox { x: 50, y: 50, width: 100, height: 100 };
        let t = std::time::Instant::now();
        for _ in 0..1_000_000 { let _ = calculate_iou(&a, &b); }
        assert!(t.elapsed().as_millis() < 500);
    }

    #[test]
    fn test_dot_similarity_normalized() {
        // 已 L2 归一化的单位向量
        let a = vec![1.0, 0.0, 0.0];
        assert!((dot_similarity_normalized(&a, &a) - 1.0).abs() < 1e-6);
        let b = vec![0.0, 1.0, 0.0];
        assert!(dot_similarity_normalized(&a, &b).abs() < 1e-6);

        // 512 维随机向量（归一化后内积应等于余弦相似度）
        let v: Vec<f32> = (0..512).map(|i| ((i as f32 * 0.7).sin())).collect();
        let norm: f32 = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        let vn: Vec<f32> = v.iter().map(|x| x / norm).collect();
        let dot = dot_similarity_normalized(&vn, &vn);
        assert!((dot - 1.0).abs() < 1e-4, "dot={}, expected ~1.0", dot);
    }

    #[test]
    fn test_dot_similarity_performance() {
        let a: Vec<f32> = (0..512).map(|i| i as f32 / 512.0).collect();
        let b: Vec<f32> = (0..512).map(|i| (i + 1) as f32 / 512.0).collect();
        let t = std::time::Instant::now();
        for _ in 0..100_000 { let _ = dot_similarity_normalized(&a, &b); }
        assert!(t.elapsed().as_millis() < 5000);
    }
}
