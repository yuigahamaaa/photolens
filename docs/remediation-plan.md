# PhotoLens 项目整改方案与执行文档

本文档基于 2026-06-04 对当前工作树的代码审查结果整理，目标是把“能跑但实现偏草率”的功能整理成可维护、可验证、可迭代的工程状态。

## 0. 当前结论

项目整体不是完全不可用，后端已有较多 Rust 单测，核心数据结构也有雏形。但现在风险集中在几个地方：

- 版本链功能依赖路径猜测和 `projects.description` 字段，容易静默失效。
- 文件监听只处理一种事件，真实编辑软件导出流程可能漏识别。
- 文件写入稳定性判断过于乐观，可能记录未写完的文件。
- 版本记录替换不是事务操作，失败时可能丢记录。
- 文件 stem 匹配逻辑散落且不可靠。
- 大文件 hash 是导入性能瓶颈，测试也已经暴露出阈值失败。
- 工作区混入 `node_modules`、`dist`、`.claude` 等生成或本地配置改动，后续开发前需要先清理边界。

## 1. 你应该先怎么做

### 第一步：保护当前现场

当前工作树有很多未提交改动，其中既有源码，也有生成物和本地配置。先不要直接 `git reset` 或删除文件。

建议先执行：

```bash
git status --short
git diff -- src src-tauri package.json package-lock.json
```

如果这些改动都是你要保留的开发成果，先创建一个临时保护提交或分支：

```bash
git switch -c codex/review-cleanup-safety
git add src src-tauri package.json package-lock.json docs
git commit -m "checkpoint before remediation"
```

如果你不想提交，也至少保存 diff：

```bash
git diff > /tmp/photolens-before-remediation.diff
```

### 第二步：清理不该参与源码审查的文件

当前 `node_modules` 和 `dist` 出现在 git 状态里，这会污染每次审查和提交。建议检查 `.gitignore`，确保至少包含：

```gitignore
node_modules/
dist/
src-tauri/target/
.DS_Store
```

如果这些文件已经被 git 跟踪，需要用 `git rm --cached` 解除跟踪，不删除本地文件：

```bash
git rm -r --cached node_modules dist
git add .gitignore
git commit -m "chore: ignore generated files"
```

注意：执行前先确认 `dist` 不是你有意发布的构建产物。

### 第三步：恢复可验证环境

当前环境里 `npm` 命令不可用，所以前端构建没有验证成功。你需要先确认 Node.js/npm 是否正确安装或进入正确 shell。

```bash
node -v
npm -v
```

如果本机没有 npm，安装 Node.js LTS 后再跑：

```bash
npm install
npm run build
```

Rust 侧目前可以跑：

```bash
cd src-tauri
cargo test
```

已知现象：`tests/edge_and_perf.rs::test_perf_hash_large_file` 在当前机器上失败，50MB hash 实测约 778ms，测试断言要求小于 500ms。

## 2. 整改路线图

建议按 P0、P1、P2 三个阶段做。不要一口气重构所有模块，先让高风险链路可靠，再处理性能和体验。

## P0：版本链可靠性修复

目标：让“外部软件导出图片后自动关联版本”在常见目录结构和保存方式下稳定工作。

### P0-1. 给项目增加明确 folder_path

现状问题：

- `src-tauri/src/commands/version.rs` 里用 `projects.description` 当项目路径。
- watcher 回调里用导出文件路径的父目录反推出项目目录。
- 如果用户使用自定义导出目录，或导出目录层级变化，版本关联会失败。

建议改法：

1. 新增迁移 `src-tauri/migrations/005_project_folder_path.sql`：

```sql
ALTER TABLE projects ADD COLUMN folder_path TEXT;
CREATE INDEX IF NOT EXISTS idx_projects_folder_path ON projects(folder_path);
```

2. 更新 `src-tauri/src/db/schema.rs`，加入迁移 005。
3. 更新项目创建/打开逻辑，把真实文件夹路径写入 `folder_path`，不要塞进 `description`。
4. 更新 `start_export_watcher`：
   - 通过 `project_id` 查询 `folder_path`。
   - 构建 watcher 回调时直接捕获 `project_id`。
   - 回调内不要再从 `path.parent().parent()` 推断项目。

验收：

- 项目目录下 `export/DSC0001-1.jpg` 可以自动关联。
- 自定义导出目录 `/any/path/exports/DSC0001-1.jpg` 也可以自动关联到当前启动监听的项目。
- description 只作为描述，不影响版本链。

### P0-2. 修复文件监听事件覆盖

现状问题：

