// 照片数据库操作模块
// 提供照片的增删改查功能
//
// 设计原则：
// - 所有数据库操作通过此模块进行，不直接写 SQL
// - 返回值使用自定义 Photo 结构体，与数据库表解耦
// - 配对操作在此模块内完成，保证数据一致性

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

/// 照片数据结构（对应数据库 photos 表）
/// 前端通过 Tauri 命令获取此结构的 JSON 序列化
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Photo {
    pub id: i64,
    pub filename: String,
    pub filepath: String,
    pub file_type: String,         // "raw" | "jpg" | "edited"
    pub file_size: i64,
    pub hash: String,
    pub camera_brand: Option<String>,
    pub camera_model: Option<String>,
    pub lens_model: Option<String>,
    pub shot_at: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub iso: Option<i64>,
    pub aperture: Option<f64>,
    pub shutter_speed: Option<String>,
    pub focal_length: Option<f64>,
    pub paired_id: Option<i64>,
    pub project_id: Option<i64>,
    pub source_type: String,
    pub source_path: Option<String>,
    pub import_batch: Option<String>,
    pub thumbnail_path: Option<String>,
    pub is_deleted: bool,
    pub is_favorite: bool,
    pub rating: i32,
    pub created_at: String,
    pub updated_at: String,
}

/// 图库分页查询参数
#[derive(Debug, Deserialize)]
pub struct GalleryQuery {
    pub project_id: Option<i64>,
    pub file_type: Option<String>,
    pub min_rating: Option<i32>,
    pub page: u32,
    pub size: u32,
}

/// 图库分页查询结果
#[derive(Debug, Serialize)]
pub struct GalleryResult {
    pub photos: Vec<Photo>,
    pub total: u64,
    pub page: u32,
    pub size: u32,
}

fn compute_normalized_stem(filename: &str) -> String {
    let lower = filename.to_lowercase();
    match lower.rfind('.') {
        Some(pos) if pos > 0 => lower[..pos].to_string(),
        _ => lower,
    }
}

/// 插入照片记录
pub fn insert_photo(conn: &Connection, photo: &Photo) -> Result<i64, rusqlite::Error> {
    let normalized_stem = compute_normalized_stem(&photo.filename);
    let modified_at = std::fs::metadata(&photo.filepath)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64);
    conn.execute(
        "INSERT INTO photos (
            filename, filepath, file_type, file_size, hash,
            camera_brand, camera_model, lens_model,
            shot_at, width, height, iso, aperture, shutter_speed, focal_length,
            paired_id, project_id, source_type, source_path, import_batch, thumbnail_path,
            is_deleted, is_favorite, rating, normalized_stem, modified_at
        ) VALUES (
            ?1, ?2, ?3, ?4, ?5,
            ?6, ?7, ?8,
            ?9, ?10, ?11, ?12, ?13, ?14, ?15,
            ?16, ?17, ?18, ?19, ?20, ?21,
            ?22, ?23, ?24, ?25, ?26
        )",
        params![
            photo.filename, photo.filepath, photo.file_type, photo.file_size, photo.hash,
            photo.camera_brand, photo.camera_model, photo.lens_model,
            photo.shot_at, photo.width, photo.height, photo.iso, photo.aperture,
            photo.shutter_speed, photo.focal_length,
            photo.paired_id, photo.project_id, photo.source_type, photo.source_path,
            photo.import_batch, photo.thumbnail_path,
            photo.is_deleted, photo.is_favorite, photo.rating, normalized_stem, modified_at,
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// 批量插入照片（事务内执行，性能更好）
pub fn insert_photos_batch(conn: &Connection, photos: &[Photo]) -> Result<Vec<i64>, rusqlite::Error> {
    let tx = conn.unchecked_transaction()?;
    let mut ids = Vec::with_capacity(photos.len());

    for photo in photos {
        let id = insert_photo(&tx, photo)?;
        ids.push(id);
    }

    tx.commit()?;
    Ok(ids)
}

/// 根据文件哈希检查是否已存在（去重）
pub fn exists_by_hash(conn: &Connection, hash: &str) -> Result<bool, rusqlite::Error> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE hash = ?1 AND is_deleted = 0",
        params![hash],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

/// 快速去重检查：根据 filepath + file_size + modified_at 判断文件是否已入库
/// 避免对重复扫描的文件重新计算 hash
pub fn exists_by_path_size_mtime(
    conn: &Connection,
    filepath: &str,
    file_size: i64,
    modified_at: i64,
) -> Result<bool, rusqlite::Error> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE filepath = ?1 AND file_size = ?2 AND modified_at = ?3 AND is_deleted = 0",
        params![filepath, file_size, modified_at],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

/// 更新照片的配对 ID（RAW-JPG 配对）
/// 按 filepath 更新已有照片的内容字段（用于外部修改文件后的重新扫描）
pub fn update_photo_by_filepath(
    conn: &Connection,
    filepath: &str,
    hash: &str,
    file_size: i64,
    thumbnail_path: &Option<String>,
) -> Result<(), rusqlite::Error> {
    let modified_at = std::fs::metadata(filepath)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64);
    conn.execute(
        "UPDATE photos SET hash = ?1, file_size = ?2, thumbnail_path = ?3, modified_at = ?4, updated_at = CURRENT_TIMESTAMP
         WHERE filepath = ?5 AND is_deleted = 0",
        params![hash, file_size, thumbnail_path, modified_at, filepath],
    )?;
    Ok(())
}

