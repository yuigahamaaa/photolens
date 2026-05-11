# PhotoLens 测试技能

TRIGGER when: 用户问到测试、写测试、跑测试、测试覆盖率、bug 验证、回归测试、性能测试等问题时触发
SKIP: 与测试无关的问题

## 测试总览

**135 个测试，全部通过。**

| 分类 | 文件 | 数量 | 耗时 |
|------|------|------|------|
| 单元测试 | src/**/\*.rs (各模块内 #[cfg(test)]) | 89 | ~60s |
| 集成测试 | tests/integration.rs | 18 | ~0.2s |
| 生命周期测试 | tests/project_lifecycle.rs | 8 | ~0.01s |
| 异常+性能+高级集成 | tests/edge_and_perf.rs | 20 | ~1.4s |

## 运行命令

```bash
cd src-tauri

# 全部测试
cargo test

# 只跑单元测试
cargo test --lib

# 只跑某个集成测试文件
cargo test --test integration
cargo test --test project_lifecycle
cargo test --test edge_and_perf

# 跑特定测试
cargo test test_delete_and_reopen_same_folder

# 带 println 输出
cargo test -- --nocapture

# Release 模式（性能测试必须用）
cargo test --release --lib core::raw_processor::tests::bench -- --nocapture

# 前端类型检查
cmd /c "npx tsc --noEmit"
```

## 测试文件结构

```
src-tauri/
├── tests/
│   ├── integration.rs          # 文件操作集成（source_scanner, backup, 完整导入）
│   ├── project_lifecycle.rs    # 项目生命周期（创建→删除→重开→验证）
│   └── edge_and_perf.rs        # 异常场景 + 性能测试 + 高级集成
└── src/
    ├── db/
    │   ├── photo_repo.rs       # 25 个测试
    │   └── settings_repo.rs    # 6 个测试
    ├── services/
    │   └── project_service.rs  # 5 个测试
    └── core/
        ├── photo_importer.rs   # 8 个测试
        ├── file_manager.rs     # 7 个测试
        ├── camera_detector.rs  # 6 个测试
        ├── raw_processor.rs    # 8 个测试（含 benchmark）
        ├── source_scanner.rs   # 1 个测试
        └── app_finder.rs       # 2 个测试
```

## 单元测试覆盖详情（79 个）

### photo_repo.rs（25 个）

- `insert_photo`: 基本插入、唯一 ID、重复 filepath 失败、软删除后同 filepath 可插入、Unicode 文件名、空格文件名、特殊字符路径、全可选字段 None/Some
- `insert_photos_batch`: 批量插入、空数组、事务回滚
- `exists_by_hash`: 存在、不存在、软删除后不存在
- `get_photo_by_id`: 找到、未找到
- `update_paired_id`: 设置配对
- `soft_delete_photo`: 基本删除、重复删除幂等
- `soft_delete_with_paired`: 无配对、有配对删两个、有配对不删配对
- `get_gallery`: 基本、分页、筛选类型、排除删除、空结果、超出页数、size=1、size=0、超大 size、不存在项目、项目隔离
- `get_stats`/`get_stats_filtered`: 混合类型、按项目、排除删除、空表 NULL 处理

### settings_repo.rs（6 个）

- `get_setting`: 存在/不存在
- `update_setting`: 新增/覆盖
- `get_all_settings`: 正常/空表

### project_service.rs（5 个）

- `get_or_create_project`: 创建新项目、按路径查找、按名称查找、空路径跳过、路径优先级

### photo_importer.rs（8 个）

- `find_pairings`: 基本、多对、无匹配、仅 RAW、仅 JPG、空 map
- `process_file`: 不存在文件

### file_manager.rs（7 个）

- `compute_file_hash`: 确定性、不同内容、不存在文件
- `file_stem`: 基本、无扩展名、多点号

### raw_processor.rs（8 个）

- `resize_to_fit`: 正常缩放、不需要缩放
- `read_metadata`: 不存在文件不 panic
- benchmark: Lanczos3 vs thumbnail 对比、JPG 保存、BLAKE3 hash、process_file、并行 vs 串行

## 集成测试详解（41 个）

### integration.rs（13 个）

- `scan_directory`: JPG 文件、忽略非照片、递归、非递归、不存在目录、空目录
- `backup_file`: 基本备份、跳过已存在、不存在文件
- `get_project_backup_dir`: 路径构造
- `test_full_import_lifecycle`: 扫描→处理→插入→去重→统计→删除
- `raw_extensions`/`jpg_extensions`: 扩展名完整性

### project_lifecycle.rs（8 个）

- 创建+插入、软删除行为、删除后重开（UNIQUE 约束修复验证）
- 软删除后 hash 不可见、增量扫描跳过已有
- 多轮删除重建数量一致、多项目互不干扰、同 hash 跨项目

### edge_and_perf.rs（20 个）

**异常场景（8 个）：**
- 零字节文件、Unicode 文件名（中文/俄文/日文）、特殊字符（空格/括号/&=）
- 5 层深层嵌套目录、500 文件大目录扫描、混合文件类型过滤
- 3 次软删除→重导入循环、设置特殊值（空/长/Unicode/JSON）

**性能测试（5 个）：**
- 逐条插入 1000 条 < 5s、批量插入 1000 条 < 2s
- 5000 条分页查询 < 100ms、6000 条统计查询 < 100ms
- 50MB 文件 hash < 500ms

**高级集成（7 个）：**
- RAW+JPG 配对完整生命周期、3 轮删除→重建数据一致性
- 多项目同文件夹去重、分页边界值
- 50 对批量导入+去重+配对、20 文件并行 hash 唯一性、同内容不同文件名 hash 一致

## 已通过测试发现并修复的 bug

1. **`filepath` UNIQUE 约束导致删除后重新导入失败**
   - 原因：软删除后 filepath 记录仍存在，重新插入冲突
   - 修复：条件唯一索引 `WHERE is_deleted = 0`
   - 迁移：`migrations/002_fix_filepath_unique.sql`

2. **`get_stats_filtered` 空表 SUM 返回 NULL**
   - 原因：`SUM(CASE WHEN ...)` 无匹配行时返回 NULL
   - 修复：`COALESCE(..., 0)`

## 添加新测试规范

1. **单元测试**：模块底部 `#[cfg(test)] mod tests { ... }`
2. **集成测试**：`tests/` 目录新建文件
3. **命名**：`test_{函数名}_{场景}` 或 `test_{场景描述}`
4. **测试数据**：`setup()` 创建内存数据库，测试间隔离
5. **临时文件**：`std::env::temp_dir()/photolens_*/`，测试后清理
6. **性能测试**：`Instant::now()` 计时，必须用 `--release` 运行
7. **错误验证**：用 `Result::is_err()` 而非 `unwrap()`

## 常见问题

### 测试编译失败
```bash
cargo clean && cargo test
```

### 测试数据残留
```bash
# Windows
Remove-Item -Recurse -Force $env:TEMP\photolens_*
# Linux/macOS
rm -rf /tmp/photolens_*
```

### 性能测试数据不准
必须用 release 模式：`cargo test --release`

---

## 合入前检查清单（硬门禁）

**任何代码变更在提交/合入前，必须全部通过。不通过 → 不准合入。**

### 自动检查

```bash
# 1. 全部 Rust 测试通过
cd src-tauri && cargo test
```

```bash
# 2. 前端类型检查通过
npx tsc --noEmit
```

### 人工检查

- [ ] **新增代码有测试** — 新函数/新分支必须有对应测试 case
- [ ] **测试名称描述了行为** — `test_<函数>_<场景>` 格式，读名字就知道测什么
- [ ] **无 skip/ignore 的失败测试** — 如果有，要么修复要么删除
- [ ] **核心路径手动验证过** — 启动应用，走一遍 happy path

### 完整检查命令（一键）

```bash
cd src-tauri && cargo test && cd .. && npx tsc --noEmit && echo "=== 全部通过 ==="
```

### 检查失败怎么办

| 失败类型 | 处理方式 |
|----------|----------|
| 已有测试失败 | 🔴 立即修复，不准绕过 |
| 新代码缺少测试 | 🔴 补上测试后再合入 |
| 类型检查失败 | 🔴 修复类型错误 |
| 手动验证发现问题 | 🔴 修复后重新验证 |

**没有例外。** 即使是"就改了一行"也要跑测试。一行代码也能引入 bug。
