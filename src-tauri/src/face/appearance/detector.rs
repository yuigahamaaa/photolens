// 人物区域检测（Phase 1：基于人脸 bbox 扩展）
//
// Phase 1 策略：
//   有脸 → 将人脸框向下扩展 ~3 倍，估算人物全身区域
//   无脸 → 回退到全图（作为单人照处理）
//
// Phase 2 升级：替换为 YOLOv8n 人物检测模型

use image::RgbImage;

/// 检测到的人物区域
#[derive(Debug, Clone)]
pub struct PersonRegion {
    pub bbox_x: i32,
    pub bbox_y: i32,
    pub bbox_w: i32,
    pub bbox_h: i32,
    pub confidence: f32,
    pub is_primary: bool,
    pub has_face: bool,
    pub face_bbox: Option<(i32, i32, i32, i32)>, // 原始人脸框
}

/// 照片场景类型
#[derive(Debug, Clone, PartialEq)]
pub enum SceneType {
    Single,  // 1 个主要人物
    Group,   // 2+ 人物
    Empty,   // 无检测结果
}

impl SceneType {
    pub fn as_str(&self) -> &'static str {
        match self {
            SceneType::Single => "single",
            SceneType::Group => "group",
            SceneType::Empty => "empty",
        }
    }
}

/// 从人脸检测结果推断人物区域
///
/// # 参数
/// - `face_bboxes`: 人脸检测结果 [(x, y, w, h, confidence), ...]
/// - `img_w`, `img_h`: 原图尺寸
/// - `min_area_ratio`: 最小面积占比阈值（过滤背景路人）
///
/// # 返回
/// - `(Vec<PersonRegion>, SceneType)`
pub fn detect_persons_from_faces(
    face_bboxes: &[(i32, i32, i32, i32, f32)],
    img_w: u32,
    img_h: u32,
    min_area_ratio: f32,
) -> (Vec<PersonRegion>, SceneType) {
    let total_area = (img_w as f32) * (img_h as f32);
    let mut regions: Vec<PersonRegion> = Vec::new();

    for &(fx, fy, fw, fh, conf) in face_bboxes {
        // 人脸框向下扩展 ~3 倍，向上扩展 ~0.3 倍，估算全身区域
        let expand_up = (fh as f32 * 0.3) as i32;
        let expand_down = (fh as f32 * 3.0) as i32;
        let expand_side = (fw as f32 * 0.5) as i32;

        let px = (fx - expand_side).max(0);
        let py = (fy - expand_up).max(0);
        let pw = (fw + expand_side * 2).min(img_w as i32 - px);
        let ph = (fh + expand_up + expand_down).min(img_h as i32 - py);

        let area_ratio = (pw * ph) as f32 / total_area;
        if area_ratio < min_area_ratio {
            continue; // 太小，可能是背景路人
        }

        regions.push(PersonRegion {
            bbox_x: px,
            bbox_y: py,
            bbox_w: pw.max(1),
            bbox_h: ph.max(1),
            confidence: conf,
            is_primary: false,
            has_face: true,
            face_bbox: Some((fx, fy, fw, fh)),
        });
    }

    // 标记面积最大的为主要人物
    if let Some(idx) = regions
        .iter()
        .enumerate()
        .max_by_key(|(_, r)| r.bbox_w * r.bbox_h)
        .map(|(i, _)| i)
    {
        regions[idx].is_primary = true;
    }

    let scene_type = match regions.len() {
        0 => SceneType::Empty,
        1 => SceneType::Single,
        _ => SceneType::Group,
    };

    (regions, scene_type)
}

/// 无脸回退：将整张图作为单人照处理
///
/// 用于背影、远景、遮挡等检测不到人脸的场景
pub fn detect_person_full_image(img_w: u32, img_h: u32) -> (Vec<PersonRegion>, SceneType) {
    let region = PersonRegion {
        bbox_x: 0,
        bbox_y: 0,
        bbox_w: img_w as i32,
        bbox_h: img_h as i32,
        confidence: 0.3, // 低置信度标记
        is_primary: true,
        has_face: false,
        face_bbox: None,
    };
    (vec![region], SceneType::Single)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_single_face() {
        let faces = vec![(200, 100, 80, 100, 0.95)];
        let (regions, scene) = detect_persons_from_faces(&faces, 1000, 1500, 0.01);
        assert_eq!(scene, SceneType::Single);
        assert_eq!(regions.len(), 1);
        assert!(regions[0].is_primary);
        assert!(regions[0].has_face);
        // 人脸框应向下扩展
        assert!(regions[0].bbox_h > 100);
        assert!(regions[0].bbox_y < 100);
    }

    #[test]
    fn test_two_faces_group() {
        let faces = vec![
            (100, 200, 60, 80, 0.9),
            (500, 200, 60, 80, 0.85),
        ];
        let (regions, scene) = detect_persons_from_faces(&faces, 1000, 1500, 0.01);
        assert_eq!(scene, SceneType::Group);
        assert_eq!(regions.len(), 2);
        assert!(regions.iter().any(|r| r.is_primary));
    }

    #[test]
    fn test_small_face_filtered() {
        // 面积占比太小的脸应被过滤
        let faces = vec![(500, 500, 5, 5, 0.6)]; // 非常小的脸
        let (regions, scene) = detect_persons_from_faces(&faces, 4000, 3000, 0.01);
        assert_eq!(scene, SceneType::Empty);
        assert!(regions.is_empty());
    }

    #[test]
    fn test_full_image_fallback() {
        let (regions, scene) = detect_person_full_image(3000, 2000);
        assert_eq!(scene, SceneType::Single);
        assert_eq!(regions.len(), 1);
        assert!(regions[0].is_primary);
        assert!(!regions[0].has_face);
        assert_eq!(regions[0].bbox_w, 3000);
        assert_eq!(regions[0].bbox_h, 2000);
    }
}
