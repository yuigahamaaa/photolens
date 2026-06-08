use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use crate::db::{appearance_repo, photo_repo::Photo};
use crate::services::project_service;

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SplitFileMode {
    Copy,
    Move,
    ProjectOnly,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateProjectsFromAppearanceGroupsRequest {
    pub source_project_id: i64,
    pub group_ids: Vec<i64>,
    pub output_root: String,
    pub file_mode: SplitFileMode,
    pub naming_template: Option<String>,
    pub overwrite_existing: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SplitProjectResultItem {
    pub group_id: i64,
    pub project_id: i64,
    pub project_name: String,
    pub folder_path: String,
    pub photo_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct SplitProjectError {
    pub group_id: Option<i64>,
    pub file_path: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SplitProjectsResult {
    pub source_project_id: i64,
    pub created_projects: Vec<SplitProjectResultItem>,
    pub total_files: usize,
    pub copied_files: usize,
    pub moved_files: usize,
    pub skipped_files: usize,
    pub failed_files: usize,
    pub errors: Vec<SplitProjectError>,
}

#[derive(Debug, Clone)]
pub struct PlannedGroupTarget {
    pub group_id: i64,
    pub project_name: String,
    pub folder_path: PathBuf,
}

pub fn sanitize_project_name(input: &str) -> String {
    let mut out = String::new();
    let mut last_was_space = false;
    for ch in input.trim().chars() {
        let replacement = match ch {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            '\n' | '\r' | '\t' => ' ',
            _ => ch,
        };
        if replacement.is_whitespace() {
            if !last_was_space {
                out.push(' ');
                last_was_space = true;
            }
        } else {
            out.push(replacement);
            last_was_space = false;
        }
    }
    let trimmed = out.trim().trim_matches(|c: char| c == '.' || c == '_').trim().to_string();
    if trimmed.is_empty() { "untitled".to_string() } else { trimmed }
}

pub fn plan_group_target(
    output_root: &Path,
    source_project_name: &str,
    group_id: i64,
    group_name: Option<&str>,
    used_names: &mut HashSet<String>,
) -> Result<PlannedGroupTarget, String> {
    let group_label = group_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("造型组{}", group_id));
    let base_name = sanitize_project_name(&format!("{}-{}", source_project_name, group_label));
    let mut project_name = base_name.clone();
    let mut suffix = 2;
    while used_names.contains(&project_name) || output_root.join(&project_name).exists() {
        project_name = format!("{}-{}", base_name, suffix);
        suffix += 1;
    }
    used_names.insert(project_name.clone());
    let folder_path = output_root.join(&project_name);
    if !folder_path.starts_with(output_root) {
        return Err("目标路径越界".to_string());
    }
    Ok(PlannedGroupTarget { group_id, project_name, folder_path })
}

pub fn collect_group_photos_with_pairs(
    conn: &rusqlite::Connection,
    group_id: i64,
) -> Result<Vec<Photo>, String> {
    let (base_photos, _) = appearance_repo::get_group_photo_details(conn, group_id, 1, i64::MAX / 4)
        .map_err(|e| format!("读取造型组照片失败: {}", e))?;
    let mut photos = Vec::new();
    let mut seen = HashSet::new();
    for photo in base_photos {
        if seen.insert(photo.id) {
            if let Some(paired_id) = photo.paired_id {
                photos.push(photo.clone());
                if seen.insert(paired_id) {
                    if let Some(pair) = get_active_photo_by_id(conn, paired_id)? {
                        photos.push(pair);
                    }
                }
            } else {
                photos.push(photo);
            }
        }
    }
    photos.sort_by_key(|photo| photo.id);
    Ok(photos)
}

fn get_active_photo_by_id(
    conn: &rusqlite::Connection,
    photo_id: i64,
) -> Result<Option<Photo>, String> {
    use rusqlite::params;
    let mut stmt = conn.prepare(
        "SELECT id, filename, filepath, file_type, file_size, hash,
                camera_brand, camera_model, lens_model, shot_at,
                width, height, iso, aperture, shutter_speed, focal_length,
                paired_id, project_id, source_type, source_path, import_batch,
                thumbnail_path, is_deleted, is_favorite, rating,
                created_at, updated_at
         FROM photos WHERE id = ?1 AND is_deleted = 0",
    ).map_err(|e| format!("查询配对照片失败: {}", e))?;
    let result = stmt.query_row(params![photo_id], |row| {
        Ok(Photo {
            id: row.get(0)?, filename: row.get(1)?, filepath: row.get(2)?,
            file_type: row.get(3)?, file_size: row.get(4)?, hash: row.get(5)?,
            camera_brand: row.get(6)?, camera_model: row.get(7)?, lens_model: row.get(8)?,
            shot_at: row.get(9)?, width: row.get(10)?, height: row.get(11)?,
            iso: row.get(12)?, aperture: row.get(13)?, shutter_speed: row.get(14)?,
            focal_length: row.get(15)?, paired_id: row.get(16)?, project_id: row.get(17)?,
            source_type: row.get(18)?, source_path: row.get(19)?, import_batch: row.get(20)?,
            thumbnail_path: row.get(21)?, is_deleted: row.get(22)?, is_favorite: row.get(23)?,
            rating: row.get(24)?, created_at: row.get(25)?, updated_at: row.get(26)?,
        })
    });
    match result {
        Ok(photo) => Ok(Some(photo)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(format!("查询配对照片失败: {}", e)),
    }
}

pub fn create_projects_from_appearance_groups_core(
    conn: &rusqlite::Connection,
    request: &CreateProjectsFromAppearanceGroupsRequest,
) -> Result<SplitProjectsResult, String> {
    if request.group_ids.is_empty() {
        return Err("请选择至少一个造型组".to_string());
    }
    let output_root = PathBuf::from(&request.output_root);
    std::fs::create_dir_all(&output_root)
        .map_err(|e| format!("创建目标根目录失败: {}", e))?;
    if !output_root.is_dir() {
        return Err("目标路径不是目录".to_string());
    }
    let source_project_name = get_project_name(conn, request.source_project_id)?;
    let overwrite = request.overwrite_existing.unwrap_or(false);
    let mut used_names = HashSet::new();
    let mut result = SplitProjectsResult {
        source_project_id: request.source_project_id,
        created_projects: Vec::new(),
        total_files: 0, copied_files: 0, moved_files: 0,
        skipped_files: 0, failed_files: 0, errors: Vec::new(),
    };
    for group_id in &request.group_ids {
        match split_one_group(conn, request, &source_project_name, *group_id, &output_root, overwrite, &mut used_names) {
            Ok(group_result) => {
                result.total_files += group_result.total_files;
                result.copied_files += group_result.copied_files;
                result.moved_files += group_result.moved_files;
                result.skipped_files += group_result.skipped_files;
                result.failed_files += group_result.failed_files;
                if let Some(item) = group_result.created_project {
                    result.created_projects.push(item);
                }
                result.errors.extend(group_result.errors);
            }
            Err(message) => {
                result.failed_files += 1;
                result.errors.push(SplitProjectError { group_id: Some(*group_id), file_path: None, message });
            }
        }
    }
    Ok(result)
}

struct OneGroupSplitResult {
    created_project: Option<SplitProjectResultItem>,
    total_files: usize,
    copied_files: usize,
    moved_files: usize,
    skipped_files: usize,
    failed_files: usize,
    errors: Vec<SplitProjectError>,
}

fn split_one_group(
    conn: &rusqlite::Connection,
    request: &CreateProjectsFromAppearanceGroupsRequest,
    source_project_name: &str,
    group_id: i64,
    output_root: &Path,
    overwrite: bool,
    used_names: &mut HashSet<String>,
) -> Result<OneGroupSplitResult, String> {
    let group_name = get_group_name(conn, group_id)?;
    let target = plan_group_target(output_root, source_project_name, group_id, group_name.as_deref(), used_names)?;
    std::fs::create_dir_all(&target.folder_path)
        .map_err(|e| format!("创建项目文件夹失败: {}", e))?;
    let photos = collect_group_photos_with_pairs(conn, group_id)?;
    let mut one = OneGroupSplitResult {
        created_project: None, total_files: photos.len(),
        copied_files: 0, moved_files: 0, skipped_files: 0, failed_files: 0, errors: Vec::new(),
    };
    for photo in &photos {
        let source = PathBuf::from(&photo.filepath);
        let dest = target.folder_path.join(&photo.filename);
        match copy_or_move_file(&source, &dest, &request.file_mode, overwrite) {
            Ok(FileAction::Copied) => one.copied_files += 1,
            Ok(FileAction::Moved) => one.moved_files += 1,
            Ok(FileAction::Skipped) => one.skipped_files += 1,
            Ok(FileAction::ProjectOnly) => {}
            Err(message) => {
                one.failed_files += 1;
                one.errors.push(SplitProjectError { group_id: Some(group_id), file_path: Some(photo.filepath.clone()), message });
            }
        }
    }
    let successful_files = one.copied_files + one.moved_files + one.skipped_files;
    if successful_files > 0 || request.file_mode == SplitFileMode::ProjectOnly {
        let folder_path = target.folder_path.to_string_lossy().to_string();
        let project_id = project_service::get_or_create_project(conn, &target.project_name, &folder_path)?;
        one.created_project = Some(SplitProjectResultItem {
            group_id, project_id, project_name: target.project_name, folder_path, photo_count: successful_files,
        });
    }
    Ok(one)
}

enum FileAction {
    Copied,
    Moved,
    Skipped,
    ProjectOnly,
}

fn copy_or_move_file(source: &Path, dest: &Path, mode: &SplitFileMode, overwrite: bool) -> Result<FileAction, String> {
    if *mode == SplitFileMode::ProjectOnly { return Ok(FileAction::ProjectOnly); }
    if !source.exists() { return Err("源文件不存在".to_string()); }
    if source == dest { return Err("源文件和目标文件相同".to_string()); }
    if dest.exists() && !overwrite { return Ok(FileAction::Skipped); }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建目标目录失败: {}", e))?;
    }
    match mode {
        SplitFileMode::Copy => {
            std::fs::copy(source, dest).map_err(|e| format!("复制文件失败: {}", e))?;
            Ok(FileAction::Copied)
        }
        SplitFileMode::Move => {
            std::fs::rename(source, dest).map_err(|e| format!("移动文件失败: {}", e))?;
            Ok(FileAction::Moved)
        }
        SplitFileMode::ProjectOnly => Ok(FileAction::ProjectOnly),
    }
}

fn get_project_name(conn: &rusqlite::Connection, project_id: i64) -> Result<String, String> {
    conn.query_row("SELECT name FROM projects WHERE id = ?1", rusqlite::params![project_id], |row| row.get(0))
        .map_err(|e| format!("源项目不存在: {}", e))
}

fn get_group_name(conn: &rusqlite::Connection, group_id: i64) -> Result<Option<String>, String> {
    conn.query_row("SELECT NULLIF(name, '') FROM appearance_groups WHERE id = ?1", rusqlite::params![group_id], |row| row.get(0))
        .map_err(|e| format!("造型组不存在: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_db() -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        crate::db::schema::run_migrations(&conn).unwrap();
        conn
    }

    fn create_project(conn: &rusqlite::Connection, name: &str, folder_path: &str) -> i64 {
        conn.execute("INSERT INTO projects (name, folder_path) VALUES (?1, ?2)", rusqlite::params![name, folder_path]).unwrap();
        conn.last_insert_rowid()
    }

    fn insert_photo_record(conn: &rusqlite::Connection, id: i64, project_id: i64, filename: &str, filepath: &str, file_type: &str, paired_id: Option<i64>, is_deleted: bool) {
        conn.execute(
            "INSERT INTO photos (id, filename, filepath, file_type, file_size, hash, project_id, paired_id, is_deleted) VALUES (?1, ?2, ?3, ?4, 10, ?5, ?6, ?7, ?8)",
            rusqlite::params![id, filename, filepath, file_type, format!("hash{}", id), project_id, paired_id, is_deleted],
        ).unwrap();
    }

    fn insert_photo_no_paired(conn: &rusqlite::Connection, id: i64, project_id: i64, filename: &str, filepath: &str, file_type: &str, is_deleted: bool) {
        conn.execute(
            "INSERT INTO photos (id, filename, filepath, file_type, file_size, hash, project_id, is_deleted) VALUES (?1, ?2, ?3, ?4, 10, ?5, ?6, ?7)",
            rusqlite::params![id, filename, filepath, file_type, format!("hash{}", id), project_id, is_deleted],
        ).unwrap();
    }

    fn insert_group_with_detection(conn: &rusqlite::Connection, project_id: i64, photo_id: i64) -> i64 {
        conn.execute("INSERT INTO appearance_groups (project_id, name, detection_method) VALUES (?1, '造型A', 'test')", rusqlite::params![project_id]).unwrap();
        let group_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO person_detections (photo_id, group_id, bbox_x, bbox_y, bbox_w, bbox_h, confidence, is_primary, has_face) VALUES (?1, ?2, 0, 0, 100, 100, 0.9, 1, 1)",
            rusqlite::params![photo_id, group_id],
        ).unwrap();
        group_id
    }

    #[test]
    fn sanitize_project_name_replaces_unsafe_path_chars() {
        assert_eq!(sanitize_project_name("  A/B:C*D?  "), "A_B_C_D");
        assert_eq!(sanitize_project_name("造型  1"), "造型 1");
        assert_eq!(sanitize_project_name(""), "untitled");
        assert_eq!(sanitize_project_name(".."), "untitled");
    }

    #[test]
    fn plan_group_target_uses_suffix_for_duplicate_names() {
        let root = std::env::temp_dir().join("photolens_split_plan_test");
        let mut used = HashSet::new();
        let first = plan_group_target(&root, "源项目", 7, Some("红裙"), &mut used).unwrap();
        let second = plan_group_target(&root, "源项目", 8, Some("红裙"), &mut used).unwrap();
        assert_eq!(first.project_name, "源项目-红裙");
        assert_eq!(second.project_name, "源项目-红裙-2");
        assert!(first.folder_path.ends_with("源项目-红裙"));
        assert!(second.folder_path.ends_with("源项目-红裙-2"));
    }

    #[test]
    fn collect_group_photos_includes_paired_active_photo() {
        let conn = setup_db();
        let project_id = create_project(&conn, "源项目", "/source");
        insert_photo_no_paired(&conn, 1, project_id, "a.jpg", "/source/a.jpg", "jpg", false);
        insert_photo_no_paired(&conn, 2, project_id, "a.arw", "/source/a.arw", "raw", false);
        insert_photo_no_paired(&conn, 3, project_id, "deleted.jpg", "/source/deleted.jpg", "jpg", true);
        conn.execute("UPDATE photos SET paired_id = 2 WHERE id = 1", []).unwrap();
        conn.execute("UPDATE photos SET paired_id = 1 WHERE id = 2", []).unwrap();
        let group_id = insert_group_with_detection(&conn, project_id, 1);
        let photos = collect_group_photos_with_pairs(&conn, group_id).unwrap();
        let ids: Vec<i64> = photos.iter().map(|p| p.id).collect();
        assert_eq!(ids, vec![1, 2]);
    }

    #[test]
    fn split_copy_mode_creates_project_folder_and_keeps_source_files() {
        let tmp = tempfile::tempdir().unwrap();
        let source_dir = tmp.path().join("source");
        let output_root = tmp.path().join("output");
        std::fs::create_dir_all(&source_dir).unwrap();
        std::fs::create_dir_all(&output_root).unwrap();
        let source_file = source_dir.join("a.jpg");
        std::fs::write(&source_file, b"jpg").unwrap();
        let conn = setup_db();
        let source_project_id = create_project(&conn, "源项目", source_dir.to_str().unwrap());
        insert_photo_record(&conn, 1, source_project_id, "a.jpg", source_file.to_str().unwrap(), "jpg", None, false);
        let group_id = insert_group_with_detection(&conn, source_project_id, 1);
        let request = CreateProjectsFromAppearanceGroupsRequest {
            source_project_id, group_ids: vec![group_id],
            output_root: output_root.to_string_lossy().to_string(),
            file_mode: SplitFileMode::Copy, naming_template: None, overwrite_existing: Some(false),
        };
        let result = create_projects_from_appearance_groups_core(&conn, &request).unwrap();
        assert_eq!(result.created_projects.len(), 1);
        assert_eq!(result.copied_files, 1);
        assert_eq!(result.moved_files, 0);
        assert!(source_file.exists());
        assert!(output_root.join("源项目-造型A").join("a.jpg").exists());
    }

    #[test]
    fn sanitize_project_name_handles_whitespace_only() {
        assert_eq!(sanitize_project_name("   "), "untitled");
        assert_eq!(sanitize_project_name("\t\n"), "untitled");
    }

    #[test]
    fn sanitize_project_name_preserves_unicode() {
        assert_eq!(sanitize_project_name("漫展_初音ミク"), "漫展_初音ミク");
        assert_eq!(sanitize_project_name(" café ☕ "), "café ☕");
    }

    #[test]
    fn sanitize_project_name_strips_edge_dots_and_underscores() {
        assert_eq!(sanitize_project_name("...foo..."), "foo");
        assert_eq!(sanitize_project_name("___bar___"), "bar");
        assert_eq!(sanitize_project_name("._._.x._._."), "x");
        assert_eq!(sanitize_project_name("..."), "untitled");
    }

    #[test]
    fn plan_group_target_falls_back_to_group_id_when_no_name() {
        let root = std::env::temp_dir().join("photolens_split_fallback_test");
        let mut used = HashSet::new();
        let result = plan_group_target(&root, "源项目", 42, None, &mut used).unwrap();
        assert_eq!(result.project_name, "源项目-造型组42");
    }

    #[test]
    fn plan_group_target_falls_back_when_name_is_blank() {
        let root = std::env::temp_dir().join("photolens_split_blank_name_test");
        let mut used = HashSet::new();
        let r1 = plan_group_target(&root, "源项目", 5, Some(""), &mut used).unwrap();
        assert_eq!(r1.project_name, "源项目-造型组5");
        let r2 = plan_group_target(&root, "源项目", 6, Some("   "), &mut used).unwrap();
        assert_eq!(r2.project_name, "源项目-造型组6");
    }

    #[test]
    fn collect_group_photos_returns_empty_for_all_deleted() {
        let conn = setup_db();
        let pid = create_project(&conn, "P", "/src");
        insert_photo_no_paired(&conn, 1, pid, "d.jpg", "/src/d.jpg", "jpg", true);
        let gid = insert_group_with_detection(&conn, pid, 1);
        let photos = collect_group_photos_with_pairs(&conn, gid).unwrap();
        assert!(photos.is_empty());
    }

    #[test]
    fn collect_group_photos_no_paired_returns_single() {
        let conn = setup_db();
        let pid = create_project(&conn, "P", "/src");
        insert_photo_no_paired(&conn, 10, pid, "solo.jpg", "/src/solo.jpg", "jpg", false);
        let gid = insert_group_with_detection(&conn, pid, 10);
        let photos = collect_group_photos_with_pairs(&conn, gid).unwrap();
        assert_eq!(photos.len(), 1);
        assert_eq!(photos[0].id, 10);
    }

    #[test]
    fn split_move_mode_moves_file_and_source_gone() {
        let tmp = tempfile::tempdir().unwrap();
        let source_dir = tmp.path().join("src_move");
        let output_root = tmp.path().join("out_move");
        std::fs::create_dir_all(&source_dir).unwrap();
        std::fs::create_dir_all(&output_root).unwrap();
        let src_file = source_dir.join("m.jpg");
        std::fs::write(&src_file, b"move me").unwrap();
        let conn = setup_db();
        let spid = create_project(&conn, "源", source_dir.to_str().unwrap());
        insert_photo_record(&conn, 1, spid, "m.jpg", src_file.to_str().unwrap(), "jpg", None, false);
        let gid = insert_group_with_detection(&conn, spid, 1);
        let req = CreateProjectsFromAppearanceGroupsRequest {
            source_project_id: spid, group_ids: vec![gid],
            output_root: output_root.to_string_lossy().to_string(),
            file_mode: SplitFileMode::Move, naming_template: None, overwrite_existing: Some(false),
        };
        let result = create_projects_from_appearance_groups_core(&conn, &req).unwrap();
        assert_eq!(result.created_projects.len(), 1);
        assert_eq!(result.moved_files, 1);
        assert_eq!(result.copied_files, 0);
        assert!(!src_file.exists());
        assert!(output_root.join("源-造型A").join("m.jpg").exists());
    }

    #[test]
    fn split_project_only_creates_project_without_copying() {
        let tmp = tempfile::tempdir().unwrap();
        let source_dir = tmp.path().join("src_po");
        let output_root = tmp.path().join("out_po");
        std::fs::create_dir_all(&source_dir).unwrap();
        std::fs::create_dir_all(&output_root).unwrap();
        let src_file = source_dir.join("p.jpg");
        std::fs::write(&src_file, b"photo").unwrap();
        let conn = setup_db();
        let spid = create_project(&conn, "源PO", source_dir.to_str().unwrap());
        insert_photo_record(&conn, 1, spid, "p.jpg", src_file.to_str().unwrap(), "jpg", None, false);
        let gid = insert_group_with_detection(&conn, spid, 1);
        let req = CreateProjectsFromAppearanceGroupsRequest {
            source_project_id: spid, group_ids: vec![gid],
            output_root: output_root.to_string_lossy().to_string(),
            file_mode: SplitFileMode::ProjectOnly, naming_template: None, overwrite_existing: Some(false),
        };
        let result = create_projects_from_appearance_groups_core(&conn, &req).unwrap();
        assert_eq!(result.created_projects.len(), 1);
        assert_eq!(result.copied_files, 0);
        assert_eq!(result.moved_files, 0);
        assert!(src_file.exists());
        assert!(!output_root.join("源PO-造型A").join("p.jpg").exists());
    }

    #[test]
    fn split_empty_group_ids_returns_error() {
        let conn = setup_db();
        let req = CreateProjectsFromAppearanceGroupsRequest {
            source_project_id: 1, group_ids: vec![],
            output_root: "/tmp/nope".to_string(),
            file_mode: SplitFileMode::Copy, naming_template: None, overwrite_existing: None,
        };
        let err = create_projects_from_appearance_groups_core(&conn, &req).unwrap_err();
        assert!(err.contains("至少一个"));
    }

    #[test]
    fn split_skip_existing_when_overwrite_false() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src_exist.jpg");
        let dest = tmp.path().join("dest_exist.jpg");
        std::fs::write(&src, b"new content").unwrap();
        std::fs::write(&dest, b"old content").unwrap();
        let r1 = copy_or_move_file(&src, &dest, &SplitFileMode::Copy, false);
        assert!(matches!(r1, Ok(FileAction::Skipped)));
        assert_eq!(std::fs::read(&dest).unwrap(), b"old content");
        let r2 = copy_or_move_file(&src, &dest, &SplitFileMode::Copy, true);
        assert!(matches!(r2, Ok(FileAction::Copied)));
        assert_eq!(std::fs::read(&dest).unwrap(), b"new content");
    }

    #[test]
    fn split_multi_group_one_failure_does_not_stop_others() {
        let tmp = tempfile::tempdir().unwrap();
        let source_dir = tmp.path().join("src_multi");
        let output_root = tmp.path().join("out_multi");
        std::fs::create_dir_all(&source_dir).unwrap();
        std::fs::create_dir_all(&output_root).unwrap();
        let f1 = source_dir.join("ok.jpg");
        std::fs::write(&f1, b"ok").unwrap();
        let conn = setup_db();
        let spid = create_project(&conn, "多组", source_dir.to_str().unwrap());
        insert_photo_record(&conn, 1, spid, "ok.jpg", f1.to_str().unwrap(), "jpg", None, false);
        insert_photo_record(&conn, 2, spid, "missing.jpg", "/nonexistent/missing.jpg", "jpg", None, false);
        let gid_ok = insert_group_with_detection(&conn, spid, 1);
        conn.execute("INSERT INTO appearance_groups (project_id, name, detection_method) VALUES (?1, '坏组', 'test')", rusqlite::params![spid]).unwrap();
        let gid_bad = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO person_detections (photo_id, group_id, bbox_x, bbox_y, bbox_w, bbox_h, confidence, is_primary, has_face) VALUES (?1, ?2, 0, 0, 100, 100, 0.9, 1, 0)",
            rusqlite::params![2, gid_bad],
        ).unwrap();
        let req = CreateProjectsFromAppearanceGroupsRequest {
            source_project_id: spid, group_ids: vec![gid_ok, gid_bad],
            output_root: output_root.to_string_lossy().to_string(),
            file_mode: SplitFileMode::Copy, naming_template: None, overwrite_existing: Some(false),
        };
        let result = create_projects_from_appearance_groups_core(&conn, &req).unwrap();
        assert_eq!(result.created_projects.len(), 1);
        assert_eq!(result.copied_files, 1);
        assert_eq!(result.failed_files, 1);
        assert!(!result.errors.is_empty());
    }

    #[test]
    fn split_group_with_no_photos_skips_project_creation() {
        let tmp = tempfile::tempdir().unwrap();
        let output_root = tmp.path().join("out_empty_grp");
        std::fs::create_dir_all(&output_root).unwrap();
        let conn = setup_db();
        let spid = create_project(&conn, "空组", "/src_empty");
        conn.execute("INSERT INTO appearance_groups (project_id, name, detection_method) VALUES (?1, '空组', 'test')", rusqlite::params![spid]).unwrap();
        let empty_gid = conn.last_insert_rowid();
        let req = CreateProjectsFromAppearanceGroupsRequest {
            source_project_id: spid, group_ids: vec![empty_gid],
            output_root: output_root.to_string_lossy().to_string(),
            file_mode: SplitFileMode::Copy, naming_template: None, overwrite_existing: Some(false),
        };
        let result = create_projects_from_appearance_groups_core(&conn, &req).unwrap();
        assert_eq!(result.created_projects.len(), 0);
        assert_eq!(result.total_files, 0);
    }
}
