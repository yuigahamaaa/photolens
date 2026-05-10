-- 修复 filepath UNIQUE 约束
-- 问题：软删除后 filepath 仍被 UNIQUE 约束，导致重新导入同路径文件失败
-- 方案：去掉列级 UNIQUE，改为条件唯一索引（只对 is_deleted=0 的记录生效）

CREATE TABLE IF NOT EXISTS photos_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    filename TEXT NOT NULL,
    filepath TEXT NOT NULL,
    file_type TEXT NOT NULL CHECK (file_type IN ('raw', 'jpg', 'edited')),
    file_size INTEGER NOT NULL,
    hash TEXT NOT NULL,
    camera_brand TEXT,
    camera_model TEXT,
    lens_model TEXT,
    shot_at DATETIME,
    width INTEGER,
    height INTEGER,
    iso INTEGER,
    aperture REAL,
    shutter_speed TEXT,
    focal_length REAL,
    paired_id INTEGER,
    project_id INTEGER,
    source_type TEXT NOT NULL DEFAULT 'local_folder'
        CHECK (source_type IN ('local_folder', 'sd_card', 'nas')),
    source_path TEXT,
    import_batch TEXT,
    thumbnail_path TEXT,
    is_deleted BOOLEAN DEFAULT 0,
    is_favorite BOOLEAN DEFAULT 0,
    rating INTEGER DEFAULT 0 CHECK (rating >= 0 AND rating <= 5),
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (paired_id) REFERENCES photos(id) ON DELETE SET NULL,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE SET NULL
);

INSERT OR IGNORE INTO photos_new SELECT * FROM photos;
DROP TABLE photos;
ALTER TABLE photos_new RENAME TO photos;

-- 重建索引
CREATE INDEX IF NOT EXISTS idx_photos_project ON photos(project_id);
CREATE INDEX IF NOT EXISTS idx_photos_shot_at ON photos(shot_at);
CREATE INDEX IF NOT EXISTS idx_photos_file_type ON photos(file_type);
CREATE INDEX IF NOT EXISTS idx_photos_hash ON photos(hash);
CREATE INDEX IF NOT EXISTS idx_photos_paired ON photos(paired_id);
-- 条件唯一索引：只对未删除记录生效
CREATE UNIQUE INDEX IF NOT EXISTS idx_photos_filepath_active ON photos(filepath) WHERE is_deleted = 0;
