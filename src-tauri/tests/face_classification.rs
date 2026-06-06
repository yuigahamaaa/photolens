// 人脸识别分类集成测试
// 测试完整的端到端流程，不依赖真实图片或 ONNX 模型
// 所有测试在数据库和逻辑层面进行

use rusqlite::Connection;

/// 创建测试数据库（使用完整的 migration）
fn setup_db() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    app_lib::db::schema::run_migrations(&conn).unwrap();
    conn
}

/// 创建测试项目
fn create_project(conn: &Connection, name: &str) -> i64 {
    conn.execute(
        "INSERT INTO projects (name) VALUES (?1)",
        rusqlite::params![name],
    ).unwrap();
    conn.last_insert_rowid()
}

/// 插入测试照片
fn insert_photo(conn: &Connection, id: i64, project_id: i64, file_type: &str, paired_id: Option<i64>) {
    conn.execute(
        "INSERT INTO photos (id, filename, filepath, file_type, file_size, hash, project_id, paired_id)
         VALUES (?1, ?2, ?3, ?4, 1000, ?5, ?6, ?7)",
        rusqlite::params![
            id,
            format!("photo{}.{}", id, if file_type == "raw" { "arw" } else { "jpg" }),
            format!("/path/photo{}.{}", id, if file_type == "raw" { "arw" } else { "jpg" }),
            file_type,
            format!("hash{}", id),
            project_id,
            paired_id,
        ],
    ).unwrap();
}

/// 创建 embedding blob（简单的测试向量）
fn make_embedding(seed: f32) -> Vec<u8> {
    let embedding: Vec<f32> = (0..512).map(|i| ((i as f32 + seed) * 0.01).sin()).collect();
    app_lib::face::pipeline::embedding_to_blob(&embedding)
}

// ============================================================
// 集成测试
// ============================================================

#[test]
fn test_embedding_blob_roundtrip_via_db() {
    let conn = setup_db();
    let original = make_embedding(42.0);

    let p = app_lib::db::person_repo::create_person_with_embedding(&conn, "测试", &original).unwrap();
    let stored = app_lib::db::person_repo::get_person_embedding(&conn, p).unwrap().unwrap();

    let original_f32 = app_lib::face::pipeline::blob_to_embedding(&original);
    let stored_f32 = app_lib::face::pipeline::blob_to_embedding(&stored);

    assert_eq!(original_f32.len(), stored_f32.len());
    for (a, b) in original_f32.iter().zip(stored_f32.iter()) {
        assert!((a - b).abs() < 1e-6, "mismatch: {} vs {}", a, b);
    }
}

#[test]
fn test_person_crud_lifecycle() {
    let conn = setup_db();
    let pid = create_project(&conn, "CRUD测试");

    // 创建
    let id = app_lib::db::person_repo::create_person(&conn, "原始名").unwrap();
    assert!(id > 0);

    // 重命名
    app_lib::db::person_repo::update_person_name(&conn, id, "新名字").unwrap();
    let persons = app_lib::db::person_repo::list_persons(&conn).unwrap();
    assert_eq!(persons[0].name, "新名字");

    // 设置头像
    insert_photo(&conn, 100, pid, "jpg", None);
    app_lib::db::person_repo::update_person_avatar(&conn, id, 100).unwrap();
    let persons = app_lib::db::person_repo::list_persons(&conn).unwrap();
    assert_eq!(persons[0].avatar_photo_id, Some(100));

    // 设置 embedding
    let blob = make_embedding(1.0);
    app_lib::db::person_repo::update_person_embedding(&conn, id, &blob).unwrap();
    let stored = app_lib::db::person_repo::get_person_embedding(&conn, id).unwrap();
    assert!(stored.is_some());

    // 删除
    app_lib::db::person_repo::delete_person(&conn, id).unwrap();
    let persons = app_lib::db::person_repo::list_persons(&conn).unwrap();
    assert!(persons.is_empty());
}

