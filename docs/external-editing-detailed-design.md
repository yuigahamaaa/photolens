# 外部修图版本图谱详细设计

## 1. 用户工作流

完整工作流：

```text
打开项目
  -> 人像/造型识别分组
  -> 单人/合照分组浏览
  -> 评分筛选
  -> 选出准备修图照片
  -> 进入修图工作台
  -> 从当前版本打开 A/B/C
  -> 外部软件导出
  -> PhotoLens 自动记录新版本
  -> 可继续打开下一个软件
  -> 可回退到任意半成品重新修
  -> 标记最终稿
  -> 批量导出成片
```

## 2. 前端详细设计

### 2.1 页面入口

入口建议放在三处：

- Gallery 页面照片详情。
- 人像/造型组页面。
- 筛选后的 selected 列表。

按钮：

- `开始修图`
- `继续修图`
- `查看版本`
- `标记最终稿`

### 2.2 修图工作台布局

建议使用右侧面板或全屏工作台，不要塞进太小的 modal。

```text
┌──────────────────────────────────────────────┐
│ 顶部：照片名 / 当前版本 / workflow 状态       │
├───────────────────┬──────────────────────────┤
│ 左侧大预览         │ 右侧版本工作台             │
│ - 当前版本图像     │ - 当前 branch              │
│ - 原图/版本切换    │ - 外部软件按钮 A/B/C        │
│ - 星级/拒绝/保留   │ - 等待导出状态              │
│                   │ - 版本树/时间线             │
│                   │ - 候选文件确认              │
└───────────────────┴──────────────────────────┘
```

### 2.3 版本工作台组件

建议新增：

```text
src/components/editing/EditWorkspace.tsx
src/components/editing/VersionGraph.tsx
src/components/editing/VersionNodeCard.tsx
src/components/editing/EditAppLauncher.tsx
src/components/editing/EditSessionBanner.tsx
src/components/editing/CandidatePickerModal.tsx
src/components/editing/BranchSwitcher.tsx
```

### 2.4 版本节点状态

版本节点 UI 状态：

- `Root`：原图。
- `Current`：当前工作版本。
- `Final`：最终稿。
- `Branch Head`：当前分支最新版本。
- `Missing Source`：外部源文件缺失，但托管文件存在。
- `Missing Managed`：托管文件缺失，需要修复。

### 2.5 外部软件按钮

按钮示例：

```text
[用 Photoshop 打开] [用 Lightroom 打开] [用 Topaz 打开] [更多...]
```

点击后：

1. 前端调用 `start_edit_session(photoId, appName, inputVersionId?)`。
2. 后端返回 session。
3. UI 出现 banner：

```text
正在等待 Photoshop 导出结果...
[手动选择导出文件] [取消等待]
```

### 2.6 候选文件确认

当 watcher 找到多个候选时弹窗：

```text
检测到多个可能的导出文件

候选 1: DSC0001-2.jpg
时间: 21:03:22
大小: 8.4MB
匹配原因: 文件名相似、时间匹配、hash 不同

候选 2: DSC0001-copy.jpg
...

[关联为新版本] [忽略]
```

### 2.7 回退与分支交互

用户在版本节点上可以：

- `设为当前版本`
- `从这里继续修`
- `标记最终稿`
- `导出此版本`
- `删除关联`
- `备注`

推荐语义：

- `设为当前版本`：只是切换 current pointer。
- `从这里继续修`：如果该版本不是当前 branch head，则创建新 branch。
- `标记最终稿`：设置 `is_final = 1`。

### 2.8 workflow 状态

照片状态建议出现在照片卡片和详情中：

```text
未处理 / 已分组 / 已筛选 / 修图中 / 已出片 / 已淘汰
```

前端可用标签：

- `selected`
- `editing`
- `final`
- `rejected`

## 3. 后端详细设计

### 3.1 新增 Tauri commands

#### get_version_graph

```rust
get_version_graph(photo_id: i64) -> VersionGraphDto
```

返回：

```ts
interface VersionGraphDto {
  original_photo_id: number;
  current_version_id: number | null;
  branches: EditBranch[];
  versions: PhotoVersionNode[];
}
```

#### start_edit_session

```rust
start_edit_session(
  photo_id: i64,
  app_name: String,
  input_version_id: Option<i64>,
) -> EditSessionDto
```

