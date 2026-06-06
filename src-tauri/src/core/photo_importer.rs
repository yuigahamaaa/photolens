/// 照片导入服务
///
/// 封装完整的照片处理流水线，消除 import.rs / project.rs / cli.rs 三份重复代码。
/// 流水线步骤（全部为 I/O 操作，不涉及数据库）：
///   1. 文件存在性检查
///   2. BLAKE3 哈希计算
///   3. 相机品牌/类型检测
///   4. EXIF 元数据读取
///   5. 缩略图生成
///   6. 构建 Photo 结构体
///
/// 调用方负责：数据库去重检查、插入、RAW-JPG 配对、备份

use std::path::Path;
use std::time::Instant;
use crate::core::{file_manager, camera_detector, raw_processor};
use crate::db::photo_repo::Photo;

/// 单个文件的处理结果
#[derive(Debug)]
pub struct ProcessedPhoto {
    pub photo: Photo,
    pub hash: String,
    pub file_type: String,
    pub stem: String,
}

/// 导入配置
pub struct ImportConfig {
    pub thumb_size: u32,
    pub project_id: Option<i64>,
    pub source_type: String,
}

impl Default for ImportConfig {
    fn default() -> Self {
        Self {
            thumb_size: 300,
            project_id: None,
            source_type: "local_folder".to_string(),
        }
    }
}

/// 处理单个照片文件（纯 I/O，无数据库操作）
///
/// 返回 ProcessedPhoto 包含构建好的 Photo 结构体和元数据。
/// 调用方拿到结果后自行决定是否插入数据库。
pub fn process_file(path: &Path, config: &ImportConfig) -> Result<ProcessedPhoto, String> {
    let total_start = Instant::now();

    // 1. 文件存在性检查
    if !path.exists() {
        return Err(format!("文件不存在: {:?}", path));
    }

    // 2. 计算哈希
    let t = Instant::now();
    let hash = file_manager::compute_file_hash(path)
        .map_err(|e| format!("计算哈希失败: {}", e))?;
    let hash_ms = t.elapsed().as_millis();

    // 3. 检测文件类型和品牌
    let detection = camera_detector::detect_from_path(path);

    // 4. 读取 EXIF 元数据
    let t = Instant::now();
    let metadata = raw_processor::read_metadata(path);
    let exif_ms = t.elapsed().as_millis();

    // 5. 获取文件大小
    let file_size = std::fs::metadata(path)
        .map(|m| m.len() as i64)
        .unwrap_or(0);

    // 6. 生成缩略图（失败则不设置 thumbnail_path）
    let thumbnail_path = {
        let tp = file_manager::get_thumbnail_path(&hash)
            .map(|p| p.to_string_lossy().to_string())
            .ok();
        match tp {
            Some(ref path_str) => {
            match raw_processor::generate_thumbnail(path, std::path::Path::new(path_str), config.thumb_size) {
                    Ok(()) => Some(path_str.clone()),
                    Err(e) => {
                        log::warn!("缩略图生成失败 {:?}: {}", path, e);
                        None
                    }
                }
            }
            None => None,
        }
    };
    let thumb_ms = 0u128;

    // 6b. RAW 文件：缓存预览图（供大图预览直接读取）
    if detection.file_type == camera_detector::FileType::Raw {
        if let Ok(preview_path) = file_manager::get_preview_path(&hash) {
            if !preview_path.exists() {
                if let Err(e) = raw_processor::save_raw_preview(path, &preview_path) {
                    log::warn!("RAW 预览缓存失败 {:?}: {}", path, e);
                }
            }
        }
    }

    let total_ms = total_start.elapsed().as_millis();
    let filename = path.file_name().unwrap_or_default().to_string_lossy();

    // 只在耗时超过 100ms 时输出详细日志，避免刷屏
    if total_ms > 100 {
        log::info!(
            "[process_file] {} | hash={}ms exif={}ms thumb={}ms total={}ms size={}MB type={}",
            filename, hash_ms, exif_ms, thumb_ms, total_ms,
            file_size / 1024 / 1024,
            detection.file_type.as_str()
        );
    }

    // 7. 构建 Photo 结构体
    let stem = file_manager::file_stem(path);

    let photo = Photo {
        id: 0,
        filename: filename.to_string(),
        filepath: path.to_string_lossy().to_string(),
        file_type: detection.file_type.as_str().to_string(),
        file_size,
        hash: hash.clone(),
        camera_brand: metadata.camera_brand.or_else(|| detection.brand.map(|b| b.as_str().to_string())),
        camera_model: metadata.camera_model,
        lens_model: metadata.lens_model,
        shot_at: metadata.shot_at,
        width: metadata.width.map(|w| w as i64),
        height: metadata.height.map(|h| h as i64),
        iso: metadata.iso.map(|i| i as i64),
        aperture: metadata.aperture,
        shutter_speed: metadata.shutter_speed,
        focal_length: metadata.focal_length,
        paired_id: None,
        project_id: config.project_id,
        source_type: config.source_type.clone(),
        source_path: Some(path.to_string_lossy().to_string()),
        import_batch: None,
        thumbnail_path,
        is_deleted: false,
        is_favorite: false,
        rating: 0,
        created_at: String::new(),
        updated_at: String::new(),
    };

    Ok(ProcessedPhoto {
        photo,
        hash,
        file_type: detection.file_type.as_str().to_string(),
        stem,
    })
}

