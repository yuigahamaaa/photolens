// 颜色直方图外观特征提取（Phase 1）
//
// 从人物区域提取 HSV 颜色直方图作为外观特征
// 上半身（衣服）+ 下半身（裤子/裙子）分别提取，加权组合
//
// Phase 2 升级：替换为 OSNet 深度外观特征

use image::RgbImage;
use rayon::prelude::*;

/// 直方图维度：H 16 bins × S 8 bins × V 4 bins = 512 维
const H_BINS: usize = 16;
const S_BINS: usize = 8;
const V_BINS: usize = 4;
pub const HISTOGRAM_DIM: usize = H_BINS * S_BINS * V_BINS; // 512

/// 从 RGB 像素计算 HSV 值（简化版，避免浮点精度问题）
#[inline]
fn rgb_to_hsv_bin(r: u8, g: u8, b: u8) -> (usize, usize, usize) {
    let r = r as f32;
    let g = g as f32;
    let b = b as f32;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let range = max - min;

    // Hue
    let h = if range < 1.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / range % 6.0)
    } else if max == g {
        60.0 * ((b - r) / range + 2.0)
    } else {
        60.0 * ((r - g) / range + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };

    // Saturation
    let s = if max == 0.0 { 0.0 } else { range / max };

    // Value
    let v = max / 255.0;

    let h_bin = ((h / 360.0) * H_BINS as f32).min((H_BINS - 1) as f32) as usize;
    let s_bin = (s * S_BINS as f32).min((S_BINS - 1) as f32) as usize;
    let v_bin = (v * V_BINS as f32).min((V_BINS - 1) as f32) as usize;

    (h_bin, s_bin, v_bin)
}

/// 提取人物区域的颜色直方图
///
/// 将人物区域分为上半身（60%）和下半身（40%），分别提取直方图后加权组合
/// 上半身权重 0.6（衣服是主要识别特征），下半身权重 0.4
pub fn extract_appearance_embedding(
    img: &RgbImage,
    bbox_x: i32,
    bbox_y: i32,
    bbox_w: i32,
    bbox_h: i32,
) -> Vec<f32> {
    let (img_w, img_h) = img.dimensions();
    let img_w = img_w as i32;
    let img_h = img_h as i32;

    // 裁剪区域（clamp 到图像边界）
    let x0 = bbox_x.max(0) as u32;
    let y0 = bbox_y.max(0) as u32;
    let x1 = (bbox_x + bbox_w).min(img_w).max(0) as u32;
    let y1 = (bbox_y + bbox_h).min(img_h).max(0) as u32;

    if x1 <= x0 || y1 <= y0 {
        return vec![0.0; HISTOGRAM_DIM];
    }

    // 上半身区域（上 60%）
    let upper_y1 = y0 + ((y1 - y0) * 6 / 10);

    let mut hist_upper = vec![0.0f32; HISTOGRAM_DIM];
    let mut hist_lower = vec![0.0f32; HISTOGRAM_DIM];
    let mut count_upper = 0u32;
    let mut count_lower = 0u32;

    // 遍历像素（步长 2 加速）
    for y in y0..y1 {
        for x in (x0..x1).step_by(2) {
            let pixel = img.get_pixel(x, y);
            let (hb, sb, vb) = rgb_to_hsv_bin(pixel[0], pixel[1], pixel[2]);
            let idx = hb * S_BINS * V_BINS + sb * V_BINS + vb;

            if y < upper_y1 {
                hist_upper[idx] += 1.0;
                count_upper += 1;
            } else {
                hist_lower[idx] += 1.0;
                count_lower += 1;
            }
        }
    }

    // 归一化
    if count_upper > 0 {
        for v in &mut hist_upper {
            *v /= count_upper as f32;
        }
    }
    if count_lower > 0 {
        for v in &mut hist_lower {
            *v /= count_lower as f32;
        }
    }

    // 加权组合：上半身 0.6 + 下半身 0.4
    let mut result = vec![0.0f32; HISTOGRAM_DIM];
    for i in 0..HISTOGRAM_DIM {
        result[i] = hist_upper[i] * 0.6 + hist_lower[i] * 0.4;
    }

    // L2 归一化
    let norm: f32 = result.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm > 1e-8 {
        for v in &mut result {
            *v /= norm;
        }
    }

    result
}

/// 计算两个外观特征的相似度（余弦相似度，已 L2 归一化 → 直接内积）
pub fn appearance_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

/// 将 f32 向量序列化为 BLOB
pub fn embedding_to_blob(embedding: &[f32]) -> Vec<u8> {
    let mut blob = Vec::with_capacity(embedding.len() * 4);
    for &v in embedding {
        blob.extend_from_slice(&v.to_le_bytes());
    }
    blob
}

/// 将 BLOB 反序列化为 f32 向量
pub fn blob_to_embedding(blob: &[u8]) -> Vec<f32> {
    blob.chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hsv_bin_black() {
        let (h, s, v) = rgb_to_hsv_bin(0, 0, 0);
        assert_eq!(s, 0);
        assert_eq!(v, 0);
    }

    #[test]
    fn test_hsv_bin_red() {
        let (h, s, v) = rgb_to_hsv_bin(255, 0, 0);
        assert_eq!(h, 0); // 红色 hue = 0
        assert_eq!(s, S_BINS - 1); // 饱和度最高
        assert_eq!(v, V_BINS - 1); // 亮度最高
    }

    #[test]
    fn test_embedding_roundtrip() {
        let original = vec![0.1, 0.5, -0.3, 0.9];
        let blob = embedding_to_blob(&original);
        let restored = blob_to_embedding(&blob);
        for (a, b) in original.iter().zip(restored.iter()) {
            assert!((a - b).abs() < 1e-6);
        }
    }

    #[test]
    fn test_similarity_identical() {
        let a = vec![1.0, 0.0, 0.0];
        let b = vec![1.0, 0.0, 0.0];
        assert!((appearance_similarity(&a, &b) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_similarity_orthogonal() {
        let a = vec![1.0, 0.0, 0.0];
        let b = vec![0.0, 1.0, 0.0];
        assert!((appearance_similarity(&a, &b)).abs() < 1e-6);
    }

    #[test]
    fn test_extract_embedding_size() {
        let img = RgbImage::new(100, 200);
        let emb = extract_appearance_embedding(&img, 0, 0, 100, 200);
        assert_eq!(emb.len(), HISTOGRAM_DIM);
    }
}
