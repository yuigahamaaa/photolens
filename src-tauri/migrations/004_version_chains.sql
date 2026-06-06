-- 图片版本链追踪表
-- 版本: 004
-- 说明: 支持外部软件循环处理时的版本链管理

CREATE TABLE IF NOT EXISTS photo_versions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    original_photo_id INTEGER NOT NULL,       -- 原图 ID
    version_number INTEGER NOT NULL,           -- 版本号 (1, 2, 3...)
    file_path TEXT NOT NULL,                   -- 版本文件完整路径
    file_name TEXT NOT NULL,                   -- 版本文件名
    source_app TEXT,                           -- 处理软件名 (如 "Photoshop")
    file_size INTEGER,                         -- 文件大小（字节）
    hash TEXT,                                 -- 文件哈希（BLAKE3）
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (original_photo_id) REFERENCES photos(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_versions_original ON photo_versions(original_photo_id);
CREATE UNIQUE INDEX IF NOT EXISTS idx_versions_path ON photo_versions(file_path);

-- 新增设置项：导出目录配置
INSERT OR IGNORE INTO settings (key, value) VALUES
    ('export_dir_name', 'export|导出'),        -- 导出目录名，多个用 | 分隔
    ('export_dir_path', '');                   -- 自定义导出目录路径（空=使用项目子目录）