#[test]
fn test_face_detection_to_person_assignment() {
    let conn = setup_db();
    let project_id = create_project(&conn, "测试项目");

    // 插入照片
    for i in 1..=5 {
        insert_photo(&conn, i, project_id, "jpg", None);
    }

    // 插入 face 记录（模拟检测结果）
    for i in 1..=5 {
        app_lib::db::person_repo::insert_face(
            &conn, i, None, 100, 100, 50, 50, 0.95, Some(&make_embedding(i as f32)),
        ).unwrap();
    }

    // 验证状态
    let status = app_lib::db::person_repo::get_face_processing_status(&conn, project_id).unwrap();
    assert_eq!(status.total_photos, 5);
    assert_eq!(status.processed_photos, 5);
    assert_eq!(status.total_faces, 5);
    assert_eq!(status.assigned_faces, 0);
    assert_eq!(status.unassigned_faces, 5);
    assert!(!status.is_complete);

    // 创建人物并关联
    let p = app_lib::db::person_repo::create_person(&conn, "人物1").unwrap();
    for i in 1..=5 {
        let faces = app_lib::db::person_repo::get_faces_by_photo(&conn, i).unwrap();
        for face in &faces {
            app_lib::db::person_repo::update_face_person(&conn, face.id, Some(p)).unwrap();
        }
    }

    // 验证分配后状态
    let status = app_lib::db::person_repo::get_face_processing_status(&conn, project_id).unwrap();
    assert_eq!(status.assigned_faces, 5);
    assert_eq!(status.unassigned_faces, 0);
    assert!(status.is_complete);
}

#[test]
fn test_merge_and_split_flow() {
    let conn = setup_db();
    let pid = create_project(&conn, "合并测试");

    // 创建两个人物
    let p1 = app_lib::db::person_repo::create_person(&conn, "人物A").unwrap();
    let p2 = app_lib::db::person_repo::create_person(&conn, "人物B").unwrap();

    // 插入照片和 face
    for i in 1..=5 {
        insert_photo(&conn, i, pid, "jpg", None);
    }
    let f1 = app_lib::db::person_repo::insert_face(&conn, 1, Some(p1), 100, 100, 50, 50, 0.95, None).unwrap();
    let f2 = app_lib::db::person_repo::insert_face(&conn, 2, Some(p1), 100, 100, 50, 50, 0.90, None).unwrap();
    let f3 = app_lib::db::person_repo::insert_face(&conn, 3, Some(p2), 100, 100, 50, 50, 0.85, None).unwrap();
    let f4 = app_lib::db::person_repo::insert_face(&conn, 4, Some(p2), 100, 100, 50, 50, 0.80, None).unwrap();

    // 合并 p2 -> p1
    app_lib::db::person_repo::merge_persons(&conn, p2, p1).unwrap();

    let persons = app_lib::db::person_repo::list_persons(&conn).unwrap();
    assert_eq!(persons.len(), 1);
    assert_eq!(persons[0].id, p1);

    let faces_p1 = app_lib::db::person_repo::get_faces_by_person(&conn, p1).unwrap();
    assert_eq!(faces_p1.len(), 4);

    // 拆分 f3 和 f4
    app_lib::db::person_repo::unmerge_faces(&conn, &[f3, f4]).unwrap();

    let faces_p1_after = app_lib::db::person_repo::get_faces_by_person(&conn, p1).unwrap();
    assert_eq!(faces_p1_after.len(), 2);

    let unassigned = app_lib::db::person_repo::get_unassigned_faces(&conn).unwrap();
    assert_eq!(unassigned.len(), 2);
}

#[test]
fn test_jpg_raw_pairing_face_inheritance() {
    let conn = setup_db();
    let project_id = create_project(&conn, "配对测试");

    // 创建 JPG 和 RAW 配对
    insert_photo(&conn, 1, project_id, "jpg", None);
    insert_photo(&conn, 2, project_id, "raw", Some(1));
    // 更新 JPG 的 paired_id
    conn.execute("UPDATE photos SET paired_id = 2 WHERE id = 1", []).unwrap();

    // 为 JPG 插入 face
    let embedding = make_embedding(42.0);
    app_lib::db::person_repo::insert_face(
        &conn, 1, None, 100, 200, 80, 80, 0.95, Some(&embedding),
    ).unwrap();

    // 模拟 pipeline 的 Phase 2：复制 face 到 RAW
    let jpg_faces = app_lib::db::person_repo::get_faces_by_photo(&conn, 1).unwrap();
    assert_eq!(jpg_faces.len(), 1);

    let face = &jpg_faces[0];
    app_lib::db::person_repo::insert_face(
        &conn, 2, face.person_id, face.bbox_x, face.bbox_y, face.bbox_w, face.bbox_h,
        face.confidence, Some(&embedding),
    ).unwrap();

    // 验证 RAW 有相同的 face 数据
    let raw_faces = app_lib::db::person_repo::get_faces_by_photo(&conn, 2).unwrap();
    assert_eq!(raw_faces.len(), 1);
    assert_eq!(raw_faces[0].bbox_x, 100);
    assert_eq!(raw_faces[0].bbox_y, 200);
    assert_eq!(raw_faces[0].confidence, 0.95);
}

