/// 异常场景 + 性能测试 + 高级集成测试

use std::path::{Path, PathBuf};
use std::time::Instant;

fn setup_test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("photolens_{}", name));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn create_test_jpg(dir: &Path, name: &str, seed: u8) -> PathBuf {
    let path = dir.join(name);
    let img = image::DynamicImage::ImageRgb8(
        image::RgbImage::from_fn(100, 100, move |x, y| {
            image::Rgb([(x.wrapping_add(seed as u32) % 256) as u8, (y.wrapping_add(seed as u32) % 256) as u8, seed])
        })
    );
    img.save_with_format(&path, image::ImageFormat::Jpeg).unwrap();
    path
}

fn setup_db() -> rusqlite::Connection {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    app_lib::db::schema::run_migrations(&conn).unwrap();
    conn
}

fn create_project(conn: &rusqlite::Connection, name: &str) -> i64 {
    conn.execute("INSERT INTO projects (name) VALUES (?1)", rusqlite::params![name]).unwrap();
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
// 一、异常场景测试
// ═══════════════════════════════════════════════════════════

/// 零字节文件应被正常处理
#[test]
fn test_zero_byte_file() {
    let dir = setup_test_dir("zero_byte");
    let path = dir.join("empty.jpg");
    std::fs::write(&path, b"").unwrap();

    let config = app_lib::core::photo_importer::ImportConfig::default();
    let result = app_lib::core::photo_importer::process_file(&path, &config);
    // 零字节文件可能处理失败（image 解码失败），但不应 panic
    // 无论成功失败，清理缩略图
    if let Ok(r) = result {
        if let Some(tp) = r.photo.thumbnail_path {
            let _ = std::fs::remove_file(&tp);
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// 文件名含 Unicode 字符
#[test]
fn test_unicode_filename_scan() {
    let dir = setup_test_dir("unicode");
    create_test_jpg(&dir, "漫展_初音未来_001.jpg", 1);
    create_test_jpg(&dir, "Концерт_фото.jpg", 2);
    create_test_jpg(&dir, "写真_モデル.jpg", 3);

    let result = app_lib::core::source_scanner::scan_directory(&dir, "local_folder", true).unwrap();
    assert_eq!(result.total_files, 3);

    let _ = std::fs::remove_dir_all(&dir);
}

/// 文件名含空格和特殊字符
#[test]
fn test_special_chars_filename() {
    let dir = setup_test_dir("special_chars");
    create_test_jpg(&dir, "DSC0001 (2024-01-15).jpg", 1);
    create_test_jpg(&dir, "photo [edited] #1.jpg", 2);
    create_test_jpg(&dir, "file&name=test.jpg", 3);

    let result = app_lib::core::source_scanner::scan_directory(&dir, "local_folder", true).unwrap();
    assert_eq!(result.total_files, 3);

    let _ = std::fs::remove_dir_all(&dir);
}

/// 深层嵌套目录（5层）
#[test]
fn test_deep_nested_directory() {
    let dir = setup_test_dir("deep_nested");
    let mut current = dir.clone();
    for i in 0..5 {
        current = current.join(format!("level_{}", i));
        std::fs::create_dir_all(&current).unwrap();
    }
    create_test_jpg(&current, "deep.jpg", 1);
    create_test_jpg(&dir, "root.jpg", 2);

    let result = app_lib::core::source_scanner::scan_directory(&dir, "local_folder", true).unwrap();
    assert_eq!(result.total_files, 2, "递归应找到所有层级的文件");

    // 非递归只找根目录
    let result_flat = app_lib::core::source_scanner::scan_directory(&dir, "local_folder", false).unwrap();
    assert_eq!(result_flat.total_files, 1);

    let _ = std::fs::remove_dir_all(&dir);
}

/// 大量文件目录（500 个）
#[test]
fn test_scan_large_directory() {
    let dir = setup_test_dir("large_dir");
    for i in 0..500 {
        create_test_jpg(&dir, &format!("photo_{:04}.jpg", i), (i % 256) as u8);
    }

    let start = Instant::now();
    let result = app_lib::core::source_scanner::scan_directory(&dir, "local_folder", true).unwrap();
    let elapsed = start.elapsed();
    assert_eq!(result.total_files, 500);
    println!("[perf] 扫描 500 个文件: {}ms", elapsed.as_millis());
    assert!(elapsed.as_secs() < 10, "扫描 500 文件不应超过 10 秒");

    let _ = std::fs::remove_dir_all(&dir);
}

/// 混合文件类型目录
#[test]
fn test_scan_mixed_file_types() {
    let dir = setup_test_dir("mixed_types");
    create_test_jpg(&dir, "photo1.jpg", 1);
    create_test_jpg(&dir, "photo2.JPG", 2); // 大写扩展名
    std::fs::write(dir.join("document.pdf"), b"not a photo").unwrap();
    std::fs::write(dir.join("video.mp4"), b"not a photo").unwrap();
    std::fs::write(dir.join("text.txt"), b"not a photo").unwrap();

    let result = app_lib::core::source_scanner::scan_directory(&dir, "local_folder", true).unwrap();
    assert_eq!(result.total_files, 2, "只应识别 JPG 文件");

    let _ = std::fs::remove_dir_all(&dir);
}

/// 重复 filepath 的软删除+重导入循环
#[test]
fn test_soft_delete_reimport_cycle() {
    let conn = setup_db();
    let pid = create_project(&conn, "P1");

    // 第一次导入
    let id1 = app_lib::db::photo_repo::insert_photo(&conn, &make_photo(pid, "photo.jpg", "hash_v1", "jpg")).unwrap();

    // 软删除
    app_lib::db::photo_repo::soft_delete_photo(&conn, id1).unwrap();
    assert!(!app_lib::db::photo_repo::exists_by_hash(&conn, "hash_v1").unwrap());

    // 第二次导入同 filepath（模拟文件被修改后重新导入）
    let id2 = app_lib::db::photo_repo::insert_photo(&conn, &make_photo(pid, "photo.jpg", "hash_v2", "jpg")).unwrap();
    assert_ne!(id1, id2);
    assert!(app_lib::db::photo_repo::exists_by_hash(&conn, "hash_v2").unwrap());

    // 第三次软删除再导入
    app_lib::db::photo_repo::soft_delete_photo(&conn, id2).unwrap();
    let id3 = app_lib::db::photo_repo::insert_photo(&conn, &make_photo(pid, "photo.jpg", "hash_v3", "jpg")).unwrap();
    assert!(id3 > id2);
}

/// 设置特殊字符值
#[test]
fn test_settings_special_values() {
    let conn = setup_db();
    // 空值
    app_lib::db::settings_repo::update_setting(&conn, "empty", "").unwrap();
    assert_eq!(app_lib::db::settings_repo::get_setting(&conn, "empty").unwrap(), Some("".into()));

    // 长值
    let long_value = "x".repeat(10000);
    app_lib::db::settings_repo::update_setting(&conn, "long", &long_value).unwrap();
    assert_eq!(app_lib::db::settings_repo::get_setting(&conn, "long").unwrap(), Some(long_value));

    // Unicode 值
    app_lib::db::settings_repo::update_setting(&conn, "unicode", "主题：二次元 🎨").unwrap();
    assert_eq!(app_lib::db::settings_repo::get_setting(&conn, "unicode").unwrap(), Some("主题：二次元 🎨".into()));

    // JSON 值
    let json = r#"{"path": "D:\\Photos\\2024", "recursive": true}"#;
    app_lib::db::settings_repo::update_setting(&conn, "json_val", json).unwrap();
    assert_eq!(app_lib::db::settings_repo::get_setting(&conn, "json_val").unwrap(), Some(json.into()));
}

/// hash 去重：同内容不同文件名
#[test]
fn test_same_content_different_names() {
    let dir = setup_test_dir("same_content");
    // 创建两个内容相同但名字不同的文件
    std::fs::write(dir.join("photo_a.jpg"), b"identical content").unwrap();
    std::fs::write(dir.join("photo_b.jpg"), b"identical content").unwrap();

    let config = app_lib::core::photo_importer::ImportConfig::default();
    let r1 = app_lib::core::photo_importer::process_file(&dir.join("photo_a.jpg"), &config).unwrap();
    let r2 = app_lib::core::photo_importer::process_file(&dir.join("photo_b.jpg"), &config).unwrap();

    assert_eq!(r1.hash, r2.hash, "同内容应有相同 hash");

    let _ = std::fs::remove_dir_all(&dir);
}

// ═══════════════════════════════════════════════════════════
// 二、性能测试
// ═══════════════════════════════════════════════════════════

/// 批量插入 1000 条记录性能
#[test]
fn test_perf_bulk_insert_1000() {
    let conn = setup_db();
    let pid = create_project(&conn, "Perf");

    let start = Instant::now();
    for i in 0..1000 {
        app_lib::db::photo_repo::insert_photo(&conn, &make_photo(pid, &format!("{}.jpg", i), &format!("h{}", i), "jpg")).unwrap();
    }
    let elapsed = start.elapsed();
    println!("[perf] 逐条插入 1000 条: {}ms", elapsed.as_millis());
    assert!(elapsed.as_secs() < 5, "1000 条插入不应超过 5 秒");
}

/// 批量插入 1000 条（事务）性能
#[test]
fn test_perf_bulk_insert_1000_batch() {
    let conn = setup_db();
    let pid = create_project(&conn, "Perf");

    let photos: Vec<_> = (0..1000).map(|i| {
        make_photo(pid, &format!("{}.jpg", i), &format!("h{}", i), "jpg")
    }).collect();

    let start = Instant::now();
    let ids = app_lib::db::photo_repo::insert_photos_batch(&conn, &photos).unwrap();
    let elapsed = start.elapsed();
    println!("[perf] 批量插入 1000 条: {}ms", elapsed.as_millis());
    assert_eq!(ids.len(), 1000);
    assert!(elapsed.as_secs() < 2, "批量 1000 条不应超过 2 秒");
}

/// 大数据集分页查询性能
#[test]
fn test_perf_gallery_query_large_dataset() {
    let conn = setup_db();
    let pid = create_project(&conn, "Perf");

    let photos: Vec<_> = (0..5000).map(|i| {
        make_photo(pid, &format!("{}.jpg", i), &format!("h{}", i), if i % 3 == 0 { "raw" } else { "jpg" })
    }).collect();
    app_lib::db::photo_repo::insert_photos_batch(&conn, &photos).unwrap();

    // 查询第 1 页
    let start = Instant::now();
    let r1 = app_lib::db::photo_repo::get_gallery(&conn, &app_lib::db::photo_repo::GalleryQuery {
        project_id: Some(pid), file_type: None, min_rating: None, page: 1, size: 50,
    }).unwrap();
    let elapsed1 = start.elapsed();
    assert_eq!(r1.photos.len(), 50);
    assert_eq!(r1.total, 5000);
    println!("[perf] 5000 条数据分页查询 page1: {}ms", elapsed1.as_millis());

    // 查询第 100 页
    let start = Instant::now();
    let r100 = app_lib::db::photo_repo::get_gallery(&conn, &app_lib::db::photo_repo::GalleryQuery {
        project_id: Some(pid), file_type: None, min_rating: None, page: 100, size: 50,
    }).unwrap();
    let elapsed2 = start.elapsed();
    assert_eq!(r100.photos.len(), 50);
    println!("[perf] 5000 条数据分页查询 page100: {}ms", elapsed2.as_millis());

    // 带筛选查询
    let start = Instant::now();
    let r_raw = app_lib::db::photo_repo::get_gallery(&conn, &app_lib::db::photo_repo::GalleryQuery {
        project_id: Some(pid), file_type: Some("raw".into()), min_rating: None, page: 1, size: 50,
    }).unwrap();
    let elapsed3 = start.elapsed();
    println!("[perf] 5000 条数据筛选 raw: {}ms ({}条)", elapsed3.as_millis(), r_raw.total);

    assert!(elapsed1.as_millis() < 100, "分页查询应 < 100ms");
    assert!(elapsed2.as_millis() < 100, "深页查询应 < 100ms");
    assert!(elapsed3.as_millis() < 100, "筛选查询应 < 100ms");
}

/// 统计查询性能
#[test]
fn test_perf_stats_query_large_dataset() {
    let conn = setup_db();
    let pid = create_project(&conn, "Perf");

    let photos: Vec<_> = (0..5000).map(|i| {
        let ft = match i % 4 { 0 => "raw", 1 => "jpg", 2 => "edited", _ => "jpg" };
        make_photo(pid, &format!("{}.jpg", i), &format!("h{}", i), ft)
    }).collect();
    app_lib::db::photo_repo::insert_photos_batch(&conn, &photos).unwrap();

    // 给一些照片设置配对
    for i in (0..1000).step_by(2) {
        let raw_id = app_lib::db::photo_repo::insert_photo(&conn, &make_photo(pid, &format!("pair_{}.arw", i), &format!("ph{}", i), "raw")).unwrap();
        let jpg_id = app_lib::db::photo_repo::insert_photo(&conn, &make_photo(pid, &format!("pair_{}.jpg", i), &format!("pj{}", i), "jpg")).unwrap();
        app_lib::db::photo_repo::update_paired_id(&conn, raw_id, jpg_id).unwrap();
        app_lib::db::photo_repo::update_paired_id(&conn, jpg_id, raw_id).unwrap();
    }

    let start = Instant::now();
    let stats = app_lib::db::photo_repo::get_stats_filtered(&conn, Some(pid)).unwrap();
    let elapsed = start.elapsed();
    println!("[perf] 6000 条统计查询: {}ms", elapsed.as_millis());
    assert_eq!(stats.total, 6000);
    assert!(elapsed.as_millis() < 100, "统计查询应 < 100ms");
}

/// hash 计算性能（大文件）
#[test]
#[ignore = "performance benchmark depends on local disk speed"]
fn test_perf_hash_large_file() {
    let dir = setup_test_dir("perf_hash");
    let path = dir.join("large.bin");
    // 创建 50MB 测试文件
    let data: Vec<u8> = (0..50_000_000).map(|i| (i % 256) as u8).collect();
    std::fs::write(&path, &data).unwrap();

    let start = Instant::now();
    let hash = app_lib::core::file_manager::compute_file_hash(&path).unwrap();
    let elapsed = start.elapsed();
    println!("[perf] 50MB 文件 hash: {}ms", elapsed.as_millis());
    assert!(!hash.is_empty());
    assert!(elapsed.as_millis() < 3000, "50MB hash 应 < 3000ms");

    let _ = std::fs::remove_dir_all(&dir);
}

// ═══════════════════════════════════════════════════════════
// 三、高级集成测试
// ═══════════════════════════════════════════════════════════

/// 完整 RAW+JPG 配对生命周期
#[test]
fn test_raw_jpg_pairing_lifecycle() {
    let conn = setup_db();
    let pid = create_project(&conn, "PairTest");

    // 插入 3 对 RAW+JPG + 1 个无配对的 RAW
    let raw1 = app_lib::db::photo_repo::insert_photo(&conn, &make_photo(pid, "DSC0001.ARW", "h1", "raw")).unwrap();
    let jpg1 = app_lib::db::photo_repo::insert_photo(&conn, &make_photo(pid, "DSC0001.JPG", "h2", "jpg")).unwrap();
    let raw2 = app_lib::db::photo_repo::insert_photo(&conn, &make_photo(pid, "DSC0002.ARW", "h3", "raw")).unwrap();
    let jpg2 = app_lib::db::photo_repo::insert_photo(&conn, &make_photo(pid, "DSC0002.JPG", "h4", "jpg")).unwrap();
    let raw3 = app_lib::db::photo_repo::insert_photo(&conn, &make_photo(pid, "DSC0003.ARW", "h5", "raw")).unwrap();
    let jpg3 = app_lib::db::photo_repo::insert_photo(&conn, &make_photo(pid, "DSC0003.JPG", "h6", "jpg")).unwrap();
    let solo_raw = app_lib::db::photo_repo::insert_photo(&conn, &make_photo(pid, "DSC0004.ARW", "h7", "raw")).unwrap();

    // 模拟配对
    let mut name_type_map = std::collections::HashMap::new();
    name_type_map.insert(("DSC0001".to_string(), "raw".to_string()), raw1);
    name_type_map.insert(("DSC0001".to_string(), "jpg".to_string()), jpg1);
    name_type_map.insert(("DSC0002".to_string(), "raw".to_string()), raw2);
    name_type_map.insert(("DSC0002".to_string(), "jpg".to_string()), jpg2);
    name_type_map.insert(("DSC0003".to_string(), "raw".to_string()), raw3);
    name_type_map.insert(("DSC0003".to_string(), "jpg".to_string()), jpg3);
    name_type_map.insert(("DSC0004".to_string(), "raw".to_string()), solo_raw);

    let pairs = app_lib::core::photo_importer::find_pairings(&name_type_map);
    assert_eq!(pairs.len(), 3, "应找到 3 对配对");

    // 执行配对
    for (jpg_id, raw_id) in &pairs {
        app_lib::db::photo_repo::update_paired_id(&conn, *jpg_id, *raw_id).unwrap();
        app_lib::db::photo_repo::update_paired_id(&conn, *raw_id, *jpg_id).unwrap();
    }

    // 验证统计
    let stats = app_lib::db::photo_repo::get_stats_filtered(&conn, Some(pid)).unwrap();
    assert_eq!(stats.total, 7);
    assert_eq!(stats.paired_count, 6, "3 对 = 6 张有配对");

    // 删除一张配对的 RAW（带配对删除）
    let deleted = app_lib::db::photo_repo::soft_delete_with_paired(&conn, raw1, true).unwrap();
    assert_eq!(deleted.len(), 2);

    let stats = app_lib::db::photo_repo::get_stats_filtered(&conn, Some(pid)).unwrap();
    assert_eq!(stats.total, 5);
    assert_eq!(stats.paired_count, 4, "删掉一对后剩 2 对 = 4 张");

    // 删除无配对的 RAW
    let deleted = app_lib::db::photo_repo::soft_delete_with_paired(&conn, solo_raw, true).unwrap();
    assert_eq!(deleted.len(), 1, "无配对时只删自己");

    let stats = app_lib::db::photo_repo::get_stats_filtered(&conn, Some(pid)).unwrap();
    assert_eq!(stats.total, 4);
}

/// 删除项目 → 重新打开 → 数量一致（完整循环）
#[test]
fn test_full_delete_reopen_cycle() {
    let conn = setup_db();
    let photo_count = 20;

    for cycle in 0..3 {
        // 创建项目
        conn.execute("INSERT INTO projects (name, folder_path) VALUES ('循环测试', '/test/cycle')", []).unwrap();
        let pid = conn.last_insert_rowid();

        // 插入照片
        for i in 0..photo_count {
            app_lib::db::photo_repo::insert_photo(&conn, &make_photo(
                pid, &format!("photo_{}_{}.jpg", cycle, i), &format!("hash_{}_{}", cycle, i), "jpg"
            )).unwrap();
        }

        let stats = app_lib::db::photo_repo::get_stats_filtered(&conn, Some(pid)).unwrap();
        assert_eq!(stats.total, photo_count, "第 {} 轮：插入后数量应为 {}", cycle, photo_count);

        // 删除项目
        conn.execute("UPDATE photos SET is_deleted = 1 WHERE project_id = ?1", rusqlite::params![pid]).unwrap();
        conn.execute("DELETE FROM projects WHERE id = ?1", rusqlite::params![pid]).unwrap();

        let active = conn.query_row("SELECT COUNT(*) FROM photos WHERE is_deleted = 0", [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(active, 0, "第 {} 轮：删除后活跃照片应为 0", cycle);
    }

    // 验证总记录数（3 轮 × 20 = 60 条软删除记录）
    let total = conn.query_row("SELECT COUNT(*) FROM photos", [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(total, 60, "3 轮软删除后总记录应为 60");
}

/// 多项目同文件夹场景
#[test]
fn test_multiple_projects_same_folder() {
    let conn = setup_db();

    // 项目 A 打开文件夹
    conn.execute("INSERT INTO projects (name, folder_path) VALUES ('项目A', '/shared/photos')", []).unwrap();
    let pid_a = conn.last_insert_rowid();
    app_lib::db::photo_repo::insert_photo(&conn, &make_photo(pid_a, "a.jpg", "h1", "jpg")).unwrap();

    // 项目 B 尝试打开同一文件夹
    let existing: Option<i64> = conn.query_row(
        "SELECT id FROM projects WHERE folder_path = '/shared/photos'",
        [], |r| r.get(0),
    ).ok();
    assert_eq!(existing, Some(pid_a), "应该找到已存在的项目 A");

    // get_or_create_project 应返回项目 A
    let pid_b = app_lib::services::project_service::get_or_create_project(&conn, "项目B", "/shared/photos").unwrap();
    assert_eq!(pid_a, pid_b, "同文件夹应返回同一项目");
}

/// 图库分页边界：page=0、size=0、超大 size
#[test]
fn test_gallery_pagination_edge_cases() {
    let conn = setup_db();
    let pid = create_project(&conn, "P1");
    for i in 0..5 {
        app_lib::db::photo_repo::insert_photo(&conn, &make_photo(pid, &format!("{}.jpg", i), &format!("h{}", i), "jpg")).unwrap();
    }

    // size=0 应返回空
    let r = app_lib::db::photo_repo::get_gallery(&conn, &app_lib::db::photo_repo::GalleryQuery {
        project_id: Some(pid), file_type: None, min_rating: None, page: 1, size: 0,
    }).unwrap();
    assert!(r.photos.is_empty());

    // 超大 size 应返回全部
    let r = app_lib::db::photo_repo::get_gallery(&conn, &app_lib::db::photo_repo::GalleryQuery {
        project_id: Some(pid), file_type: None, min_rating: None, page: 1, size: 9999,
    }).unwrap();
    assert_eq!(r.photos.len(), 5);

    // 不存在的 project_id
    let r = app_lib::db::photo_repo::get_gallery(&conn, &app_lib::db::photo_repo::GalleryQuery {
        project_id: Some(9999), file_type: None, min_rating: None, page: 1, size: 10,
    }).unwrap();
    assert!(r.photos.is_empty());

    // project_id = None 应返回所有项目的照片
    let p2 = create_project(&conn, "P2");
    app_lib::db::photo_repo::insert_photo(&conn, &make_photo(p2, "other.jpg", "h_other", "jpg")).unwrap();
    let r = app_lib::db::photo_repo::get_gallery(&conn, &app_lib::db::photo_repo::GalleryQuery {
        project_id: None, file_type: None, min_rating: None, page: 1, size: 100,
    }).unwrap();
    assert_eq!(r.photos.len(), 6);
}

/// 批量导入 + 去重 + 配对完整流程
#[test]
fn test_bulk_import_dedup_pairing() {
    let dir = setup_test_dir("bulk_import");
    let conn = setup_db();
    conn.execute("INSERT INTO projects (name, folder_path) VALUES ('批量测试', ?1)",
        rusqlite::params![dir.to_string_lossy()]).unwrap();
    let pid = conn.last_insert_rowid();

    // 创建 50 对 RAW+JPG
    for i in 0..50 {
        create_test_jpg(&dir, &format!("DSC{:04}.ARW", i), (i % 256) as u8);
        create_test_jpg(&dir, &format!("DSC{:04}.JPG", i), ((i + 128) % 256) as u8);
    }

    let scan = app_lib::core::source_scanner::scan_directory(&dir, "local_folder", true).unwrap();
    assert_eq!(scan.total_files, 100);

    let config = app_lib::core::photo_importer::ImportConfig {
        thumb_size: 300, project_id: Some(pid), source_type: "local_folder".into(),
    };

    // 处理并插入
    let mut name_type_map = std::collections::HashMap::new();
    for file in scan.groups.iter().flat_map(|g| g.files.iter()) {
        let path = PathBuf::from(&file.path);
        let processed = app_lib::core::photo_importer::process_file(&path, &config).unwrap();
        if !app_lib::db::photo_repo::exists_by_hash(&conn, &processed.hash).unwrap() {
            let id = app_lib::db::photo_repo::insert_photo(&conn, &processed.photo).unwrap();
            name_type_map.insert((processed.stem, processed.file_type), id);
        }
    }

    // 配对
    let pairs = app_lib::core::photo_importer::find_pairings(&name_type_map);
    assert_eq!(pairs.len(), 50, "应找到 50 对配对");
    for (jpg_id, raw_id) in &pairs {
        app_lib::db::photo_repo::update_paired_id(&conn, *jpg_id, *raw_id).unwrap();
        app_lib::db::photo_repo::update_paired_id(&conn, *raw_id, *jpg_id).unwrap();
    }

    // 验证
    let stats = app_lib::db::photo_repo::get_stats_filtered(&conn, Some(pid)).unwrap();
    assert_eq!(stats.total, 100);
    assert_eq!(stats.paired_count, 100, "全部 100 张都应有配对");

    // 重复导入（去重）
    for file in scan.groups.iter().flat_map(|g| g.files.iter()) {
        let path = PathBuf::from(&file.path);
        let processed = app_lib::core::photo_importer::process_file(&path, &config).unwrap();
        assert!(app_lib::db::photo_repo::exists_by_hash(&conn, &processed.hash).unwrap());
    }

    let stats = app_lib::db::photo_repo::get_stats_filtered(&conn, Some(pid)).unwrap();
    assert_eq!(stats.total, 100, "重复导入不应增加数量");

    let _ = std::fs::remove_dir_all(&dir);
}

/// 并发 hash 计算
#[test]
fn test_concurrent_hash_computation() {
    use rayon::prelude::*;

    let dir = setup_test_dir("concurrent_hash");
    let mut paths = Vec::new();
    for i in 0..20 {
        let path = dir.join(format!("file_{}.bin", i));
        let data: Vec<u8> = (0..1_000_000).map(|j| ((i * 1000 + j) % 256) as u8).collect();
        std::fs::write(&path, data).unwrap();
        paths.push(path);
    }

    let start = Instant::now();
    let hashes: Vec<String> = paths.par_iter().map(|p| {
        app_lib::core::file_manager::compute_file_hash(p).unwrap()
    }).collect();
    let elapsed = start.elapsed();

    assert_eq!(hashes.len(), 20);
    // 验证所有 hash 唯一
    let unique: std::collections::HashSet<_> = hashes.iter().collect();
    assert_eq!(unique.len(), 20, "所有 hash 应唯一");
    println!("[perf] 20 个 1MB 文件并行 hash: {}ms", elapsed.as_millis());

    let _ = std::fs::remove_dir_all(&dir);
}
