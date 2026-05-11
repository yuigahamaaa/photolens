// 图库相关 Tauri 命令
//
// 提供以下功能：
// 1. get_gallery - 分页获取图库照片列表
// 2. get_photo_detail - 获取单张照片详情
// 3. get_stats - 获取图库统计信息
// 4. delete_photo - 删除照片（含配对删除）

use tauri::State;
use crate::AppState;
use crate::db::photo_repo;
use crate::core::{file_manager, raw_processor};
use crate::constants;

/// 分页获取图库照片（含缩略图 base64 数据）
///
/// 前端调用：invoke('get_gallery', { projectId, fileType, page, size })
#[tauri::command]
pub fn get_gallery(
    state: State<'_, AppState>,
    project_id: Option<i64>,
    file_type: Option<String>,
    min_rating: Option<i32>,
    page: Option<u32>,
    size: Option<u32>,
) -> Result<serde_json::Value, String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    let query = photo_repo::GalleryQuery {
        project_id,
        file_type,
        min_rating,
        page: page.unwrap_or(1),
        size: size.unwrap_or(constants::DEFAULT_PAGE_SIZE),
    };

    log::info!("查询图库: page={}, size={}", query.page, query.size);

    let result = photo_repo::get_gallery(&db, &query)
        .map_err(|e| format!("查询图库失败: {}", e))?;

    // 为每张照片添加缩略图 base64 数据
    let photos_with_thumbs: Vec<serde_json::Value> = result.photos.iter().map(|photo| {
        let mut json = serde_json::to_value(photo).unwrap_or_default();

        // 读取或生成缩略图
        let thumb_b64 = read_or_generate_thumbnail(&photo.filepath, photo.thumbnail_path.as_deref(), photo.hash.as_str());
        if let Some(b64) = thumb_b64 {
            json["thumbnail_data"] = serde_json::Value::String(b64);
        }

        json
    }).collect();

    log::info!("图库查询结果: 返回 {} 张照片，总计 {} 张", result.photos.len(), result.total);

    Ok(serde_json::json!({
        "photos": photos_with_thumbs,
        "total": result.total,
        "page": result.page,
        "size": result.size,
    }))
}

/// 获取单张照片详情
///
/// 包含完整 EXIF 信息、配对信息、项目信息
#[tauri::command]
pub fn get_photo_detail(
    state: State<'_, AppState>,
    id: i64,
) -> Result<photo_repo::Photo, String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    photo_repo::get_photo_by_id(&db, id)
        .map_err(|e| format!("查询照片失败: {}", e))?
        .ok_or_else(|| format!("照片不存在: {}", id))
}

/// 获取图库统计信息
#[tauri::command]
pub fn get_stats(
    state: State<'_, AppState>,
    project_id: Option<i64>,
) -> Result<photo_repo::GalleryStats, String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    let stats = photo_repo::get_stats_filtered(&db, project_id)
        .map_err(|e| format!("获取统计失败: {}", e))?;

    log::info!("图库统计: 项目={:?}, 总计={}, RAW={}, JPG={}, 已修图={}, 已配对={}",
        project_id, stats.total, stats.raw_count, stats.jpg_count, stats.edited_count, stats.paired_count);

    Ok(stats)
}

/// 删除照片
///
/// # 参数
/// - id: 照片 ID
/// - delete_paired: 是否同时删除配对的 RAW/JPG
/// - permanent: 是否永久删除（false 则送回收站）
#[tauri::command]
pub fn delete_photo(
    state: State<'_, AppState>,
    id: i64,
    delete_paired: Option<bool>,
    permanent: Option<bool>,
) -> Result<Vec<i64>, String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    let delete_paired = delete_paired.unwrap_or(false);
    let permanent = permanent.unwrap_or(false);

    // 获取要删除的照片
    let photo = photo_repo::get_photo_by_id(&db, id)
        .map_err(|e| format!("查询照片失败: {}", e))?
        .ok_or_else(|| format!("照片不存在: {}", id))?;

    // 软删除数据库记录
    let deleted_ids = photo_repo::soft_delete_with_paired(&db, id, delete_paired)
        .map_err(|e| format!("删除失败: {}", e))?;

    // 如果永久删除，删除实际文件
    if permanent {
        let path = std::path::PathBuf::from(&photo.filepath);
        let _ = file_manager::safe_delete(&path);

        // 删除配对文件
        if delete_paired {
            if let Some(paired_id) = photo.paired_id {
                if let Ok(Some(paired_photo)) = photo_repo::get_photo_by_id(&db, paired_id) {
                    let paired_path = std::path::PathBuf::from(&paired_photo.filepath);
                    let _ = file_manager::safe_delete(&paired_path);
                }
            }
        }

        // 删除缩略图
        if let Some(ref tp) = photo.thumbnail_path {
            let _ = std::fs::remove_file(tp);
        }
    }

    Ok(deleted_ids)
}

