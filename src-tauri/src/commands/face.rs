// 人脸识别 Tauri 命令
// 提供人脸分类、人物管理、进度查询等前端可调用的接口

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::db::person_repo;
use crate::face::inference::FaceInference;
use crate::face::model_manager::ModelManager;
use crate::face::pipeline;
use crate::AppState;

/// 人脸分类取消标志（全局共享）
pub struct FaceCancelFlag(pub Arc<AtomicBool>);

/// 人脸分类进度事件的 payload
#[derive(Clone, Serialize)]
struct FaceProgressPayload {
    phase: String,
    current: usize,
    total: usize,
    current_file: String,
    percentage: f32,
}

/// 人脸分类完成事件的 payload
#[derive(Clone, Serialize)]
struct FaceCompletedPayload {
    success: bool,
    message: String,
    total_photos: usize,
    processed_photos: usize,
    total_faces: usize,
    persons_found: usize,
}

// ============================================================
// 人脸分类命令
// ============================================================

/// 启动人脸分类（异步执行，通过事件推送进度）
#[tauri::command]
pub async fn start_face_classification(
    app: AppHandle,
    state: State<'_, AppState>,
    cancel_flag: State<'_, FaceCancelFlag>,
    project_id: i64,
    match_threshold: Option<f32>,
) -> Result<(), String> {
    // 重置取消标志
    cancel_flag.0.store(false, Ordering::Relaxed);

    let db = state.db.clone();
    let cancel = cancel_flag.0.clone();
    let app_handle = app.clone();
    let threshold = match_threshold.unwrap_or(0.65);

    // 获取模型路径
    let resource_dir = app.path().resource_dir()
        .map_err(|e| format!("获取资源目录失败: {}", e))?;

    let model_manager = ModelManager::new(&resource_dir);

    // 检查模型文件
    if let Err(e) = model_manager.check_models() {
        return Err(format!("模型文件检查失败: {}", e));
    }

    // 初始化推理引擎
    let mut inference = FaceInference::new(model_manager.models_dir().to_path_buf())
        .map_err(|e| format!("初始化推理引擎失败: {}", e))?;

    log::info!("启动人脸分类，项目ID: {}, 阈值: {}", project_id, threshold);

    // 在后台线程执行分类（db 是 Arc<Mutex<Connection>>，pipeline 内部按需加锁）
    tokio::task::spawn_blocking(move || {
        let result = pipeline::run_face_classification(
                &db,
                &mut inference,
                project_id,
                threshold,
                cancel.clone(),
                |progress| {
                    // 发送进度事件到前端
                    let total = if progress.total > 0 { progress.total } else { 1 };
                    let percentage = (progress.current as f32 / total as f32 * 100.0).min(100.0);

                    let payload = FaceProgressPayload {
                        phase: progress.phase.clone(),
                        current: progress.current,
                        total: progress.total,
                        current_file: progress.current_file.clone(),
                        percentage,
                    };

                    if let Err(e) = app_handle.emit("face-progress", &payload) {
                        log::warn!("发送进度事件失败: {}", e);
                    }
                },
            );

        // 发送完成事件
        match result {
            Ok(classification_result) => {
                log::info!(
                    "人脸分类完成: 处理 {}/{} 张照片, 发现 {} 张人脸, {} 个人物",
                    classification_result.processed_photos,
                    classification_result.total_photos,
                    classification_result.total_faces,
                    classification_result.persons_found
                );

                let _ = app_handle.emit("face-completed", &FaceCompletedPayload {
                    success: true,
                    message: format!(
                        "分类完成！处理 {} 张照片，发现 {} 张人脸，{} 个人物",
                        classification_result.processed_photos,
                        classification_result.total_faces,
                        classification_result.persons_found
                    ),
                    total_photos: classification_result.total_photos,
                    processed_photos: classification_result.processed_photos,
                    total_faces: classification_result.total_faces,
                    persons_found: classification_result.persons_found,
                });
            }
            Err(e) => {
                log::error!("人脸分类失败: {}", e);
                let _ = app_handle.emit("face-completed", &FaceCompletedPayload {
                    success: false,
                    message: format!("分类失败: {}", e),
                    total_photos: 0,
                    processed_photos: 0,
                    total_faces: 0,
                    persons_found: 0,
                });
            }
        }
    });

    Ok(())
}