行为：

1. 解析输入版本。
2. 如果 `input_version_id` 为空，使用 `photos.current_version_id`。
3. 如果没有 current version，则使用原图 `photos.filepath`。
4. 创建 session。
5. 调用系统命令打开外部软件。
6. 返回 session。

#### complete_edit_session

```rust
complete_edit_session(
  session_id: i64,
  exported_file_path: String,
) -> PhotoVersionNode
```

行为：

1. 检查 session 是否 open。
2. 等待文件稳定。
3. 计算 hash。
4. 复制托管快照。
5. 创建版本节点。
6. 更新 branch head。
7. 更新 `photos.current_version_id`。
8. 设置 session completed。

#### cancel_edit_session

```rust
cancel_edit_session(session_id: i64) -> ()
```

#### checkout_version

```rust
checkout_version(photo_id: i64, version_id: Option<i64>) -> ()
```

`version_id = null` 表示切回原图。

#### create_branch_from_version

```rust
create_branch_from_version(
  photo_id: i64,
  version_id: Option<i64>,
  branch_name: Option<String>,
) -> EditBranchDto
```

#### mark_version_final

```rust
mark_version_final(version_id: i64, is_final: bool) -> ()
```

#### list_open_edit_sessions

```rust
list_open_edit_sessions(project_id: i64) -> Vec<EditSessionDto>
```

用于应用重启后恢复 UI。

#### link_candidate_to_session

```rust
link_candidate_to_session(candidate_id: i64) -> PhotoVersionNode
```

## 4. 数据库详细设计

### 4.1 版本节点字段定义

`photo_versions` 建议最终字段：

```sql
id INTEGER PRIMARY KEY AUTOINCREMENT
original_photo_id INTEGER NOT NULL
parent_version_id INTEGER
branch_id INTEGER
version_number INTEGER NOT NULL
file_path TEXT NOT NULL              -- 保持兼容，建议存 managed_path
file_name TEXT NOT NULL
managed_path TEXT
source_path TEXT
source_app TEXT
source_session_id INTEGER
file_size INTEGER
hash TEXT
status TEXT DEFAULT 'active'
is_final BOOLEAN DEFAULT 0
note TEXT
created_at DATETIME DEFAULT CURRENT_TIMESTAMP
```

字段语义：

- `file_path`：兼容旧代码，可等同于 `managed_path`。
- `managed_path`：PhotoLens 托管快照路径。
- `source_path`：外部软件导出的原始路径。
- `parent_version_id`：从哪个版本继续修。
- `branch_id`：属于哪条修图路线。
- `status`：
  - `active`
  - `archived`
  - `missing`
  - `deleted`

### 4.2 version_number 规则

现有 `version_number` 仍可保留，但不能表达分支层级。建议：

- 同一 `original_photo_id` 下全局递增。
- 不再用文件名里的 `-1/-2` 作为唯一真相。
- 文件名版本号只作为匹配辅助。

### 4.3 branch head 更新规则

创建新版本时：

```text
new.parent_version_id = input_version_id
new.branch_id = session.branch_id
branch.head_version_id = new.id
photos.current_version_id = new.id
```

### 4.4 回退规则

`checkout_version` 只更新指针，不删除版本：

```sql
UPDATE photos SET current_version_id = ? WHERE id = ?;
```

如果用户从旧版本继续修，则创建分支：

```text
branch.created_from_version_id = selected_version_id
branch.head_version_id = selected_version_id
```

## 5. 文件系统详细设计

### 5.1 托管目录

推荐：

```text
{project_folder}/.photolens/edits/{photo_id}/{branch_id}/
```

示例：

```text
.photolens/edits/42/3/v007_photoshop_a1b2c3d4.jpg
```

### 5.2 文件名规则

```text
v{version_number:03}_{app_slug}_{hash8}.{ext}
```

规则：

- app_slug 只保留 `[a-z0-9_-]`。
- hash8 取 BLAKE3 前 8 位。
- 如果扩展名缺失，尝试从 MIME/图片解码推断。

### 5.3 原图保护

永远不修改 `photos.filepath` 指向的原图。

### 5.4 外部导出文件处理

初版策略：

- 复制，不移动。
- 数据库记录 `source_path`。
- 托管副本作为 `file_path/managed_path`。

后续可支持：