/// 读取缩略图 base64
///
/// RAW 图片数据（内嵌预览 → 1200px 缩略图回退）
fn read_raw_image_data(path: &std::path::Path) -> Result<Vec<u8>, String> {
    match crate::core::raw_processor::read_raw_preview(path) {
        Ok(img) => {
            let mut buf = std::io::Cursor::new(Vec::new());
            img.write_to(&mut buf, image::ImageFormat::Jpeg)
                .map_err(|e| format!("JPEG 编码失败: {}", e))?;
            return Ok(buf.into_inner());
        }
        Err(e) => log::warn!("RAW 内嵌预览失败 {:?}: {}", path, e),
    }
    // 回退：生成 1200px 缩略图
    let tmp = std::env::temp_dir().join(format!("photolens_raw_{}.jpg",
        crate::core::file_manager::compute_file_hash(path).unwrap_or_default()));
    crate::core::raw_processor::generate_thumbnail(path, &tmp, 1200)
        .map_err(|e| format!("RAW 缩略图回退失败: {}", e))?;
    let data = std::fs::read(&tmp).map_err(|e| format!("读取回退缩略图失败: {}", e))?;
    let _ = std::fs::remove_file(&tmp);
    Ok(data)
}

/// 从已知路径读取缩略图，不在此处生成（避免阻塞）
fn read_or_generate_thumbnail(filepath: &str, thumb_path: Option<&str>, hash: &str) -> Option<String> {
    use base64::Engine;

    // 1. 从已知路径读取
    if let Some(tp) = thumb_path {
        if let Ok(data) = std::fs::read(tp) {
            let b64 = base64::engine::general_purpose::STANDARD.encode(&data);
            return Some(format!("data:image/jpeg;base64,{}", b64));
        }
    }

    // 2. 从标准路径读取
    if let Ok(std_path) = file_manager::get_thumbnail_path(hash) {
        if let Ok(data) = std::fs::read(&std_path) {
            let b64 = base64::engine::general_purpose::STANDARD.encode(&data);
            return Some(format!("data:image/jpeg;base64,{}", b64));
        }
    }

    // 3. 缩略图不存在，从源文件生成
    let source = std::path::Path::new(filepath);
    if source.exists() {
        let lower = filepath.to_lowercase();
        let is_raw = lower.ends_with(".arw") || lower.ends_with(".srf") || lower.ends_with(".sr2")
            || lower.ends_with(".cr2") || lower.ends_with(".cr3") || lower.ends_with(".crw")
            || lower.ends_with(".nef") || lower.ends_with(".nrw") || lower.ends_with(".raf")
            || lower.ends_with(".rw2") || lower.ends_with(".orf") || lower.ends_with(".dng");

        if is_raw {
            // RAW: 提取内嵌缩略图（快，~160px）
            if let Ok(std_path) = file_manager::get_thumbnail_path(hash) {
                if let Ok(img) = crate::core::raw_processor::read_raw_preview(source) {
                    let thumb = img.thumbnail(300, 300);
                    if thumb.save_with_format(&std_path, image::ImageFormat::Jpeg).is_ok() {
                        if let Ok(data) = std::fs::read(&std_path) {
                            let b64 = base64::engine::general_purpose::STANDARD.encode(&data);
                            return Some(format!("data:image/jpeg;base64,{}", b64));
                        }
                    }
                }
            }
        } else {
            // JPG: 直接生成
            if let Ok(std_path) = file_manager::get_thumbnail_path(hash) {
                if raw_processor::generate_thumbnail(source, &std_path, 300).is_ok() {
                    if let Ok(data) = std::fs::read(&std_path) {
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&data);
                        return Some(format!("data:image/jpeg;base64,{}", b64));
                    }
                }
            }
        }
    }

    None
}

/// 获取原图 base64 数据（用于大图预览）
///
/// JPG: 直接读取文件并 base64
/// RAW: 提取内嵌预览；失败则生成 1200px 缩略图回退
#[tauri::command]
pub fn get_image_data(
    filepath: String,
) -> Result<String, String> {
    use base64::Engine;

    let path = std::path::Path::new(&filepath);
    if !path.exists() {
        return Err(format!("文件不存在: {}", filepath));
    }

    let detection = crate::core::camera_detector::detect_from_path(path);
    let is_raw = detection.file_type == crate::core::camera_detector::FileType::Raw;

    let data = if is_raw {
        read_raw_image_data(path).map_err(|e| format!("RAW: {}", e))?
    } else {
        std::fs::read(path).map_err(|e| format!("读取文件失败: {}", e))?
    };

    let b64 = base64::engine::general_purpose::STANDARD.encode(&data);
    Ok(format!("data:image/jpeg;base64,{}", b64))
}

/// 更新照片评分
#[tauri::command]
pub fn update_rating(
    state: State<'_, AppState>,
    id: i64,
    rating: i32,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
    photo_repo::update_rating(&db, id, rating)
        .map_err(|e| format!("更新评分失败: {}", e))
}

/// 批量更新照片评分
#[tauri::command]
pub fn update_rating_batch(
    state: State<'_, AppState>,
    ids: Vec<i64>,
    rating: i32,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
    photo_repo::update_rating_batch(&db, &ids, rating)
        .map_err(|e| format!("批量更新评分失败: {}", e))
}