#[test]
fn test_clear_and_rescan() {
    let conn = setup_db();
    let pid = create_project(&conn, "清除测试");
    let p = app_lib::db::person_repo::create_person(&conn, "人物").unwrap();
    for i in 1..=5 {
        insert_photo(&conn, i, pid, "jpg", None);
        app_lib::db::person_repo::insert_face(&conn, i, Some(p), 100, 100, 50, 50, 0.95, None).unwrap();
    }

    // 清除
    app_lib::db::person_repo::delete_all_face_data(&conn).unwrap();
    assert!(app_lib::db::person_repo::list_persons(&conn).unwrap().is_empty());
    assert!(app_lib::db::person_repo::get_unassigned_faces(&conn).unwrap().is_empty());

    // 重新插入
    let p2 = app_lib::db::person_repo::create_person(&conn, "新人物").unwrap();
    for i in 1..=3 {
        app_lib::db::person_repo::insert_face(&conn, i, Some(p2), 100, 100, 50, 50, 0.90, None).unwrap();
    }

    let persons = app_lib::db::person_repo::list_persons(&conn).unwrap();
    assert_eq!(persons.len(), 1);
    assert_eq!(persons[0].name, "新人物");
}

#[test]
fn test_multiple_projects_face_isolation() {
    let conn = setup_db();
    let pa = create_project(&conn, "项目A");
    let pb = create_project(&conn, "项目B");

    insert_photo(&conn, 1, pa, "jpg", None);
    insert_photo(&conn, 2, pb, "jpg", None);

    app_lib::db::person_repo::insert_face(&conn, 1, None, 100, 100, 50, 50, 0.95, None).unwrap();
    app_lib::db::person_repo::insert_face(&conn, 2, None, 100, 100, 50, 50, 0.90, None).unwrap();

    assert!(app_lib::db::person_repo::has_face_data(&conn, pa).unwrap());
    assert!(app_lib::db::person_repo::has_face_data(&conn, pb).unwrap());

    // 删除项目 A 的照片的 face
    app_lib::db::person_repo::delete_faces_by_photo(&conn, 1).unwrap();

    assert!(!app_lib::db::person_repo::has_face_data(&conn, pa).unwrap());
    assert!(app_lib::db::person_repo::has_face_data(&conn, pb).unwrap()); // 不受影响
}

#[test]
fn test_person_photo_count_consistency() {
    let conn = setup_db();
    let pid = create_project(&conn, "计数测试");
    let p = app_lib::db::person_repo::create_person(&conn, "人物").unwrap();

    for i in 1..=5 {
        insert_photo(&conn, i, pid, "jpg", None);
    }
    // 照片 1 有 2 条 face，照片 2-3 各 1 条
    app_lib::db::person_repo::insert_face(&conn, 1, Some(p), 100, 100, 50, 50, 0.95, None).unwrap();
    app_lib::db::person_repo::insert_face(&conn, 1, Some(p), 200, 100, 50, 50, 0.90, None).unwrap();
    app_lib::db::person_repo::insert_face(&conn, 2, Some(p), 100, 100, 50, 50, 0.85, None).unwrap();
    app_lib::db::person_repo::insert_face(&conn, 3, Some(p), 100, 100, 50, 50, 0.80, None).unwrap();

    app_lib::db::person_repo::recalc_person_photo_count(&conn, p).unwrap();
    let persons = app_lib::db::person_repo::list_persons(&conn).unwrap();
    assert_eq!(persons[0].photo_count, 3); // DISTINCT photo_id = 3

    // 删除一条 face 后重新计算
    let faces = app_lib::db::person_repo::get_faces_by_photo(&conn, 1).unwrap();
    conn.execute("DELETE FROM faces WHERE id = ?1", rusqlite::params![faces[0].id]).unwrap();

    app_lib::db::person_repo::recalc_person_photo_count(&conn, p).unwrap();
    let persons = app_lib::db::person_repo::list_persons(&conn).unwrap();
    assert_eq!(persons[0].photo_count, 3); // 仍然 3 张（照片 1 还有一条 face）
}

