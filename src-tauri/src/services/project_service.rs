/// 项目业务逻辑

use rusqlite::Connection;

/// 获取或创建项目，返回项目 ID
///
/// 查找顺序：先按 folder_path（description 字段）查找，再按 name 查找
/// 找到则更新时间戳并返回已有 ID，否则创建新项目
pub fn get_or_create_project(
    conn: &Connection,
    name: &str,
    folder_path: &str,
) -> Result<i64, String> {
    // 先按文件夹路径查找（非空时）
    if !folder_path.is_empty() {
        let by_path: Option<i64> = conn.query_row(
            "SELECT id FROM projects WHERE description = ?1",
            rusqlite::params![folder_path],
            |row| row.get(0),
        ).ok();

        if let Some(id) = by_path {
            let _ = conn.execute(
                "UPDATE projects SET updated_at = CURRENT_TIMESTAMP WHERE id = ?1",
                rusqlite::params![id],
            );
            return Ok(id);
        }
    }

    // 按名称查找
    let by_name: Option<i64> = conn.query_row(
        "SELECT id FROM projects WHERE name = ?1",
        rusqlite::params![name],
        |row| row.get(0),
    ).ok();

    if let Some(id) = by_name {
        let _ = conn.execute(
            "UPDATE projects SET updated_at = CURRENT_TIMESTAMP WHERE id = ?1",
            rusqlite::params![id],
        );
        return Ok(id);
    }

    // 创建新项目，用 description 字段存储文件夹路径
    conn.execute(
        "INSERT INTO projects (name, description) VALUES (?1, ?2)",
        rusqlite::params![name, folder_path],
    ).map_err(|e| format!("创建项目失败: {}", e))?;

    Ok(conn.last_insert_rowid())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::schema::run_migrations(&conn).unwrap();
        conn
    }

    #[test]
    fn test_create_new_project() {
        let conn = setup();
        let id = get_or_create_project(&conn, "新项目", "/test/photos").unwrap();
        assert!(id > 0);
    }

    #[test]
    fn test_find_by_folder_path() {
        let conn = setup();
        let id1 = get_or_create_project(&conn, "项目A", "/test/photos").unwrap();
        let id2 = get_or_create_project(&conn, "任意名", "/test/photos").unwrap();
        assert_eq!(id1, id2, "同 folder_path 应返回同一项目");
    }

    #[test]
    fn test_find_by_name() {
        let conn = setup();
        let id1 = get_or_create_project(&conn, "同名项目", "/path/a").unwrap();
        let id2 = get_or_create_project(&conn, "同名项目", "/path/b").unwrap();
        assert_eq!(id1, id2, "同 name 应返回同一项目");
    }

    #[test]
    fn test_empty_folder_path_skips_path_lookup() {
        let conn = setup();
        let id1 = get_or_create_project(&conn, "项目X", "").unwrap();
        let id2 = get_or_create_project(&conn, "项目X", "").unwrap();
        assert_eq!(id1, id2, "空 folder_path 应按 name 查找");
    }

    #[test]
    fn test_path_takes_priority_over_name() {
        let conn = setup();
        // 创建一个按 path 存在的项目
        let id1 = get_or_create_project(&conn, "名称A", "/test/path").unwrap();
        // 创建一个同名但不同 path 的项目
        let id2 = get_or_create_project(&conn, "名称A", "/other/path").unwrap();
        // 名称A 已存在，应该找到 id1（因为 name 匹配）
        assert_eq!(id1, id2, "name 匹配优先于不同 path");

        // 用原始 path 查找，应该也找到 id1
        let id3 = get_or_create_project(&conn, "任意名", "/test/path").unwrap();
        assert_eq!(id1, id3, "path 匹配应找到原始项目");
    }
}
