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
        (4, "version_chains", include_str!("../../migrations/004_version_chains.sql")),
        (5, "project_folder_path", include_str!("../../migrations/005_project_folder_path.sql")),
        (6, "version_number_unique", include_str!("../../migrations/006_version_number_unique.sql")),
        (7, "normalized_stem", include_str!("../../migrations/007_normalized_stem.sql")),
        (8, "photo_modified_at", include_str!("../../migrations/008_photo_modified_at.sql")),
        (9, "appearance_groups", include_str!("../../migrations/009_appearance_groups.sql")),
        (10, "version_tree", include_str!("../../migrations/010_version_tree.sql")),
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

    // 回填 normalized_stem：仅处理为 NULL 的行，用 Rust rfind('.') 确保与 INSERT 逻辑一致
    backfill_normalized_stem(conn)?;

    Ok(())
}

/// 回填 normalized_stem 列（幂等，只处理 NULL 行）
/// SQL 无法可靠地找最后一个 '.'，所以在 Rust 中做
fn backfill_normalized_stem(conn: &Connection) -> Result<(), Box<dyn std::error::Error>> {
    let rows: Vec<(i64, String)> = {
        let mut stmt = conn.prepare("SELECT id, filename FROM photos WHERE normalized_stem IS NULL")?;
        let result: Vec<(i64, String)> = stmt.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?
        .filter_map(|r| r.ok())
        .collect();
        result
    };

    if rows.is_empty() {
        return Ok(());
    }

    log::info!("回填 normalized_stem: {} 张照片", rows.len());
    let mut update = conn.prepare("UPDATE photos SET normalized_stem = ?1 WHERE id = ?2")?;
    for (id, filename) in &rows {
        let lower = filename.to_lowercase();
        let stem = match lower.rfind('.') {
            Some(pos) if pos > 0 => &lower[..pos],
            _ => &lower,
        };
        update.execute(rusqlite::params![stem, id])?;
    }

    Ok(())
}
