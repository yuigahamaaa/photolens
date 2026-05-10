// 设置数据库操作模块
// 使用键值对存储应用配置
// 配置项在 migrations/001_init.sql 中预设

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// 设置项
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingEntry {
    pub key: String,
    pub value: String,
}

/// 获取单个设置值
pub fn get_setting(conn: &Connection, key: &str) -> Result<Option<String>, rusqlite::Error> {
    let mut stmt = conn.prepare("SELECT value FROM settings WHERE key = ?1")?;
    let mut rows = stmt.query_map(params![key], |row| row.get(0))?;
    match rows.next() {
        Some(Ok(value)) => Ok(Some(value)),
        Some(Err(e)) => Err(e),
        None => Ok(None),
    }
}

/// 获取所有设置
pub fn get_all_settings(conn: &Connection) -> Result<HashMap<String, String>, rusqlite::Error> {
    let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
    let settings = stmt.query_map([], |row| {
        Ok(SettingEntry {
            key: row.get(0)?,
            value: row.get(1)?,
        })
    })?.filter_map(|r| r.ok())
      .map(|s| (s.key, s.value))
      .collect();
    Ok(settings)
}

/// 更新设置值
pub fn update_setting(conn: &Connection, key: &str, value: &str) -> Result<(), rusqlite::Error> {
    conn.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
        params![key, value],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)").unwrap();
        conn
    }

    #[test]
    fn test_get_existing_setting() {
        let conn = setup();
        conn.execute("INSERT INTO settings (key, value) VALUES ('theme', 'anime')", []).unwrap();
        let val = get_setting(&conn, "theme").unwrap();
        assert_eq!(val, Some("anime".to_string()));
    }

    #[test]
    fn test_get_nonexistent_setting() {
        let conn = setup();
        let val = get_setting(&conn, "nonexistent").unwrap();
        assert_eq!(val, None);
    }

    #[test]
    fn test_update_setting_insert() {
        let conn = setup();
        update_setting(&conn, "theme", "dark").unwrap();
        let val = get_setting(&conn, "theme").unwrap();
        assert_eq!(val, Some("dark".to_string()));
    }

    #[test]
    fn test_update_setting_overwrite() {
        let conn = setup();
        update_setting(&conn, "theme", "light").unwrap();
        update_setting(&conn, "theme", "anime").unwrap();
        let val = get_setting(&conn, "theme").unwrap();
        assert_eq!(val, Some("anime".to_string()));
    }

    #[test]
    fn test_get_all_settings() {
        let conn = setup();
        update_setting(&conn, "theme", "anime").unwrap();
        update_setting(&conn, "backup_root", "/backup").unwrap();
        let all = get_all_settings(&conn).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all.get("theme").unwrap(), "anime");
        assert_eq!(all.get("backup_root").unwrap(), "/backup");
    }

    #[test]
    fn test_get_all_settings_empty() {
        let conn = setup();
        let all = get_all_settings(&conn).unwrap();
        assert!(all.is_empty());
    }
}