/// 取消正在进行的人脸分类
#[tauri::command]
pub fn cancel_face_classification(cancel_flag: State<'_, FaceCancelFlag>) -> Result<(), String> {
    cancel_flag.0.store(true, Ordering::Relaxed);
    log::info!("用户取消人脸分类");
    Ok(())
}

// ============================================================
// 人物管理命令
// ============================================================

/// 获取所有人物列表（含统计信息）
#[tauri::command]
pub fn list_persons(state: State<'_, AppState>) -> Result<Vec<person_repo::PersonWithStats>, String> {
    let conn = state.db.lock().map_err(|e| format!("锁获取失败: {}", e))?;

    // 获取人物列表
    let mut persons = person_repo::list_persons_with_stats(&conn)
        .map_err(|e| format!("获取人物列表失败: {}", e))?;

    // 为每个人物填充头像缩略图
    for person in &mut persons {
        if let Some(photo_id) = person.avatar_photo_id {
            person.avatar_thumbnail = read_photo_thumbnail(&conn, photo_id);
        }
    }

    Ok(persons)
}

/// 读取照片缩略图并转为 base64 data URI
fn read_photo_thumbnail(conn: &rusqlite::Connection, photo_id: i64) -> Option<String> {
    let path: Option<String> = conn.query_row(
        "SELECT thumbnail_path FROM photos WHERE id = ?1",
        rusqlite::params![photo_id],
        |row| row.get(0),
    ).ok()?;

    let path = path?;
    let data = std::fs::read(&path).ok()?;

    use base64::Engine;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&data);
    Some(format!("data:image/jpeg;base64,{}", encoded))
}

/// 获取人物的照片列表（分页）
#[tauri::command]
pub fn get_person_photos(
    state: State<'_, AppState>,
    person_id: i64,
    page: Option<i64>,
    page_size: Option<i64>,
) -> Result<serde_json::Value, String> {
    let conn = state.db.lock().map_err(|e| format!("锁获取失败: {}", e))?;
    let p = page.unwrap_or(1);
    let ps = page_size.unwrap_or(50);

    let (photos, total) = person_repo::get_photos_by_person(&conn, person_id, p, ps)
        .map_err(|e| format!("获取照片失败: {}", e))?;

    // 为每张照片添加 thumbnail_data
    let photos_with_thumbs: Vec<serde_json::Value> = photos
        .iter()
        .map(|photo| {
            let thumbnail_data = photo
                .thumbnail_path
                .as_ref()
                .and_then(|path| {
                    std::fs::read(path).ok().map(|data| {
                        use base64::Engine;
                        let encoded = base64::engine::general_purpose::STANDARD.encode(&data);
                        format!("data:image/jpeg;base64,{}", encoded)
                    })
                });

            serde_json::json!({
                "id": photo.id,
                "filename": photo.filename,
                "file_type": photo.file_type,
                "thumbnail_path": photo.thumbnail_path,
                "thumbnail_data": thumbnail_data,
                "rating": photo.rating,
                "shot_at": photo.shot_at,
            })
        })
        .collect();

    Ok(serde_json::json!({
        "photos": photos_with_thumbs,
        "total": total,
        "page": p,
        "page_size": ps,
    }))
}

/// 重命名人物
#[tauri::command]
pub fn rename_person(
    state: State<'_, AppState>,
    person_id: i64,
    name: String,
) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| format!("锁获取失败: {}", e))?;
    person_repo::update_person_name(&conn, person_id, &name)
        .map_err(|e| format!("重命名失败: {}", e))
}

/// 合并两个人物
#[tauri::command]
pub fn merge_persons(
    state: State<'_, AppState>,
    from_id: i64,
    to_id: i64,
) -> Result<(), String> {
    if from_id == to_id {
        return Err("不能合并同一个人物".to_string());
    }

    let conn = state.db.lock().map_err(|e| format!("锁获取失败: {}", e))?;
    person_repo::merge_persons(&conn, from_id, to_id)
        .map_err(|e| format!("合并失败: {}", e))
}