- 导出目录自动清理。
- 托管目录体积统计。
- 缺失文件修复。

## 6. watcher 和候选匹配

### 6.1 watcher 输出事件

watcher 不直接创建版本，而是输出：

```rust
ExportCandidate {
  path: PathBuf,
  file_name: String,
  file_size: i64,
  hash: Option<String>,
  created_or_modified_at: i64,
}
```

### 6.2 匹配 open session

对所有 open session 打分：

| 条件 | 分数 |
|---|---:|
| 文件时间晚于 session.started_at | +30 |
| 文件在 session.watch_dirs | +20 |
| stem 与 expected_stem 相似 | +20 |
| hash 不同于 input hash | +20 |
| 扩展名是支持图片 | +10 |
| 文件尺寸大于 0 且稳定 | +10 |
| source_app 已知且目录匹配 | +5 |

自动完成规则：

- 最高分 >= 70。
- 与第二名差距 >= 20。
- 只有一个 open session 或只有一个明显候选。

否则：

- 写入 `edit_candidates`。
- 前端弹确认。

### 6.3 session 超时

建议 30 分钟未完成时状态变为：

```text
needs_manual_link
```

前端显示：

```text
没有自动检测到导出文件，请手动选择导出结果。
```

## 7. 与现有功能的关系

### 7.1 与评分筛选

评分属于照片本身或版本？

建议：

- `photos.rating` 保留为原片筛选评分。
- 后续可新增 `photo_versions.rating` 表示版本评分。

初版只用 `photos.rating`。

### 7.2 与软删除

不要直接删除版本文件。

建议：

- 照片 soft delete：隐藏整张照片及其版本。
- 版本 archive：隐藏某个版本节点。
- 物理删除托管文件放到后续“清理存储”功能。

### 7.3 与人像/造型分类

识别分类负责把照片组织成组；修图版本图谱只绑定 `photo_id`。

合照或单人照都可以有版本图谱。

## 8. 前端服务接口

新增：

```ts
export interface PhotoVersionNode {
  id: number;
  original_photo_id: number;
  parent_version_id: number | null;
  branch_id: number | null;
  version_number: number;
  file_path: string;
  file_name: string;
  managed_path: string | null;
  source_path: string | null;
  source_app: string | null;
  file_size: number | null;
  hash: string | null;
  status: string;
  is_final: boolean;
  note: string | null;
  created_at: string;
}

export interface EditSession {
  id: number;
  project_id: number;
  original_photo_id: number;
  input_version_id: number | null;
  branch_id: number | null;
  target_app: string;
  input_path: string;
  status: string;
  started_at: string;
  ended_at: string | null;
  detected_version_id: number | null;
}
```

服务：

```ts
editingService.getVersionGraph(photoId)
editingService.startEditSession(photoId, appName, inputVersionId?)
editingService.completeEditSession(sessionId, exportedFilePath)
editingService.cancelEditSession(sessionId)
editingService.checkoutVersion(photoId, versionId)
editingService.createBranchFromVersion(photoId, versionId, name?)
editingService.markVersionFinal(versionId, isFinal)
editingService.listOpenEditSessions(projectId)
editingService.onEditSessionCompleted(callback)
editingService.onEditCandidateDetected(callback)
```

## 9. 错误处理设计

### 9.1 外部软件启动失败

session 不创建或创建后立即 failed。前端提示：

```text
无法启动 Photoshop，请检查软件路径设置。
```

### 9.2 导出文件与输入 hash 相同

认为没有产生新版本。前端提示：

```text
检测到导出文件与输入版本相同，未创建新版本。
```

### 9.3 托管快照复制失败

session 状态：

```text
failed
```

保留 candidate，允许重试。

### 9.4 应用重启

启动时查询 open session：

- 如果导出文件已候选，继续提示确认。
- 如果没有候选，显示“待手动关联/取消”。

## 10. 最小可行版本范围

MVP 必须包含：

- `parent_version_id`
- `current_version_id`
- `edit_sessions`
- 手动完成 session
- 托管快照
- 版本图谱查询
- checkout
- 从旧版本创建新分支

MVP 可以暂缓：

- 自动候选打分。
- 多候选确认。
- 复杂图形版版本树。
- 版本评分。
- 托管文件清理。

这样即使没有安装真实外部软件，也可以用“手动选择导出文件”完整验证核心闭环。

