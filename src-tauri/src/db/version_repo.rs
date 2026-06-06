// 图片版本链数据库操作
//
// 管理 photo_versions 表的增删改查
// 支持版本链的建立、查询、删除

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

/// 版本记录（对应 photo_versions 表）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhotoVersion {
    pub id: i64,
    pub original_photo_id: i64,
    pub version_number: i64,
    pub file_path: String,
    pub file_name: String,
    pub source_app: Option<String>,
    pub file_size: Option<i64>,
    pub hash: Option<String>,
    pub created_at: String,
}

/// 插入版本记录
pub fn insert_version(
    conn: &Connection,
    original_photo_id: i64,
    version_number: i64,
    file_path: &str,
    file_name: &str,
    source_app: Option<&str>,
    file_size: Option<i64>,
    hash: Option<&str>,
) -> Result<i64, rusqlite::Error> {
    conn.execute(
        "INSERT INTO photo_versions (original_photo_id, version_number, file_path, file_name, source_app, file_size, hash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![original_photo_id, version_number, file_path, file_name, source_app, file_size, hash],
    )?;
    Ok(conn.last_insert_rowid())
}

/// 获取某张原图的所有版本（按版本号排序）
pub fn get_versions_by_original(
    conn: &Connection,
    original_photo_id: i64,
) -> Result<Vec<PhotoVersion>, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT id, original_photo_id, version_number, file_path, file_name, source_app, file_size, hash, created_at
         FROM photo_versions WHERE original_photo_id = ?1 ORDER BY version_number ASC"
    )?;

    let versions = stmt.query_map(params![original_photo_id], |row| {
        Ok(PhotoVersion {
            id: row.get(0)?,
            original_photo_id: row.get(1)?,
            version_number: row.get(2)?,
            file_path: row.get(3)?,
            file_name: row.get(4)?,
            source_app: row.get(5)?,
            file_size: row.get(6)?,
            hash: row.get(7)?,
            created_at: row.get(8)?,
        })
    })?
    .filter_map(|r| r.ok())
    .collect();

    Ok(versions)
}

/// 获取某张原图的最新版本
pub fn get_latest_version(
    conn: &Connection,
    original_photo_id: i64,
) -> Result<Option<PhotoVersion>, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT id, original_photo_id, version_number, file_path, file_name, source_app, file_size, hash, created_at
         FROM photo_versions WHERE original_photo_id = ?1 ORDER BY version_number DESC LIMIT 1"
    )?;

    let mut rows = stmt.query_map(params![original_photo_id], |row| {
        Ok(PhotoVersion {
            id: row.get(0)?,
            original_photo_id: row.get(1)?,
            version_number: row.get(2)?,
            file_path: row.get(3)?,
            file_name: row.get(4)?,
            source_app: row.get(5)?,
            file_size: row.get(6)?,
            hash: row.get(7)?,
            created_at: row.get(8)?,
        })
    })?;

    match rows.next() {
        Some(Ok(v)) => Ok(Some(v)),
        Some(Err(e)) => Err(e),
        None => Ok(None),
    }
}

/// 根据文件路径查找版本记录
pub fn get_version_by_path(
    conn: &Connection,
    file_path: &str,
) -> Result<Option<PhotoVersion>, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT id, original_photo_id, version_number, file_path, file_name, source_app, file_size, hash, created_at
         FROM photo_versions WHERE file_path = ?1"
    )?;

    let mut rows = stmt.query_map(params![file_path], |row| {
        Ok(PhotoVersion {
            id: row.get(0)?,
            original_photo_id: row.get(1)?,
            version_number: row.get(2)?,
            file_path: row.get(3)?,
            file_name: row.get(4)?,
            source_app: row.get(5)?,
            file_size: row.get(6)?,
            hash: row.get(7)?,
            created_at: row.get(8)?,
        })
    })?;

    match rows.next() {
        Some(Ok(v)) => Ok(Some(v)),
        Some(Err(e)) => Err(e),
        None => Ok(None),
    }
}

/// 根据原图 ID 和版本号查找版本记录
pub fn get_version_by_number(
    conn: &Connection,
    original_photo_id: i64,
    version_number: i64,
) -> Result<Option<PhotoVersion>, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT id, original_photo_id, version_number, file_path, file_name, source_app, file_size, hash, created_at
         FROM photo_versions WHERE original_photo_id = ?1 AND version_number = ?2"
    )?;

    let mut rows = stmt.query_map(params![original_photo_id, version_number], |row| {
        Ok(PhotoVersion {
            id: row.get(0)?,
            original_photo_id: row.get(1)?,
            version_number: row.get(2)?,
            file_path: row.get(3)?,
            file_name: row.get(4)?,
            source_app: row.get(5)?,
            file_size: row.get(6)?,
            hash: row.get(7)?,
            created_at: row.get(8)?,
        })
    })?;

    match rows.next() {
        Some(Ok(v)) => Ok(Some(v)),
        Some(Err(e)) => Err(e),
        None => Ok(None),
    }
}

