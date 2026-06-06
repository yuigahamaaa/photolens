use tauri::{State, Emitter, AppHandle};
use crate::AppState;
use crate::db::{version_repo, edit_session_repo, photo_repo};
use crate::core::{snapshot_store, file_manager};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditBranchDto {
    pub id: i64,
    pub original_photo_id: i64,
    pub name: Option<String>,
    pub head_version_id: Option<i64>,
    pub created_from_version_id: Option<i64>,
    pub is_default: bool,
    pub created_at: String,
    pub updated_at: String,
}

impl From<edit_session_repo::EditBranch> for EditBranchDto {
    fn from(b: edit_session_repo::EditBranch) -> Self {
        Self {
            id: b.id,
            original_photo_id: b.original_photo_id,
            name: b.name,
            head_version_id: b.head_version_id,
            created_from_version_id: b.created_from_version_id,
            is_default: b.is_default,
            created_at: b.created_at,
            updated_at: b.updated_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhotoVersionNodeDto {
    pub id: i64,
    pub original_photo_id: i64,
    pub version_number: i64,
    pub file_path: String,
    pub file_name: String,
    pub source_app: Option<String>,
    pub file_size: Option<i64>,
    pub hash: Option<String>,
    pub created_at: String,
    pub parent_version_id: Option<i64>,
    pub branch_id: Option<i64>,
    pub source_session_id: Option<i64>,
    pub managed_path: Option<String>,
    pub source_path: Option<String>,
    pub status: String,
    pub is_final: bool,
    pub note: Option<String>,
}

impl From<version_repo::PhotoVersion> for PhotoVersionNodeDto {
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
            parent_version_id: v.parent_version_id,
            branch_id: v.branch_id,
            source_session_id: v.source_session_id,
            managed_path: v.managed_path,
            source_path: v.source_path,
            status: v.status,
            is_final: v.is_final,
            note: v.note,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditSessionDto {
    pub id: i64,
    pub project_id: i64,
    pub original_photo_id: i64,
    pub input_version_id: Option<i64>,
    pub branch_id: Option<i64>,
    pub target_app: String,
    pub input_path: String,
    pub expected_stem: Option<String>,
    pub watch_dirs: Option<String>,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub status: String,
    pub detected_version_id: Option<i64>,
    pub error_message: Option<String>,
}

impl From<edit_session_repo::EditSession> for EditSessionDto {
    fn from(s: edit_session_repo::EditSession) -> Self {
        Self {
            id: s.id,
            project_id: s.project_id,
            original_photo_id: s.original_photo_id,
            input_version_id: s.input_version_id,
            branch_id: s.branch_id,
            target_app: s.target_app,
            input_path: s.input_path,
            expected_stem: s.expected_stem,
            watch_dirs: s.watch_dirs,
            started_at: s.started_at,
            ended_at: s.ended_at,
            status: s.status,
            detected_version_id: s.detected_version_id,
            error_message: s.error_message,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionGraphDto {
    pub original_photo_id: i64,
    pub current_version_id: Option<i64>,
    pub branches: Vec<EditBranchDto>,
    pub versions: Vec<PhotoVersionNodeDto>,
}

fn get_or_create_default_branch(
    conn: &rusqlite::Connection,
    photo_id: i64,
) -> Result<edit_session_repo::EditBranch, String> {
    if let Some(branch) = edit_session_repo::get_default_branch(conn, photo_id)
        .map_err(|e| format!("查询默认分支失败: {}", e))?
    {
        Ok(branch)
    } else {
        edit_session_repo::create_default_branch(conn, photo_id)
            .map_err(|e| format!("创建默认分支失败: {}", e))
    }
}

fn next_version_number(
    conn: &rusqlite::Connection,
    photo_id: i64,
) -> Result<i64, String> {
    let latest = version_repo::get_latest_version(conn, photo_id)
        .map_err(|e| format!("查询最新版本失败: {}", e))?;
    Ok(latest.map(|v| v.version_number + 1).unwrap_or(1))
}

#[tauri::command]
pub fn get_version_graph(
    state: State<'_, AppState>,
    photo_id: i64,
) -> Result<VersionGraphDto, String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    let current_version_id: Option<i64> = db.query_row(
        "SELECT current_version_id FROM photos WHERE id = ?1",
        rusqlite::params![photo_id],
        |row| row.get(0),
    ).ok().flatten();

    let branches = edit_session_repo::get_branches_by_photo(&db, photo_id)
        .map_err(|e| format!("查询分支失败: {}", e))?
        .into_iter()
        .map(EditBranchDto::from)
        .collect();

    let versions = version_repo::get_version_graph(&db, photo_id)
        .map_err(|e| format!("查询版本图失败: {}", e))?
        .into_iter()
        .map(PhotoVersionNodeDto::from)
        .collect();

    Ok(VersionGraphDto {
        original_photo_id: photo_id,
        current_version_id,
        branches,
        versions,
    })
}

#[tauri::command]
pub fn start_edit_session(
    state: State<'_, AppState>,
    app: AppHandle,
    photo_id: i64,
    app_name: String,
    input_version_id: Option<i64>,
) -> Result<EditSessionDto, String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    let photo = photo_repo::get_photo_by_id(&db, photo_id)
        .map_err(|e| format!("查询照片失败: {}", e))?
        .ok_or("照片不存在")?;

    let project_id = photo.project_id.ok_or("照片未关联项目")?;

    let (resolved_version_id, input_path) = if let Some(vid) = input_version_id {
        let (ver_id, path) = db.query_row(
            "SELECT id, file_path FROM photo_versions WHERE id = ?1 AND original_photo_id = ?2",
            rusqlite::params![vid, photo_id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
        ).map_err(|e| format!("查询版本失败: {}", e))?;
        (Some(ver_id), path)
    } else {
        let current_version_id: Option<i64> = db.query_row(
            "SELECT current_version_id FROM photos WHERE id = ?1",
            rusqlite::params![photo_id],
            |row| row.get(0),
        ).ok().flatten();
        if let Some(cvid) = current_version_id {
            let path: String = db.query_row(
                "SELECT file_path FROM photo_versions WHERE id = ?1",
                rusqlite::params![cvid],
                |row| row.get(0),
            ).map_err(|e| format!("查询当前版本失败: {}", e))?;
            (Some(cvid), path)
        } else {
            (None, photo.filepath.clone())
        }
    };

    let branch = get_or_create_default_branch(&db, photo_id)?;

    let session = edit_session_repo::create_session(
        &db,
        project_id,
        photo_id,
        resolved_version_id,
        Some(branch.id),
        &app_name,
        &input_path,
        None,
    ).map_err(|e| format!("创建编辑会话失败: {}", e))?;

    let _ = app.emit("edit-session-started", serde_json::json!({
        "session_id": session.id,
        "photo_id": photo_id,
        "input_path": input_path,
    }));

    Ok(EditSessionDto::from(session))
}

#[tauri::command]
pub fn complete_edit_session(
    state: State<'_, AppState>,
    app: AppHandle,
    session_id: i64,
    exported_file_path: String,
) -> Result<PhotoVersionNodeDto, String> {
    let source_path = Path::new(&exported_file_path);
    if !source_path.exists() {
        return Err(format!("导出文件不存在: {}", exported_file_path));
    }

    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    let session = edit_session_repo::get_session(&db, session_id)
        .map_err(|e| format!("查询会话失败: {}", e))?;

    if session.status != "open" && session.status != "needs_manual_link" {
        return Err(format!("会话状态不允许完成: {}", session.status));
    }

    let source_hash = file_manager::compute_file_hash(source_path)
        .map_err(|e| format!("计算文件hash失败: {}", e))?;

    if let Some(input_ver_id) = session.input_version_id {
        let input_hash: Option<String> = db.query_row(
            "SELECT hash FROM photo_versions WHERE id = ?1",
            rusqlite::params![input_ver_id],
            |row| row.get(0),
        ).ok().flatten();
        if input_hash.as_deref() == Some(&source_hash) {
            return Err("导出文件与输入版本 hash 相同，未产生新版本".to_string());
        }
    }

    let branch = get_or_create_default_branch(&db, session.original_photo_id)?;

    let version_number = next_version_number(&db, session.original_photo_id)?;

    let file_name = source_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();

    let project_folder: String = db.query_row(
        "SELECT COALESCE(folder_path, '') FROM projects WHERE id = ?1",
        rusqlite::params![session.project_id],
        |row| row.get(0),
    ).map_err(|e| format!("查询项目路径失败: {}", e))?;

    let snapshot = snapshot_store::create_managed_snapshot(
        &project_folder,
        session.original_photo_id,
        branch.id,
        version_number,
        &session.target_app,
        source_path,
    )?;

    let version_id = version_repo::insert_version_with_parent(
        &db,
        session.original_photo_id,
        version_number,
        &snapshot.managed_path,
        &file_name,
        Some(&session.target_app),
        Some(snapshot.file_size),
        Some(&snapshot.hash),
        session.input_version_id,
        Some(branch.id),
        Some(session.id),
        Some(&snapshot.managed_path),
        Some(&exported_file_path),
    ).map_err(|e| format!("插入版本记录失败: {}", e))?;

    edit_session_repo::update_branch_head(&db, branch.id, version_id)
        .map_err(|e| format!("更新分支头失败: {}", e))?;

    db.execute(
        "UPDATE photos SET current_version_id = ?1 WHERE id = ?2",
        rusqlite::params![version_id, session.original_photo_id],
    ).map_err(|e| format!("更新照片当前版本失败: {}", e))?;

    edit_session_repo::complete_session(&db, session_id, version_id)
        .map_err(|e| format!("完成会话失败: {}", e))?;

    let version = version_repo::get_version_graph(&db, session.original_photo_id)
        .map_err(|e| format!("查询版本失败: {}", e))?
        .into_iter()
        .find(|v| v.id == version_id)
        .ok_or("版本记录未找到")?;

    let _ = app.emit("edit-session-completed", serde_json::json!({
        "session_id": session_id,
        "version_id": version_id,
        "photo_id": session.original_photo_id,
    }));

    Ok(PhotoVersionNodeDto::from(version))
}

#[tauri::command]
pub fn cancel_edit_session(
    state: State<'_, AppState>,
    session_id: i64,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
    edit_session_repo::cancel_session(&db, session_id)
        .map_err(|e| format!("取消会话失败: {}", e))?;
    Ok(())
}

#[tauri::command]
pub fn checkout_version(
    state: State<'_, AppState>,
    photo_id: i64,
    version_id: Option<i64>,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
    db.execute(
        "UPDATE photos SET current_version_id = ?1 WHERE id = ?2",
        rusqlite::params![version_id, photo_id],
    ).map_err(|e| format!("更新当前版本失败: {}", e))?;
    Ok(())
}

#[tauri::command]
pub fn create_branch_from_version(
    state: State<'_, AppState>,
    photo_id: i64,
    version_id: Option<i64>,
    branch_name: Option<String>,
) -> Result<EditBranchDto, String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    let branch = edit_session_repo::create_branch(
        &db,
        photo_id,
        branch_name.as_deref(),
        version_id,
        version_id,
    ).map_err(|e| format!("创建分支失败: {}", e))?;

    if let Some(vid) = version_id {
        db.execute(
            "UPDATE photos SET current_version_id = ?1 WHERE id = ?2",
            rusqlite::params![vid, photo_id],
        ).map_err(|e| format!("更新当前版本失败: {}", e))?;
    }

    Ok(EditBranchDto::from(branch))
}

#[tauri::command]
pub fn mark_version_final(
    state: State<'_, AppState>,
    version_id: i64,
    is_final: bool,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
    version_repo::mark_version_final(&db, version_id, is_final)
        .map_err(|e| format!("标记版本失败: {}", e))?;
    Ok(())
}

#[tauri::command]
pub fn list_open_edit_sessions(
    state: State<'_, AppState>,
    project_id: i64,
) -> Result<Vec<EditSessionDto>, String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;
    let sessions = edit_session_repo::get_open_sessions_by_project(&db, project_id)
        .map_err(|e| format!("查询会话失败: {}", e))?
        .into_iter()
        .map(EditSessionDto::from)
        .collect();
    Ok(sessions)
}
