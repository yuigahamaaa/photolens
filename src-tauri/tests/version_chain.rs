/// 版本链 watcher 流程集成测试

use rusqlite::{Connection, params};

fn setup_db() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    app_lib::db::schema::run_migrations(&conn).unwrap();
    conn
}

fn create_project(conn: &Connection, name: &str) -> i64 {
    conn.execute("INSERT INTO projects (name) VALUES (?1)", params![name]).unwrap();
    conn.last_insert_rowid()
}

fn make_photo(project_id: i64, filename: &str, hash: &str, file_type: &str) -> app_lib::db::photo_repo::Photo {
    app_lib::db::photo_repo::Photo {
        id: 0, filename: filename.into(), filepath: format!("/test/{}", filename),
        file_type: file_type.into(), file_size: 1000000, hash: hash.into(),
        camera_brand: None, camera_model: None, lens_model: None,
        shot_at: None, width: None, height: None, iso: None, aperture: None,
        shutter_speed: None, focal_length: None, paired_id: None,
        project_id: Some(project_id), source_type: "local_folder".into(),
        source_path: Some(format!("/test/{}", filename)), import_batch: None,
        thumbnail_path: None, is_deleted: false, is_favorite: false, rating: 0,
        created_at: String::new(), updated_at: String::new(),
    }
}

// ═══════════════════════════════════════════════════════════
// 一、upsert_version_by_number 测试
// ═══════════════════════════════════════════════════════════

/// upsert 不存在的版本号应创建新记录
#[test]
fn test_upsert_version_creates_new() {
    let conn = setup_db();
    let pid = create_project(&conn, "P1");
    let photo_id = app_lib::db::photo_repo::insert_photo(
        &conn, &make_photo(pid, "DSC0001.jpg", "h1", "jpg"),
    ).unwrap();

    let v_id = app_lib::db::version_repo::upsert_version_by_number(
        &conn, photo_id, 1,
        "/export/DSC0001-1.jpg", "DSC0001-1.jpg",
        Some("Photoshop"), Some(80000), Some("hash_v1"),
    ).unwrap();
    assert!(v_id > 0);

    let versions = app_lib::db::version_repo::get_versions_by_original(&conn, photo_id).unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].version_number, 1);
    assert_eq!(versions[0].file_path, "/export/DSC0001-1.jpg");
    assert_eq!(versions[0].hash.as_deref(), Some("hash_v1"));
}

/// upsert 已存在的版本号应更新而非新增
#[test]
fn test_upsert_version_updates_existing() {
    let conn = setup_db();
    let pid = create_project(&conn, "P1");
    let photo_id = app_lib::db::photo_repo::insert_photo(
        &conn, &make_photo(pid, "DSC0002.jpg", "h1", "jpg"),
    ).unwrap();

    let v_id = app_lib::db::version_repo::upsert_version_by_number(
        &conn, photo_id, 1,
        "/export/DSC0002-1.jpg", "DSC0002-1.jpg",
        None, Some(50000), Some("old_hash"),
    ).unwrap();

    let v_id2 = app_lib::db::version_repo::upsert_version_by_number(
        &conn, photo_id, 1,
        "/export/DSC0002-1-v2.jpg", "DSC0002-1-v2.jpg",
        Some("Lightroom"), Some(60000), Some("new_hash"),
    ).unwrap();

    assert_eq!(v_id, v_id2, "upsert 应返回相同的 id（更新而非新增）");

    let versions = app_lib::db::version_repo::get_versions_by_original(&conn, photo_id).unwrap();
    assert_eq!(versions.len(), 1, "不应产生重复记录");
    assert_eq!(versions[0].file_path, "/export/DSC0002-1-v2.jpg");
    assert_eq!(versions[0].hash.as_deref(), Some("new_hash"));
    assert_eq!(versions[0].source_app.as_deref(), Some("Lightroom"));
}