/// RAW-JPG 配对：遍历 name_type_map，为同名的 RAW 和 JPG 互相设置 paired_id
pub fn find_pairings(
    name_type_map: &std::collections::HashMap<(String, String), i64>,
) -> Vec<(i64, i64)> {
    let mut pairs = Vec::new();
    for (stem, file_type) in name_type_map.keys() {
        if file_type == "jpg" {
            let raw_key = (stem.clone(), "raw".to_string());
            if let (Some(&jpg_id), Some(&raw_id)) = (
                name_type_map.get(&(stem.clone(), "jpg".to_string())),
                name_type_map.get(&raw_key),
            ) {
                pairs.push((jpg_id, raw_id));
            }
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_pairings_basic() {
        let mut map = std::collections::HashMap::new();
        map.insert(("DSC0001".to_string(), "raw".to_string()), 1);
        map.insert(("DSC0001".to_string(), "jpg".to_string()), 2);

        let pairs = find_pairings(&map);
        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0], (2, 1)); // (jpg_id, raw_id)
    }

    #[test]
    fn test_find_pairings_multiple() {
        let mut map = std::collections::HashMap::new();
        map.insert(("A".to_string(), "raw".to_string()), 1);
        map.insert(("A".to_string(), "jpg".to_string()), 2);
        map.insert(("B".to_string(), "raw".to_string()), 3);
        map.insert(("B".to_string(), "jpg".to_string()), 4);

        let pairs = find_pairings(&map);
        assert_eq!(pairs.len(), 2);
    }

    #[test]
    fn test_find_pairings_no_match() {
        let mut map = std::collections::HashMap::new();
        map.insert(("A".to_string(), "raw".to_string()), 1);
        map.insert(("B".to_string(), "jpg".to_string()), 2);

        let pairs = find_pairings(&map);
        assert!(pairs.is_empty(), "不同 stem 不应配对");
    }

    #[test]
    fn test_find_pairings_only_raw() {
        let mut map = std::collections::HashMap::new();
        map.insert(("A".to_string(), "raw".to_string()), 1);

        let pairs = find_pairings(&map);
        assert!(pairs.is_empty(), "只有 raw 不应配对");
    }

    #[test]
    fn test_find_pairings_only_jpg() {
        let mut map = std::collections::HashMap::new();
        map.insert(("A".to_string(), "jpg".to_string()), 1);

        let pairs = find_pairings(&map);
        assert!(pairs.is_empty(), "只有 jpg 不应配对");
    }

    #[test]
    fn test_find_pairings_empty_map() {
        let map = std::collections::HashMap::new();
        let pairs = find_pairings(&map);
        assert!(pairs.is_empty());
    }

    #[test]
    fn test_process_file_nonexistent() {
        let config = ImportConfig::default();
        let result = process_file(std::path::Path::new("/nonexistent/file.jpg"), &config);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("文件不存在"));
    }
}
