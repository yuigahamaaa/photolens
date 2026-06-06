/// 项目生命周期集成测试
///
/// 测试：创建项目 → 插入照片 → 删除项目 → 重新打开 → 验证数量

use rusqlite::{Connection, params};

fn setup_db() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    app_lib::db::schema::run_migrations(&conn).unwrap();
    conn
}

/// 插入一条测试照片记录
fn insert_test_photo(conn: &Connection, project_id: i64, filename: &str, hash: &str) -> i64 {
    conn.execute(
        "INSERT INTO photos (
            filename, filepath, file_type, file_size, hash,
            camera_brand, camera_model, lens_model,
            shot_at, width, height, iso, aperture, shutter_speed, focal_length,
            paired_id, project_id, source_type, source_path, import_batch, thumbnail_path,
            is_deleted, is_favorite, rating
        ) VALUES (
            ?1, ?2, 'jpg', 1000000, ?3,
            NULL, NULL, NULL,
            NULL, NULL, NULL, NULL, NULL, NULL, NULL,
            NULL, ?4, 'local_folder', ?2, NULL, NULL,
            0, 0, 0
        )",
        params![filename, format!("/test/{}", filename), hash, project_id],
    ).unwrap();
    conn.last_insert_rowid()
}

/// 获取项目的照片数量（未删除）
fn get_photo_count(conn: &Connection, project_id: i64) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE project_id = ?1 AND is_deleted = 0",
        params![project_id],
        |row| row.get(0),
    ).unwrap_or(0)
}

/// 获取所有照片数量（含已删除）
fn get_total_photo_count(conn: &Connection) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM photos",
        [],
        |row| row.get(0),
    ).unwrap_or(0)
}

/// 获取未删除的照片数量
fn get_active_photo_count(conn: &Connection) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE is_deleted = 0",
        [],
        |row| row.get(0),
    ).unwrap_or(0)
}

// ═══════════════════════════════════════════
// 测试用例
// ═══════════════════════════════════════════

/// 测试 1：基本项目创建和照片插入
#[test]
fn test_create_project_and_insert_photos() {
    let conn = setup_db();

    // 创建项目
    conn.execute(
        "INSERT INTO projects (name, folder_path) VALUES ('测试项目', '/test/photos')",
        [],
    ).unwrap();
    let project_id = conn.last_insert_rowid();

    // 插入 3 张照片
    insert_test_photo(&conn, project_id, "DSC0001.ARW", "hash1");
    insert_test_photo(&conn, project_id, "DSC0001.JPG", "hash2");
    insert_test_photo(&conn, project_id, "DSC0002.ARW", "hash3");

    assert_eq!(get_photo_count(&conn, project_id), 3);
    assert_eq!(get_active_photo_count(&conn), 3);
}

/// 测试 2：删除项目后照片被软删除
#[test]
fn test_delete_project_soft_deletes_photos() {
    let conn = setup_db();

    // 创建项目并插入照片
    conn.execute("INSERT INTO projects (name, folder_path) VALUES ('项目A', '/test/a')", []).unwrap();
    let project_id = conn.last_insert_rowid();
    insert_test_photo(&conn, project_id, "photo1.jpg", "hash_a1");
    insert_test_photo(&conn, project_id, "photo2.jpg", "hash_a2");

    assert_eq!(get_photo_count(&conn, project_id), 2);
    assert_eq!(get_active_photo_count(&conn), 2);

    // 软删除照片
    conn.execute(
        "UPDATE photos SET is_deleted = 1 WHERE project_id = ?1",
        params![project_id],
    ).unwrap();

    // 删除项目记录
    conn.execute("DELETE FROM projects WHERE id = ?1", params![project_id]).unwrap();

    // 验证：项目照片数量为 0，总照片数仍为 2（软删除）
    assert_eq!(get_photo_count(&conn, project_id), 0);
    assert_eq!(get_total_photo_count(&conn), 2);
    assert_eq!(get_active_photo_count(&conn), 0);

    // 验证 exists_by_hash 应该返回 false（因为 is_deleted=1）
    let exists: bool = conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE hash = 'hash_a1' AND is_deleted = 0",
        [],
        |row| row.get::<_, i64>(0),
    ).unwrap() > 0;
    assert!(!exists, "软删除后 exists_by_hash 应该返回 false");
}

