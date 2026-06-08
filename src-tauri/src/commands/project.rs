// 项目管理命令
//
// 项目制设计：打开文件夹 = 打开项目
// 类似 VS Code 打开工作区，照片保持在原位不复制
//
// 核心流程：
// 1. 用户选择文件夹 → 扫描照片 → 缓存元数据和缩略图到数据库
// 2. 所有操作限定在当前项目内
// 3. 项目信息存储在数据库，支持最近打开列表

use tauri::{State, Emitter, AppHandle};
use crate::AppState;
use crate::core::{source_scanner, app_finder, photo_importer};
use crate::db::{photo_repo, settings_repo};
use crate::constants;
use crate::services::project_split_service::{
    CreateProjectsFromAppearanceGroupsRequest, SplitProjectsResult,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use rayon::prelude::*;

/// 项目信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectInfo {
    pub id: i64,
    pub name: String,
    pub folder_path: String,
    pub photo_count: i64,
    pub created_at: String,
}

/// 扫描文件夹并建立项目
///
/// 不复制文件，只扫描元数据和生成缩略图
#[tauri::command]
pub fn open_project(
    state: State<'_, AppState>,
    folder_path: String,
    project_name: Option<String>,
) -> Result<ProjectInfo, String> {
    let folder = PathBuf::from(&folder_path);
    if !folder.exists() || !folder.is_dir() {
        return Err(format!("文件夹不存在: {}", folder_path));
    }

    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    let name = project_name.unwrap_or_else(|| {
        folder.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    });

    let project_id = crate::services::project_service::get_or_create_project(&db, &name, &folder_path)?;

    log::info!("打开项目: {} (ID={})", name, project_id);

    Ok(ProjectInfo {
        id: project_id,
        name,
        folder_path,
        photo_count: 0,
        created_at: String::new(),
    })
}

/// 扫描当前项目的照片并缓存到数据库
///
/// rayon 并行处理所有文件（哈希+EXIF+缩略图），全部完成后通知前端
#[tauri::command]
pub async fn scan_project(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: i64,
) -> Result<ScanProjectResult, String> {
    let state = state.inner().clone();
    let app_clone = app.clone();
    let result = tokio::task::spawn_blocking(move || {
        scan_project_impl(&state, project_id, &app_clone)
    }).await.map_err(|e| format!("扫描任务失败: {}", e))?;

    if let Ok(ref r) = result {
        if r.added > 0 {
            let _ = app.emit("import-completed", project_id);
        }
    }

    result
}

