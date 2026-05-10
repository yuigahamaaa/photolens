// 导入相关 Tauri 命令
//
// 提供以下功能：
// 1. scan_source - 扫描来源目录中的照片
// 2. import_photos - 导入照片到本地
// 3. list_sources - 列出已保存的导入来源
// 4. add_source - 添加新的导入来源

use tauri::{State, Emitter, AppHandle};
use crate::AppState;
use crate::core::{source_scanner, backup, photo_importer};
use crate::db::{photo_repo, settings_repo};
use crate::constants;
use serde::{Deserialize, Serialize};
use rayon::prelude::*;

/// 扫描来源目录
///
/// 前端调用：invoke('scan_source', { sourceType, path, recursive })
#[tauri::command]
pub fn scan_source(
    source_type: String,
    path: String,
    recursive: Option<bool>,
) -> Result<source_scanner::ScanResult, String> {
    let dir = std::path::PathBuf::from(&path);
    let recursive = recursive.unwrap_or(true);

    source_scanner::scan_directory(&dir, &source_type, recursive)
        .map_err(|e| format!("扫描失败: {}", e))
}

/// 导入照片请求参数
#[derive(Debug, Deserialize)]
pub struct ImportRequest {
    pub source_paths: Vec<String>,       // 要导入的文件路径列表
    pub project_name: String,            // 目标项目名
    pub backup_root: Option<String>,     // 备份根目录（可选）
}

/// 导入结果
#[derive(Debug, Serialize)]
pub struct ImportResult {
    pub total: usize,                    // 总文件数
    pub imported: usize,                 // 成功导入数
    pub skipped: usize,                  // 跳过数（已存在）
    pub failed: usize,                   // 失败数
    pub errors: Vec<String>,             // 错误信息列表
    pub project_id: Option<i64>,         // 创建/使用的项目 ID
}

/// 导入照片到本地
///
/// 两阶段导入：
/// 1. 并行阶段：用 rayon 并行处理文件（哈希、EXIF、缩略图）— 无锁
/// 2. 串行阶段：批量数据库操作（去重检查、备份、插入）— 短暂持锁
#[tauri::command]
pub fn import_photos(
    app: AppHandle,
    state: State<'_, AppState>,
    request: ImportRequest,
) -> Result<ImportResult, String> {
    let total = request.source_paths.len();
    log::info!("开始导入照片: 项目={}, 文件数={}", request.project_name, total);

    // 短暂持锁：读取配置 + 创建项目
    let (project_id, thumb_size, backup_root) = {
        let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

        let backup_root_config = settings_repo::get_setting(&db, "backup_root")
            .map_err(|e| format!("读取设置失败: {}", e))?;
        let backup_root = backup::get_backup_root(
            request.backup_root.as_deref().or(backup_root_config.as_deref())
        ).map_err(|e| format!("获取备份目录失败: {}", e))?;

        let project_id = crate::services::project_service::get_or_create_project(&db, &request.project_name, "")?;

        let thumb_size: u32 = settings_repo::get_setting(&db, "thumbnail_size")
            .ok()
            .flatten()
            .and_then(|s| s.parse().ok())
            .unwrap_or(constants::DEFAULT_THUMBNAIL_SIZE);

        (project_id, thumb_size, backup_root)
    }; // 锁释放

    let config = photo_importer::ImportConfig {
        thumb_size,
        project_id: Some(project_id),
        source_type: "local_folder".to_string(),
    };

    // ─── 阶段 1：并行处理文件（哈希、EXIF、缩略图）───
    // 所有 CPU/IO 密集操作在 rayon 线程池中并行执行，不持有数据库锁
    let processed_results: Vec<_> = request.source_paths
        .par_iter()
        .map(|source_path| {
            let path = std::path::PathBuf::from(source_path);
            let result = photo_importer::process_file(&path, &config);
            (source_path.clone(), path, result)
        })
        .collect();

    log::info!("并行处理完成，开始写入数据库");

    // ─── 阶段 2：串行数据库操作 ───
    let mut result = ImportResult {
        total,
        imported: 0,
        skipped: 0,
        failed: 0,
        errors: Vec::new(),
        project_id: Some(project_id),
    };
    let mut name_type_map: std::collections::HashMap<(String, String), i64> = std::collections::HashMap::new();

    {
        let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

        // 开启事务，批量插入
        let tx = db.unchecked_transaction().map_err(|e| format!("事务创建失败: {}", e))?;

        for (source_path, path, processed) in processed_results {
            let processed = match processed {
                Ok(p) => p,
                Err(e) => {
                    result.failed += 1;
                    result.errors.push(e);
                    continue;
                }
            };

            // 去重检查
            if photo_repo::exists_by_hash(&tx, &processed.hash).unwrap_or(false) {
                result.skipped += 1;
                continue;
            }

            // 备份
            let backup_dir = backup::get_project_backup_dir(&backup_root, &request.project_name);
            if let Err(e) = backup::backup_file(&path, &backup_dir) {
                result.failed += 1;
                result.errors.push(format!("备份失败 {}: {}", source_path, e));
                continue;
            }

            // 插入数据库
            match photo_repo::insert_photo(&tx, &processed.photo) {
                Ok(id) => {
                    result.imported += 1;
                    name_type_map.insert((processed.stem, processed.file_type), id);
                }
                Err(e) => {
                    result.failed += 1;
                    result.errors.push(format!("数据库写入失败 {}: {}", source_path, e));
                }
            }
        }

        // RAW-JPG 配对
        for (jpg_id, raw_id) in photo_importer::find_pairings(&name_type_map) {
            let _ = photo_repo::update_paired_id(&tx, jpg_id, raw_id);
            let _ = photo_repo::update_paired_id(&tx, raw_id, jpg_id);
        }

        // 提交事务
        tx.commit().map_err(|e| format!("事务提交失败: {}", e))?;
    } // 锁释放

    log::info!("导入完成: 总计 {}, 导入 {}, 跳过 {}, 失败 {}",
        result.total, result.imported, result.skipped, result.failed);
    if !result.errors.is_empty() {
        log::warn!("导入错误: {:?}", result.errors);
    }

    // 通知前端导入完成，触发图库刷新
    let _ = app.emit("import-completed", project_id);

    Ok(result)
}

/// 列出已保存的导入来源
#[tauri::command]
pub fn list_sources(
    state: State<'_, AppState>,
) -> Result<Vec<serde_json::Value>, String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    let mut stmt = db.prepare(
        "SELECT id, source_type, source_path, display_name, last_import_at, import_count
         FROM import_sources ORDER BY last_import_at DESC"
    ).map_err(|e| format!("查询失败: {}", e))?;

    let sources = stmt.query_map([], |row| {
        Ok(serde_json::json!({
            "id": row.get::<_, i64>(0)?,
            "source_type": row.get::<_, String>(1)?,
            "source_path": row.get::<_, String>(2)?,
            "display_name": row.get::<_, String>(3)?,
            "last_import_at": row.get::<_, Option<String>>(4)?,
            "import_count": row.get::<_, i64>(5)?,
        }))
    }).map_err(|e| format!("查询失败: {}", e))?
    .filter_map(|r| r.ok())
    .collect();

    Ok(sources)
}

/// 添加导入来源
#[tauri::command]
pub fn add_source(
    state: State<'_, AppState>,
    source_type: String,
    path: String,
    display_name: String,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    db.execute(
        "INSERT OR REPLACE INTO import_sources (source_type, source_path, display_name)
         VALUES (?1, ?2, ?3)",
        rusqlite::params![source_type, path, display_name],
    ).map_err(|e| format!("添加来源失败: {}", e))?;

    Ok(())
}

