// 人物数据库操作模块
// 管理人物/角色信息和人脸关联
// Phase 3 人脸识别核心模块

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

/// 人物数据结构
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Person {
    pub id: i64,
    pub name: String,
    pub avatar_photo_id: Option<i64>,
    pub photo_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

/// 人物统计数据（含头像缩略图）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonWithStats {
    pub id: i64,
    pub name: String,
    pub avatar_photo_id: Option<i64>,
    pub avatar_thumbnail: Option<String>, // base64 data URI
    pub photo_count: i64,
    pub face_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

/// 人脸记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceRecord {
    pub id: i64,
    pub photo_id: i64,
    pub person_id: Option<i64>,
    pub bbox_x: i32,
    pub bbox_y: i32,
    pub bbox_w: i32,
    pub bbox_h: i32,
    pub confidence: f32,
    pub has_embedding: bool,
    pub created_at: String,
}

/// 人脸分类状态
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceProcessingStatus {
    pub total_photos: i64,
    pub processed_photos: i64,
    pub total_faces: i64,
    pub total_persons: i64,
    pub assigned_faces: i64,
    pub unassigned_faces: i64,
    pub is_complete: bool,
}

// ============================================================
// 人物 CRUD
// ============================================================

/// 创建新人物
pub fn create_person(conn: &Connection, name: &str) -> Result<i64, rusqlite::Error> {
    conn.execute(
        "INSERT INTO persons (name) VALUES (?1)",
        params![name],
    )?;
    Ok(conn.last_insert_rowid())
}

/// 创建人物并设置 embedding
pub fn create_person_with_embedding(
    conn: &Connection,
    name: &str,
    embedding: &[u8],
) -> Result<i64, rusqlite::Error> {
    conn.execute(
        "INSERT INTO persons (name, face_embedding, photo_count) VALUES (?1, ?2, 0)",
        params![name, embedding],
    )?;
    Ok(conn.last_insert_rowid())
}

/// 获取所有人物（按照片数量降序）
pub fn list_persons(conn: &Connection) -> Result<Vec<Person>, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT id, name, avatar_photo_id, photo_count, created_at, updated_at
         FROM persons ORDER BY photo_count DESC, name ASC"
    )?;

    let persons = stmt.query_map([], |row| {
        Ok(Person {
            id: row.get(0)?,
            name: row.get(1)?,
            avatar_photo_id: row.get(2)?,
            photo_count: row.get(3)?,
            created_at: row.get(4)?,
            updated_at: row.get(5)?,
        })
    })?.filter_map(|r| r.ok()).collect();

    Ok(persons)
}

/// 获取人物列表（含统计信息，不含头像缩略图）
/// 头像缩略图需要在调用层单独获取（避免 borrow checker 问题）
pub fn list_persons_with_stats(
    conn: &Connection,
) -> Result<Vec<PersonWithStats>, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT p.id, p.name, p.avatar_photo_id, p.photo_count, p.created_at, p.updated_at,
                (SELECT COUNT(*) FROM faces f WHERE f.person_id = p.id) as face_count
         FROM persons p ORDER BY p.photo_count DESC, p.name ASC"
    )?;

    let persons = stmt.query_map([], |row| {
        let id: i64 = row.get(0)?;
        let avatar_photo_id: Option<i64> = row.get(2)?;

        Ok(PersonWithStats {
            id,
            name: row.get(1)?,
            avatar_photo_id,
            avatar_thumbnail: None,
            photo_count: row.get(3)?,
            face_count: row.get(6)?,
            created_at: row.get(4)?,
            updated_at: row.get(5)?,
        })
    })?.filter_map(|r| r.ok()).collect();

    Ok(persons)
}

/// 更新人物名称
pub fn update_person_name(conn: &Connection, id: i64, name: &str) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE persons SET name = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![name, id],
    )?;
    Ok(())
}

/// 更新人物头像
pub fn update_person_avatar(
    conn: &Connection,
    person_id: i64,
    photo_id: i64,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE persons SET avatar_photo_id = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![photo_id, person_id],
    )?;
    Ok(())
}

/// 更新人物 embedding
pub fn update_person_embedding(
    conn: &Connection,
    person_id: i64,
    embedding: &[u8],
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE persons SET face_embedding = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![embedding, person_id],
    )?;
    Ok(())
}

