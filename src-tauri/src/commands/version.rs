// 图片版本链管理命令
//
// 提供版本链的查询、手动关联、导出等功能
// 以及导出目录监听的启停控制

use tauri::{State, Emitter, AppHandle};
use crate::AppState;
use crate::db::{version_repo, photo_repo, settings_repo};
use crate::core::{version_tracker, export_watcher, file_manager};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// 版本信息（前端用）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionInfo {
    pub id: i64,
    pub original_photo_id: i64,
    pub version_number: i64,
    pub file_path: String,
    pub file_name: String,
    pub source_app: Option<String>,
    pub file_size: Option<i64>,
    pub hash: Option<String>,
    pub created_at: String,
}

impl From<version_repo::PhotoVersion> for VersionInfo {
    fn from(v: version_repo::PhotoVersion) -> Self {
        Self {
            id: v.id,
            original_photo_id: v.original_photo_id,
            version_number: v.version_number,
            file_path: v.file_path,
            file_name: v.file_name,
            source_app: v.source_app,
            file_size: v.file_size,
            hash: v.hash,
            created_at: v.created_at,
        }
    }
}

/// 获取某张照片的版本链
#[tauri::command]
pub fn get_photo_versions(
    state: State<'_, AppState>,
    photo_id: i64,
) -> Result<Vec<VersionInfo>, String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
    let versions = version_repo::get_versions_by_original(&db, photo_id)
        .map_err(|e| format!("查询版本链失败: {}", e))?;
    Ok(versions.into_iter().map(VersionInfo::from).collect())
}

/// 手动关联版本文件
#[tauri::command]
pub fn link_version(
    state: State<'_, AppState>,
    app: AppHandle,
    original_photo_id: i64,
    version_file_path: String,
    source_app: Option<String>,
) -> Result<VersionInfo, String> {
    let path = PathBuf::from(&version_file_path);
    if !path.exists() {
        return Err(format!("文件不存在: {}", version_file_path));
    }

    let file_name = path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();

    let file_size = std::fs::metadata(&path)
        .map(|m| m.len() as i64)
        .ok();

    let hash = file_manager::compute_file_hash(&path).ok();

    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    // 计算下一个版本号
    let latest = version_repo::get_latest_version(&db, original_photo_id)
        .map_err(|e| format!("查询版本失败: {}", e))?;
    let next_version = latest.map(|v| v.version_number + 1).unwrap_or(1);

    let id = version_repo::insert_version(
        &db,
        original_photo_id,
        next_version,
        &version_file_path,
        &file_name,
        source_app.as_deref(),
        file_size,
        hash.as_deref(),
    ).map_err(|e| format!("插入版本记录失败: {}", e))?;

    let version = VersionInfo {
        id,
        original_photo_id,
        version_number: next_version,
        file_path: version_file_path,
        file_name,
        source_app,
        file_size,
        hash,
        created_at: String::new(),
    };

    let _ = app.emit("version-linked", serde_json::json!({
        "original_id": original_photo_id,
        "version": version,
    }));

    Ok(version)
}

/// 取消版本关联
#[tauri::command]
pub fn unlink_version(
    state: State<'_, AppState>,
    version_id: i64,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
    version_repo::delete_version(&db, version_id)
        .map_err(|e| format!("删除版本记录失败: {}", e))?;
    Ok(())
}

/// 导出原图 + 最新版本到指定目录
#[tauri::command]
pub async fn export_final(
    state: State<'_, AppState>,
    photo_id: i64,
    output_dir: String,
) -> Result<Vec<String>, String> {
    let state = state.inner().clone();
    let output = PathBuf::from(&output_dir);

    tokio::task::spawn_blocking(move || {
        export_final_impl(&state, photo_id, &output)
    }).await.map_err(|e| format!("导出任务失败: {}", e))?
}

fn export_final_impl(
    state: &AppState,
    photo_id: i64,
    output_dir: &PathBuf,
) -> Result<Vec<String>, String> {
    if !output_dir.exists() {
        std::fs::create_dir_all(output_dir)
            .map_err(|e| format!("创建输出目录失败: {}", e))?;
    }

    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    // 获取原图信息
    let photo = photo_repo::get_photo_by_id(&db, photo_id)
        .map_err(|e| format!("查询原图失败: {}", e))?
        .ok_or("原图不存在")?;

    // 获取最新版本
    let latest = version_repo::get_latest_version(&db, photo_id)
        .map_err(|e| format!("查询版本失败: {}", e))?;

    let mut exported = Vec::new();

    // 复制原图
    let orig_src = PathBuf::from(&photo.filepath);
    let orig_name = format!("original_{}", photo.filename);
    let orig_dst = output_dir.join(&orig_name);
    if orig_src.exists() {
        std::fs::copy(&orig_src, &orig_dst)
            .map_err(|e| format!("复制原图失败: {}", e))?;
        exported.push(orig_dst.to_string_lossy().to_string());
    }

    // 复制最新版本
    if let Some(ver) = latest {
        let ver_src = PathBuf::from(&ver.file_path);
        if ver_src.exists() {
            let ver_dst = output_dir.join(&ver.file_name);
            std::fs::copy(&ver_src, &ver_dst)
                .map_err(|e| format!("复制版本文件失败: {}", e))?;
            exported.push(ver_dst.to_string_lossy().to_string());
        }
    }

    Ok(exported)
}

