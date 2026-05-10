// 工具函数模块
// 包含 EXIF 读取、文件哈希、路径处理等通用工具

pub mod path;

/// 生成 UUID（用于导入批次标识等）
pub fn generate_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