`src-tauri/src/core/export_watcher.rs` 只处理：

```rust
EventKind::Create(CreateKind::File)
```

很多软件导出时会：

- 写临时文件再 rename。
- 覆盖已有文件。
- 触发 modify 而不是 create。

建议改法：

1. 监听 `Create`、`Modify`、`Modify(Name)` 等事件。
2. 对每个事件里的最终 path 做统一处理。
3. 用一个短时间去重缓存，避免同一文件被重复处理多次。

建议引入内部函数：

```rust
fn should_process_event(event: &Event) -> bool
fn collect_candidate_paths(event: Event) -> Vec<PathBuf>
```

验收：

- 新建文件触发关联。
- 覆盖已有 `DSC0001-1.jpg` 会更新版本记录。
- 临时文件 rename 成 `DSC0001-2.jpg` 会触发关联。

### P0-3. 修复文件稳定性判断

现状问题：

`wait_for_file_stable` 超时后返回 `true`，这意味着即使文件还在写，也会继续计算 hash 并入库。

建议改法：

- 超时返回 `false`。
- watcher 收到 `false` 时不入库，记录 warn，并可以延迟重试一次。
- 稳定判断至少检查两次连续相同 size，且 size 大于 0。

验收：

- 仍在写入的大文件不会被提前入库。
- 写完后再次触发或重试会入库。

### P0-4. 版本记录替换改为事务/upsert

现状问题：

同版本号不同内容时，当前逻辑先删旧记录，再插新记录。插入失败时版本链会丢失该版本。

建议改法：

在 `src-tauri/src/db/version_repo.rs` 增加方法：

```rust
pub fn upsert_version_by_number(...)
```

实现策略：

- 优先用事务包裹查询和更新。
- 如果 `(original_photo_id, version_number)` 已存在，就更新 `file_path/file_name/source_app/file_size/hash`。
- 如果不存在，则插入。

建议给 `photo_versions` 增加唯一索引：

```sql
CREATE UNIQUE INDEX IF NOT EXISTS idx_versions_original_number
ON photo_versions(original_photo_id, version_number);
```

验收：

- 同版本号重复导出不会丢记录。
- 插入失败不会删除原有记录。
- 路径唯一和版本号唯一约束都能被测试覆盖。

## P1：路径和 stem 匹配模型整理

目标：把文件名匹配从“SQL 字符串替换”改成明确、可复用、可测试的模型。

### P1-1. 给 photos 增加 normalized_stem

现状问题：

`find_original_by_stem` 使用大量 `REPLACE(filename, '.jpg', '')`，逻辑难维护，也不覆盖所有大小写和扩展形式。

建议改法：

1. 新增迁移：

```sql
ALTER TABLE photos ADD COLUMN normalized_stem TEXT;
CREATE INDEX IF NOT EXISTS idx_photos_project_stem
ON photos(project_id, normalized_stem)
WHERE is_deleted = 0;
```

2. 导入照片时用统一 Rust 函数生成 stem：

```rust
let normalized_stem = strip_extension(filename).to_lowercase();
```

3. 版本文件解析出的 stem 也做相同 normalize。
4. `find_original_by_stem` 改为：

```sql
WHERE project_id = ?1
  AND is_deleted = 0
  AND normalized_stem = ?2
ORDER BY CASE file_type WHEN 'jpg' THEN 0 WHEN 'raw' THEN 1 ELSE 2 END
LIMIT 1
```

验收：

- `DSC0001.JPG`、`DSC0001.jpg`、`DSC0001.ARW` 可以匹配同一个 stem。
- stem 中间包含 `.jpg` 字符串时不会被误处理。
- 中文、日文、空格、括号文件名测试通过。

### P1-2. 补齐版本链集成测试

建议新增或扩展测试文件：

- `src-tauri/tests/version_chain.rs`

至少覆盖：

- 项目默认 export 目录自动关联。
- 自定义 export 目录自动关联。
- 同版本号覆盖更新。
- 文件未稳定时不入库。
- rename 保存模式。
- stem 大小写和特殊字符匹配。

## P2：导入性能和测试稳定性

目标：降低大图库导入卡顿，并让性能测试不再因为机器波动误报。

### P2-1. 优化导入去重策略

现状问题：

`process_file` 每个文件都先计算完整 BLAKE3 hash，然后才由调用方判断是否入库。对 RAW 文件和大批量导入很贵。

建议改法：

分两层判断：

1. 快速判断：
   - filepath
   - file_size
   - modified time