/// 获取人物 embedding
pub fn get_person_embedding(conn: &Connection, person_id: i64) -> Result<Option<Vec<u8>>, rusqlite::Error> {
    let result = conn.query_row(
        "SELECT face_embedding FROM persons WHERE id = ?1",
        params![person_id],
        |row| row.get::<_, Option<Vec<u8>>>(0),
    );
    match result {
        Ok(val) => Ok(val),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e),
    }
}

/// 合并两个人物（将 from_id 的所有 face 转移到 to_id）
pub fn merge_persons(conn: &Connection, from_id: i64, to_id: i64) -> Result<(), rusqlite::Error> {
    // 将 from_id 的所有 face 记录转移到 to_id
    conn.execute(
        "UPDATE faces SET person_id = ?1 WHERE person_id = ?2",
        params![to_id, from_id],
    )?;

    // 删除 from_id 人物
    conn.execute(
        "DELETE FROM persons WHERE id = ?1",
        params![from_id],
    )?;

    // 更新 to_id 的照片计数
    recalc_person_photo_count(conn, to_id)?;

    Ok(())
}

/// 拆分人物：将指定的 face 记录设为未分配
pub fn unmerge_faces(conn: &Connection, face_ids: &[i64]) -> Result<(), rusqlite::Error> {
    for &face_id in face_ids {
        conn.execute(
            "UPDATE faces SET person_id = NULL WHERE id = ?1",
            params![face_id],
        )?;
    }
    Ok(())
}

/// 删除人物（不删除照片和 face 记录，只解除关联）
pub fn delete_person(conn: &Connection, person_id: i64) -> Result<(), rusqlite::Error> {
    // 解除所有 face 关联
    conn.execute(
        "UPDATE faces SET person_id = NULL WHERE person_id = ?1",
        params![person_id],
    )?;

    // 删除人物
    conn.execute(
        "DELETE FROM persons WHERE id = ?1",
        params![person_id],
    )?;

    Ok(())
}

/// 重新计算人物的照片数量
pub fn recalc_person_photo_count(conn: &Connection, person_id: i64) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE persons SET photo_count = (
            SELECT COUNT(DISTINCT photo_id) FROM faces WHERE person_id = ?1
        ), updated_at = CURRENT_TIMESTAMP WHERE id = ?1",
        params![person_id],
    )?;
    Ok(())
}

// ============================================================
// 人脸记录 CRUD
// ============================================================

/// 插入单条人脸记录
pub fn insert_face(
    conn: &Connection,
    photo_id: i64,
    person_id: Option<i64>,
    bbox_x: i32,
    bbox_y: i32,
    bbox_w: i32,
    bbox_h: i32,
    confidence: f32,
    embedding: Option<&[u8]>,
) -> Result<i64, rusqlite::Error> {
    conn.execute(
        "INSERT INTO faces (photo_id, person_id, bbox_x, bbox_y, bbox_w, bbox_h, confidence, embedding)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![photo_id, person_id, bbox_x, bbox_y, bbox_w, bbox_h, confidence, embedding],
    )?;
    Ok(conn.last_insert_rowid())
}

/// 批量插入人脸记录
pub fn insert_faces_batch(conn: &Connection, faces: &[(i64, Option<i64>, i32, i32, i32, i32, f32, Option<Vec<u8>>)]) -> Result<(), rusqlite::Error> {
    let tx = conn.unchecked_transaction()?;
    {
        let mut stmt = tx.prepare(
            "INSERT INTO faces (photo_id, person_id, bbox_x, bbox_y, bbox_w, bbox_h, confidence, embedding)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"
        )?;

        for (photo_id, person_id, bx, by, bw, bh, conf, emb) in faces {
            stmt.execute(params![photo_id, person_id, bx, by, bw, bh, conf, emb.as_deref()])?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// 获取照片的所有人脸记录
pub fn get_faces_by_photo(conn: &Connection, photo_id: i64) -> Result<Vec<FaceRecord>, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT id, photo_id, person_id, bbox_x, bbox_y, bbox_w, bbox_h, confidence, embedding, created_at
         FROM faces WHERE photo_id = ?1 ORDER BY id"
    )?;

    let faces = stmt.query_map(params![photo_id], |row| {
        let embedding_blob: Option<Vec<u8>> = row.get(8)?;
        Ok(FaceRecord {
            id: row.get(0)?,
            photo_id: row.get(1)?,
            person_id: row.get(2)?,
            bbox_x: row.get(3)?,
            bbox_y: row.get(4)?,
            bbox_w: row.get(5)?,
            bbox_h: row.get(6)?,
            confidence: row.get(7)?,
            has_embedding: embedding_blob.is_some(),
            created_at: row.get(9)?,
        })
    })?.filter_map(|r| r.ok()).collect();

    Ok(faces)
}

/// 获取人物的所有人脸记录
pub fn get_faces_by_person(conn: &Connection, person_id: i64) -> Result<Vec<FaceRecord>, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT id, photo_id, person_id, bbox_x, bbox_y, bbox_w, bbox_h, confidence, embedding, created_at
         FROM faces WHERE person_id = ?1 ORDER BY photo_id, id"
    )?;

    let faces = stmt.query_map(params![person_id], |row| {
        let embedding_blob: Option<Vec<u8>> = row.get(8)?;
        Ok(FaceRecord {
            id: row.get(0)?,
            photo_id: row.get(1)?,
            person_id: row.get(2)?,
            bbox_x: row.get(3)?,
            bbox_y: row.get(4)?,
            bbox_w: row.get(5)?,
            bbox_h: row.get(6)?,
            confidence: row.get(7)?,
            has_embedding: embedding_blob.is_some(),
            created_at: row.get(9)?,
        })
    })?.filter_map(|r| r.ok()).collect();

    Ok(faces)
}