// ═══════════════════════════════════════════════════════════
// 二、find_original_by_stem 测试
// ═══════════════════════════════════════════════════════════

/// stem 匹配应不区分大小写
#[test]
fn test_find_original_by_stem_case_insensitive() {
    let conn = setup_db();
    let pid = create_project(&conn, "P1");
    app_lib::db::photo_repo::insert_photo(
        &conn, &make_photo(pid, "DSC0001.jpg", "h1", "jpg"),
    ).unwrap();
    app_lib::db::photo_repo::insert_photo(
        &conn, &make_photo(pid, "DSC0002.ARW", "h2", "raw"),
    ).unwrap();

    let r1 = app_lib::db::version_repo::find_original_by_stem(&conn, pid, "DSC0001").unwrap();
    let r2 = app_lib::db::version_repo::find_original_by_stem(&conn, pid, "dsc0001").unwrap();
    let r3 = app_lib::db::version_repo::find_original_by_stem(&conn, pid, "Dsc0001").unwrap();

    assert!(r1.is_some());
    assert!(r2.is_some());
    assert!(r3.is_some());

    let p1 = r1.unwrap();
    let p2 = r2.unwrap();
    let p3 = r3.unwrap();
    assert_eq!(p1.id, p2.id);
    assert_eq!(p2.id, p3.id);
    assert_eq!(p1.filename, "DSC0001.jpg");
}

/// stem 匹配应支持 Unicode 文件名
#[test]
fn test_find_original_by_stem_special_chars() {
    let conn = setup_db();
    let pid = create_project(&conn, "P1");
    app_lib::db::photo_repo::insert_photo(
        &conn, &make_photo(pid, "漫展_初音ミク.jpg", "h1", "jpg"),
    ).unwrap();

    let found = app_lib::db::version_repo::find_original_by_stem(&conn, pid, "漫展_初音ミク").unwrap();
    assert!(found.is_some(), "应匹配 Unicode stem");
    assert_eq!(found.unwrap().filename, "漫展_初音ミク.jpg");
}

// ═══════════════════════════════════════════════════════════
// 三、唯一约束测试
// ═══════════════════════════════════════════════════════════

/// file_path 应有唯一约束（migration 004: idx_versions_path）
#[test]
fn test_version_path_unique_constraint() {
    let conn = setup_db();
    let pid = create_project(&conn, "P1");
    let photo_a = app_lib::db::photo_repo::insert_photo(
        &conn, &make_photo(pid, "A.jpg", "h1", "jpg"),
    ).unwrap();
    let photo_b = app_lib::db::photo_repo::insert_photo(
        &conn, &make_photo(pid, "B.jpg", "h2", "jpg"),
    ).unwrap();

    app_lib::db::version_repo::insert_version(
        &conn, photo_a, 1, "/export/v1.jpg", "v1.jpg", None, None, None,
    ).unwrap();

    let result = app_lib::db::version_repo::insert_version(
        &conn, photo_b, 1, "/export/v1.jpg", "v1.jpg", None, None, None,
    );
    assert!(result.is_err(), "不同原图插入相同路径应失败（唯一约束）");
}

/// (original_photo_id, version_number) 应有唯一约束（migration 006）
#[test]
fn test_version_number_unique_constraint() {
    let conn = setup_db();
    let pid = create_project(&conn, "P1");
    let photo_id = app_lib::db::photo_repo::insert_photo(
        &conn, &make_photo(pid, "DSC0001.jpg", "h1", "jpg"),
    ).unwrap();

    app_lib::db::version_repo::insert_version(
        &conn, photo_id, 1, "/export/DSC0001-1.jpg", "DSC0001-1.jpg", None, None, None,
    ).unwrap();

    let result = app_lib::db::version_repo::insert_version(
        &conn, photo_id, 1, "/export/DSC0001-1-dup.jpg", "DSC0001-1-dup.jpg", None, None, None,
    );
    assert!(result.is_err(), "同一原图重复插入相同版本号应失败（唯一约束）");
}
