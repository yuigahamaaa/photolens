/// 集成测试：文件操作模块
///
/// 测试 source_scanner、backup、file_manager 的实际文件 I/O 操作

use std::path::{Path, PathBuf};

/// 创建临时测试目录，返回路径
fn setup_test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("photolens_test_{}", name));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 创建测试 JPG 文件（带唯一像素值，保证 hash 不同）
fn create_test_jpg(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    // 用文件名的 hash 值作为种子，生成不同的像素数据
    let seed: u8 = name.bytes().fold(0u8, |acc, b| acc.wrapping_add(b));
    let img = image::DynamicImage::ImageRgb8(
        image::RgbImage::from_fn(100, 100, move |x, y| {
            image::Rgb([(x.wrapping_add(seed as u32) % 256) as u8, (y.wrapping_add(seed as u32) % 256) as u8, seed])
        })
    );
    img.save_with_format(&path, image::ImageFormat::Jpeg).unwrap();
    path
}

/// 创建测试文件（任意内容）
fn create_test_file(dir: &Path, name: &str, content: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, content).unwrap();
    path
}

// ═══════════════════════════════════════════
// source_scanner 测试
// ═══════════════════════════════════════════

#[test]
fn test_scan_directory_finds_jpg_files() {
    let dir = setup_test_dir("scan_jpg");
    create_test_jpg(&dir, "DSC0001.JPG");
    create_test_jpg(&dir, "DSC0002.jpg");

    let result = app_lib::core::source_scanner::scan_directory(&dir, "local_folder", true).unwrap();
    assert_eq!(result.total_files, 2);
    assert_eq!(result.jpg_count, 2);
    assert_eq!(result.raw_count, 0);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_scan_directory_ignores_non_photo_files() {
    let dir = setup_test_dir("scan_ignore");
    create_test_jpg(&dir, "photo.jpg");
    create_test_file(&dir, "readme.txt", b"hello");
    create_test_file(&dir, "data.csv", b"a,b,c");

    let result = app_lib::core::source_scanner::scan_directory(&dir, "local_folder", true).unwrap();
    assert_eq!(result.total_files, 1, "只应找到 1 个照片文件");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_scan_directory_recursive() {
    let dir = setup_test_dir("scan_recursive");
    create_test_jpg(&dir, "root.jpg");
    let sub = dir.join("subdir");
    std::fs::create_dir_all(&sub).unwrap();
    create_test_jpg(&sub, "nested.jpg");

    let result = app_lib::core::source_scanner::scan_directory(&dir, "local_folder", true).unwrap();
    assert_eq!(result.total_files, 2, "递归扫描应找到 2 个文件");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_scan_directory_non_recursive() {
    let dir = setup_test_dir("scan_non_recursive");
    create_test_jpg(&dir, "root.jpg");
    let sub = dir.join("subdir");
    std::fs::create_dir_all(&sub).unwrap();
    create_test_jpg(&sub, "nested.jpg");

    let result = app_lib::core::source_scanner::scan_directory(&dir, "local_folder", false).unwrap();
    assert_eq!(result.total_files, 1, "非递归扫描应只找到根目录文件");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_scan_directory_nonexistent() {
    let result = app_lib::core::source_scanner::scan_directory(
        Path::new("/nonexistent/path"), "local_folder", true
    );
    assert!(result.is_err());
}

#[test]
fn test_scan_directory_empty() {
    let dir = setup_test_dir("scan_empty");
    let result = app_lib::core::source_scanner::scan_directory(&dir, "local_folder", true).unwrap();
    assert_eq!(result.total_files, 0);

    let _ = std::fs::remove_dir_all(&dir);
}

// ═══════════════════════════════════════════
// backup 测试
// ═══════════════════════════════════════════

#[test]
fn test_get_project_backup_dir() {
    let root = PathBuf::from("/backup");
    let dir = app_lib::core::backup::get_project_backup_dir(&root, "my_project");
    assert_eq!(dir, PathBuf::from("/backup/my_project/original"));
}

#[test]
fn test_backup_file_basic() {
    let src_dir = setup_test_dir("backup_src");
    let dst_dir = setup_test_dir("backup_dst");
    let src = create_test_file(&src_dir, "photo.jpg", b"fake image data");

    let result = app_lib::core::backup::backup_file(&src, &dst_dir).unwrap();
    assert!(result.exists(), "备份文件应存在");
    assert_eq!(std::fs::read(&result).unwrap(), b"fake image data");

    let _ = std::fs::remove_dir_all(&src_dir);
    let _ = std::fs::remove_dir_all(&dst_dir);
}

#[test]
fn test_backup_file_skips_existing() {
    let src_dir = setup_test_dir("backup_skip_src");
    let dst_dir = setup_test_dir("backup_skip_dst");
    let src = create_test_file(&src_dir, "photo.jpg", b"original data");

    // 第一次备份
    app_lib::core::backup::backup_file(&src, &dst_dir).unwrap();
    // 修改源文件
    std::fs::write(&src, b"modified data").unwrap();
    // 第二次备份（应该跳过，保留原始）
    app_lib::core::backup::backup_file(&src, &dst_dir).unwrap();

    let backup_path = dst_dir.join("photo.jpg");
    assert_eq!(std::fs::read(&backup_path).unwrap(), b"original data", "已存在时应跳过");

    let _ = std::fs::remove_dir_all(&src_dir);
    let _ = std::fs::remove_dir_all(&dst_dir);
}

#[test]
fn test_backup_file_nonexistent() {
    let dst_dir = setup_test_dir("backup_nonexist");
    let result = app_lib::core::backup::backup_file(
        Path::new("/nonexistent/photo.jpg"), &dst_dir
    );
    assert!(result.is_err());

    let _ = std::fs::remove_dir_all(&dst_dir);
}

// ═══════════════════════════════════════════
// 完整导入流程测试
// ═══════════════════════════════════════════

#[test]
fn test_full_import_lifecycle() {
    use rusqlite::{Connection, params};

    // 1. 创建测试文件
    let src_dir = setup_test_dir("import_lifecycle");
    create_test_jpg(&src_dir, "DSC0001.JPG");
    create_test_jpg(&src_dir, "DSC0002.JPG");

    // 2. 设置数据库
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    app_lib::db::schema::run_migrations(&conn).unwrap();

    // 3. 创建项目
    conn.execute("INSERT INTO projects (name, folder_path) VALUES ('测试', ?1)",
        params![src_dir.to_string_lossy()]).unwrap();
    let project_id = conn.last_insert_rowid();

    // 4. 扫描目录
    let scan = app_lib::core::source_scanner::scan_directory(&src_dir, "local_folder", true).unwrap();
    assert_eq!(scan.total_files, 2);

    // 5. 处理每张照片并插入数据库
    let config = app_lib::core::photo_importer::ImportConfig {
        thumb_size: 300,
        project_id: Some(project_id),
        source_type: "local_folder".to_string(),
    };

    for file in &scan.groups.iter().flat_map(|g| g.files.iter()).collect::<Vec<_>>() {
        let path = PathBuf::from(&file.path);
        let processed = app_lib::core::photo_importer::process_file(&path, &config).unwrap();

        // 去重检查
        assert!(!app_lib::db::photo_repo::exists_by_hash(&conn, &processed.hash).unwrap());

        // 插入
        let id = app_lib::db::photo_repo::insert_photo(&conn, &processed.photo).unwrap();
        assert!(id > 0);
    }

    // 6. 验证统计
    let stats = app_lib::db::photo_repo::get_stats_filtered(&conn, Some(project_id)).unwrap();
    assert_eq!(stats.total, 2);
    assert_eq!(stats.jpg_count, 2);

    // 7. 验证图库查询
    let gallery = app_lib::db::photo_repo::get_gallery(&conn, &app_lib::db::photo_repo::GalleryQuery {
        project_id: Some(project_id),
        file_type: None,
        min_rating: None,
        page: 1,
        size: 10,
    }).unwrap();
    assert_eq!(gallery.photos.len(), 2);

    // 8. 重复导入检测（去重）
    for file in &scan.groups.iter().flat_map(|g| g.files.iter()).collect::<Vec<_>>() {
        let path = PathBuf::from(&file.path);
        let processed = app_lib::core::photo_importer::process_file(&path, &config).unwrap();
        // 已插入的文件应该被 exists_by_hash 检测到
        assert!(app_lib::db::photo_repo::exists_by_hash(&conn, &processed.hash).unwrap(),
            "已导入的文件应被检测到: {}", file.path);
    }

    // 9. 软删除一张
    let photo_id = gallery.photos[0].id;
    app_lib::db::photo_repo::soft_delete_photo(&conn, photo_id).unwrap();
    let stats = app_lib::db::photo_repo::get_stats_filtered(&conn, Some(project_id)).unwrap();
    assert_eq!(stats.total, 1);

    let _ = std::fs::remove_dir_all(&src_dir);
}

// ═══════════════════════════════════════════
// camera_detector 测试（补充）
// ═══════════════════════════════════════════

#[test]
fn test_raw_extensions_contains_common_formats() {
    let exts = app_lib::core::camera_detector::raw_extensions();
    assert!(exts.contains(&"arw"), "应包含 Sony ARW");
    assert!(exts.contains(&"cr2"), "应包含 Canon CR2");
    assert!(exts.contains(&"cr3"), "应包含 Canon CR3");
    assert!(exts.contains(&"nef"), "应包含 Nikon NEF");
    assert!(exts.contains(&"raf"), "应包含 Fuji RAF");
    assert!(exts.contains(&"dng"), "应包含 Adobe DNG");
}

#[test]
fn test_jpg_extensions() {
    let exts = app_lib::core::camera_detector::jpg_extensions();
    assert!(exts.contains(&"jpg"));
    assert!(exts.contains(&"jpeg"));
}

// ═══════════════════════════════════════════
// get_image_data 测试
// ═══════════════════════════════════════════

#[test]
fn test_get_image_data_jpg() {
    let dir = setup_test_dir("image_data");
    create_test_jpg(&dir, "test.jpg");
    let path = dir.join("test.jpg");

    let result = app_lib::commands::gallery::get_image_data(
        path.to_string_lossy().to_string()
    ).unwrap();

    assert!(result.starts_with("data:image/jpeg;base64,"), "应返回 data URL 格式");
    let base64_part = result.strip_prefix("data:image/jpeg;base64,").unwrap();
    assert!(!base64_part.is_empty(), "base64 数据不应为空");

    // 解码验证
    let decoded = base64::Engine::decode(
        &base64::engine::general_purpose::STANDARD, base64_part
    ).unwrap();
    assert!(!decoded.is_empty(), "解码后数据不应为空");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_get_image_data_nonexistent() {
    let result = app_lib::commands::gallery::get_image_data("/nonexistent/file.jpg".to_string());
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("文件不存在"));
}

#[test]
fn test_get_image_data_lowercase_jpg() {
    let dir = setup_test_dir("image_data_lower");
    create_test_jpg(&dir, "photo.JPG"); // 大写扩展名
    let path = dir.join("photo.JPG");

    let result = app_lib::commands::gallery::get_image_data(
        path.to_string_lossy().to_string()
    ).unwrap();
    assert!(result.starts_with("data:image/jpeg;base64,"));
    assert!(!result.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_get_image_data_raw_format_detection() {
    // 验证 RAW 扩展名的文件会走 RAW 解码路径（不会 crash）
    let dir = setup_test_dir("image_data_raw");
    // 创建假的 RAW 文件（rawler 可能无法解析，但应返回错误而非 panic）
    std::fs::write(dir.join("test.ARW"), b"fake raw data").unwrap();
    let path = dir.join("test.ARW");

    let result = app_lib::commands::gallery::get_image_data(
        path.to_string_lossy().to_string()
    );
    // RAW 解码可能成功（提取内嵌图）或失败（无内嵌图），但不应 panic
    match result {
        Ok(data) => assert!(data.starts_with("data:image/jpeg;base64,")),
        Err(e) => assert!(e.contains("RAW") || e.contains("解码器") || e.contains("预览")),
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_get_image_data_decoded_is_valid_jpeg() {
    let dir = setup_test_dir("image_data_valid");
    create_test_jpg(&dir, "photo.jpg");
    let path = dir.join("photo.jpg");
    let result = app_lib::commands::gallery::get_image_data(path.to_string_lossy().to_string()).unwrap();
    assert!(result.starts_with("data:image/jpeg;base64,"));
    let b64 = result.strip_prefix("data:image/jpeg;base64,").unwrap();
    let decoded = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64).unwrap();
    assert!(decoded[0] == 0xFF && decoded[1] == 0xD8);
    assert!(decoded.len() > 100);
    let _ = std::fs::remove_dir_all(&dir);
}

// ═══════════════════════════════════════════
// 命令级集成测试
// ═══════════════════════════════════════════

#[test]
fn test_get_photo_detail_existing() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    app_lib::db::schema::run_migrations(&conn).unwrap();
    conn.execute("INSERT INTO projects (name, folder_path) VALUES ('P','/test')", []).unwrap();
    let pid = conn.last_insert_rowid();
    let photo = app_lib::db::photo_repo::Photo {
        id: 0, filename: "test.jpg".into(), filepath: "/test/test.jpg".into(),
        file_type: "jpg".into(), file_size: 1000, hash: "hhh".into(),
        camera_brand: None, camera_model: None, lens_model: None,
        shot_at: None, width: None, height: None, iso: None, aperture: None,
        shutter_speed: None, focal_length: None, paired_id: None,
        project_id: Some(pid), source_type: "local_folder".into(),
        source_path: None, import_batch: None, thumbnail_path: None,
        is_deleted: false, is_favorite: false, rating: 0,
        created_at: String::new(), updated_at: String::new(),
    };
    let id = app_lib::db::photo_repo::insert_photo(&conn, &photo).unwrap();
    let detail = app_lib::db::photo_repo::get_photo_by_id(&conn, id).unwrap().unwrap();
    assert_eq!(detail.filename, "test.jpg");
}

#[test]
fn test_stats_after_insert_and_delete() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    app_lib::db::schema::run_migrations(&conn).unwrap();
    conn.execute("INSERT INTO projects (name, folder_path) VALUES ('P','/test')", []).unwrap();
    let pid = conn.last_insert_rowid();
    for i in 0..5 {
        conn.execute("INSERT INTO photos (filename,filepath,file_type,file_size,hash,project_id,source_type,source_path,is_deleted,is_favorite,rating) VALUES (?1,?2,'jpg',1000,?3,?4,'local_folder',?2,0,0,0)",
            rusqlite::params![format!("{}.jpg",i), format!("/test/{}.jpg",i), format!("h{}",i), pid]).unwrap();
    }
    let s1 = app_lib::db::photo_repo::get_stats_filtered(&conn, Some(pid)).unwrap();
    assert_eq!(s1.total, 5);
    let ids: Vec<i64> = conn.prepare("SELECT id FROM photos WHERE project_id=?1 LIMIT 2").unwrap()
        .query_map(rusqlite::params![pid], |r| r.get(0)).unwrap().filter_map(|r| r.ok()).collect();
    for id in &ids { app_lib::db::photo_repo::soft_delete_photo(&conn, *id).unwrap(); }
    let s2 = app_lib::db::photo_repo::get_stats_filtered(&conn, Some(pid)).unwrap();
    assert_eq!(s2.total, 3);
}
