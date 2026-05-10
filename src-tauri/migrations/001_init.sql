-- PhotoLens 数据库初始化迁移
-- 版本: 001
-- 说明: 创建所有核心表结构

-- ============================================================
-- 照片表：存储所有导入的照片信息
-- ============================================================
CREATE TABLE IF NOT EXISTS photos (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- 文件基本信息
    filename TEXT NOT NULL,                    -- 原始文件名，如 DSC00001.ARW
    filepath TEXT NOT NULL,                     -- 完整存储路径
    file_type TEXT NOT NULL CHECK (file_type IN ('raw', 'jpg', 'edited')),
    file_size INTEGER NOT NULL,                -- 文件大小（字节）
    hash TEXT NOT NULL,                        -- BLAKE3 文件哈希（用于去重和校验）

    -- 相机信息（从 EXIF 解析）
    camera_brand TEXT,                         -- 相机品牌: sony/canon/fuji/nikon/panasonic/olympus/other
    camera_model TEXT,                         -- 相机型号，如 ILCE-7M4
    lens_model TEXT,                           -- 镜头型号

    -- 拍摄参数（从 EXIF 解析）
    shot_at DATETIME,                          -- 拍摄时间
    width INTEGER,                             -- 图片宽度（像素）
    height INTEGER,                            -- 图片高度（像素）
    iso INTEGER,                               -- ISO 感光度
    aperture REAL,                             -- 光圈值，如 2.8
    shutter_speed TEXT,                        -- 快门速度，如 "1/200"
    focal_length REAL,                         -- 焦距（mm）

    -- 关联信息
    paired_id INTEGER,                         -- 配对的 RAW/JPG 的 ID（互相指向）
    project_id INTEGER,                        -- 所属项目/拍摄分组

    -- 导入信息
    source_type TEXT NOT NULL DEFAULT 'local_folder'
        CHECK (source_type IN ('local_folder', 'sd_card', 'nas')),
    source_path TEXT,                          -- 原始来源路径
    import_batch TEXT,                         -- 导入批次标识（UUID）
    thumbnail_path TEXT,                       -- 缩略图文件路径

    -- 状态标记
    is_deleted BOOLEAN DEFAULT 0,              -- 软删除标记
    is_favorite BOOLEAN DEFAULT 0,             -- 收藏标记
    rating INTEGER DEFAULT 0 CHECK (rating >= 0 AND rating <= 5), -- 评分 0-5

    -- 时间戳
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,

    -- 外键约束
    FOREIGN KEY (paired_id) REFERENCES photos(id) ON DELETE SET NULL,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE SET NULL
);

-- ============================================================
-- 项目/拍摄分组表：按拍摄活动组织照片
-- ============================================================
CREATE TABLE IF NOT EXISTS projects (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,                        -- 项目名，如 "20240101_漫展_Cos角色名"
    description TEXT,                          -- 项目描述
    cover_photo_id INTEGER,                    -- 封面图 ID
    photo_count INTEGER DEFAULT 0,             -- 照片数量（缓存字段）
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (cover_photo_id) REFERENCES photos(id) ON DELETE SET NULL
);

-- ============================================================
-- 人物表：存储识别出的人物/角色信息
-- ============================================================
CREATE TABLE IF NOT EXISTS persons (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,                        -- 人物名/角色名
    avatar_photo_id INTEGER,                   -- 头像照片 ID
    face_embedding BLOB,                       -- 人脸特征向量（用于匹配）
    photo_count INTEGER DEFAULT 0,             -- 包含此人物的照片数量
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (avatar_photo_id) REFERENCES photos(id) ON DELETE SET NULL
);

-- ============================================================
-- 人脸表：存储每张照片中检测到的人脸区域
-- ============================================================
CREATE TABLE IF NOT EXISTS faces (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    photo_id INTEGER NOT NULL,                 -- 所属照片 ID
    person_id INTEGER,                         -- 识别出的人物 ID（NULL = 未识别/未分配）

    -- 人脸位置（相对于原图的像素坐标）
    bbox_x INTEGER NOT NULL,                   -- 人脸框左上角 X
    bbox_y INTEGER NOT NULL,                   -- 人脸框左上角 Y
    bbox_w INTEGER NOT NULL,                   -- 人脸框宽度
    bbox_h INTEGER NOT NULL,                   -- 人脸框高度

    confidence REAL,                           -- 检测置信度（0.0 ~ 1.0）
    embedding BLOB,                            -- 人脸特征向量（512 维浮点数）

    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,

    FOREIGN KEY (photo_id) REFERENCES photos(id) ON DELETE CASCADE,
    FOREIGN KEY (person_id) REFERENCES persons(id) ON DELETE SET NULL
);

-- ============================================================
-- 导入来源表：保存用户常用的导入路径
-- ============================================================
CREATE TABLE IF NOT EXISTS import_sources (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source_type TEXT NOT NULL
        CHECK (source_type IN ('local_folder', 'sd_card', 'nas')),
    source_path TEXT NOT NULL,                 -- 本地路径或 NAS URL
    display_name TEXT NOT NULL,                -- 显示名称
    nas_config TEXT,                           -- NAS 连接配置（JSON，加密存储）
    last_import_at DATETIME,                   -- 最后一次导入时间
    import_count INTEGER DEFAULT 0,            -- 导入次数
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(source_type, source_path)
);

-- ============================================================
-- 账号表：预留，Phase 6 实现
-- ============================================================
CREATE TABLE IF NOT EXISTS accounts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    username TEXT NOT NULL UNIQUE,
    email TEXT,
    password_hash TEXT,                        -- bcrypt hash
    token TEXT,                                -- JWT 登录 token
    token_expires_at DATETIME,
    cloud_quota INTEGER DEFAULT 0,             -- 云端配额（字节）
    cloud_used INTEGER DEFAULT 0,              -- 已用云端空间
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

-- ============================================================
-- 设置表：键值对存储应用配置
-- ============================================================
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- ============================================================
-- 索引：加速常用查询
-- ============================================================
CREATE INDEX IF NOT EXISTS idx_photos_project ON photos(project_id);
CREATE INDEX IF NOT EXISTS idx_photos_shot_at ON photos(shot_at);
CREATE INDEX IF NOT EXISTS idx_photos_file_type ON photos(file_type);
CREATE INDEX IF NOT EXISTS idx_photos_hash ON photos(hash);
CREATE INDEX IF NOT EXISTS idx_photos_paired ON photos(paired_id);
-- 条件唯一索引：只对未删除的记录强制 filepath 唯一
-- 软删除后的 filepath 不受约束，允许重新导入同路径文件
CREATE UNIQUE INDEX IF NOT EXISTS idx_photos_filepath_active ON photos(filepath) WHERE is_deleted = 0;
CREATE INDEX IF NOT EXISTS idx_faces_photo ON faces(photo_id);
CREATE INDEX IF NOT EXISTS idx_faces_person ON faces(person_id);

-- ============================================================
-- 预设配置
-- ============================================================
INSERT OR IGNORE INTO settings (key, value) VALUES
    ('theme', 'anime'),                       -- 默认主题：二次元
    ('wallpaper', ''),                        -- 壁纸路径（空=使用主题默认）
    ('backup_root', ''),                      -- 备份根目录
    ('face_provider', 'local'),               -- 人脸识别提供者：local/cloud
    ('cloud_api_key', ''),                    -- 云端 API Key（预留）
    ('thumbnail_size', '300'),                -- 缩略图最大边长（像素）
    ('db_encrypted', 'true');                 -- 数据库是否加密