/// 拆分人物：将指定的 face 记录设为未分配
#[tauri::command]
pub fn unmerge_person(
    state: State<'_, AppState>,
    face_ids: Vec<i64>,
) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| format!("锁获取失败: {}", e))?;
    person_repo::unmerge_faces(&conn, &face_ids)
        .map_err(|e| format!("拆分失败: {}", e))
}

/// 设置人物头像
#[tauri::command]
pub fn set_person_avatar(
    state: State<'_, AppState>,
    person_id: i64,
    photo_id: i64,
) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| format!("锁获取失败: {}", e))?;
    person_repo::update_person_avatar(&conn, person_id, photo_id)
        .map_err(|e| format!("设置头像失败: {}", e))
}

/// 删除人物（不删除照片）
#[tauri::command]
pub fn delete_person(
    state: State<'_, AppState>,
    person_id: i64,
) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| format!("锁获取失败: {}", e))?;
    person_repo::delete_person(&conn, person_id)
        .map_err(|e| format!("删除人物失败: {}", e))
}

// ============================================================
// 状态查询命令
// ============================================================

/// 获取人脸处理状态
#[tauri::command]
pub fn get_face_detection_status(
    state: State<'_, AppState>,
    project_id: i64,
) -> Result<person_repo::FaceProcessingStatus, String> {
    let conn = state.db.lock().map_err(|e| format!("锁获取失败: {}", e))?;
    person_repo::get_face_processing_status(&conn, project_id)
        .map_err(|e| format!("获取状态失败: {}", e))
}

/// 获取人脸设置
#[tauri::command]
pub fn get_face_settings(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let conn = state.db.lock().map_err(|e| format!("锁获取失败: {}", e))?;

    let face_provider = crate::db::settings_repo::get_setting(&conn, "face_provider")
        .map_err(|e| e.to_string())?
        .unwrap_or_else(|| "local".to_string());

    let match_threshold = crate::db::settings_repo::get_setting(&conn, "face_match_threshold")
        .map_err(|e| e.to_string())?
        .unwrap_or_else(|| "0.65".to_string());

    Ok(serde_json::json!({
        "face_provider": face_provider,
        "match_threshold": match_threshold,
    }))
}

/// 更新人脸设置
#[tauri::command]
pub fn update_face_settings(
    state: State<'_, AppState>,
    settings: serde_json::Value,
) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| format!("锁获取失败: {}", e))?;

    if let Some(provider) = settings.get("face_provider").and_then(|v| v.as_str()) {
        crate::db::settings_repo::update_setting(&conn, "face_provider", provider)
            .map_err(|e| e.to_string())?;
    }

    if let Some(threshold) = settings.get("match_threshold").and_then(|v| v.as_str()) {
        crate::db::settings_repo::update_setting(&conn, "face_match_threshold", threshold)
            .map_err(|e| e.to_string())?;
    }

    Ok(())
}

/// 获取模型状态
#[tauri::command]
pub fn get_model_status(app: AppHandle) -> Result<serde_json::Value, String> {
    let resource_dir = app.path().resource_dir()
        .map_err(|e| format!("获取资源目录失败: {}", e))?;

    let model_manager = ModelManager::new(&resource_dir);
    let status = model_manager.get_status();

    Ok(serde_json::json!({
        "models_dir": status.models_dir,
        "available": status.available,
        "missing": status.missing,
        "all_ready": status.all_ready,
    }))
}

/// 清除所有人脸数据（重新分类前调用）
#[tauri::command]
pub fn clear_all_face_data(state: State<'_, AppState>) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| format!("锁获取失败: {}", e))?;
    person_repo::delete_all_face_data(&conn)
        .map_err(|e| format!("清除数据失败: {}", e))?;
    log::info!("已清除所有人脸数据");
    Ok(())
}

/// 获取照片的人脸信息
#[tauri::command]
pub fn get_photo_faces(
    state: State<'_, AppState>,
    photo_id: i64,
) -> Result<Vec<person_repo::FaceRecord>, String> {
    let conn = state.db.lock().map_err(|e| format!("锁获取失败: {}", e))?;
    person_repo::get_faces_by_photo(&conn, photo_id)
        .map_err(|e| format!("获取人脸信息失败: {}", e))
}
