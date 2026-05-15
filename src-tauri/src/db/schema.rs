// 数据库表结构定义
// 使用 SQL 迁移脚本管理表结构版本

use rusqlite::Connection;

/// 执行数据库迁移
/// 按顺序执行所有迁移脚本，确保表结构是最新的
pub fn run_migrations(conn: &Connection) -> Result<(), Box<dyn std::error::Error>> {
    // 创建迁移版本跟踪表
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS _migrations (
            version INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            applied_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );"
    )?;

    // 获取已应用的迁移版本
    let applied: Vec<i32> = {
        let mut stmt = conn.prepare("SELECT version FROM _migrations ORDER BY version")?;
        let result: Vec<i32> = stmt.query_map([], |row| row.get(0))?
            .filter_map(|r| r.ok())
            .collect();
        result
    };

    // 迁移脚本列表（按版本号排序）
    let migrations: Vec<(i32, &str, &str)> = vec![
        (1, "init_schema", include_str!("../../migrations/001_init.sql")),
        (2, "fix_filepath_unique", include_str!("../../migrations/002_fix_filepath_unique.sql")),
        (3, "face_indexes", include_str!("../../migrations/003_face_indexes.sql")),
    ];

    for (version, name, sql) in migrations {
        if !applied.contains(&version) {
            log::info!("执行迁移 #{}: {}", version, name);
            conn.execute_batch(sql)?;
            conn.execute(
                "INSERT INTO _migrations (version, name) VALUES (?1, ?2)",
                [version.to_string(), name.to_string()],
            )?;
        }
    }

    Ok(())
}