/// 获取未分配的人脸记录
pub fn get_unassigned_faces(conn: &Connection) -> Result<Vec<FaceRecord>, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT id, photo_id, person_id, bbox_x, bbox_y, bbox_w, bbox_h, confidence, embedding, created_at
         FROM faces WHERE person_id IS NULL ORDER BY photo_id, id"
    )?;

    let faces = stmt.query_map([], |row| {
        let embedding_blob: Option<Vec<u8>> = row.get(8)?;
        Ok(FaceRecord {
            id: row.get(0)?,
            photo_id: row.get(1)?,
            person_id: row.get(2)?,
            bbox_x: row.get(3)?,
            bbox_y: row.get(4)?,
            bbox_w: row.get(5)?,
            bbox_h: row.get(6)?,
            confidence: row.get(7)?,
            has_embedding: embedding_blob.is_some(),
            created_at: row.get(9)?,
        })
    })?.filter_map(|r| r.ok()).collect();

    Ok(faces)
}

/// 更新人脸记录的人物关联
pub fn update_face_person(
    conn: &Connection,
    face_id: i64,
    person_id: Option<i64>,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE faces SET person_id = ?1 WHERE id = ?2",
        params![person_id, face_id],
    )?;
    Ok(())
}

/// 删除照片的所有人脸记录
pub fn delete_faces_by_photo(conn: &Connection, photo_id: i64) -> Result<(), rusqlite::Error> {
    conn.execute(
        "DELETE FROM faces WHERE photo_id = ?1",
        params![photo_id],
    )?;
    Ok(())
}

/// 删除所有人脸数据（重新检测前清空）
pub fn delete_all_face_data(conn: &Connection) -> Result<(), rusqlite::Error> {
    conn.execute("DELETE FROM faces", [])?;
    conn.execute("DELETE FROM persons", [])?;
    Ok(())
}

// ============================================================
// 查询：按人物获取照片
// ============================================================

/// 获取人物的照片列表（分页）
pub fn get_photos_by_person(
    conn: &Connection,
    person_id: i64,
    page: i64,
    page_size: i64,
) -> Result<(Vec<PhotoSummary>, i64), rusqlite::Error> {
    // 获取总数
    let total: i64 = conn.query_row(
        "SELECT COUNT(DISTINCT photo_id) FROM faces WHERE person_id = ?1",
        params![person_id],
        |row| row.get(0),
    )?;

    // 获取分页数据
    let offset = (page - 1) * page_size;
    let mut stmt = conn.prepare(
        "SELECT DISTINCT p.id, p.filename, p.file_type, p.thumbnail_path, p.rating, p.shot_at
         FROM photos p
         INNER JOIN faces f ON f.photo_id = p.id
         WHERE f.person_id = ?1 AND p.is_deleted = 0
         ORDER BY p.shot_at DESC
         LIMIT ?2 OFFSET ?3"
    )?;

    let photos = stmt.query_map(params![person_id, page_size, offset], |row| {
        Ok(PhotoSummary {
            id: row.get(0)?,
            filename: row.get(1)?,
            file_type: row.get(2)?,
            thumbnail_path: row.get(3)?,
            rating: row.get(4)?,
            shot_at: row.get(5)?,
        })
    })?.filter_map(|r| r.ok()).collect();

    Ok((photos, total))
}