/// scan_project 的实际实现
///
/// rayon 并行：哈希 + EXIF + 缩略图同时生成，全部完成后批量写入数据库
fn scan_project_impl(
    state: &AppState,
    project_id: i64,
    app: &AppHandle,
) -> Result<ScanProjectResult, String> {
    // 获取项目信息 + 检查是否已有照片
    let (folder_path, existing_count) = {
        let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
        let path: String = db.query_row(
            "SELECT COALESCE(folder_path, '') FROM projects WHERE id = ?1",
            rusqlite::params![project_id],
            |row| row.get(0),
        ).map_err(|e| format!("项目不存在: {}", e))?;

        let count: i64 = db.query_row(
            "SELECT COUNT(*) FROM photos WHERE project_id = ?1 AND is_deleted = 0",
            rusqlite::params![project_id],
            |row| row.get(0),
        ).unwrap_or(0);

        (path, count)
    };

    if folder_path.is_empty() {
        return Err("项目没有关联文件夹路径".into());
    }

    let thumb_size: u32 = {
        let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
        settings_repo::get_setting(&db, "thumbnail_size")
            .ok()
            .flatten()
            .and_then(|s| s.parse().ok())
            .unwrap_or(constants::DEFAULT_THUMBNAIL_SIZE)
    };

    let folder = PathBuf::from(&folder_path);
    let scan_result = source_scanner::scan_directory(&folder, "local_folder", true)
        .map_err(|e| format!("扫描失败: {}", e))?;

    // 收集所有文件路径
    let all_paths: Vec<String> = scan_result.groups.iter()
        .flat_map(|g| g.files.iter().map(|f| f.path.clone()))
        .collect();

    // 增量扫描：识别新增文件 + 识别被外部修改的文件
    let new_paths: Vec<String> = if existing_count > 0 {
        // 从 DB 读取已有文件的 filepath 和 modified_at
        let existing_records: std::collections::HashMap<String, Option<i64>> = {
            let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
            let mut stmt = db.prepare(
                "SELECT filepath, modified_at FROM photos WHERE project_id = ?1 AND is_deleted = 0"
            ).map_err(|e| format!("查询失败: {}", e))?;
            stmt.query_map(rusqlite::params![project_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Option<i64>>(1)?))
            })
            .map(|rows| rows.filter_map(|r| r.ok()).collect())
            .unwrap_or_default()
        };

        let mut to_process: Vec<String> = Vec::new();

        for path_str in &all_paths {
            match existing_records.get(path_str) {
                None => {
                    // 文件不在 DB 中 → 新增
                    to_process.push(path_str.clone());
                }
                Some(db_mtime) => {
                    // 文件已在 DB 中 → 检查是否被外部修改
                    let fs_mtime = std::fs::metadata(path_str)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs() as i64);

                    match (db_mtime, fs_mtime) {
                        (Some(db_t), Some(fs_t)) if fs_t > *db_t => {
                            log::info!("文件已变更，将重新处理: {}", path_str);
                            to_process.push(path_str.clone());
                        }
                        _ => {} // 未变化，跳过
                    }
                }
            }
        }

        if to_process.is_empty() {
            log::info!("项目已有 {} 张照片，无新增或变更文件，跳过扫描", existing_count);
            return Ok(ScanProjectResult {
                total: existing_count as usize,
                added: 0,
                skipped: existing_count as usize,
                failed: 0,
            });
        }

        let new_count = to_process.iter().filter(|p| !existing_records.contains_key(*p)).count();
        let changed_count = to_process.len() - new_count;
        log::info!("增量扫描: 已有 {} 张，{} 个新文件，{} 个变更文件", existing_count, new_count, changed_count);
        to_process
    } else {
        all_paths
    };

    let total = new_paths.len();

    // 通知前端：开始扫描
    let _ = app.emit("scan-start", serde_json::json!({"project_id": project_id, "total": total}));

    let config = photo_importer::ImportConfig {
        thumb_size,
        project_id: Some(project_id),
        source_type: "local_folder".to_string(),
    };

    // ─── rayon 并行处理新文件 ───
    let processed: Vec<_> = new_paths.par_iter().map(|source_path| {
        let path = PathBuf::from(source_path);
        photo_importer::process_file(&path, &config)
    }).collect();

    log::info!("并行处理完成，开始写入数据库");

    // ─── 串行写入数据库（事务批量提交）───
    let mut added = 0u32;
    let skipped = 0u32;
    let mut failed = 0u32;
    let mut name_type_map: std::collections::HashMap<(String, String), i64> = std::collections::HashMap::new();

    {
        let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
        let tx = db.unchecked_transaction().map_err(|e| format!("事务创建失败: {}", e))?;

        for result in processed {
            let processed = match result {
                Ok(p) => p,
                Err(_) => { failed += 1; continue; }
            };

            // 尝试插入新记录
            match photo_repo::insert_photo(&tx, &processed.photo) {
                Ok(id) => {
                    added += 1;
                    name_type_map.insert((processed.stem, processed.file_type), id);
                }
                Err(rusqlite::Error::SqliteFailure(e, _))
                    if e.code == rusqlite::ErrorCode::ConstraintViolation =>
                {
                    // filepath 唯一约束冲突 → 文件被外部修改，更新内容
                    match photo_repo::update_photo_by_filepath(
                        &tx,
                        &processed.photo.filepath,
                        &processed.hash,
                        processed.photo.file_size,
                        &processed.photo.thumbnail_path,
                    ) {
                        Ok(()) => {
                            added += 1;
                            log::info!("更新已变更文件: {}", processed.photo.filename);
                        }
                        Err(_) => { failed += 1; }
                    }
                }
                Err(_) => { failed += 1; }
            }
        }

        // RAW-JPG 配对
        for (jpg_id, raw_id) in photo_importer::find_pairings(&name_type_map) {
            let _ = photo_repo::update_paired_id(&tx, jpg_id, raw_id);
            let _ = photo_repo::update_paired_id(&tx, raw_id, jpg_id);
        }

        tx.commit().map_err(|e| format!("事务提交失败: {}", e))?;
    }

    // 通知前端：全部完成
    let _ = app.emit("scan-done", serde_json::json!({
        "project_id": project_id,
        "added": added,
        "skipped": skipped,
        "failed": failed,
    }));

    log::info!("项目扫描完成: 新增={}, 跳过={}, 失败={}", added, skipped, failed);

    Ok(ScanProjectResult {
        total,
        added: added as usize,
        skipped: skipped as usize,
        failed: failed as usize,
    })
}