#[test]
fn test_unassigned_faces_query() {
    let conn = setup_db();
    let pid = create_project(&conn, "未分配测试");
    let p = app_lib::db::person_repo::create_person(&conn, "人物").unwrap();

    for i in 1..=10 {
        insert_photo(&conn, i, pid, "jpg", None);
    }
    // 6 条分配，4 条未分配
    for i in 1..=6 {
        app_lib::db::person_repo::insert_face(&conn, i, Some(p), 100, 100, 50, 50, 0.95, None).unwrap();
    }
    for i in 7..=10 {
        app_lib::db::person_repo::insert_face(&conn, i, None, 100, 100, 50, 50, 0.90, None).unwrap();
    }

    let unassigned = app_lib::db::person_repo::get_unassigned_faces(&conn).unwrap();
    assert_eq!(unassigned.len(), 4);
}

#[test]
fn test_processing_status_accuracy() {
    let conn = setup_db();
    let project_id = create_project(&conn, "状态测试");
    let p = app_lib::db::person_repo::create_person(&conn, "人物").unwrap();

    for i in 1..=20 {
        insert_photo(&conn, i, project_id, "jpg", None);
    }
    // 15 张有 face，12 张已分配
    for i in 1..=12 {
        app_lib::db::person_repo::insert_face(&conn, i, Some(p), 100, 100, 50, 50, 0.95, None).unwrap();
    }
    for i in 13..=15 {
        app_lib::db::person_repo::insert_face(&conn, i, None, 100, 100, 50, 50, 0.90, None).unwrap();
    }

    let status = app_lib::db::person_repo::get_face_processing_status(&conn, project_id).unwrap();
    assert_eq!(status.total_photos, 20);
    assert_eq!(status.processed_photos, 15);
    assert_eq!(status.assigned_faces, 12);
    assert_eq!(status.unassigned_faces, 3);
    assert!(!status.is_complete);
}

// ===== 性能集成测试 =====

#[test]
fn test_large_scale_face_insert_performance() {
    let conn = setup_db();
    let project_id = create_project(&conn, "性能测试");

    // 插入 1000 张照片
    for i in 1..=1000 {
        insert_photo(&conn, i, project_id, "jpg", None);
    }

    // 批量插入 1000 条 face 记录
    let faces: Vec<(i64, Option<i64>, i32, i32, i32, i32, f32, Option<Vec<u8>>)> = (1..=1000)
        .map(|i| (i, None, 100, 100, 50, 50, 0.9, Some(make_embedding(i as f32))))
        .collect();

    let start = std::time::Instant::now();
    app_lib::db::person_repo::insert_faces_batch(&conn, &faces).unwrap();
    let elapsed = start.elapsed();

    // 1000 条带 embedding 的批量插入应在 500ms 内
    assert!(
        elapsed.as_millis() < 500,
        "batch insert 1000 with embeddings took {}ms",
        elapsed.as_millis()
    );
}

#[test]
fn test_status_query_performance() {
    let conn = setup_db();
    let project_id = create_project(&conn, "查询性能");
    let p = app_lib::db::person_repo::create_person(&conn, "人物").unwrap();

    for i in 1..=500 {
        insert_photo(&conn, i, project_id, "jpg", None);
        app_lib::db::person_repo::insert_face(&conn, i, Some(p), 100, 100, 50, 50, 0.95, None).unwrap();
    }

    let start = std::time::Instant::now();
    for _ in 0..100 {
        let _ = app_lib::db::person_repo::get_face_processing_status(&conn, project_id).unwrap();
    }
    let elapsed = start.elapsed();

    // 100 次状态查询应在 500ms 内
    assert!(
        elapsed.as_millis() < 500,
        "100 status queries took {}ms",
        elapsed.as_millis()
    );
}

#[test]
fn test_embedding_db_roundtrip_performance() {
    let conn = setup_db();
    let blob = make_embedding(42.0);

    let start = std::time::Instant::now();
    for i in 1..=100 {
        let _ = app_lib::db::person_repo::create_person_with_embedding(
            &conn, &format!("p{}", i), &blob,
        ).unwrap();
    }
    let elapsed = start.elapsed();

    // 100 次 embedding 写入应在 200ms 内
    assert!(
        elapsed.as_millis() < 200,
        "100 embedding writes took {}ms",
        elapsed.as_millis()
    );
}