/// 启动导出目录监听
#[tauri::command]
pub async fn start_export_watcher(
    app: AppHandle,
    state: State<'_, AppState>,
    watcher_state: State<'_, export_watcher::ExportWatcherState>,
    project_id: i64,
) -> Result<Vec<String>, String> {
    // 获取项目路径（从 folder_path 字段读取，不再是 description）
    let project_path = {
        let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
        let path: String = db.query_row(
            "SELECT COALESCE(folder_path, '') FROM projects WHERE id = ?1",
            rusqlite::params![project_id],
            |row| row.get(0),
        ).map_err(|e| format!("项目不存在: {}", e))?;
        path
    };

    if project_path.is_empty() {
        return Err("项目没有关联文件夹路径".into());
    }

    // 获取导出目录配置
    let (dir_names, custom_path) = {
        let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
        let names = settings_repo::get_setting(&db, "export_dir_name")
            .ok()
            .flatten()
            .unwrap_or_else(|| "export|导出".to_string());
        let custom = settings_repo::get_setting(&db, "export_dir_path")
            .ok()
            .flatten()
            .unwrap_or_default();
        (names, custom)
    };

    // 确定要监听的目录
    let dirs = if !custom_path.is_empty() {
        // 使用自定义路径
        vec![PathBuf::from(&custom_path)]
    } else {
        // 自动检测项目下的导出子目录
        let detected = export_watcher::detect_export_dirs(
            Path::new(&project_path),
            &dir_names,
        );
        if detected.is_empty() {
            // 没找到现有目录，创建默认的
            let default_dir = Path::new(&project_path).join("export");
            vec![default_dir]
        } else {
            detected
        }
    };

    let db_state = state.inner().clone();
    let watcher_project_id = project_id;
    let app_clone = app.clone();

    let on_new_file: Arc<dyn Fn(PathBuf) + Send + Sync> = Arc::new(move |path: PathBuf| {
        let file_name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => return,
        };

        // 解析版本文件名
        let (stem, version_number) = match version_tracker::parse_version_from_filename(&file_name) {
            Some((s, v)) => (s, v),
            None => return, // 不是版本文件格式
        };

        log::info!("检测到新版本文件: {} (stem={}, v={})", file_name, stem, version_number);

        // 在数据库中查找匹配的原图
        let result = {
            let db = match db_state.db.lock() {
                Ok(db) => db,
                Err(e) => {
                    log::error!("数据库锁获取失败: {}", e);
                    return;
                }
            };

            // 直接使用启动监听时绑定的 project_id
            let photo = match version_repo::find_original_by_stem(&db, watcher_project_id, &stem) {
                Ok(Some(p)) => p,
                _ => {
                    log::debug!("未找到匹配的原图: project_id={} stem={}", watcher_project_id, stem);
                    return;
                }
            };

            // 检查是否已有相同版本号的记录
            let file_path = path.to_string_lossy().to_string();
            let file_size = std::fs::metadata(&path).map(|m| m.len() as i64).ok();
            let hash = file_manager::compute_file_hash(&path).ok();

            // 检查是否已存在同路径记录
            if let Ok(Some(existing)) = version_repo::get_version_by_path(&db, &file_path) {
                // 同路径已存在，检查 hash 是否变化
                if let (Some(new_hash), Some(old_hash)) = (&hash, &existing.hash) {
                    if new_hash == old_hash {
                        log::debug!("文件未变化，跳过: {}", file_name);
                        return;
                    }
                }
                // hash 变化，更新记录
                if let (Some(h), Some(s)) = (&hash, file_size) {
                    let _ = version_repo::update_version_hash(&db, existing.id, h, s);
                    log::info!("版本文件内容已更新: {}", file_name);
                }
                return;
            }

            // 原子化 upsert：同版本号存在则更新，不存在则插入
            match version_repo::upsert_version_by_number(
                &db,
                photo.id,
                version_number,
                &file_path,
                &file_name,
                None,
                file_size,
                hash.as_deref(),
            ) {
                Ok(id) => {
                    log::info!("自动关联版本: {} -> 原图 {} (v{})", file_name, photo.filename, version_number);
                    Some((photo.id, VersionInfo {
                        id,
                        original_photo_id: photo.id,
                        version_number,
                        file_path,
                        file_name,
                        source_app: None,
                        file_size,
                        hash,
                        created_at: String::new(),
                    }))
                }
                Err(e) => {
                    log::error!("插入版本记录失败: {}", e);
                    None
                }
            }
        };

        // 发送事件通知前端
        if let Some((original_id, version)) = result {
            let _ = app_clone.emit("version-linked", serde_json::json!({
                "original_id": original_id,
                "version": version,
            }));
        }
    });

    let watched = watcher_state.start(dirs, on_new_file)
        .map_err(|e| format!("启动监听失败: {}", e))?;

    let _ = app.emit("watcher-status", serde_json::json!({
        "running": true,
        "dirs": watched,
    }));

    Ok(watched)
}

/// 停止导出目录监听
#[tauri::command]
pub fn stop_export_watcher(
    app: AppHandle,
    watcher_state: State<'_, export_watcher::ExportWatcherState>,
) -> Result<(), String> {
    watcher_state.stop()?;
    let _ = app.emit("watcher-status", serde_json::json!({
        "running": false,
        "dirs": [],
    }));
    Ok(())
}

/// 获取导出目录监听状态
#[tauri::command]
pub fn get_watcher_status(
    watcher_state: State<'_, export_watcher::ExportWatcherState>,
) -> Result<WatcherStatus, String> {
    Ok(WatcherStatus {
        running: watcher_state.is_running(),
        dirs: watcher_state.watched_dirs(),
    })
}

#[derive(Debug, Serialize)]
pub struct WatcherStatus {
    pub running: bool,
    pub dirs: Vec<String>,
}