/// 照片摘要（用于人物页面展示）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhotoSummary {
    pub id: i64,
    pub filename: String,
    pub file_type: String,
    pub thumbnail_path: Option<String>,
    pub rating: i32,
    pub shot_at: Option<String>,
}

// ============================================================
// 状态检查
// ============================================================

/// 检查项目是否已有人脸数据
pub fn has_face_data(conn: &Connection, project_id: i64) -> Result<bool, rusqlite::Error> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM faces f
         INNER JOIN photos p ON f.photo_id = p.id
         WHERE p.project_id = ?1",
        params![project_id],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

/// 获取人脸处理状态
pub fn get_face_processing_status(
    conn: &Connection,
    project_id: i64,
) -> Result<FaceProcessingStatus, rusqlite::Error> {
    let total_photos: i64 = conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE project_id = ?1 AND is_deleted = 0",
        params![project_id],
        |row| row.get(0),
    )?;

    let processed_photos: i64 = conn.query_row(
        "SELECT COUNT(DISTINCT f.photo_id) FROM faces f
         INNER JOIN photos p ON f.photo_id = p.id
         WHERE p.project_id = ?1",
        params![project_id],
        |row| row.get(0),
    )?;

    let total_faces: i64 = conn.query_row(
        "SELECT COUNT(*) FROM faces f
         INNER JOIN photos p ON f.photo_id = p.id
         WHERE p.project_id = ?1",
        params![project_id],
        |row| row.get(0),
    )?;

    let total_persons: i64 = conn.query_row(
        "SELECT COUNT(*) FROM persons",
        [],
        |row| row.get(0),
    )?;

    let assigned_faces: i64 = conn.query_row(
        "SELECT COUNT(*) FROM faces f
         INNER JOIN photos p ON f.photo_id = p.id
         WHERE p.project_id = ?1 AND f.person_id IS NOT NULL",
        params![project_id],
        |row| row.get(0),
    )?;

    let unassigned_faces = total_faces - assigned_faces;

    Ok(FaceProcessingStatus {
        total_photos,
        processed_photos,
        total_faces,
        total_persons,
        assigned_faces,
        unassigned_faces,
        is_complete: processed_photos >= total_photos && unassigned_faces == 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("
            CREATE TABLE persons (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                avatar_photo_id INTEGER,
                face_embedding BLOB,
                photo_count INTEGER DEFAULT 0,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
                updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
            );
            CREATE TABLE faces (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                photo_id INTEGER NOT NULL,
                person_id INTEGER,
                bbox_x INTEGER NOT NULL,
                bbox_y INTEGER NOT NULL,
                bbox_w INTEGER NOT NULL,
                bbox_h INTEGER NOT NULL,
                confidence REAL,
                embedding BLOB,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            );
            CREATE TABLE photos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                filename TEXT NOT NULL,
                filepath TEXT NOT NULL,
                file_type TEXT NOT NULL,
                file_size INTEGER NOT NULL,
                hash TEXT NOT NULL,
                project_id INTEGER,
                paired_id INTEGER,
                thumbnail_path TEXT,
                rating INTEGER DEFAULT 0,
                shot_at DATETIME,
                is_deleted BOOLEAN DEFAULT 0
            );
        ").unwrap();
        conn
    }

    #[test]
    fn test_create_person() {
        let conn = setup();
        let id = create_person(&conn, "张三").unwrap();
        assert!(id > 0);

        let persons = list_persons(&conn).unwrap();
        assert_eq!(persons.len(), 1);
        assert_eq!(persons[0].name, "张三");
    }

    #[test]
    fn test_update_person_name() {
        let conn = setup();
        let id = create_person(&conn, "张三").unwrap();
        update_person_name(&conn, id, "李四").unwrap();

        let persons = list_persons(&conn).unwrap();
        assert_eq!(persons[0].name, "李四");
    }

    #[test]
    fn test_insert_face() {
        let conn = setup();
        let person_id = create_person(&conn, "张三").unwrap();
        let face_id = insert_face(&conn, 1, Some(person_id), 100, 100, 50, 50, 0.95, None).unwrap();
        assert!(face_id > 0);
    }

    #[test]
    fn test_get_faces_by_photo() {
        let conn = setup();
        insert_face(&conn, 1, None, 100, 100, 50, 50, 0.95, None).unwrap();
        insert_face(&conn, 1, None, 200, 100, 50, 50, 0.90, None).unwrap();

        let faces = get_faces_by_photo(&conn, 1).unwrap();
        assert_eq!(faces.len(), 2);
    }

    #[test]
    fn test_delete_person() {
        let conn = setup();
        let person_id = create_person(&conn, "张三").unwrap();
        insert_face(&conn, 1, Some(person_id), 100, 100, 50, 50, 0.95, None).unwrap();

        delete_person(&conn, person_id).unwrap();

        let persons = list_persons(&conn).unwrap();
        assert_eq!(persons.len(), 0);

        // face 记录应该保留，但 person_id 变为 NULL
        let faces = get_faces_by_photo(&conn, 1).unwrap();
        assert_eq!(faces.len(), 1);
        assert!(faces[0].person_id.is_none());
    }

    #[test]
    fn test_merge_persons() {
        let conn = setup();
        let p1 = create_person(&conn, "人物1").unwrap();
        let p2 = create_person(&conn, "人物2").unwrap();

        insert_face(&conn, 1, Some(p1), 100, 100, 50, 50, 0.95, None).unwrap();
        insert_face(&conn, 2, Some(p2), 100, 100, 50, 50, 0.90, None).unwrap();

        merge_persons(&conn, p2, p1).unwrap();

        let persons = list_persons(&conn).unwrap();
        assert_eq!(persons.len(), 1);
        assert_eq!(persons[0].id, p1);

        let faces = get_faces_by_person(&conn, p1).unwrap();
        assert_eq!(faces.len(), 2);
    }

    #[test]
    fn test_get_unassigned_faces() {
        let conn = setup();
        insert_face(&conn, 1, None, 100, 100, 50, 50, 0.95, None).unwrap();
        insert_face(&conn, 2, None, 100, 100, 50, 50, 0.90, None).unwrap();

        let unassigned = get_unassigned_faces(&conn).unwrap();
        assert_eq!(unassigned.len(), 2);
    }

    // ===== 新增测试 =====

    fn insert_test_photo(conn: &Connection, id: i64, project_id: i64) {
        conn.execute(
            "INSERT INTO photos (id, filename, filepath, file_type, file_size, hash, project_id)
             VALUES (?1, ?2, ?3, 'jpg', 1000, ?4, ?5)",
            params![id, format!("photo{}.jpg", id), format!("/path/photo{}.jpg", id), format!("hash{}", id), project_id],
        ).unwrap();
    }

    #[test]
    fn test_create_person_with_embedding() {
        let conn = setup();
        let embedding = vec![0u8; 512 * 4]; // 512 维全零
        let id = create_person_with_embedding(&conn, "测试人物", &embedding).unwrap();
        assert!(id > 0);

        let stored = get_person_embedding(&conn, id).unwrap();
        assert!(stored.is_some());
        assert_eq!(stored.unwrap().len(), 512 * 4);
    }

    #[test]
    fn test_list_persons_with_stats() {
        let conn = setup();
        let p1 = create_person(&conn, "人物A").unwrap();
        let p2 = create_person(&conn, "人物B").unwrap();

        insert_test_photo(&conn, 1, 1);
        insert_test_photo(&conn, 2, 1);
        insert_face(&conn, 1, Some(p1), 100, 100, 50, 50, 0.95, None).unwrap();
        insert_face(&conn, 2, Some(p1), 100, 100, 50, 50, 0.90, None).unwrap();
        insert_face(&conn, 1, Some(p2), 200, 100, 50, 50, 0.85, None).unwrap();

        let persons = list_persons_with_stats(&conn).unwrap();
        assert_eq!(persons.len(), 2);
        // 人物 A 有 2 条 face（2 张不同照片）
        let a = persons.iter().find(|p| p.id == p1).unwrap();
        assert_eq!(a.face_count, 2);
        // 人物 B 有 1 条 face
        let b = persons.iter().find(|p| p.id == p2).unwrap();
        assert_eq!(b.face_count, 1);
    }

    #[test]
    fn test_list_persons_order() {
        let conn = setup();
        // 手动设置 photo_count 来测试排序
        conn.execute("INSERT INTO persons (name, photo_count) VALUES ('少', 1)", []).unwrap();
        conn.execute("INSERT INTO persons (name, photo_count) VALUES ('多', 5)", []).unwrap();
        conn.execute("INSERT INTO persons (name, photo_count) VALUES ('中', 3)", []).unwrap();

        let persons = list_persons(&conn).unwrap();
        assert_eq!(persons.len(), 3);
        assert_eq!(persons[0].name, "多");
        assert_eq!(persons[1].name, "中");
        assert_eq!(persons[2].name, "少");
    }

    #[test]
    fn test_update_person_avatar() {
        let conn = setup();
        let id = create_person(&conn, "测试").unwrap();
        update_person_avatar(&conn, id, 42).unwrap();

        let persons = list_persons(&conn).unwrap();
        assert_eq!(persons[0].avatar_photo_id, Some(42));
    }

    #[test]
    fn test_update_person_embedding() {
        let conn = setup();
        let id = create_person(&conn, "测试").unwrap();

        let blob1 = vec![1u8; 100];
        update_person_embedding(&conn, id, &blob1).unwrap();

        let stored = get_person_embedding(&conn, id).unwrap();
        assert_eq!(stored.unwrap(), blob1);

        let blob2 = vec![2u8; 100];
        update_person_embedding(&conn, id, &blob2).unwrap();
        let stored2 = get_person_embedding(&conn, id).unwrap();
        assert_eq!(stored2.unwrap(), blob2);
    }

    #[test]
    fn test_get_person_embedding_nonexistent() {
        let conn = setup();
        let result = get_person_embedding(&conn, 99999).unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn test_unmerge_faces_multiple() {
        let conn = setup();
        let p = create_person(&conn, "人物").unwrap();
        let f1 = insert_face(&conn, 1, Some(p), 100, 100, 50, 50, 0.95, None).unwrap();
        let f2 = insert_face(&conn, 2, Some(p), 100, 100, 50, 50, 0.90, None).unwrap();
        let _f3 = insert_face(&conn, 3, Some(p), 100, 100, 50, 50, 0.85, None).unwrap();

        // 拆分 f1 和 f2
        unmerge_faces(&conn, &[f1, f2]).unwrap();

        let faces_p = get_faces_by_person(&conn, p).unwrap();
        assert_eq!(faces_p.len(), 1); // 只剩 f3

        let unassigned = get_unassigned_faces(&conn).unwrap();
        assert_eq!(unassigned.len(), 2); // f1 和 f2
    }

    #[test]
    fn test_unmerge_faces_empty_list() {
        let conn = setup();
        // 空列表不报错
        assert!(unmerge_faces(&conn, &[]).is_ok());
    }

    #[test]
    fn test_delete_faces_by_photo() {
        let conn = setup();
        insert_face(&conn, 1, None, 100, 100, 50, 50, 0.95, None).unwrap();
        insert_face(&conn, 1, None, 200, 100, 50, 50, 0.90, None).unwrap();
        insert_face(&conn, 2, None, 100, 100, 50, 50, 0.85, None).unwrap();

        delete_faces_by_photo(&conn, 1).unwrap();

        let faces1 = get_faces_by_photo(&conn, 1).unwrap();
        assert!(faces1.is_empty());

        let faces2 = get_faces_by_photo(&conn, 2).unwrap();
        assert_eq!(faces2.len(), 1); // 不受影响
    }

    #[test]
    fn test_delete_all_face_data() {
        let conn = setup();
        let p1 = create_person(&conn, "A").unwrap();
        let p2 = create_person(&conn, "B").unwrap();
        insert_face(&conn, 1, Some(p1), 100, 100, 50, 50, 0.95, None).unwrap();
        insert_face(&conn, 2, Some(p2), 100, 100, 50, 50, 0.90, None).unwrap();
        insert_face(&conn, 3, None, 100, 100, 50, 50, 0.85, None).unwrap();

        delete_all_face_data(&conn).unwrap();

        let persons = list_persons(&conn).unwrap();
        assert!(persons.is_empty());

        let unassigned = get_unassigned_faces(&conn).unwrap();
        assert!(unassigned.is_empty());
    }

    #[test]
    fn test_get_photos_by_person_basic() {
        let conn = setup();
        let p = create_person(&conn, "人物").unwrap();
        insert_test_photo(&conn, 1, 1);
        insert_test_photo(&conn, 2, 1);
        insert_test_photo(&conn, 3, 1);
        insert_face(&conn, 1, Some(p), 100, 100, 50, 50, 0.95, None).unwrap();
        insert_face(&conn, 2, Some(p), 100, 100, 50, 50, 0.90, None).unwrap();
        insert_face(&conn, 3, Some(p), 100, 100, 50, 50, 0.85, None).unwrap();

        let (photos, total) = get_photos_by_person(&conn, p, 1, 50).unwrap();
        assert_eq!(total, 3);
        assert_eq!(photos.len(), 3);
    }

    #[test]
    fn test_get_photos_by_person_pagination() {
        let conn = setup();
        let p = create_person(&conn, "人物").unwrap();
        for i in 1..=20 {
            insert_test_photo(&conn, i, 1);
            insert_face(&conn, i, Some(p), 100, 100, 50, 50, 0.95, None).unwrap();
        }

        let (photos, total) = get_photos_by_person(&conn, p, 1, 10).unwrap();
        assert_eq!(total, 20);
        assert_eq!(photos.len(), 10);

        let (photos2, _) = get_photos_by_person(&conn, p, 2, 10).unwrap();
        assert_eq!(photos2.len(), 10);

        let (photos3, _) = get_photos_by_person(&conn, p, 3, 10).unwrap();
        assert!(photos3.is_empty());
    }

    #[test]
    fn test_get_photos_by_person_empty() {
        let conn = setup();
        let p = create_person(&conn, "空人物").unwrap();

        let (photos, total) = get_photos_by_person(&conn, p, 1, 50).unwrap();
        assert!(photos.is_empty());
        assert_eq!(total, 0);
    }

    #[test]
    fn test_has_face_data_true() {
        let conn = setup();
        insert_test_photo(&conn, 1, 1);
        insert_face(&conn, 1, None, 100, 100, 50, 50, 0.95, None).unwrap();

        assert!(has_face_data(&conn, 1).unwrap());
    }

    #[test]
    fn test_has_face_data_false() {
        let conn = setup();
        insert_test_photo(&conn, 1, 1);
        // 没有 face 记录

        assert!(!has_face_data(&conn, 1).unwrap());
    }

    #[test]
    fn test_has_face_data_empty_project() {
        let conn = setup();
        // 空项目
        assert!(!has_face_data(&conn, 999).unwrap());
    }

    #[test]
    fn test_get_face_processing_status_complete() {
        let conn = setup();
        let p = create_person(&conn, "人物").unwrap();
        insert_test_photo(&conn, 1, 1);
        insert_test_photo(&conn, 2, 1);
        insert_face(&conn, 1, Some(p), 100, 100, 50, 50, 0.95, None).unwrap();
        insert_face(&conn, 2, Some(p), 100, 100, 50, 50, 0.90, None).unwrap();

        let status = get_face_processing_status(&conn, 1).unwrap();
        assert_eq!(status.total_photos, 2);
        assert_eq!(status.processed_photos, 2);
        assert_eq!(status.total_faces, 2);
        assert_eq!(status.assigned_faces, 2);
        assert_eq!(status.unassigned_faces, 0);
        assert!(status.is_complete);
    }

    #[test]
    fn test_get_face_processing_status_partial() {
        let conn = setup();
        let p = create_person(&conn, "人物").unwrap();
        for i in 1..=10 {
            insert_test_photo(&conn, i, 1);
        }
        // 只有 5 张照片有 face，其中 3 张已分配
        insert_face(&conn, 1, Some(p), 100, 100, 50, 50, 0.95, None).unwrap();
        insert_face(&conn, 2, Some(p), 100, 100, 50, 50, 0.90, None).unwrap();
        insert_face(&conn, 3, Some(p), 100, 100, 50, 50, 0.85, None).unwrap();
        insert_face(&conn, 4, None, 100, 100, 50, 50, 0.80, None).unwrap();
        insert_face(&conn, 5, None, 100, 100, 50, 50, 0.75, None).unwrap();

        let status = get_face_processing_status(&conn, 1).unwrap();
        assert_eq!(status.total_photos, 10);
        assert_eq!(status.processed_photos, 5);
        assert_eq!(status.total_faces, 5);
        assert_eq!(status.assigned_faces, 3);
        assert_eq!(status.unassigned_faces, 2);
        assert!(!status.is_complete);
    }

    #[test]
    fn test_recalc_person_photo_count() {
        let conn = setup();
        let p = create_person(&conn, "人物").unwrap();
        insert_test_photo(&conn, 1, 1);
        insert_test_photo(&conn, 2, 1);
        insert_test_photo(&conn, 3, 1);
        // 3 条 face，指向 2 张不同照片（照片 1 有 2 条 face）
        insert_face(&conn, 1, Some(p), 100, 100, 50, 50, 0.95, None).unwrap();
        insert_face(&conn, 1, Some(p), 200, 100, 50, 50, 0.90, None).unwrap();
        insert_face(&conn, 2, Some(p), 100, 100, 50, 50, 0.85, None).unwrap();

        recalc_person_photo_count(&conn, p).unwrap();

        let persons = list_persons(&conn).unwrap();
        assert_eq!(persons[0].photo_count, 2); // DISTINCT photo_id = 2
    }

    #[test]
    fn test_insert_faces_batch() {
        let conn = setup();
        for i in 1..=5 {
            insert_test_photo(&conn, i, 1);
        }

        let faces: Vec<(i64, Option<i64>, i32, i32, i32, i32, f32, Option<Vec<u8>>)> = (1..=5)
            .map(|i| (i, None, 100, 100, 50, 50, 0.9, None))
            .collect();

        insert_faces_batch(&conn, &faces).unwrap();

        for i in 1..=5 {
            let photo_faces = get_faces_by_photo(&conn, i).unwrap();
            assert_eq!(photo_faces.len(), 1);
        }
    }

    #[test]
    fn test_merge_persons_photo_count_update() {
        let conn = setup();
        let p1 = create_person(&conn, "A").unwrap();
        let p2 = create_person(&conn, "B").unwrap();

        insert_test_photo(&conn, 1, 1);
        insert_test_photo(&conn, 2, 1);
        insert_test_photo(&conn, 3, 1);
        insert_test_photo(&conn, 4, 1);

        // A 有照片 1,2,3 的 face
        insert_face(&conn, 1, Some(p1), 100, 100, 50, 50, 0.95, None).unwrap();
        insert_face(&conn, 2, Some(p1), 100, 100, 50, 50, 0.90, None).unwrap();
        insert_face(&conn, 3, Some(p1), 100, 100, 50, 50, 0.85, None).unwrap();
        // B 有照片 3,4 的 face（照片 3 与 A 重叠）
        insert_face(&conn, 3, Some(p2), 200, 100, 50, 50, 0.80, None).unwrap();
        insert_face(&conn, 4, Some(p2), 100, 100, 50, 50, 0.75, None).unwrap();

        merge_persons(&conn, p2, p1).unwrap();
        recalc_person_photo_count(&conn, p1).unwrap();

        let persons = list_persons(&conn).unwrap();
        assert_eq!(persons.len(), 1);
        assert_eq!(persons[0].id, p1);
        // DISTINCT photo_id = 4 (1,2,3,4)
        assert_eq!(persons[0].photo_count, 4);
    }

    #[test]
    fn test_delete_person_preserves_faces() {
        let conn = setup();
        let p = create_person(&conn, "人物").unwrap();
        for i in 1..=5 {
            insert_test_photo(&conn, i, 1);
            insert_face(&conn, i, Some(p), 100, 100, 50, 50, 0.95, None).unwrap();
        }

        delete_person(&conn, p).unwrap();

        // 人物已删除
        let persons = list_persons(&conn).unwrap();
        assert!(persons.is_empty());

        // face 记录保留，person_id 为 NULL
        for i in 1..=5 {
            let faces = get_faces_by_photo(&conn, i).unwrap();
            assert_eq!(faces.len(), 1);
            assert!(faces[0].person_id.is_none());
        }
    }

    // ===== 性能测试 =====

    #[test]
    fn test_batch_insert_performance() {
        let conn = setup();
        for i in 1..=1000 {
            insert_test_photo(&conn, i, 1);
        }

        let faces: Vec<(i64, Option<i64>, i32, i32, i32, i32, f32, Option<Vec<u8>>)> = (1..=1000)
            .map(|i| (i, None, 100, 100, 50, 50, 0.9, None))
            .collect();

        let start = std::time::Instant::now();
        insert_faces_batch(&conn, &faces).unwrap();
        let elapsed = start.elapsed();

        // 1000 条批量插入应在 100ms 内完成
        assert!(
            elapsed.as_millis() < 100,
            "batch insert 1000 took {}ms",
            elapsed.as_millis()
        );
    }

    #[test]
    fn test_query_performance() {
        let conn = setup();
        let p = create_person(&conn, "人物").unwrap();
        for i in 1..=500 {
            insert_test_photo(&conn, i, 1);
            insert_face(&conn, i, Some(p), 100, 100, 50, 50, 0.95, None).unwrap();
        }

        let start = std::time::Instant::now();
        for _ in 0..100 {
            let _ = get_photos_by_person(&conn, p, 1, 50).unwrap();
        }
        let elapsed = start.elapsed();

        // 100 次分页查询应在 500ms 内
        assert!(
            elapsed.as_millis() < 500,
            "100 paginated queries took {}ms",
            elapsed.as_millis()
        );
    }
}