/// 更新照片的配对 ID（RAW-JPG 配对）
pub fn update_paired_id(conn: &Connection, photo_id: i64, paired_id: i64) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE photos SET paired_id = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![paired_id, photo_id],
    )?;
    Ok(())
}

/// 分页查询图库照片
pub fn get_gallery(conn: &Connection, query: &GalleryQuery) -> Result<GalleryResult, rusqlite::Error> {
    let offset = (query.page - 1) * query.size;

    // 构建 WHERE 条件
    let mut conditions = vec!["is_deleted = 0".to_string()];
    let mut param_values: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();

    if let Some(pid) = query.project_id {
        conditions.push(format!("project_id = ?{}", param_values.len() + 1));
        param_values.push(Box::new(pid));
    }
    if let Some(ref ft) = query.file_type {
        conditions.push(format!("file_type = ?{}", param_values.len() + 1));
        param_values.push(Box::new(ft.clone()));
    }
    if let Some(min_r) = query.min_rating {
        if min_r > 0 {
            conditions.push(format!("rating >= ?{}", param_values.len() + 1));
            param_values.push(Box::new(min_r));
        }
    }

    let where_clause = conditions.join(" AND ");

    // 查询总数
    let count_sql = format!("SELECT COUNT(*) FROM photos WHERE {}", where_clause);
    let total: u64 = {
        let mut stmt = conn.prepare(&count_sql)?;
        let params_ref: Vec<&dyn rusqlite::types::ToSql> = param_values.iter().map(|p| p.as_ref()).collect();
        stmt.query_row(params_ref.as_slice(), |row| row.get(0))?
    };

    // 查询分页数据（按拍摄时间倒序）
    let data_sql = format!(
        "SELECT id, filename, filepath, file_type, file_size, hash,
                camera_brand, camera_model, lens_model,
                shot_at, width, height, iso, aperture, shutter_speed, focal_length,
                paired_id, project_id, source_type, source_path, import_batch, thumbnail_path,
                is_deleted, is_favorite, rating, created_at, updated_at
         FROM photos WHERE {}
         ORDER BY shot_at DESC, created_at DESC
         LIMIT ?{} OFFSET ?{}",
        where_clause,
        param_values.len() + 1,
        param_values.len() + 2
    );

    let mut stmt = conn.prepare(&data_sql)?;
    let size_i64 = query.size as i64;
    let offset_i64 = offset as i64;
    let mut all_params: Vec<&dyn rusqlite::types::ToSql> = param_values.iter().map(|p| p.as_ref()).collect();
    all_params.push(&size_i64);
    all_params.push(&offset_i64);

    let photos = stmt.query_map(all_params.as_slice(), photo_from_row)?.filter_map(|r| {
        r.map_err(|e| log::warn!("图库行解析失败: {}", e)).ok()
    }).collect();

    Ok(GalleryResult {
        photos,
        total,
        page: query.page,
        size: query.size,
    })
}

/// 根据 ID 获取单张照片详情
pub fn get_photo_by_id(conn: &Connection, id: i64) -> Result<Option<Photo>, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT id, filename, filepath, file_type, file_size, hash,
                camera_brand, camera_model, lens_model,
                shot_at, width, height, iso, aperture, shutter_speed, focal_length,
                paired_id, project_id, source_type, source_path, import_batch, thumbnail_path,
                is_deleted, is_favorite, rating, created_at, updated_at
         FROM photos WHERE id = ?1"
    )?;

    let mut rows = stmt.query_map(params![id], photo_from_row)?;

    match rows.next() {
        Some(Ok(photo)) => Ok(Some(photo)),
        Some(Err(e)) => Err(e),
        None => Ok(None),
    }
}

/// 软删除照片（标记 is_deleted = true）
pub fn soft_delete_photo(conn: &Connection, id: i64) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE photos SET is_deleted = 1, updated_at = CURRENT_TIMESTAMP WHERE id = ?1",
        params![id],
    )?;
    Ok(())
}

/// 更新照片评分（0-5 星）
pub fn update_rating(conn: &Connection, id: i64, rating: i32) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE photos SET rating = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![rating.clamp(0, 5), id],
    )?;
    Ok(())
}

