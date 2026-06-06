// 造型组（Appearance Group）Tauri 命令
//
// 核心功能：按外观/服装对照片自动分组

use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};

use rusqlite::Connection;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::AppState;
use crate::db::appearance_repo;
use crate::face::appearance::pipeline;
use crate::face::inference::FaceInference;
use crate::face::model_manager::ModelManager;
use crate::face::provider::FaceError;

/// 造型组分类取消标志
pub struct AppearanceCancelFlag(pub Arc<AtomicBool>);

/// 造型组分类进度事件 payload
#[derive(Serialize, Clone)]
struct AppearanceProgressPayload {
    phase: String,
    current: usize,
    total: usize,
    current_file: String,
    percentage: f32,
}

/// 造型组分类完成事件 payload
#[derive(Serialize, Clone)]
struct AppearanceCompletedPayload {
    success: bool,
    message: String,
    total_photos: usize,
    processed_photos: usize,
    single_photos: usize,
    group_photos: usize,
    total_detections: usize,
    groups_found: usize,
}

/// 启动造型组分类（异步执行，通过事件推送进度）
#[tauri::command]
pub async fn start_appearance_classification(
    app: AppHandle,
    state: State<'_, AppState>,
    cancel_flag: State<'_, AppearanceCancelFlag>,
    project_id: i64,
    similarity_threshold: Option<f32>,
) -> Result<(), String> {
    cancel_flag.0.store(false, Ordering::Relaxed);

    let db = state.db.clone();
    let cancel = cancel_flag.0.clone();
    let app_handle = app.clone();
    let threshold = similarity_threshold.unwrap_or(0.45);

    // 获取模型路径
    let resource_dir = app.path().resource_dir()
        .map_err(|e| format!("获取资源目录失败: {}", e))?;

    let model_manager = ModelManager::new(&resource_dir);

    // 检查模型文件
    if let Err(e) = model_manager.check_models() {
        return Err(format!("模型文件检查失败: {}", e));
    }

    // 初始化推理引擎（用于人脸检测，作为人物区域推断的输入）
    let mut inference = FaceInference::new(model_manager.models_dir().to_path_buf())
        .map_err(|e| format!("初始化推理引擎失败: {}", e))?;

    log::info!("启动造型组分类，项目ID: {}, 阈值: {}", project_id, threshold);

    tokio::task::spawn_blocking(move || {
        let result = pipeline::run_appearance_classification(
            &db,
            &mut inference,
            project_id,
            threshold,
            cancel.clone(),
            |progress| {
                let total = if progress.total > 0 { progress.total } else { 1 };
                let percentage = (progress.current as f32 / total as f32 * 100.0).min(100.0);

                let payload = AppearanceProgressPayload {
                    phase: progress.phase.clone(),
                    current: progress.current,
                    total: progress.total,
                    current_file: progress.current_file.clone(),
                    percentage,
                };

                if let Err(e) = app_handle.emit("appearance-progress", &payload) {
                    log::warn!("发送进度事件失败: {}", e);
                }
            },
        );

        match result {
            Ok(classification_result) => {
                log::info!(
                    "造型组分类完成: 处理 {}/{} 张照片，{} 单人/{} 多人，{} 检测，{} 组",
                    classification_result.processed_photos,
                    classification_result.total_photos,
                    classification_result.single_photos,
                    classification_result.group_photos,
                    classification_result.total_detections,
                    classification_result.groups_found,
                );

                let _ = app_handle.emit("appearance-completed", &AppearanceCompletedPayload {
                    success: true,
                    message: format!(
                        "分类完成！处理 {} 张照片，{} 单人/{} 多人，{} 组",
                        classification_result.processed_photos,
                        classification_result.single_photos,
                        classification_result.group_photos,
                        classification_result.groups_found,
                    ),
                    total_photos: classification_result.total_photos,
                    processed_photos: classification_result.processed_photos,
                    single_photos: classification_result.single_photos,
                    group_photos: classification_result.group_photos,
                    total_detections: classification_result.total_detections,
                    groups_found: classification_result.groups_found,
                });
            }
            Err(e) => {
                log::error!("造型组分类失败: {}", e);
                let _ = app_handle.emit("appearance-completed", &AppearanceCompletedPayload {
                    success: false,
                    message: format!("分类失败: {}", e),
                    total_photos: 0,
                    processed_photos: 0,
                    single_photos: 0,
                    group_photos: 0,
                    total_detections: 0,
                    groups_found: 0,
                });
            }
        }
    });

    Ok(())
}

/// 取消正在进行的造型组分类
#[tauri::command]
pub fn cancel_appearance_classification(cancel_flag: State<'_, AppearanceCancelFlag>) -> Result<(), String> {
    cancel_flag.0.store(true, Ordering::Relaxed);
    Ok(())
}

/// 获取项目的造型组列表
#[tauri::command]
pub fn list_appearance_groups(
    state: State<'_, AppState>,
    project_id: i64,
) -> Result<Vec<appearance_repo::AppearanceGroup>, String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
    appearance_repo::list_groups(&db, project_id)
        .map_err(|e| format!("查询失败: {}", e))
}

/// 获取造型组的照片列表（分页）
#[tauri::command]
pub fn get_appearance_group_photos(
    state: State<'_, AppState>,
    group_id: i64,
    page: Option<i64>,
    size: Option<i64>,
) -> Result<(Vec<i64>, i64), String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
    let page = page.unwrap_or(1);
    let size = size.unwrap_or(50);
    appearance_repo::get_group_photos(&db, group_id, page, size)
        .map_err(|e| format!("查询失败: {}", e))
}

/// 获取项目的外观分类状态
#[tauri::command]
pub fn get_appearance_status(
    state: State<'_, AppState>,
    project_id: i64,
) -> Result<appearance_repo::AppearanceStatus, String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
    appearance_repo::get_appearance_status(&db, project_id)
        .map_err(|e| format!("查询失败: {}", e))
}

/// 重命名造型组
#[tauri::command]
pub fn rename_appearance_group(
    state: State<'_, AppState>,
    group_id: i64,
    name: String,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
    appearance_repo::rename_group(&db, group_id, &name)
        .map_err(|e| format!("重命名失败: {}", e))
}

/// 合并多个造型组
#[tauri::command]
pub fn merge_appearance_groups(
    state: State<'_, AppState>,
    source_ids: Vec<i64>,
    target_id: i64,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
    appearance_repo::merge_groups(&db, &source_ids, target_id)
        .map_err(|e| format!("合并失败: {}", e))
}

/// 删除造型组
#[tauri::command]
pub fn delete_appearance_group(
    state: State<'_, AppState>,
    group_id: i64,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
    appearance_repo::delete_group(&db, group_id)
        .map_err(|e| format!("删除失败: {}", e))
}

/// 清除项目的所有造型组数据
#[tauri::command]
pub fn clear_appearance_data(
    state: State<'_, AppState>,
    project_id: i64,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
    appearance_repo::clear_appearance_data(&db, project_id)
        .map_err(|e| format!("清除失败: {}", e))
}