/// 测试 3：删除后重新打开同一文件夹
#[test]
fn test_delete_and_reopen_same_folder() {
    let conn = setup_db();

    // ── 第一次打开 ──
    conn.execute("INSERT INTO projects (name, folder_path) VALUES ('项目A', '/test/photos')", []).unwrap();
    let project_id_1 = conn.last_insert_rowid();
    insert_test_photo(&conn, project_id_1, "DSC0001.ARW", "hash1");
    insert_test_photo(&conn, project_id_1, "DSC0001.JPG", "hash2");
    insert_test_photo(&conn, project_id_1, "DSC0002.ARW", "hash3");

    assert_eq!(get_photo_count(&conn, project_id_1), 3);
    println!("第一次打开: project_id={}, photos={}", project_id_1, get_photo_count(&conn, project_id_1));

    // ── 删除项目 ──
    conn.execute("UPDATE photos SET is_deleted = 1 WHERE project_id = ?1", params![project_id_1]).unwrap();
    conn.execute("DELETE FROM projects WHERE id = ?1", params![project_id_1]).unwrap();

    assert_eq!(get_photo_count(&conn, project_id_1), 0);
    assert_eq!(get_active_photo_count(&conn), 0);
    println!("删除后: active_photos={}", get_active_photo_count(&conn));

    // ── 第二次打开同一文件夹 ──
    // get_or_create_project 应该创建新项目
    let existing: Option<i64> = conn.query_row(
        "SELECT id FROM projects WHERE folder_path = '/test/photos'",
        [],
        |row| row.get(0),
    ).ok();
    assert!(existing.is_none(), "删除后不应找到旧项目");

    conn.execute("INSERT INTO projects (name, folder_path) VALUES ('项目A', '/test/photos')", []).unwrap();
    let project_id_2 = conn.last_insert_rowid();

    assert_ne!(project_id_1, project_id_2, "新项目应该有不同的 ID");

    // exists_by_hash 应该返回 false（旧照片 is_deleted=1）
    for hash in &["hash1", "hash2", "hash3"] {
        let exists: bool = conn.query_row(
            "SELECT COUNT(*) FROM photos WHERE hash = ?1 AND is_deleted = 0",
            params![hash],
            |row| row.get::<_, i64>(0),
        ).unwrap() > 0;
        assert!(!exists, "hash={} 不应该存在于活跃记录中", hash);
    }

    // 重新插入照片（模拟扫描）
    insert_test_photo(&conn, project_id_2, "DSC0001.ARW", "hash1");
    insert_test_photo(&conn, project_id_2, "DSC0001.JPG", "hash2");
    insert_test_photo(&conn, project_id_2, "DSC0002.ARW", "hash3");

    assert_eq!(get_photo_count(&conn, project_id_2), 3, "重新打开后应该有 3 张照片");
    assert_eq!(get_active_photo_count(&conn), 3, "活跃照片应该为 3");

    println!("重新打开: project_id={}, photos={}", project_id_2, get_photo_count(&conn, project_id_2));
}

/// 测试 4：exists_by_hash 在软删除后的行为
#[test]
fn test_exists_by_hash_after_soft_delete() {
    let conn = setup_db();

    conn.execute("INSERT INTO projects (name, folder_path) VALUES ('P1', '/test')", []).unwrap();
    let pid = conn.last_insert_rowid();
    insert_test_photo(&conn, pid, "photo.jpg", "unique_hash");

    // 存在时应该返回 true
    let exists: bool = conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE hash = 'unique_hash' AND is_deleted = 0",
        [], |row| row.get::<_, i64>(0),
    ).unwrap() > 0;
    assert!(exists);

    // 软删除后应该返回 false
    conn.execute("UPDATE photos SET is_deleted = 1 WHERE hash = 'unique_hash'", []).unwrap();
    let exists: bool = conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE hash = 'unique_hash' AND is_deleted = 0",
        [], |row| row.get::<_, i64>(0),
    ).unwrap() > 0;
    assert!(!exists, "软删除后 exists_by_hash 应返回 false");
}

/// 测试 5：增量扫描 —— 只处理新文件
#[test]
fn test_incremental_scan_skips_existing() {
    let conn = setup_db();

    conn.execute("INSERT INTO projects (name, folder_path) VALUES ('P1', '/test')", []).unwrap();
    let pid = conn.last_insert_rowid();

    // 插入 2 张已有照片
    insert_test_photo(&conn, pid, "old1.jpg", "hash_old1");
    insert_test_photo(&conn, pid, "old2.jpg", "hash_old2");

    // 模拟增量扫描：检查哪些文件已存在
    let all_hashes = vec!["hash_old1", "hash_old2", "hash_new1", "hash_new2"];
    let mut new_hashes = Vec::new();

    for hash in &all_hashes {
        let exists: bool = conn.query_row(
            "SELECT COUNT(*) FROM photos WHERE hash = ?1 AND is_deleted = 0",
            params![hash], |row| row.get::<_, i64>(0),
        ).unwrap() > 0;
        if !exists {
            new_hashes.push(hash.to_string());
        }
    }

    assert_eq!(new_hashes.len(), 2, "应该只有 2 个新文件");
    assert!(new_hashes.contains(&"hash_new1".to_string()));
    assert!(new_hashes.contains(&"hash_new2".to_string()));
}