/// 项目扫描结果
#[derive(Debug, Serialize)]
pub struct ScanProjectResult {
    pub total: usize,
    pub added: usize,
    pub skipped: usize,
    pub failed: usize,
}

/// 列出最近打开的项目
#[tauri::command]
pub fn list_projects(
    state: State<'_, AppState>,
) -> Result<Vec<ProjectInfo>, String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    let mut stmt = db.prepare(
        &format!("SELECT p.id, p.name, COALESCE(p.folder_path, '') as folder_path,
                (SELECT COUNT(*) FROM photos WHERE project_id = p.id AND is_deleted = 0) as photo_count,
                p.created_at
         FROM projects p
         ORDER BY p.updated_at DESC
         LIMIT {}", constants::PROJECT_LIST_LIMIT)
    ).map_err(|e| format!("查询失败: {}", e))?;

    let projects = stmt.query_map([], |row| {
        Ok(ProjectInfo {
            id: row.get(0)?,
            name: row.get(1)?,
            folder_path: row.get(2)?,
            photo_count: row.get(3)?,
            created_at: row.get(4)?,
        })
    }).map_err(|e| format!("查询失败: {}", e))?
    .filter_map(|r| r.ok())
    .collect();

    Ok(projects)
}

/// 打开图片（系统默认或指定软件）
#[tauri::command]
pub fn open_with(
    file_path: String,
    app_path: Option<String>,
) -> Result<(), String> {
    log::info!("open_with: file={:?}, app={:?}", file_path, app_path);

    if !std::path::Path::new(&file_path).exists() {
        log::error!("文件不存在: {}", file_path);
        return Err(format!("文件不存在: {}", file_path));
    }

    if let Some(app) = app_path {
        let resolved_path = app_finder::find_app_path(&app);

        match resolved_path {
            Some(path) => {
                let path_str = path.to_string_lossy().to_string();
                log::info!("找到软件: {} -> {}", app, path_str);
                launch_app_with_file(&path_str, &file_path)
            }
            None => {
                log::warn!("未找到软件: {}，尝试直接使用名称", app);
                launch_app_with_file(&app, &file_path)
            }
        }
    } else {
        log::info!("使用系统默认方式打开");
        open_with_system_default(&file_path)
    }
}

fn launch_app_with_file(app_path: &str, file_path: &str) -> Result<(), String> {
    log::info!("启动应用: {} 打开: {}", app_path, file_path);

    let result = std::process::Command::new(app_path)
        .arg(file_path)
        .spawn();

    match result {
        Ok(_) => {
            log::info!("成功启动: {}", app_path);
            Ok(())
        }
        Err(e) => {
            log::error!("启动 {} 失败: {}", app_path, e);
            Err(format!("启动失败: {}", e))
        }
    }
}

fn open_with_system_default(file_path: &str) -> Result<(), String> {
    log::info!("open_with_system_default: {:?}", file_path);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        log::info!("使用 cmd /C start 打开: {}", file_path);

        let result = std::process::Command::new("cmd")
            .args(["/C", "start", "", file_path])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();

        match result {
            Ok(_) => {
                log::info!("系统默认打开成功");
                Ok(())
            }
            Err(e) => {
                log::error!("系统默认打开失败: {}", e);
                Err(format!("打开失败: {}", e))
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(file_path)
            .spawn()
            .map_err(|e| format!("打开失败: {}", e))?;
        Ok(())
    }

    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(file_path)
            .spawn()
            .map_err(|e| format!("打开失败: {}", e))?;
        Ok(())
    }
}