/// 批量更新照片评分
pub fn update_rating_batch(conn: &Connection, ids: &[i64], rating: i32) -> Result<(), rusqlite::Error> {
    let clamped = rating.clamp(0, 5);
    let tx = conn.unchecked_transaction()?;
    for id in ids {
        tx.execute(
            "UPDATE photos SET rating = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
            params![clamped, id],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// 软删除照片及其配对文件
/// 如果 delete_paired = true，同时删除配对的 RAW/JPG
pub fn soft_delete_with_paired(conn: &Connection, id: i64, delete_paired: bool) -> Result<Vec<i64>, rusqlite::Error> {
    let tx = conn.unchecked_transaction()?;
    let mut deleted_ids = vec![id];

    // 获取配对 ID
    if delete_paired {
        if let Some(photo) = get_photo_by_id(&tx, id)? {
            if let Some(paired_id) = photo.paired_id {
                tx.execute(
                    "UPDATE photos SET is_deleted = 1, updated_at = CURRENT_TIMESTAMP WHERE id = ?1",
                    params![paired_id],
                )?;
                deleted_ids.push(paired_id);
            }
        }
    }

    // 删除当前照片
    tx.execute(
        "UPDATE photos SET is_deleted = 1, updated_at = CURRENT_TIMESTAMP WHERE id = ?1",
        params![id],
    )?;

    tx.commit()?;
    Ok(deleted_ids)
}

/// 获取图库统计信息
pub fn get_stats(conn: &Connection) -> Result<GalleryStats, rusqlite::Error> {
    get_stats_filtered(conn, None)
}

/// 获取图库统计信息（可按项目过滤）
///
/// 使用单条 SQL + 条件聚合，避免 5 次独立 COUNT 查询
pub fn get_stats_filtered(conn: &Connection, project_id: Option<i64>) -> Result<GalleryStats, rusqlite::Error> {
    let sql = "SELECT
        COUNT(*) as total,
        COALESCE(SUM(CASE WHEN file_type = 'raw' THEN 1 ELSE 0 END), 0) as raw_count,
        COALESCE(SUM(CASE WHEN file_type = 'jpg' THEN 1 ELSE 0 END), 0) as jpg_count,
        COALESCE(SUM(CASE WHEN file_type = 'edited' THEN 1 ELSE 0 END), 0) as edited_count,
        COALESCE(SUM(CASE WHEN paired_id IS NOT NULL THEN 1 ELSE 0 END), 0) as paired_count
      FROM photos WHERE is_deleted = 0";

    match project_id {
        Some(id) => conn.query_row(
            &format!("{} AND project_id = ?1", sql),
            params![id],
            |row| Ok(GalleryStats {
                total: row.get(0)?,
                raw_count: row.get(1)?,
                jpg_count: row.get(2)?,
                edited_count: row.get(3)?,
                paired_count: row.get(4)?,
            }),
        ),
        None => conn.query_row(sql, [], |row| Ok(GalleryStats {
            total: row.get(0)?,
            raw_count: row.get(1)?,
            jpg_count: row.get(2)?,
            edited_count: row.get(3)?,
            paired_count: row.get(4)?,
        })),
    }
}

/// 图库统计信息
#[derive(Debug, Serialize)]
pub struct GalleryStats {
    pub total: u64,
    pub raw_count: u64,
    pub jpg_count: u64,
    pub edited_count: u64,
    pub paired_count: u64,
}

/// 从数据库行构造 Photo 结构体（消除重复的 row mapping 代码）
pub fn photo_from_row(row: &rusqlite::Row) -> Result<Photo, rusqlite::Error> {
    Ok(Photo {
        id: row.get(0)?,
        filename: row.get(1)?,
        filepath: row.get(2)?,
        file_type: row.get(3)?,
        file_size: row.get(4)?,
        hash: row.get(5)?,
        camera_brand: row.get(6)?,
        camera_model: row.get(7)?,
        lens_model: row.get(8)?,
        shot_at: row.get(9)?,
        width: row.get(10)?,
        height: row.get(11)?,
        iso: row.get(12)?,
        aperture: row.get(13)?,
        shutter_speed: row.get(14)?,
        focal_length: row.get(15)?,
        paired_id: row.get(16)?,
        project_id: row.get(17)?,
        source_type: row.get(18)?,
        source_path: row.get(19)?,
        import_batch: row.get(20)?,
        thumbnail_path: row.get(21)?,
        is_deleted: row.get(22)?,
        is_favorite: row.get(23)?,
        rating: row.get(24)?,
        created_at: row.get(25)?,
        updated_at: row.get(26)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        crate::db::schema::run_migrations(&conn).unwrap();
        conn
    }

    fn make_photo(project_id: i64, filename: &str, hash: &str, file_type: &str) -> Photo {
        Photo {
            id: 0,
            filename: filename.to_string(),
            filepath: format!("/test/{}", filename),
            file_type: file_type.to_string(),
            file_size: 1000000,
            hash: hash.to_string(),
            camera_brand: None,
            camera_model: None,
            lens_model: None,
            shot_at: None,
            width: None,
            height: None,
            iso: None,
            aperture: None,
            shutter_speed: None,
            focal_length: None,
            paired_id: None,
            project_id: Some(project_id),
            source_type: "local_folder".to_string(),
            source_path: Some(format!("/test/{}", filename)),
            import_batch: None,
            thumbnail_path: None,
            is_deleted: false,
            is_favorite: false,
            rating: 0,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    fn create_project(conn: &Connection, name: &str) -> i64 {
        conn.execute("INSERT INTO projects (name) VALUES (?1)", params![name]).unwrap();
        conn.last_insert_rowid()
    }

    // ── insert_photo ──

    #[test]
    fn test_insert_photo_basic() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id = insert_photo(&conn, &make_photo(pid, "test.jpg", "h1", "jpg")).unwrap();
        assert!(id > 0);
    }

    #[test]
    fn test_insert_photo_returns_unique_ids() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id1 = insert_photo(&conn, &make_photo(pid, "a.jpg", "h1", "jpg")).unwrap();
        let id2 = insert_photo(&conn, &make_photo(pid, "b.jpg", "h2", "jpg")).unwrap();
        assert_ne!(id1, id2);
    }

    #[test]
    fn test_insert_photo_duplicate_filepath_fails() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        insert_photo(&conn, &make_photo(pid, "same.jpg", "h1", "jpg")).unwrap();
        let result = insert_photo(&conn, &make_photo(pid, "same.jpg", "h2", "jpg"));
        assert!(result.is_err(), "同 filepath 应该失败");
    }

    #[test]
    fn test_insert_photo_after_soft_delete_same_filepath_ok() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id = insert_photo(&conn, &make_photo(pid, "photo.jpg", "h1", "jpg")).unwrap();
        soft_delete_photo(&conn, id).unwrap();
        // 软删除后同 filepath 应该可以插入
        let id2 = insert_photo(&conn, &make_photo(pid, "photo.jpg", "h2", "jpg")).unwrap();
        assert!(id2 > 0);
    }

    // ── insert_photos_batch ──

    #[test]
    fn test_batch_insert() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let photos = vec![
            make_photo(pid, "a.jpg", "h1", "jpg"),
            make_photo(pid, "b.jpg", "h2", "jpg"),
            make_photo(pid, "c.arw", "h3", "raw"),
        ];
        let ids = insert_photos_batch(&conn, &photos).unwrap();
        assert_eq!(ids.len(), 3);
    }

    // ── exists_by_hash ──

    #[test]
    fn test_exists_by_hash_found() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        insert_photo(&conn, &make_photo(pid, "test.jpg", "hash_abc", "jpg")).unwrap();
        assert!(exists_by_hash(&conn, "hash_abc").unwrap());
    }

    #[test]
    fn test_exists_by_hash_not_found() {
        let conn = setup();
        assert!(!exists_by_hash(&conn, "nonexistent").unwrap());
    }

    #[test]
    fn test_exists_by_hash_after_soft_delete() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id = insert_photo(&conn, &make_photo(pid, "test.jpg", "hash_del", "jpg")).unwrap();
        assert!(exists_by_hash(&conn, "hash_del").unwrap());
        soft_delete_photo(&conn, id).unwrap();
        assert!(!exists_by_hash(&conn, "hash_del").unwrap());
    }

    // ── get_photo_by_id ──

    #[test]
    fn test_get_photo_by_id_found() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id = insert_photo(&conn, &make_photo(pid, "test.jpg", "h1", "jpg")).unwrap();
        let photo = get_photo_by_id(&conn, id).unwrap().unwrap();
        assert_eq!(photo.filename, "test.jpg");
        assert_eq!(photo.file_type, "jpg");
    }

    #[test]
    fn test_get_photo_by_id_not_found() {
        let conn = setup();
        let result = get_photo_by_id(&conn, 999).unwrap();
        assert!(result.is_none());
    }

    // ── update_paired_id ──

    #[test]
    fn test_update_paired_id() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let raw_id = insert_photo(&conn, &make_photo(pid, "DSC0001.ARW", "h1", "raw")).unwrap();
        let jpg_id = insert_photo(&conn, &make_photo(pid, "DSC0001.JPG", "h2", "jpg")).unwrap();

        update_paired_id(&conn, raw_id, jpg_id).unwrap();
        update_paired_id(&conn, jpg_id, raw_id).unwrap();

        let raw = get_photo_by_id(&conn, raw_id).unwrap().unwrap();
        let jpg = get_photo_by_id(&conn, jpg_id).unwrap().unwrap();
        assert_eq!(raw.paired_id, Some(jpg_id));
        assert_eq!(jpg.paired_id, Some(raw_id));
    }

    // ── soft_delete_photo ──

    #[test]
    fn test_soft_delete_photo() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id = insert_photo(&conn, &make_photo(pid, "test.jpg", "h1", "jpg")).unwrap();
        soft_delete_photo(&conn, id).unwrap();
        let photo = get_photo_by_id(&conn, id).unwrap().unwrap();
        assert!(photo.is_deleted);
    }

    // ── soft_delete_with_paired ──

    #[test]
    fn test_soft_delete_without_paired() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id = insert_photo(&conn, &make_photo(pid, "solo.jpg", "h1", "jpg")).unwrap();
        let deleted = soft_delete_with_paired(&conn, id, false).unwrap();
        assert_eq!(deleted, vec![id]);
        assert!(get_photo_by_id(&conn, id).unwrap().unwrap().is_deleted);
    }

    #[test]
    fn test_soft_delete_with_paired_true() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let raw_id = insert_photo(&conn, &make_photo(pid, "DSC0001.ARW", "h1", "raw")).unwrap();
        let jpg_id = insert_photo(&conn, &make_photo(pid, "DSC0001.JPG", "h2", "jpg")).unwrap();
        update_paired_id(&conn, raw_id, jpg_id).unwrap();

        let deleted = soft_delete_with_paired(&conn, raw_id, true).unwrap();
        assert_eq!(deleted.len(), 2);
        assert!(deleted.contains(&raw_id));
        assert!(deleted.contains(&jpg_id));
        assert!(get_photo_by_id(&conn, raw_id).unwrap().unwrap().is_deleted);
        assert!(get_photo_by_id(&conn, jpg_id).unwrap().unwrap().is_deleted);
    }

    #[test]
    fn test_soft_delete_with_paired_false() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let raw_id = insert_photo(&conn, &make_photo(pid, "DSC0001.ARW", "h1", "raw")).unwrap();
        let jpg_id = insert_photo(&conn, &make_photo(pid, "DSC0001.JPG", "h2", "jpg")).unwrap();
        update_paired_id(&conn, raw_id, jpg_id).unwrap();

        let deleted = soft_delete_with_paired(&conn, raw_id, false).unwrap();
        assert_eq!(deleted, vec![raw_id]);
        assert!(get_photo_by_id(&conn, raw_id).unwrap().unwrap().is_deleted);
        assert!(!get_photo_by_id(&conn, jpg_id).unwrap().unwrap().is_deleted);
    }

    // ── get_gallery ──

    #[test]
    fn test_get_gallery_basic() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        for i in 0..5 {
            insert_photo(&conn, &make_photo(pid, &format!("{}.jpg", i), &format!("h{}", i), "jpg")).unwrap();
        }
        let result = get_gallery(&conn, &GalleryQuery {
            project_id: Some(pid),
            file_type: None,
            min_rating: None,
            page: 1,
            size: 10,
        }).unwrap();
        assert_eq!(result.photos.len(), 5);
        assert_eq!(result.total, 5);
    }

    #[test]
    fn test_get_gallery_pagination() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        for i in 0..15 {
            insert_photo(&conn, &make_photo(pid, &format!("{}.jpg", i), &format!("h{}", i), "jpg")).unwrap();
        }
        let page1 = get_gallery(&conn, &GalleryQuery {
            project_id: Some(pid), file_type: None, min_rating: None, page: 1, size: 10,
        }).unwrap();
        let page2 = get_gallery(&conn, &GalleryQuery {
            project_id: Some(pid), file_type: None, min_rating: None, page: 2, size: 10,
        }).unwrap();
        assert_eq!(page1.photos.len(), 10);
        assert_eq!(page1.total, 15);
        assert_eq!(page2.photos.len(), 5);
    }

    #[test]
    fn test_get_gallery_filter_by_file_type() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        insert_photo(&conn, &make_photo(pid, "a.arw", "h1", "raw")).unwrap();
        insert_photo(&conn, &make_photo(pid, "b.arw", "h2", "raw")).unwrap();
        insert_photo(&conn, &make_photo(pid, "c.jpg", "h3", "jpg")).unwrap();

        let raw_only = get_gallery(&conn, &GalleryQuery {
            project_id: Some(pid), file_type: Some("raw".to_string()), min_rating: None, page: 1, size: 10,
        }).unwrap();
        assert_eq!(raw_only.photos.len(), 2);
        assert_eq!(raw_only.total, 2);
    }

    #[test]
    fn test_get_gallery_excludes_deleted() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id = insert_photo(&conn, &make_photo(pid, "a.jpg", "h1", "jpg")).unwrap();
        insert_photo(&conn, &make_photo(pid, "b.jpg", "h2", "jpg")).unwrap();
        soft_delete_photo(&conn, id).unwrap();

        let result = get_gallery(&conn, &GalleryQuery {
            project_id: Some(pid), file_type: None, min_rating: None, page: 1, size: 10,
        }).unwrap();
        assert_eq!(result.photos.len(), 1);
        assert_eq!(result.total, 1);
    }

    #[test]
    fn test_get_gallery_empty() {
        let conn = setup();
        let result = get_gallery(&conn, &GalleryQuery {
            project_id: None, file_type: None, min_rating: None, page: 1, size: 10,
        }).unwrap();
        assert!(result.photos.is_empty());
        assert_eq!(result.total, 0);
    }

    // ── get_stats / get_stats_filtered ──

    #[test]
    fn test_get_stats_counts() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        insert_photo(&conn, &make_photo(pid, "a.arw", "h1", "raw")).unwrap();
        insert_photo(&conn, &make_photo(pid, "b.arw", "h2", "raw")).unwrap();
        insert_photo(&conn, &make_photo(pid, "c.jpg", "h3", "jpg")).unwrap();
        insert_photo(&conn, &make_photo(pid, "d.jpg", "h4", "jpg")).unwrap();
        insert_photo(&conn, &make_photo(pid, "e.jpg", "h5", "jpg")).unwrap();
        // 配对一张
        let raw_id = insert_photo(&conn, &make_photo(pid, "f.arw", "h6", "raw")).unwrap();
        let jpg_id = insert_photo(&conn, &make_photo(pid, "f.jpg", "h7", "jpg")).unwrap();
        update_paired_id(&conn, raw_id, jpg_id).unwrap();
        update_paired_id(&conn, jpg_id, raw_id).unwrap();

        let stats = get_stats(&conn).unwrap();
        assert_eq!(stats.total, 7);
        assert_eq!(stats.raw_count, 3);
        assert_eq!(stats.jpg_count, 4);
        assert_eq!(stats.edited_count, 0);
        assert_eq!(stats.paired_count, 2, "互相配对后应有 2 张有 paired_id");
    }

    #[test]
    fn test_get_stats_filtered_by_project() {
        let conn = setup();
        let p1 = create_project(&conn, "P1");
        let p2 = create_project(&conn, "P2");
        insert_photo(&conn, &make_photo(p1, "a.jpg", "h1", "jpg")).unwrap();
        insert_photo(&conn, &make_photo(p1, "b.jpg", "h2", "jpg")).unwrap();
        insert_photo(&conn, &make_photo(p2, "c.jpg", "h3", "jpg")).unwrap();

        let stats = get_stats_filtered(&conn, Some(p1)).unwrap();
        assert_eq!(stats.total, 2);
    }

    #[test]
    fn test_get_stats_excludes_deleted() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id = insert_photo(&conn, &make_photo(pid, "a.jpg", "h1", "jpg")).unwrap();
        insert_photo(&conn, &make_photo(pid, "b.jpg", "h2", "jpg")).unwrap();
        soft_delete_photo(&conn, id).unwrap();

        let stats = get_stats(&conn).unwrap();
        assert_eq!(stats.total, 1);
    }

    #[test]
    fn test_get_stats_empty() {
        let conn = setup();
        let stats = get_stats(&conn).unwrap();
        assert_eq!(stats.total, 0);
        assert_eq!(stats.raw_count, 0);
        assert_eq!(stats.jpg_count, 0);
    }

    // ── 边界值和异常场景 ──

    #[test]
    fn test_insert_photo_unicode_filename() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id = insert_photo(&conn, &make_photo(pid, "漫展_Cos角色_001.ARW", "hash_unicode", "raw")).unwrap();
        let photo = get_photo_by_id(&conn, id).unwrap().unwrap();
        assert_eq!(photo.filename, "漫展_Cos角色_001.ARW");
    }

    #[test]
    fn test_insert_photo_filename_with_spaces() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id = insert_photo(&conn, &make_photo(pid, "DSC0001 2024 01 15.JPG", "hash_spaces", "jpg")).unwrap();
        let photo = get_photo_by_id(&conn, id).unwrap().unwrap();
        assert_eq!(photo.filename, "DSC0001 2024 01 15.JPG");
    }

    #[test]
    fn test_insert_photo_with_all_optional_fields_none() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let photo = Photo {
            id: 0, filename: "test.jpg".into(), filepath: "/test/test.jpg".into(),
            file_type: "jpg".into(), file_size: 100, hash: "h1".into(),
            camera_brand: None, camera_model: None, lens_model: None,
            shot_at: None, width: None, height: None, iso: None, aperture: None,
            shutter_speed: None, focal_length: None, paired_id: None,
            project_id: Some(pid), source_type: "local_folder".into(),
            source_path: None, import_batch: None, thumbnail_path: None,
            is_deleted: false, is_favorite: false, rating: 0,
            created_at: String::new(), updated_at: String::new(),
        };
        let id = insert_photo(&conn, &photo).unwrap();
        let loaded = get_photo_by_id(&conn, id).unwrap().unwrap();
        assert!(loaded.camera_brand.is_none());
        assert!(loaded.shot_at.is_none());
        assert!(loaded.source_path.is_none());
    }

    #[test]
    fn test_insert_photo_with_all_optional_fields_some() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let photo = Photo {
            id: 0, filename: "test.arw".into(), filepath: "/test/test.arw".into(),
            file_type: "raw".into(), file_size: 30_000_000, hash: "h_full".into(),
            camera_brand: Some("Sony".into()), camera_model: Some("ILCE-7M4".into()),
            lens_model: Some("FE 24-70mm F2.8 GM".into()),
            shot_at: Some("2024-01-15T14:30:00".into()),
            width: Some(7008), height: Some(4672), iso: Some(400),
            aperture: Some(2.8), shutter_speed: Some("1/200".into()),
            focal_length: Some(35.0), paired_id: None, project_id: Some(pid),
            source_type: "local_folder".into(), source_path: Some("/test/test.arw".into()),
            import_batch: None, thumbnail_path: Some("/thumbs/h_full.jpg".into()),
            is_deleted: false, is_favorite: true, rating: 5,
            created_at: String::new(), updated_at: String::new(),
        };
        let id = insert_photo(&conn, &photo).unwrap();
        let loaded = get_photo_by_id(&conn, id).unwrap().unwrap();
        assert_eq!(loaded.camera_brand.unwrap(), "Sony");
        assert_eq!(loaded.width.unwrap(), 7008);
        assert_eq!(loaded.aperture.unwrap(), 2.8);
        assert!(loaded.is_favorite);
        assert_eq!(loaded.rating, 5);
    }

    #[test]
    fn test_insert_photo_filepath_with_special_chars() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let filepath = r#"D:\Photos\2024\01 15 - 漫展 (Cos)\DSC0001 [edited].JPG"#;
        let photo = Photo {
            id: 0, filename: "DSC0001 [edited].JPG".into(), filepath: filepath.into(),
            file_type: "jpg".into(), file_size: 100, hash: "h_special".into(),
            camera_brand: None, camera_model: None, lens_model: None,
            shot_at: None, width: None, height: None, iso: None, aperture: None,
            shutter_speed: None, focal_length: None, paired_id: None,
            project_id: Some(pid), source_type: "local_folder".into(),
            source_path: None, import_batch: None, thumbnail_path: None,
            is_deleted: false, is_favorite: false, rating: 0,
            created_at: String::new(), updated_at: String::new(),
        };
        let id = insert_photo(&conn, &photo).unwrap();
        let loaded = get_photo_by_id(&conn, id).unwrap().unwrap();
        assert_eq!(loaded.filepath, filepath);
    }

    #[test]
    fn test_get_gallery_page_beyond_total() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        insert_photo(&conn, &make_photo(pid, "a.jpg", "h1", "jpg")).unwrap();

        let result = get_gallery(&conn, &GalleryQuery {
            project_id: Some(pid), file_type: None, min_rating: None, page: 100, size: 10,
        }).unwrap();
        assert!(result.photos.is_empty());
        assert_eq!(result.total, 1);
    }

    #[test]
    fn test_get_gallery_size_one() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        for i in 0..5 {
            insert_photo(&conn, &make_photo(pid, &format!("{}.jpg", i), &format!("h{}", i), "jpg")).unwrap();
        }
        let result = get_gallery(&conn, &GalleryQuery {
            project_id: Some(pid), file_type: None, min_rating: None, page: 1, size: 1,
        }).unwrap();
        assert_eq!(result.photos.len(), 1);
        assert_eq!(result.total, 5);
    }

    #[test]
    fn test_get_gallery_filter_nonexistent_type() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        insert_photo(&conn, &make_photo(pid, "a.jpg", "h1", "jpg")).unwrap();

        let result = get_gallery(&conn, &GalleryQuery {
            project_id: Some(pid), file_type: Some("png".to_string()), min_rating: None, page: 1, size: 10,
        }).unwrap();
        assert!(result.photos.is_empty());
    }

    #[test]
    fn test_get_gallery_different_projects() {
        let conn = setup();
        let p1 = create_project(&conn, "P1");
        let p2 = create_project(&conn, "P2");
        insert_photo(&conn, &make_photo(p1, "a.jpg", "h1", "jpg")).unwrap();
        insert_photo(&conn, &make_photo(p2, "b.jpg", "h2", "jpg")).unwrap();

        let r1 = get_gallery(&conn, &GalleryQuery {
            project_id: Some(p1), file_type: None, min_rating: None, page: 1, size: 10,
        }).unwrap();
        let r2 = get_gallery(&conn, &GalleryQuery {
            project_id: Some(p2), file_type: None, min_rating: None, page: 1, size: 10,
        }).unwrap();
        assert_eq!(r1.photos.len(), 1);
        assert_eq!(r2.photos.len(), 1);
        assert_ne!(r1.photos[0].id, r2.photos[0].id);
    }

    #[test]
    fn test_soft_delete_already_deleted() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id = insert_photo(&conn, &make_photo(pid, "a.jpg", "h1", "jpg")).unwrap();
        soft_delete_photo(&conn, id).unwrap();
        // 再次删除不应报错
        soft_delete_photo(&conn, id).unwrap();
        let photo = get_photo_by_id(&conn, id).unwrap().unwrap();
        assert!(photo.is_deleted);
    }

    #[test]
    fn test_batch_insert_empty() {
        let conn = setup();
        let ids = insert_photos_batch(&conn, &[]).unwrap();
        assert!(ids.is_empty());
    }

    #[test]
    fn test_batch_insert_transaction_rollback() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let photos = vec![
            make_photo(pid, "ok.jpg", "h1", "jpg"),
            make_photo(pid, "ok.jpg", "h2", "jpg"), // 重复 filepath，应该回滚
        ];
        let result = insert_photos_batch(&conn, &photos);
        assert!(result.is_err(), "批量插入中有一个失败应回滚整个事务");
        // 验证第一条也没插入
        assert!(!exists_by_hash(&conn, "h1").unwrap());
    }

    #[test]
    fn test_stats_mixed_file_types() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        insert_photo(&conn, &make_photo(pid, "a.arw", "h1", "raw")).unwrap();
        insert_photo(&conn, &make_photo(pid, "b.jpg", "h2", "jpg")).unwrap();
        insert_photo(&conn, &make_photo(pid, "c.jpg", "h3", "jpg")).unwrap();
        insert_photo(&conn, &make_photo(pid, "d.arw", "h4", "raw")).unwrap();
        insert_photo(&conn, &make_photo(pid, "e.jpg", "h5", "jpg")).unwrap();

        let stats = get_stats_filtered(&conn, Some(pid)).unwrap();
        assert_eq!(stats.total, 5);
        assert_eq!(stats.raw_count, 2);
        assert_eq!(stats.jpg_count, 3);
        assert_eq!(stats.edited_count, 0);
    }

    // ── 评分功能 ──

    #[test]
    fn test_update_rating_basic() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id = insert_photo(&conn, &make_photo(pid, "a.jpg", "h1", "jpg")).unwrap();

        update_rating(&conn, id, 3).unwrap();
        let photo = get_photo_by_id(&conn, id).unwrap().unwrap();
        assert_eq!(photo.rating, 3);
    }

    #[test]
    fn test_update_rating_to_zero() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id = insert_photo(&conn, &make_photo(pid, "a.jpg", "h1", "jpg")).unwrap();

        update_rating(&conn, id, 5).unwrap();
        assert_eq!(get_photo_by_id(&conn, id).unwrap().unwrap().rating, 5);

        update_rating(&conn, id, 0).unwrap();
        assert_eq!(get_photo_by_id(&conn, id).unwrap().unwrap().rating, 0);
    }

    #[test]
    fn test_update_rating_clamped() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id = insert_photo(&conn, &make_photo(pid, "a.jpg", "h1", "jpg")).unwrap();

        // 超过 5 应被 clamp 到 5
        update_rating(&conn, id, 10).unwrap();
        assert_eq!(get_photo_by_id(&conn, id).unwrap().unwrap().rating, 5);

        // 负数应被 clamp 到 0
        update_rating(&conn, id, -1).unwrap();
        assert_eq!(get_photo_by_id(&conn, id).unwrap().unwrap().rating, 0);
    }

    #[test]
    fn test_update_rating_batch() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id1 = insert_photo(&conn, &make_photo(pid, "a.jpg", "h1", "jpg")).unwrap();
        let id2 = insert_photo(&conn, &make_photo(pid, "b.jpg", "h2", "jpg")).unwrap();
        let id3 = insert_photo(&conn, &make_photo(pid, "c.jpg", "h3", "jpg")).unwrap();

        update_rating_batch(&conn, &[id1, id2, id3], 4).unwrap();

        assert_eq!(get_photo_by_id(&conn, id1).unwrap().unwrap().rating, 4);
        assert_eq!(get_photo_by_id(&conn, id2).unwrap().unwrap().rating, 4);
        assert_eq!(get_photo_by_id(&conn, id3).unwrap().unwrap().rating, 4);
    }

    #[test]
    fn test_get_gallery_filter_by_rating() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id1 = insert_photo(&conn, &make_photo(pid, "a.jpg", "h1", "jpg")).unwrap();
        let id2 = insert_photo(&conn, &make_photo(pid, "b.jpg", "h2", "jpg")).unwrap();
        let id3 = insert_photo(&conn, &make_photo(pid, "c.jpg", "h3", "jpg")).unwrap();
        let _id4 = insert_photo(&conn, &make_photo(pid, "d.jpg", "h4", "jpg")).unwrap();

        update_rating(&conn, id1, 1).unwrap();
        update_rating(&conn, id2, 3).unwrap();
        update_rating(&conn, id3, 5).unwrap();
        // id4 保持 0

        // 全部
        let r = get_gallery(&conn, &GalleryQuery {
            project_id: Some(pid), file_type: None, min_rating: None, page: 1, size: 10,
        }).unwrap();
        assert_eq!(r.photos.len(), 4);

        // >= 3 星
        let r = get_gallery(&conn, &GalleryQuery {
            project_id: Some(pid), file_type: None, min_rating: Some(3), page: 1, size: 10,
        }).unwrap();
        assert_eq!(r.photos.len(), 2);

        // >= 5 星
        let r = get_gallery(&conn, &GalleryQuery {
            project_id: Some(pid), file_type: None, min_rating: Some(5), page: 1, size: 10,
        }).unwrap();
        assert_eq!(r.photos.len(), 1);

        // >= 1 星（排除 0 分）
        let r = get_gallery(&conn, &GalleryQuery {
            project_id: Some(pid), file_type: None, min_rating: Some(1), page: 1, size: 10,
        }).unwrap();
        assert_eq!(r.photos.len(), 3);
    }

    #[test]
    fn test_rating_persists_across_queries() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id = insert_photo(&conn, &make_photo(pid, "a.jpg", "h1", "jpg")).unwrap();

        update_rating(&conn, id, 4).unwrap();

        // 通过 get_gallery 查询
        let gallery = get_gallery(&conn, &GalleryQuery {
            project_id: Some(pid), file_type: None, min_rating: None, page: 1, size: 10,
        }).unwrap();
        assert_eq!(gallery.photos[0].rating, 4);

        // 通过 get_photo_by_id 查询
        let photo = get_photo_by_id(&conn, id).unwrap().unwrap();
        assert_eq!(photo.rating, 4);
    }

    #[test]
    fn test_rating_with_filter_combined() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let id1 = insert_photo(&conn, &make_photo(pid, "a.arw", "h1", "raw")).unwrap();
        let id2 = insert_photo(&conn, &make_photo(pid, "b.jpg", "h2", "jpg")).unwrap();
        insert_photo(&conn, &make_photo(pid, "c.arw", "h3", "raw")).unwrap();

        update_rating(&conn, id1, 5).unwrap();
        update_rating(&conn, id2, 3).unwrap();

        // RAW + >= 3 星
        let r = get_gallery(&conn, &GalleryQuery {
            project_id: Some(pid), file_type: Some("raw".into()), min_rating: Some(3), page: 1, size: 10,
        }).unwrap();
        assert_eq!(r.photos.len(), 1);
        assert_eq!(r.photos[0].id, id1);

        // JPG + >= 3 星
        let r = get_gallery(&conn, &GalleryQuery {
            project_id: Some(pid), file_type: Some("jpg".into()), min_rating: Some(3), page: 1, size: 10,
        }).unwrap();
        assert_eq!(r.photos.len(), 1);
        assert_eq!(r.photos[0].id, id2);
    }

    #[test]
    fn test_update_rating_batch_empty() {
        let conn = setup();
        // 空数组不应报错
        let result = update_rating_batch(&conn, &[], 3);
        assert!(result.is_ok());
    }

    #[test]
    fn test_get_gallery_rating_filter_no_match() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        insert_photo(&conn, &make_photo(pid, "a.jpg", "h1", "jpg")).unwrap();
        insert_photo(&conn, &make_photo(pid, "b.jpg", "h2", "jpg")).unwrap();

        let r = get_gallery(&conn, &GalleryQuery {
            project_id: Some(pid), file_type: None, min_rating: Some(5), page: 1, size: 10,
        }).unwrap();
        assert_eq!(r.photos.len(), 0);
        assert_eq!(r.total, 0);
    }

    #[test]
    fn test_update_rating_nonexistent_id() {
        let conn = setup();
        // 不存在的 ID 不应 panic
        let result = update_rating(&conn, 99999, 3);
        assert!(result.is_ok()); // SQLite UPDATE 不报错，只是影响 0 行
    }
}
