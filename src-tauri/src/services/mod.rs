/// 服务层
///
/// 封装业务逻辑，位于 commands（控制器）和 db（数据访问）之间。
/// commands 调用 services，services 调用 db + core。

pub mod project_service;
pub mod project_split_service;