/// 搜索已安装应用
#[tauri::command]
pub fn search_installed_apps(name: String) -> Result<Vec<InstalledAppInfo>, String> {
    log::info!("搜索已安装应用: {}", name);
    let results = app_finder::search_app(&name);
    Ok(results.into_iter().map(|app| InstalledAppInfo {
        name: app.name,
        path: app.path.map(|p| p.to_string_lossy().to_string()),
        version: app.version,
    }).collect())
}

/// 列出所有已安装应用
#[tauri::command]
pub fn list_installed_apps() -> Result<Vec<InstalledAppInfo>, String> {
    log::info!("列出所有已安装应用");
    let apps = app_finder::list_all_apps();
    Ok(apps.into_iter().map(|app| InstalledAppInfo {
        name: app.name,
        path: app.path.map(|p| p.to_string_lossy().to_string()),
        version: app.version,
    }).collect())
}

#[tauri::command]
pub async fn create_projects_from_appearance_groups(
    app: AppHandle,
    state: State<'_, AppState>,
    request: CreateProjectsFromAppearanceGroupsRequest,
) -> Result<SplitProjectsResult, String> {
    let state_clone = state.inner().clone();
    let app_clone = app.clone();
    tokio::task::spawn_blocking(move || {
        let db = state_clone.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
        let result = crate::services::project_split_service::create_projects_from_appearance_groups_core(&db, &request)?;
        drop(db);
        for project in &result.created_projects {
            let _ = scan_project_impl(&state_clone, project.project_id, &app_clone);
        }
        Ok(result)
    }).await.map_err(|e| format!("拆分项目任务失败: {}", e))?
}

/// 已安装应用信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledAppInfo {
    pub name: String,
    pub path: Option<String>,
    pub version: Option<String>,
}

/// 删除项目（不删除源文件）
#[tauri::command]
pub async fn delete_project(
    state: State<'_, AppState>,
    project_id: i64,
) -> Result<(), String> {
    log::info!("delete_project: project_id={}", project_id);

    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || {
        delete_project_impl(&state, project_id)
    }).await.map_err(|e| format!("删除任务失败: {}", e))?
}

fn delete_project_impl(
    state: &AppState,
    project_id: i64,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    let mut stmt = db.prepare(
        "SELECT thumbnail_path FROM photos WHERE project_id = ?1 AND thumbnail_path IS NOT NULL"
    ).map_err(|e| format!("查询失败: {}", e))?;
    let thumbnail_paths: Vec<String> = stmt.query_map(rusqlite::params![project_id], |row| row.get(0))
        .map_err(|e| format!("查询失败: {}", e))?
        .filter_map(|r| r.ok())
        .collect();
    drop(stmt);

    let photos_deleted = db.execute(
        "UPDATE photos SET is_deleted = 1 WHERE project_id = ?1 AND is_deleted = 0",
        rusqlite::params![project_id],
    ).map_err(|e| format!("删除照片记录失败: {}", e))?;
    log::info!("软删除了 {} 条照片记录", photos_deleted);

    let affected = db.execute(
        "DELETE FROM projects WHERE id = ?1",
        rusqlite::params![project_id],
    ).map_err(|e| format!("删除项目失败: {}", e))?;
    log::info!("删除了 {} 条项目记录", affected);

    if affected == 0 {
        return Err(format!("项目不存在: {}", project_id));
    }

    let mut thumbs_deleted = 0;
    for thumb_path in thumbnail_paths {
        if std::fs::remove_file(&thumb_path).is_ok() {
            thumbs_deleted += 1;
        }
    }
    log::info!("清理了 {} 个缩略图缓存", thumbs_deleted);

    log::info!("项目已删除: ID={}（源文件未动）", project_id);
    Ok(())
}