2. 必要时再 hash：
   - 路径变了但内容可能重复。
   - 用户要求强去重。
   - 首次导入。

建议给 `photos` 增加字段：

```sql
ALTER TABLE photos ADD COLUMN modified_at INTEGER;
```

验收：

- 重复扫描同目录时，大部分文件不重新 hash。
- 首次导入仍能用 hash 去重。
- 删除后重新导入行为保持当前预期。

### P2-2. 调整性能测试策略

现状问题：

`test_perf_hash_large_file` 写死 50MB hash 小于 500ms，在不同机器或负载下容易失败。

建议改法：

- 把硬阈值测试改为 `#[ignore]` 的 benchmark 型测试。
- 或者改成更宽松的 sanity check，例如小于 3000ms。
- 把性能数据打印保留，用于人工观察趋势。

推荐：

```rust
#[test]
#[ignore = "performance benchmark depends on local disk speed"]
fn bench_hash_large_file() { ... }
```

日常 CI 跑：

```bash
cargo test
```

需要性能观测时跑：

```bash
cargo test bench_hash_large_file -- --ignored --nocapture
```

## P3：前端状态和交互补强

目标：避免监听泄漏和用户误解。

### P3-1. 修复 VersionPanel 事件监听泄漏

现状问题：

`versionService.onVersionLinked(...).then(...)` 是异步注册。组件卸载后 promise 才 resolve 时，unlisten 可能来不及执行。

建议改法：

```tsx
useEffect(() => {
  if (!visible) return;
  let cancelled = false;
  let cleanupFns: Array<() => void> = [];

  versionService.onVersionLinked(...).then((fn) => {
    if (cancelled) fn();
    else cleanupFns.push(fn);
  });

  return () => {
    cancelled = true;
    cleanupFns.forEach((fn) => fn());
  };
}, [visible, photoId, loadVersions]);
```

验收：

- 快速打开/关闭照片详情不会重复弹出多条“新版本已关联”消息。
- React dev 模式下不会出现监听相关 warning。

### P3-2. 增加版本链失败反馈

现在很多 watcher 失败只是 log，用户不知道为什么没有关联。

建议：

- watcher 发现文件名不符合规则时不提示。
- 找不到原图时发一个轻量事件到前端，显示到设置或版本面板的状态区。
- 文件未稳定、hash 失败、数据库插入失败时显示错误状态。

## 3. 推荐提交顺序

建议拆成小提交，避免一个巨大的重构提交难以回滚。

1. `chore: ignore generated files`
2. `db: add project folder path`
3. `fix: bind export watcher to project id`
4. `fix: handle export watcher modify and rename events`
5. `fix: avoid linking unstable export files`
6. `db: upsert photo versions atomically`
7. `db: add normalized photo stem`
8. `test: cover version chain watcher flows`
9. `perf: avoid unnecessary hash on repeated imports`
10. `test: make hash benchmark opt-in`
11. `fix: cleanup frontend event listeners`

## 4. 每次改完怎么验收

### 后端基础验证

```bash
cd src-tauri
cargo fmt
cargo test
```

### 前端验证

```bash
npm install
npm run build
```

### 手动功能验证

1. 创建或打开一个项目。
2. 导入 `DSC0001.JPG` 和/或 `DSC0001.ARW`。
3. 在项目目录创建 `export/DSC0001-1.jpg`。
4. 打开照片详情，确认版本链出现 V1。
5. 覆盖 `DSC0001-1.jpg`，确认版本记录更新而不是重复。
6. 创建 `DSC0001-2.jpg`，确认出现 V2。
7. 设置自定义导出目录，重复 3-6。

## 5. 判断完成的标准

可以认为本轮整改完成，当满足：

- `cargo test` 通过，性能 benchmark 不再阻塞日常测试。
- `npm run build` 通过。
- 默认导出目录和自定义导出目录都能自动关联版本。
- 覆盖保存、rename 保存、新建保存都能被识别。
- 文件未写完不会入库。
- 同版本号更新不会丢旧记录。
- 项目路径不再依赖 `description`。
- `git status --short` 只显示你明确要提交的源码和文档改动。

## 6. 如果你让我继续落地

建议下一步从 P0 开始，我会按下面顺序实施：

1. 清理 `.gitignore` 和生成物跟踪状态，但不会删除本地文件。
2. 增加项目 `folder_path` 迁移和读写逻辑。
3. 重写 watcher 绑定项目的逻辑。
4. 修复文件事件和稳定性判断。
5. 增加版本 upsert 和测试。

这一组改动最直接影响“功能是否靠谱”，收益最大。