/// 测试 6：删除后重新打开，照片数量一致
#[test]
fn test_reopen_photo_count_matches() {
    let conn = setup_db();

    let photo_count = 10;

    // ── 第一次打开 ──
    conn.execute("INSERT INTO projects (name, folder_path) VALUES ('P', '/test')", []).unwrap();
    let pid1 = conn.last_insert_rowid();
    for i in 0..photo_count {
        insert_test_photo(&conn, pid1, &format!("photo{}.jpg", i), &format!("hash{}", i));
    }
    assert_eq!(get_photo_count(&conn, pid1), photo_count);

    // ── 删除 ──
    conn.execute("UPDATE photos SET is_deleted = 1 WHERE project_id = ?1", params![pid1]).unwrap();
    conn.execute("DELETE FROM projects WHERE id = ?1", params![pid1]).unwrap();

    // ── 第二次打开 ──
    conn.execute("INSERT INTO projects (name, folder_path) VALUES ('P', '/test')", []).unwrap();
    let pid2 = conn.last_insert_rowid();
    for i in 0..photo_count {
        insert_test_photo(&conn, pid2, &format!("photo{}.jpg", i), &format!("hash{}", i));
    }

    assert_eq!(get_photo_count(&conn, pid2), photo_count,
        "重新打开后照片数量应该一致: 期望 {}", photo_count);
}

/// 测试 7：多个项目互不干扰
#[test]
fn test_multiple_projects_independent() {
    let conn = setup_db();

    // 项目 A
    conn.execute("INSERT INTO projects (name, folder_path) VALUES ('A', '/a')", []).unwrap();
    let pid_a = conn.last_insert_rowid();
    insert_test_photo(&conn, pid_a, "a1.jpg", "hash_a1");
    insert_test_photo(&conn, pid_a, "a2.jpg", "hash_a2");

    // 项目 B
    conn.execute("INSERT INTO projects (name, folder_path) VALUES ('B', '/b')", []).unwrap();
    let pid_b = conn.last_insert_rowid();
    insert_test_photo(&conn, pid_b, "b1.jpg", "hash_b1");

    assert_eq!(get_photo_count(&conn, pid_a), 2);
    assert_eq!(get_photo_count(&conn, pid_b), 1);
    assert_eq!(get_active_photo_count(&conn), 3);

    // 删除项目 A
    conn.execute("UPDATE photos SET is_deleted = 1 WHERE project_id = ?1", params![pid_a]).unwrap();
    conn.execute("DELETE FROM projects WHERE id = ?1", params![pid_a]).unwrap();

    // 项目 B 不受影响
    assert_eq!(get_photo_count(&conn, pid_b), 1, "项目 B 不应受影响");
    assert_eq!(get_active_photo_count(&conn), 1);
}

/// 测试 8：同 hash 跨项目场景
#[test]
fn test_same_hash_cross_project() {
    let conn = setup_db();

    // 项目 A 有一张照片
    conn.execute("INSERT INTO projects (name, folder_path) VALUES ('A', '/a')", []).unwrap();
    let pid_a = conn.last_insert_rowid();
    insert_test_photo(&conn, pid_a, "shared.jpg", "same_hash");

    // 项目 B 试图插入同 hash 的照片
    conn.execute("INSERT INTO projects (name, folder_path) VALUES ('B', '/b')", []).unwrap();
    let pid_b = conn.last_insert_rowid();

    // exists_by_hash 应该返回 true（跨项目检查）
    let exists: bool = conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE hash = 'same_hash' AND is_deleted = 0",
        [], |row| row.get::<_, i64>(0),
    ).unwrap() > 0;
    assert!(exists, "同 hash 在另一项目中应该被检测到");

    // 删除项目 A 后，exists_by_hash 应该返回 false
    conn.execute("UPDATE photos SET is_deleted = 1 WHERE project_id = ?1", params![pid_a]).unwrap();
    conn.execute("DELETE FROM projects WHERE id = ?1", params![pid_a]).unwrap();

    let exists: bool = conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE hash = 'same_hash' AND is_deleted = 0",
        [], |row| row.get::<_, i64>(0),
    ).unwrap() > 0;
    assert!(!exists, "项目 A 删除后，hash 应该可被项目 B 使用");
}
