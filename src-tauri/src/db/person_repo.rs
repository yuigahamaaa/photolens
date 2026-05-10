// 人物数据库操作模块
// 管理人物/角色信息和人脸关联
// Phase 3 人脸识别时会大量使用此模块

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

/// 创建新人物
pub fn create_person(conn: &Connection, name: &str) -> Result<i64, rusqlite::Error> {
    conn.execute(
        "INSERT INTO persons (name) VALUES (?1)",
        params![name],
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

/// 更新人物名称
pub fn update_person_name(conn: &Connection, id: i64, name: &str) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE persons SET name = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![name, id],
    )?;
    Ok(())
}