/// 更新版本记录的 hash 和 file_size（文件内容变化时）
///
/// 原子化 upsert：同 (original_photo_id, version_number) 存在则更新，不存在则插入
/// 使用事务包裹，失败时不会丢失原有记录
pub fn upsert_version_by_number(
    conn: &Connection,
    original_photo_id: i64,
    version_number: i64,
    file_path: &str,
    file_name: &str,
    source_app: Option<&str>,
    file_size: Option<i64>,
    hash: Option<&str>,
) -> Result<i64, rusqlite::Error> {
    let tx = conn.unchecked_transaction()?;

    let existing_id: Option<i64> = tx.query_row(
        "SELECT id FROM photo_versions WHERE original_photo_id = ?1 AND version_number = ?2",
        params![original_photo_id, version_number],
        |row| row.get(0),
    ).ok();

    let id = if let Some(vid) = existing_id {
        tx.execute(
            "UPDATE photo_versions SET file_path = ?1, file_name = ?2, source_app = ?3, file_size = ?4, hash = ?5
             WHERE id = ?6",
            params![file_path, file_name, source_app, file_size, hash, vid],
        )?;
        vid
    } else {
        tx.execute(
            "INSERT INTO photo_versions (original_photo_id, version_number, file_path, file_name, source_app, file_size, hash)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![original_photo_id, version_number, file_path, file_name, source_app, file_size, hash],
        )?;
        tx.last_insert_rowid()
    };

    tx.commit()?;
    Ok(id)
}

/// 更新版本记录的 hash 和 file_size（文件内容变化时）
pub fn update_version_hash(
    conn: &Connection,
    version_id: i64,
    hash: &str,
    file_size: i64,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE photo_versions SET hash = ?1, file_size = ?2 WHERE id = ?3",
        params![hash, file_size, version_id],
    )?;
    Ok(())
}

/// 更新版本记录的 source_app
pub fn update_version_source_app(
    conn: &Connection,
    version_id: i64,
    source_app: &str,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE photo_versions SET source_app = ?1 WHERE id = ?2",
        params![source_app, version_id],
    )?;
    Ok(())
}

/// 删除版本记录
pub fn delete_version(conn: &Connection, version_id: i64) -> Result<(), rusqlite::Error> {
    conn.execute("DELETE FROM photo_versions WHERE id = ?1", params![version_id])?;
    Ok(())
}

/// 删除某张原图的所有版本记录
pub fn delete_versions_by_original(
    conn: &Connection,
    original_photo_id: i64,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "DELETE FROM photo_versions WHERE original_photo_id = ?1",
        params![original_photo_id],
    )?;
    Ok(())
}

