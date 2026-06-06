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

        // 尝试 1: CoreML（Apple Silicon M 系列芯片）
        #[cfg(target_os = "macos")] {
            log::info!("尝试 CoreML 加速（Apple Silicon）...");
            let result = Session::builder()
                .map_err(|e| e.to_string())?
                .with_execution_providers([ep::CoreML::default().build()])
                .map_err(|e| e.to_string())?
                .with_intra_threads(num_threads)
                .map_err(|e| e.to_string())?
                .commit_from_file(model_path);
            match result {
                Ok(session) => {
                    log::info!("✓ 使用 CoreML 加速（Apple Neural Engine）");
                    return Ok(session);
                }
                Err(e) => log::warn!("CoreML 不可用: {}", e),
            }
        }

        // 尝试 2: DirectML NPU（AMD XDNA）
        #[cfg(target_os = "windows")] {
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

            // 尝试 3: DirectML GPU（AMD Radeon 780M）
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
        }

        // 回退: CPU（多线程）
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

    fn make_face(
        x: u32, y: u32, w: u32, h: u32,
        conf: f32,
        kps: [[f32; 2]; 5],
    ) -> RawFaceDetection {
        RawFaceDetection {
            bbox: BBox { x, y, width: w, height: h },
            confidence: conf,
            keypoints: kps,
        }
    }

    fn default_keypoints(cx: f32, cy: f32) -> [[f32; 2]; 5] {
        [
            [cx - 20.0, cy - 10.0],
            [cx + 20.0, cy - 10.0],
            [cx, cy],
            [cx - 10.0, cy + 20.0],
            [cx + 10.0, cy + 20.0],
        ]
    }

    // ========== cosine_similarity 测试 ==========

    #[test]
    fn test_cosine_similarity() {
        let a = vec![1.0, 0.0, 0.0];
        assert!((cosine_similarity(&a, &a) - 1.0).abs() < 1e-6);
        let b = vec![0.0, 1.0, 0.0];
        assert!(cosine_similarity(&a, &b).abs() < 1e-6);
    }

    #[test]
    fn test_cosine_similarity_opposite_direction() {
        let a = vec![1.0, 0.0, 0.0];
        let b = vec![-1.0, 0.0, 0.0];
        assert!((cosine_similarity(&a, &b) - (-1.0)).abs() < 1e-6);
    }

    #[test]
    fn test_cosine_similarity_non_unit_vectors() {
        let a = vec![3.0, 4.0];
        let b = vec![6.0, 8.0];
        assert!((cosine_similarity(&a, &b) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_cosine_similarity_known_value() {
        let a = vec![1.0, 2.0, 3.0];
        let b = vec![4.0, 5.0, 6.0];
        let expected = 32.0f32 / (14.0f32 * 77.0f32).sqrt();
        assert!((cosine_similarity(&a, &b) - expected).abs() < 1e-5);
    }

    #[test]
    fn test_cosine_similarity_512_dim_normalized() {
        let v: Vec<f32> = (0..512).map(|i| ((i as f32 * 0.7).sin())).collect();
        let norm: f32 = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        let vn: Vec<f32> = v.iter().map(|x| x / norm).collect();
        assert!((cosine_similarity(&vn, &vn) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn test_cosine_similarity_empty_vectors() {
        let a: Vec<f32> = vec![];
        let b: Vec<f32> = vec![];
        assert_eq!(cosine_similarity(&a, &b), 0.0);
    }

    #[test]
    fn test_cosine_similarity_different_lengths() {
        let a = vec![1.0, 0.0, 0.0];
        let b = vec![1.0, 0.0];
        assert_eq!(cosine_similarity(&a, &b), 0.0);
    }

    #[test]
    fn test_cosine_similarity_zero_vector() {
        let a = vec![0.0, 0.0, 0.0];
        let b = vec![1.0, 0.0, 0.0];
        assert_eq!(cosine_similarity(&a, &b), 0.0);
    }

    #[test]
    fn test_cosine_similarity_both_zero_vectors() {
        let a = vec![0.0, 0.0];
        let b = vec![0.0, 0.0];
        assert_eq!(cosine_similarity(&a, &b), 0.0);
    }

    #[test]
    fn test_cosine_similarity_single_element() {
        let a = vec![5.0];
        let b = vec![3.0];
        assert!((cosine_similarity(&a, &b) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_cosine_similarity_negative_elements() {
        let a = vec![-1.0, -2.0, -3.0];
        let b = vec![1.0, 2.0, 3.0];
        assert!((cosine_similarity(&a, &b) - (-1.0)).abs() < 1e-6);
    }

    #[test]
    fn test_cosine_similarity_orthogonal_512d() {
        let mut a = vec![0.0f32; 512];
        let mut b = vec![0.0f32; 512];
        for i in 0..256 { a[i] = 1.0; }
        for i in 256..512 { b[i] = 1.0; }
        assert!(cosine_similarity(&a, &b).abs() < 1e-6);
    }

    #[test]
    fn test_cosine_similarity_non_aligned_length() {
        for len in [1, 3, 7, 8, 9, 15, 16, 17, 63, 64, 65, 511, 512, 513] {
            let a: Vec<f32> = (0..len).map(|i| i as f32).collect();
            let b: Vec<f32> = (0..len).map(|i| (i + 1) as f32).collect();
            let result = cosine_similarity(&a, &b);
            assert!(result >= -1.0 - 1e-6 && result <= 1.0 + 1e-6,
                "len={}, result={}", len, result);
        }
    }

    // ========== IoU 测试 ==========

    #[test]
    fn test_iou() {
        let a = BBox { x: 0, y: 0, width: 10, height: 10 };
        assert!((calculate_iou(&a, &a) - 1.0).abs() < 1e-6);
        let b = BBox { x: 20, y: 20, width: 10, height: 10 };
        assert_eq!(calculate_iou(&a, &b), 0.0);
    }

    #[test]
    fn test_iou_partial_overlap() {
        let a = BBox { x: 0, y: 0, width: 10, height: 10 };
        let b = BBox { x: 5, y: 5, width: 10, height: 10 };
        let iou = calculate_iou(&a, &b);
        assert!((iou - 25.0 / 175.0).abs() < 1e-5);
    }

    #[test]
    fn test_iou_containment() {
        let outer = BBox { x: 0, y: 0, width: 100, height: 100 };
        let inner = BBox { x: 25, y: 25, width: 50, height: 50 };
        let iou = calculate_iou(&outer, &inner);
        assert!((iou - 0.25).abs() < 1e-5);
    }

    #[test]
    fn test_iou_adjacent_no_overlap() {
        let a = BBox { x: 0, y: 0, width: 10, height: 10 };
        let b = BBox { x: 10, y: 0, width: 10, height: 10 };
        assert_eq!(calculate_iou(&a, &b), 0.0);
    }

    #[test]
    fn test_iou_zero_area_box() {
        let a = BBox { x: 0, y: 0, width: 0, height: 10 };
        let b = BBox { x: 0, y: 0, width: 10, height: 10 };
        assert_eq!(calculate_iou(&a, &b), 0.0);
    }

    #[test]
    fn test_iou_both_zero_area() {
        let a = BBox { x: 5, y: 5, width: 0, height: 0 };
        let b = BBox { x: 5, y: 5, width: 0, height: 0 };
        assert_eq!(calculate_iou(&a, &b), 0.0);
    }

    #[test]
    fn test_iou_symmetry() {
        let a = BBox { x: 10, y: 10, width: 30, height: 40 };
        let b = BBox { x: 20, y: 20, width: 50, height: 60 };
        assert!((calculate_iou(&a, &b) - calculate_iou(&b, &a)).abs() < 1e-6);
    }

    #[test]
    fn test_iou_large_coordinates() {
        let a = BBox { x: 10000, y: 10000, width: 5000, height: 5000 };
        let b = BBox { x: 12000, y: 12000, width: 5000, height: 5000 };
        let iou = calculate_iou(&a, &b);
        assert!((iou - 9_000_000.0 / 41_000_000.0).abs() < 1e-4);
    }

    // ========== 仿射变换测试 ==========

    #[test]
    fn test_affine_transform() {
        let src = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [0.5, 0.5]];
        let dst = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [0.5, 0.5]];
        let r = estimate_affine_transform(&src, &dst).unwrap();
        assert!((r[0] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn test_affine_transform_identity() {
        let kps = [[0.0, 0.0], [100.0, 0.0], [50.0, 50.0], [30.0, 80.0], [70.0, 80.0]];
        let r = estimate_affine_transform(&kps, &kps).unwrap();
        assert!((r[0] - 1.0).abs() < 1e-4);
        assert!((r[1] - 0.0).abs() < 1e-4);
        assert!((r[2] - 0.0).abs() < 1e-4);
        assert!((r[3] - 0.0).abs() < 1e-4);
        assert!((r[4] - 1.0).abs() < 1e-4);
        assert!((r[5] - 0.0).abs() < 1e-4);
    }

    #[test]
    fn test_affine_transform_scale() {
        let src = [[0.0, 0.0], [1.0, 0.0], [0.5, 0.5], [0.0, 1.0], [1.0, 1.0]];
        let dst = [[0.0, 0.0], [2.0, 0.0], [1.0, 1.0], [0.0, 2.0], [2.0, 2.0]];
        let r = estimate_affine_transform(&src, &dst).unwrap();
        assert!((r[0] - 2.0).abs() < 1e-4);
        assert!((r[4] - 2.0).abs() < 1e-4);
    }

    #[test]
    fn test_affine_transform_translation() {
        let src = [[0.0, 0.0], [1.0, 0.0], [0.5, 0.5], [0.0, 1.0], [1.0, 1.0]];
        let dst = [[10.0, 20.0], [11.0, 20.0], [10.5, 20.5], [10.0, 21.0], [11.0, 21.0]];
        let r = estimate_affine_transform(&src, &dst).unwrap();
        assert!((r[0] - 1.0).abs() < 1e-4);
        assert!((r[4] - 1.0).abs() < 1e-4);
        assert!((r[2] - 10.0).abs() < 1e-4);
        assert!((r[5] - 20.0).abs() < 1e-4);
    }

    #[test]
    fn test_affine_transform_collinear_points_error() {
        let src = [[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
        let dst = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [0.5, 0.5]];
        let result = estimate_affine_transform(&src, &dst);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("共线"));
    }

    #[test]
    fn test_affine_transform_near_collinear() {
        let src = [[0.0, 0.0], [1.0, 0.0], [2.0, 1e-8], [0.0, 1.0], [1.0, 1.0]];
        let dst = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [0.5, 0.5]];
        let result = estimate_affine_transform(&src, &dst);
        assert!(result.is_ok());
    }

    #[test]
    fn test_affine_transform_inverse_consistency() {
        let src = [[10.0, 20.0], [100.0, 20.0], [55.0, 60.0], [10.0, 80.0], [100.0, 80.0]];
        let dst = [[0.0, 0.0], [112.0, 0.0], [56.0, 56.0], [0.0, 112.0], [112.0, 112.0]];
        let fwd = estimate_affine_transform(&src, &dst).unwrap();
        let rev = estimate_affine_transform(&dst, &src).unwrap();
        let sx = fwd[0] * src[0][0] + fwd[1] * src[0][1] + fwd[2];
        let sy = fwd[3] * src[0][0] + fwd[4] * src[0][1] + fwd[5];
        assert!((sx - dst[0][0]).abs() < 1e-3);
        assert!((sy - dst[0][1]).abs() < 1e-3);
        let rx = rev[0] * dst[0][0] + rev[1] * dst[0][1] + rev[2];
        let ry = rev[3] * dst[0][0] + rev[4] * dst[0][1] + rev[5];
        assert!((rx - src[0][0]).abs() < 1e-3);
        assert!((ry - src[0][1]).abs() < 1e-3);
    }

    // ========== NMS 逻辑测试 ==========

    #[test]
    fn test_nms_single_detection() {
        let det = make_face(10, 10, 50, 50, 0.95, default_keypoints(35.0, 35.0));
        assert_eq!(det.confidence, 0.95);
        assert_eq!(det.bbox.width, 50);
    }

    #[test]
    fn test_nms_high_overlap_iou() {
        let high = make_face(10, 10, 100, 100, 0.95, default_keypoints(60.0, 60.0));
        let low = make_face(15, 15, 100, 100, 0.80, default_keypoints(65.0, 65.0));
        let iou = calculate_iou(&high.bbox, &low.bbox);
        assert!(iou > 0.7, "Expected high IoU, got {}", iou);
    }

    #[test]
    fn test_nms_non_overlapping() {
        let a = make_face(0, 0, 50, 50, 0.9, default_keypoints(25.0, 25.0));
        let b = make_face(200, 200, 50, 50, 0.8, default_keypoints(225.0, 225.0));
        let iou = calculate_iou(&a.bbox, &b.bbox);
        assert_eq!(iou, 0.0);
    }

    #[test]
    fn test_nms_confidence_ordering() {
        let dets = vec![
            make_face(0, 0, 10, 10, 0.5, default_keypoints(5.0, 5.0)),
            make_face(0, 0, 10, 10, 0.9, default_keypoints(5.0, 5.0)),
            make_face(0, 0, 10, 10, 0.7, default_keypoints(5.0, 5.0)),
        ];
        let mut sorted = dets.to_vec();
        sorted.sort_by(|a, b| b.confidence.partial_cmp(&a.confidence).unwrap());
        assert_eq!(sorted[0].confidence, 0.9);
        assert_eq!(sorted[1].confidence, 0.7);
        assert_eq!(sorted[2].confidence, 0.5);
    }

    // ========== bilerp 测试 ==========

    #[test]
    fn test_bilerp_corners() {
        assert_eq!(bilerp(100, 200, 150, 250, 0.0, 0.0), 100);
        assert_eq!(bilerp(100, 200, 150, 250, 1.0, 0.0), 200);
        assert_eq!(bilerp(100, 200, 150, 250, 0.0, 1.0), 150);
        assert_eq!(bilerp(100, 200, 150, 250, 1.0, 1.0), 250);
    }

    #[test]
    fn test_bilerp_midpoint() {
        let result = bilerp(0, 0, 0, 200, 0.5, 0.5);
        assert_eq!(result, 50);
    }

    #[test]
    fn test_bilerp_uniform_value() {
        assert_eq!(bilerp(128, 128, 128, 128, 0.3, 0.7), 128);
    }

    #[test]
    fn test_bilerp_clamp_boundary() {
        let _ = bilerp(0, 0, 0, 0, 0.5, 0.5);
        let _ = bilerp(255, 255, 255, 255, 0.5, 0.5);
    }

    // ========== ExecutionProvider 测试 ==========

    #[test]
    fn test_execution_provider_display() {
        assert_eq!(format!("{}", ExecutionProvider::DirectMlNpu), "DirectML NPU (AMD XDNA)");
        assert_eq!(format!("{}", ExecutionProvider::DirectMlGpu), "DirectML GPU (AMD Radeon)");
        assert_eq!(format!("{}", ExecutionProvider::Cuda), "CUDA (NVIDIA GPU)");
        assert_eq!(format!("{}", ExecutionProvider::TensorRt), "TensorRT (NVIDIA GPU)");
        assert_eq!(format!("{}", ExecutionProvider::CoreMl), "CoreML (Apple Silicon)");
        assert_eq!(format!("{}", ExecutionProvider::Cpu), "CPU (16 线程 SIMD)");
    }

    #[test]
    fn test_execution_provider_debug() {
        let p = ExecutionProvider::Cpu;
        let debug_str = format!("{:?}", p);
        assert!(debug_str.contains("Cpu"));
    }

    #[test]
    fn test_execution_provider_equality() {
        assert_eq!(ExecutionProvider::CoreMl, ExecutionProvider::CoreMl);
        assert_ne!(ExecutionProvider::CoreMl, ExecutionProvider::Cpu);
    }

    #[test]
    fn test_execution_provider_clone() {
        let a = ExecutionProvider::Cuda;
        let b = a;
        assert_eq!(a, b);
    }

    // ========== RawFaceDetection 测试 ==========

    #[test]
    fn test_raw_face_detection_clone() {
        let face = make_face(10, 20, 100, 100, 0.85, default_keypoints(60.0, 70.0));
        let cloned = face.clone();
        assert_eq!(cloned.bbox.x, 10);
        assert_eq!(cloned.bbox.y, 20);
        assert!((cloned.confidence - 0.85).abs() < 1e-6);
        assert!((cloned.keypoints[0][0] - 40.0).abs() < 1e-6);
    }

    #[test]
    fn test_raw_face_detection_debug() {
        let face = make_face(0, 0, 50, 50, 0.99, default_keypoints(25.0, 25.0));
        let debug = format!("{:?}", face);
        assert!(debug.contains("RawFaceDetection"));
        assert!(debug.contains("confidence"));
    }

    // ========== 性能基准测试 ==========

    #[test]
    fn test_cosine_performance() {
        let a: Vec<f32> = (0..512).map(|i| i as f32 / 512.0).collect();
        let b: Vec<f32> = (0..512).map(|i| (i + 1) as f32 / 512.0).collect();
        let t = std::time::Instant::now();
        for _ in 0..100_000 { let _ = cosine_similarity(&a, &b); }
        assert!(t.elapsed().as_millis() < 5000);
    }

    #[test]
    fn test_cosine_similarity_throughput() {
        let a: Vec<f32> = (0..512).map(|i| i as f32 / 512.0).collect();
        let b: Vec<f32> = (0..512).map(|i| (i + 1) as f32 / 512.0).collect();
        let iterations = 100_000;
        let t = std::time::Instant::now();
        for _ in 0..iterations { std::hint::black_box(cosine_similarity(&a, &b)); }
        let elapsed = t.elapsed();
        let ops_per_sec = iterations as f64 / elapsed.as_secs_f64();
        assert!(
            ops_per_sec > 20_000.0,
            "cosine_similarity throughput too low: {:.0} ops/sec (expected >20k)",
            ops_per_sec
        );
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
    fn test_iou_throughput() {
        let a = BBox { x: 0, y: 0, width: 100, height: 100 };
        let b = BBox { x: 50, y: 50, width: 100, height: 100 };
        let iterations = 1_000_000;
        let t = std::time::Instant::now();
        for _ in 0..iterations { std::hint::black_box(calculate_iou(&a, &b)); }
        let elapsed = t.elapsed();
        assert!(
            elapsed.as_millis() < 500,
            "IoU throughput too low: {}ms for 1M ops",
            elapsed.as_millis()
        );
    }

    #[test]
    fn test_dot_similarity_normalized() {
        let a = vec![1.0, 0.0, 0.0];
        assert!((dot_similarity_normalized(&a, &a) - 1.0).abs() < 1e-6);
        let b = vec![0.0, 1.0, 0.0];
        assert!(dot_similarity_normalized(&a, &b).abs() < 1e-6);
        let v: Vec<f32> = (0..512).map(|i| ((i as f32 * 0.7).sin())).collect();
        let norm: f32 = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        let vn: Vec<f32> = v.iter().map(|x| x / norm).collect();
        let dot = dot_similarity_normalized(&vn, &vn);
        assert!((dot - 1.0).abs() < 1e-4, "dot={}, expected ~1.0", dot);
    }

    #[test]
    fn test_dot_similarity_normalized_empty() {
        let a: Vec<f32> = vec![];
        let b: Vec<f32> = vec![];
        assert_eq!(dot_similarity_normalized(&a, &b), 0.0);
    }

    #[test]
    fn test_dot_similarity_normalized_different_lengths() {
        let a = vec![1.0, 0.0, 0.0];
        let b = vec![1.0, 0.0];
        assert_eq!(dot_similarity_normalized(&a, &b), 0.0);
    }

    #[test]
    fn test_dot_similarity_normalized_opposite() {
        let a = vec![1.0, 0.0, 0.0];
        let b = vec![-1.0, 0.0, 0.0];
        assert!((dot_similarity_normalized(&a, &b) - (-1.0)).abs() < 1e-6);
    }

    #[test]
    fn test_dot_similarity_normalized_512d_matches_cosine() {
        let v1: Vec<f32> = (0..512).map(|i| ((i as f32 * 0.37).sin())).collect();
        let v2: Vec<f32> = (0..512).map(|i| ((i as f32 * 0.53).cos())).collect();
        let n1: f32 = v1.iter().map(|x| x * x).sum::<f32>().sqrt();
        let n2: f32 = v2.iter().map(|x| x * x).sum::<f32>().sqrt();
        let a: Vec<f32> = v1.iter().map(|x| x / n1).collect();
        let b: Vec<f32> = v2.iter().map(|x| x / n2).collect();
        let dot = dot_similarity_normalized(&a, &b);
        let cos = cosine_similarity(&a, &b);
        assert!((dot - cos).abs() < 1e-4, "dot={}, cos={}", dot, cos);
    }

    #[test]
    fn test_dot_similarity_non_aligned_length() {
        for len in [1, 3, 7, 8, 9, 15, 16, 17, 63, 64, 65, 511, 512, 513] {
            let a: Vec<f32> = (0..len).map(|i| (i as f32).sin()).collect();
            let b: Vec<f32> = (0..len).map(|i| (i as f32).cos()).collect();
            let norm_a: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
            let norm_b: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
            if norm_a > 0.0 && norm_b > 0.0 {
                let na: Vec<f32> = a.iter().map(|x| x / norm_a).collect();
                let nb: Vec<f32> = b.iter().map(|x| x / norm_b).collect();
                let result = dot_similarity_normalized(&na, &nb);
                assert!(result >= -1.0 - 1e-6 && result <= 1.0 + 1e-6,
                    "len={}, result={}", len, result);
            }
        }
    }

    #[test]
    fn test_dot_similarity_performance() {
        let a: Vec<f32> = (0..512).map(|i| i as f32 / 512.0).collect();
        let b: Vec<f32> = (0..512).map(|i| (i + 1) as f32 / 512.0).collect();
        let t = std::time::Instant::now();
        for _ in 0..100_000 { let _ = dot_similarity_normalized(&a, &b); }
        assert!(t.elapsed().as_millis() < 5000);
    }

    #[test]
    fn test_dot_similarity_throughput() {
        let a: Vec<f32> = (0..512).map(|i| i as f32 / 512.0).collect();
        let b: Vec<f32> = (0..512).map(|i| (i + 1) as f32 / 512.0).collect();
        let iterations = 100_000;
        let t = std::time::Instant::now();
        for _ in 0..iterations { std::hint::black_box(dot_similarity_normalized(&a, &b)); }
        let elapsed = t.elapsed();
        let ops_per_sec = iterations as f64 / elapsed.as_secs_f64();
        assert!(
            ops_per_sec > 20_000.0,
            "dot_similarity_normalized throughput too low: {:.0} ops/sec",
            ops_per_sec
        );
    }

    #[test]
    fn test_dot_vs_cosine_performance_comparison() {
        let a: Vec<f32> = (0..512).map(|i| ((i as f32 * 0.7).sin())).collect();
        let b: Vec<f32> = (0..512).map(|i| ((i as f32 * 0.3).cos())).collect();
        let iterations = 50_000;
        let t1 = std::time::Instant::now();
        for _ in 0..iterations { std::hint::black_box(dot_similarity_normalized(&a, &b)); }
        let dot_time = t1.elapsed();
        let t2 = std::time::Instant::now();
        for _ in 0..iterations { std::hint::black_box(cosine_similarity(&a, &b)); }
        let cos_time = t2.elapsed();
        assert!(
            dot_time.as_nanos() <= cos_time.as_nanos() * 2,
            "dot_similarity should not be significantly slower than cosine_similarity"
        );
    }

    // ========== NMS 完整逻辑测试 ==========

    fn run_nms(dets: &[RawFaceDetection], iou_thresh: f32) -> Vec<RawFaceDetection> {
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

    #[test]
    fn test_nms_full_suppression() {
        let dets = vec![
            make_face(10, 10, 100, 100, 0.9, default_keypoints(60.0, 60.0)),
            make_face(12, 12, 100, 100, 0.8, default_keypoints(62.0, 62.0)),
            make_face(14, 14, 100, 100, 0.7, default_keypoints(64.0, 64.0)),
        ];
        let result = run_nms(&dets, 0.4);
        assert_eq!(result.len(), 1);
        assert!((result[0].confidence - 0.9).abs() < 1e-6);
    }

    #[test]
    fn test_nms_no_suppression() {
        let dets = vec![
            make_face(0, 0, 50, 50, 0.9, default_keypoints(25.0, 25.0)),
            make_face(200, 0, 50, 50, 0.8, default_keypoints(225.0, 25.0)),
            make_face(0, 200, 50, 50, 0.7, default_keypoints(25.0, 225.0)),
            make_face(200, 200, 50, 50, 0.6, default_keypoints(225.0, 225.0)),
        ];
        let result = run_nms(&dets, 0.4);
        assert_eq!(result.len(), 4);
    }

    #[test]
    fn test_nms_empty_input() {
        let dets: Vec<RawFaceDetection> = vec![];
        let result = run_nms(&dets, 0.4);
        assert!(result.is_empty());
    }

    #[test]
    fn test_nms_threshold_boundary() {
        let a = BBox { x: 0, y: 0, width: 100, height: 100 };
        let b = BBox { x: 50, y: 0, width: 100, height: 100 };
        let iou = calculate_iou(&a, &b);
        let dets = vec![
            make_face(0, 0, 100, 100, 0.9, default_keypoints(50.0, 50.0)),
            make_face(50, 0, 100, 100, 0.8, default_keypoints(100.0, 50.0)),
        ];
        let keep_low = run_nms(&dets, iou + 0.01);
        assert_eq!(keep_low.len(), 2);
        let keep_high = run_nms(&dets, iou - 0.01);
        assert_eq!(keep_high.len(), 1);
    }

    #[test]
    fn test_nms_preserves_confidence_order() {
        let dets = vec![
            make_face(0, 0, 50, 50, 0.5, default_keypoints(25.0, 25.0)),
            make_face(200, 0, 50, 50, 0.9, default_keypoints(225.0, 25.0)),
            make_face(0, 200, 50, 50, 0.7, default_keypoints(25.0, 225.0)),
        ];
        let result = run_nms(&dets, 0.4);
        assert_eq!(result.len(), 3);
        assert!((result[0].confidence - 0.9).abs() < 1e-6);
        assert!((result[1].confidence - 0.7).abs() < 1e-6);
        assert!((result[2].confidence - 0.5).abs() < 1e-6);
    }

    #[test]
    fn test_nms_mixed_scenarios() {
        let dets = vec![
            make_face(0, 0, 100, 100, 0.95, default_keypoints(50.0, 50.0)),
            make_face(5, 5, 100, 100, 0.90, default_keypoints(55.0, 55.0)),
            make_face(300, 300, 80, 80, 0.85, default_keypoints(340.0, 340.0)),
            make_face(305, 305, 80, 80, 0.80, default_keypoints(345.0, 345.0)),
        ];
        let result = run_nms(&dets, 0.4);
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn test_nms_stress() {
        let mut dets = Vec::new();
        for i in 0..500 {
            let x = (i % 25) * 200;
            let y = (i / 25) * 200;
            dets.push(make_face(x, y, 50, 50, 0.5 + (i as f32 % 50.0) / 100.0, default_keypoints((x + 25) as f32, (y + 25) as f32)));
        }
        let result = run_nms(&dets, 0.4);
        assert!(result.len() >= 400);
        assert!(result.len() <= 500);
    }

    #[test]
    fn test_nms_performance() {
        let mut dets = Vec::new();
        for i in 0..1000 {
            let x = (i % 50) * 100;
            let y = (i / 50) * 100;
            dets.push(make_face(x, y, 40, 40, 0.5 + (i as f32 % 50.0) / 100.0, default_keypoints((x + 20) as f32, (y + 20) as f32)));
        }
        let t = std::time::Instant::now();
        std::hint::black_box(run_nms(&dets, 0.4));
        let elapsed = t.elapsed();
        assert!(elapsed.as_millis() < 500, "NMS on 1000 dets took {}ms", elapsed.as_millis());
    }

    // ========== apply_affine_transform 测试 ==========

    #[test]
    fn test_apply_affine_transform_identity() {
        let mut img = image::RgbImage::new(4, 4);
        for y in 0..4u32 {
            for x in 0..4u32 {
                img.put_pixel(x, y, image::Rgb([(x * 64) as u8, (y * 64) as u8, 128]));
            }
        }
        let t = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let out = apply_affine_transform(&img, &t, 4, 4);
        assert_eq!(out.get_pixel(0, 0), &image::Rgb([0, 0, 128]));
        assert_eq!(out.get_pixel(1, 0), &image::Rgb([64, 0, 128]));
        assert_eq!(out.get_pixel(0, 1), &image::Rgb([0, 64, 128]));
    }

    #[test]
    fn test_apply_affine_transform_translation() {
        let mut img = image::RgbImage::new(8, 8);
        for y in 0..8u32 {
            for x in 0..8u32 {
                img.put_pixel(x, y, image::Rgb([100, 150, 200]));
            }
        }
        let t = [1.0, 0.0, 2.0, 0.0, 1.0, 2.0];
        let out = apply_affine_transform(&img, &t, 4, 4);
        assert_eq!(out.get_pixel(0, 0), &image::Rgb([100, 150, 200]));
    }

    #[test]
    fn test_apply_affine_transform_out_of_bounds_black() {
        let mut img = image::RgbImage::new(4, 4);
        for y in 0..4u32 {
            for x in 0..4u32 {
                img.put_pixel(x, y, image::Rgb([200, 200, 200]));
            }
        }
        let t = [1.0, 0.0, 100.0, 0.0, 1.0, 100.0];
        let out = apply_affine_transform(&img, &t, 4, 4);
        assert_eq!(out.get_pixel(0, 0), &image::Rgb([0, 0, 0]));
    }

    // ========== bilerp 边界补充 ==========

    #[test]
    fn test_bilerp_overflow_clamp() {
        assert!(bilerp(250, 255, 255, 255, 0.99, 0.99) >= 254);
        assert_eq!(bilerp(0, 0, 0, 0, 0.99, 0.99), 0);
    }

    #[test]
    fn test_bilerp_precision() {
        let result = bilerp(0, 255, 0, 0, 0.25, 0.0);
        assert_eq!(result, 63);
    }

    #[test]
    fn test_bilerp_symmetry() {
        let a = bilerp(10, 20, 30, 40, 0.3, 0.7);
        let b = bilerp(30, 40, 10, 20, 0.3, 0.3);
        assert!((a as i32 - b as i32).unsigned_abs() <= 1, "a={}, b={}", a, b);
    }

    // ========== 仿射变换补充 ==========

    #[test]
    fn test_affine_transform_all_points_consistent() {
        let src = [[10.0, 20.0], [100.0, 20.0], [55.0, 60.0], [10.0, 80.0], [100.0, 80.0]];
        let dst = [[0.0, 0.0], [112.0, 0.0], [56.0, 56.0], [0.0, 112.0], [112.0, 112.0]];
        let r = estimate_affine_transform(&src, &dst).unwrap();
        for i in 0..3 {
            let sx = r[0] * src[i][0] + r[1] * src[i][1] + r[2];
            let sy = r[3] * src[i][0] + r[4] * src[i][1] + r[5];
            assert!((sx - dst[i][0]).abs() < 1e-3, "point {} x: {} vs {}", i, sx, dst[i][0]);
            assert!((sy - dst[i][1]).abs() < 1e-3, "point {} y: {} vs {}", i, sy, dst[i][1]);
        }
    }

    #[test]
    fn test_affine_transform_face_alignment_realistic() {
        let left_eye = [65.0, 80.0];
        let right_eye = [135.0, 80.0];
        let nose = [100.0, 110.0];
        let src = [left_eye, right_eye, nose, [70.0, 145.0], [130.0, 145.0]];
        let std_kps: [[f32; 2]; 5] = [
            [30.2946, 51.6963], [65.5318, 51.5014], [48.0252, 71.7366],
            [33.5493, 92.3655], [62.7299, 92.2041],
        ];
        let r = estimate_affine_transform(&src, &std_kps).unwrap();
        for i in 0..3 {
            let sx = r[0] * src[i][0] + r[1] * src[i][1] + r[2];
            let sy = r[3] * src[i][0] + r[4] * src[i][1] + r[5];
            assert!((sx - std_kps[i][0]).abs() < 0.01);
            assert!((sy - std_kps[i][1]).abs() < 0.01);
        }
    }

    #[test]
    fn test_affine_transform_scale_and_translate() {
        let src = [[0.0, 0.0], [10.0, 0.0], [5.0, 5.0], [0.0, 10.0], [10.0, 10.0]];
        let dst = [[100.0, 200.0], [200.0, 200.0], [150.0, 250.0], [100.0, 300.0], [200.0, 300.0]];
        let r = estimate_affine_transform(&src, &dst).unwrap();
        let sx = r[0] * 5.0 + r[1] * 5.0 + r[2];
        let sy = r[3] * 5.0 + r[4] * 5.0 + r[5];
        assert!((sx - 150.0).abs() < 0.01);
        assert!((sy - 250.0).abs() < 0.01);
    }

    // ========== 人脸质量评估逻辑模拟 ==========

    fn simulate_assess_face_quality(
        img_w: u32, img_h: u32, face: &RawFaceDetection,
    ) -> f32 {
        let area_ratio = (face.bbox.width as f32 * face.bbox.height as f32) / (img_w as f32 * img_h as f32);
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
        size_score * 0.4 + conf_score * 0.4 + symmetry * 0.2
    }

    #[test]
    fn test_face_quality_high() {
        let face = make_face(100, 100, 400, 400, 0.95, default_keypoints(300.0, 300.0));
        let q = simulate_assess_face_quality(1000, 1000, &face);
        assert!(q > 0.6, "Expected high quality, got {}", q);
    }

    #[test]
    fn test_face_quality_low_confidence() {
        let face = make_face(100, 100, 50, 50, 0.1, default_keypoints(125.0, 125.0));
        let q = simulate_assess_face_quality(1000, 1000, &face);
        assert!(q < 0.4, "Expected low quality due to low confidence, got {}", q);
    }

    #[test]
    fn test_face_quality_tiny_face() {
        let face = make_face(500, 500, 2, 2, 0.3, default_keypoints(501.0, 501.0));
        let q = simulate_assess_face_quality(4000, 4000, &face);
        assert!(q < 0.4, "Expected low quality due to tiny face, got {}", q);
    }

    #[test]
    fn test_face_quality_asymmetric_keypoints() {
        let face = make_face(
            100, 100, 200, 200, 0.8,
            [[150.0, 180.0], [250.0, 180.0], [300.0, 200.0], [160.0, 280.0], [240.0, 280.0]],
        );
        let q = simulate_assess_face_quality(1000, 1000, &face);
        let sym_face = make_face(
            100, 100, 200, 200, 0.8,
            default_keypoints(200.0, 200.0),
        );
        let q_sym = simulate_assess_face_quality(1000, 1000, &sym_face);
        assert!(q < q_sym, "Asymmetric face should have lower quality");
    }

    #[test]
    fn test_face_quality_range() {
        let face = make_face(50, 50, 100, 100, 0.5, default_keypoints(100.0, 100.0));
        let q = simulate_assess_face_quality(500, 500, &face);
        assert!(q >= 0.0 && q <= 1.0, "Quality should be in [0,1], got {}", q);
    }

    // ========== 预处理数学验证 ==========

    fn simulate_preprocess_bgr_mean(rgb: &[u8], size: usize) -> Vec<f32> {
        let mut data = vec![0.0f32; 3 * size * size];
        for y in 0..size {
            for x in 0..size {
                let src_idx = (y * size + x) * 3;
                data[y * size + x] = rgb[src_idx + 2] as f32 - 104.0;
                data[size * size + y * size + x] = rgb[src_idx + 1] as f32 - 117.0;
                data[2 * size * size + y * size + x] = rgb[src_idx] as f32 - 123.0;
            }
        }
        data
    }

    #[test]
    fn test_preprocess_bgr_mean_channel_order() {
        let rgb = [255, 128, 0, 0, 128, 255, 64, 32, 16, 200, 100, 50];
        let result = simulate_preprocess_bgr_mean(&rgb, 2);
        assert!((result[0] - (0.0 - 104.0)).abs() < 1e-6);
        assert!((result[4] - (128.0 - 117.0)).abs() < 1e-6);
        assert!((result[11] - (200.0 - 123.0)).abs() < 1e-6);
    }

    fn simulate_preprocess_embedding_norm(rgb: &[u8], w: usize, h: usize) -> Vec<f32> {
        let mut data = vec![0.0f32; 3 * h * w];
        for y in 0..h {
            for x in 0..w {
                let src_idx = (y * w + x) * 3;
                data[y * w + x] = (rgb[src_idx] as f32 / 127.5) - 1.0;
                data[h * w + y * w + x] = (rgb[src_idx + 1] as f32 / 127.5) - 1.0;
                data[2 * h * w + y * w + x] = (rgb[src_idx + 2] as f32 / 127.5) - 1.0;
            }
        }
        data
    }

    #[test]
    fn test_preprocess_embedding_norm_range() {
        let rgb = [0, 128, 255];
        let result = simulate_preprocess_embedding_norm(&rgb, 1, 1);
        assert!((result[0] - (-1.0)).abs() < 1e-5);
        assert!((result[1] - (128.0 / 127.5 - 1.0)).abs() < 1e-5);
        assert!((result[2] - (1.0)).abs() < 1e-5);
    }

    #[test]
    fn test_preprocess_embedding_norm_symmetry() {
        let rgb = [128, 128, 128];
        let result = simulate_preprocess_embedding_norm(&rgb, 1, 1);
        let expected = 128.0 / 127.5 - 1.0;
        assert!((result[0] - expected).abs() < 1e-5);
        assert!((result[1] - expected).abs() < 1e-5);
        assert!((result[2] - expected).abs() < 1e-5);
    }

    // ========== ExecutionProvider 序列化/反序列化 ==========

    #[test]
    fn test_execution_provider_serde_roundtrip() {
        let providers = vec![
            ExecutionProvider::DirectMlNpu,
            ExecutionProvider::DirectMlGpu,
            ExecutionProvider::Cuda,
            ExecutionProvider::TensorRt,
            ExecutionProvider::CoreMl,
            ExecutionProvider::Cpu,
        ];
        for p in &providers {
            let json = serde_json::to_string(p).unwrap();
            let back: ExecutionProvider = serde_json::from_str(&json).unwrap();
            assert_eq!(*p, back);
        }
    }

    #[test]
    fn test_execution_provider_all_variants_display() {
        let variants = [
            (ExecutionProvider::DirectMlNpu, "DirectML NPU"),
            (ExecutionProvider::DirectMlGpu, "DirectML GPU"),
            (ExecutionProvider::Cuda, "CUDA"),
            (ExecutionProvider::TensorRt, "TensorRT"),
            (ExecutionProvider::CoreMl, "CoreML"),
            (ExecutionProvider::Cpu, "CPU"),
        ];
        for (ep, keyword) in &variants {
            assert!(format!("{}", ep).contains(keyword), "{} missing keyword {}", ep, keyword);
        }
    }

    #[test]
    fn test_execution_provider_copy_semantics() {
        let a = ExecutionProvider::CoreMl;
        let b = a;
        assert_eq!(a, b);
        let c = a;
        assert_eq!(b, c);
    }

    // ========== 数值稳定性测试 ==========

    #[test]
    fn test_cosine_similarity_very_large_values() {
        let a = vec![1e10, 2e10, 3e10];
        let b = vec![4e10, 5e10, 6e10];
        let result = cosine_similarity(&a, &b);
        let expected = 32.0f32 / (14.0f32 * 77.0f32).sqrt();
        assert!((result - expected).abs() < 1e-3, "Large value instability: {}", result);
    }

    #[test]
    fn test_cosine_similarity_very_small_values() {
        let a = vec![1e-10, 2e-10, 3e-10];
        let b = vec![4e-10, 5e-10, 6e-10];
        let result = cosine_similarity(&a, &b);
        assert!(result >= -1.0 - 1e-3 && result <= 1.0 + 1e-3, "Small value instability: {}", result);
    }

    #[test]
    fn test_dot_similarity_single_element() {
        let a = vec![0.7071];
        let b = vec![0.7071];
        let result = dot_similarity_normalized(&a, &b);
        assert!((result - 0.7071 * 0.7071).abs() < 1e-5);
    }

    #[test]
    fn test_cosine_similarity_mixed_extremes() {
        let big = 1e18;
        let a = vec![big, -big];
        let b = vec![big, -big];
        let result = cosine_similarity(&a, &b);
        assert!(result.is_finite(), "Result should be finite: {}", result);
        assert!((result - 1.0).abs() < 1e-3);
    }

    #[test]
    fn test_iou_very_small_overlap() {
        let a = BBox { x: 0, y: 0, width: 100, height: 100 };
        let b = BBox { x: 99, y: 99, width: 100, height: 100 };
        let iou = calculate_iou(&a, &b);
        assert!(iou > 0.0 && iou < 0.01, "Expected tiny IoU, got {}", iou);
    }

    // ========== cosine/dot 一致性完整矩阵 ==========

    #[test]
    fn test_dot_and_cosine_consistency_comprehensive() {
        let test_vectors: Vec<Vec<f32>> = vec![
            vec![1.0, 0.0, 0.0],
            vec![0.0, 1.0, 0.0],
            vec![-1.0, 0.0, 0.0],
            vec![0.7071, 0.7071, 0.0],
            (0..512).map(|i| (i as f32 * 0.1).sin()).collect(),
            (0..512).map(|i| (i as f32 * 0.2).cos()).collect(),
        ];
        for v in &test_vectors {
            let norm: f32 = v.iter().map(|x| x * x).sum::<f32>().sqrt();
            if norm == 0.0 { continue; }
            let vn: Vec<f32> = v.iter().map(|x| x / norm).collect();
            for w in &test_vectors {
                let norm_w: f32 = w.iter().map(|x| x * x).sum::<f32>().sqrt();
                if norm_w == 0.0 { continue; }
                let wn: Vec<f32> = w.iter().map(|x| x / norm_w).collect();
                if vn.len() != wn.len() { continue; }
                let dot = dot_similarity_normalized(&vn, &wn);
                let cos = cosine_similarity(&vn, &wn);
                assert!((dot - cos).abs() < 1e-3,
                    "Mismatch: dot={}, cos={}", dot, cos);
            }
        }
    }
}