/// 根据文件名前缀在指定项目中查找原图
/// 匹配逻辑：输入 stem 转小写后与 photos.normalized_stem 匹配
pub fn find_original_by_stem(
    conn: &Connection,
    project_id: i64,
    stem: &str,
) -> Result<Option<super::photo_repo::Photo>, rusqlite::Error> {
    let normalized = stem.to_lowercase();
    let mut stmt = conn.prepare(
        "SELECT id, filename, filepath, file_type, file_size, hash,
                camera_brand, camera_model, lens_model,
                shot_at, width, height, iso, aperture, shutter_speed, focal_length,
                paired_id, project_id, source_type, source_path, import_batch, thumbnail_path,
                is_deleted, is_favorite, rating, created_at, updated_at
         FROM photos
         WHERE project_id = ?1 AND is_deleted = 0
           AND normalized_stem = ?2
         ORDER BY CASE file_type WHEN 'jpg' THEN 0 WHEN 'raw' THEN 1 ELSE 2 END
         LIMIT 1"
    )?;

    let mut rows = stmt.query_map(params![project_id, normalized], super::photo_repo::photo_from_row)?;

    match rows.next() {
        Some(Ok(photo)) => Ok(Some(photo)),
        Some(Err(e)) => Err(e),
        None => Ok(None),
    }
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

    fn create_project(conn: &Connection, name: &str) -> i64 {
        conn.execute("INSERT INTO projects (name) VALUES (?1)", params![name]).unwrap();
        conn.last_insert_rowid()
    }

    fn insert_test_photo(conn: &Connection, project_id: i64, filename: &str, hash: &str) -> i64 {
        let photo = super::super::photo_repo::Photo {
            id: 0,
            filename: filename.to_string(),
            filepath: format!("/test/{}", filename),
            file_type: if filename.ends_with(".arw") || filename.ends_with(".ARW") { "raw".to_string() } else { "jpg".to_string() },
            file_size: 1000000,
            hash: hash.to_string(),
            camera_brand: None, camera_model: None, lens_model: None,
            shot_at: None, width: None, height: None, iso: None, aperture: None,
            shutter_speed: None, focal_length: None, paired_id: None,
            project_id: Some(project_id),
            source_type: "local_folder".to_string(),
            source_path: None, import_batch: None, thumbnail_path: None,
            is_deleted: false, is_favorite: false, rating: 0,
            created_at: String::new(), updated_at: String::new(),
        };
        super::super::photo_repo::insert_photo(conn, &photo).unwrap()
    }

    #[test]
    fn test_insert_and_get_versions() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let photo_id = insert_test_photo(&conn, pid, "DSC0001.jpg", "h1");

        let _v1_id = insert_version(&conn, photo_id, 1, "/export/DSC0001-1.jpg", "DSC0001-1.jpg", Some("PS"), Some(50000), Some("h2")).unwrap();
        let _v2_id = insert_version(&conn, photo_id, 2, "/export/DSC0001-2.jpg", "DSC0001-2.jpg", Some("LR"), Some(60000), Some("h3")).unwrap();

        let versions = get_versions_by_original(&conn, photo_id).unwrap();
        assert_eq!(versions.len(), 2);
        assert_eq!(versions[0].version_number, 1);
        assert_eq!(versions[0].source_app.as_deref(), Some("PS"));
        assert_eq!(versions[1].version_number, 2);
        assert_eq!(versions[1].source_app.as_deref(), Some("LR"));
    }

    #[test]
    fn test_get_latest_version() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let photo_id = insert_test_photo(&conn, pid, "DSC0001.jpg", "h1");

        insert_version(&conn, photo_id, 1, "/export/DSC0001-1.jpg", "DSC0001-1.jpg", None, None, None).unwrap();
        insert_version(&conn, photo_id, 2, "/export/DSC0001-2.jpg", "DSC0001-2.jpg", None, None, None).unwrap();
        insert_version(&conn, photo_id, 3, "/export/DSC0001-3.jpg", "DSC0001-3.jpg", None, None, None).unwrap();

        let latest = get_latest_version(&conn, photo_id).unwrap().unwrap();
        assert_eq!(latest.version_number, 3);
    }

    #[test]
    fn test_delete_version() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let photo_id = insert_test_photo(&conn, pid, "DSC0001.jpg", "h1");

        let v1_id = insert_version(&conn, photo_id, 1, "/export/DSC0001-1.jpg", "DSC0001-1.jpg", None, None, None).unwrap();
        delete_version(&conn, v1_id).unwrap();

        let versions = get_versions_by_original(&conn, photo_id).unwrap();
        assert!(versions.is_empty());
    }

    #[test]
    fn test_delete_versions_by_original() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let photo_id = insert_test_photo(&conn, pid, "DSC0001.jpg", "h1");

        insert_version(&conn, photo_id, 1, "/export/DSC0001-1.jpg", "DSC0001-1.jpg", None, None, None).unwrap();
        insert_version(&conn, photo_id, 2, "/export/DSC0001-2.jpg", "DSC0001-2.jpg", None, None, None).unwrap();

        delete_versions_by_original(&conn, photo_id).unwrap();
        let versions = get_versions_by_original(&conn, photo_id).unwrap();
        assert!(versions.is_empty());
    }

    #[test]
    fn test_find_original_by_stem() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        insert_test_photo(&conn, pid, "DSC0001.jpg", "h1");
        insert_test_photo(&conn, pid, "DSC0002.jpg", "h2");

        let found = find_original_by_stem(&conn, pid, "DSC0001").unwrap();
        assert!(found.is_some());
        assert_eq!(found.unwrap().filename, "DSC0001.jpg");

        let not_found = find_original_by_stem(&conn, pid, "DSC9999").unwrap();
        assert!(not_found.is_none());
    }

    #[test]
    fn test_version_path_unique() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let photo_id = insert_test_photo(&conn, pid, "DSC0001.jpg", "h1");

        insert_version(&conn, photo_id, 1, "/export/DSC0001-1.jpg", "DSC0001-1.jpg", None, None, None).unwrap();
        let result = insert_version(&conn, photo_id, 2, "/export/DSC0001-1.jpg", "DSC0001-1.jpg", None, None, None);
        assert!(result.is_err(), "同路径应唯一约束失败");
    }
}
