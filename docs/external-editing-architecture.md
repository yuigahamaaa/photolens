# 外部修图版本图谱架构设计

## 1. 背景

PhotoLens 的目标工作流不是单纯管理照片文件，而是覆盖摄影师从导入、分类、筛选、评分，到外部软件修图、回退、分支、最终交付的完整过程。

当前项目已经具备：

- 项目制图库。
- 评分、筛选、软删除。
- 人脸分类基础能力。
- `photo_versions` 版本记录雏形。
- 导出目录 watcher。
- `open_with` 外部软件打开能力。

但当前版本链仍是线性列表，无法表达真实修图流程：

```text
原图 -> A导出 -> B导出 -> A导出 -> C导出
              └─ 回退到 B 的半成品后重新修 -> C导出
```

所以新的核心能力应定义为：

> PhotoLens 维护外部修图过程中的“当前工作版本指针”和“版本图谱”，外部软件只负责编辑和导出文件。

## 2. 设计目标

### 2.1 用户目标

用户希望：

- 先用识别分类功能把项目照片分成若干组。
- 在组内筛选、评分、软删除。
- 从满意照片开始修图。
- 使用多个外部软件 A/B/C 循环处理。
- 每次打开外部软件时，默认打开“当前已经修到一半的版本”。
- 外部软件导出后，PhotoLens 自动建立新版本。
- 可以回退到任意半成品，并从该版本重新开始修。
- 可以保留多条修图路线，而不是覆盖旧成果。
- 最终标记满意版本为成片。

### 2.2 系统目标

系统需要做到：

- 版本不是线性列表，而是可分支的 DAG/树。
- 每个原图有一个或多个 branch。
- 每个 branch 有当前 head。
- 每张照片有当前工作版本。
- 每次外部软件打开都创建 edit session。
- watcher 或手动选择导出文件后完成 edit session。
- 导出文件被复制为托管快照，避免外部目录清理导致历史丢失。
- 自动匹配失败时可以人工确认。
- 所有状态可恢复、可测试、可追踪。

## 3. 核心概念

### 3.1 Original Photo

原始导入照片，对应当前 `photos` 表记录。它是版本图谱的根。

### 3.2 Photo Version

一次外部编辑产生的图像快照。包括：

- 输入来自哪个版本。
- 由哪个软件产生。
- 文件 hash。
- 托管快照路径。
- 外部原始导出路径。
- 所属 branch。
- 是否为 final。

### 3.3 Edit Branch

一条修图路线。

例如：

```text
Branch main: 原图 -> V1 -> V2 -> V3
Branch alt1:        V1 -> V4 -> V5
```

### 3.4 Current Version Pointer

当前工作版本指针。用户点击“用 B 打开”时，PhotoLens 打开的不是原图，而是当前版本指针对应的文件。

### 3.5 Edit Session

一次“从某个版本打开外部软件并等待导出”的操作。

生命周期：

```text
open -> detected/export_selected -> completed
open -> timeout -> needs_manual_link
open -> cancelled
```

### 3.6 Managed Snapshot

PhotoLens 将外部软件导出的文件复制到自己管理的版本目录。数据库主路径指向托管快照，而不是外部软件导出目录。

推荐路径：

```text
{project_folder}/.photolens/edits/{photo_id}/{branch_id}/v{seq}_{app}_{hash8}.{ext}
```

## 4. 目标架构

```mermaid
flowchart LR
  User["用户"]
  UI["前端版本工作台"]
  Cmd["Tauri Commands"]
  Session["Edit Session Service"]
  Watcher["Export Watcher"]
  Repo["Version Repository"]
  FS["Managed Snapshot Store"]
  DB["SQLite"]
  App["外部软件 A/B/C"]

  User --> UI
  UI --> Cmd
  Cmd --> Session
  Session --> Repo
  Repo --> DB
  Session --> App
  App --> Watcher
  Watcher --> Session
  Session --> FS
  FS --> Repo
```

## 5. 数据模型概览

### 5.1 photos 扩展

```sql
ALTER TABLE photos ADD COLUMN current_version_id INTEGER;
ALTER TABLE photos ADD COLUMN workflow_status TEXT DEFAULT 'imported';
```

`workflow_status` 建议值：

- `imported`
- `grouped`
- `selected`
- `editing`
- `final`
- `rejected`

### 5.2 photo_versions 扩展

```sql
ALTER TABLE photo_versions ADD COLUMN parent_version_id INTEGER;
ALTER TABLE photo_versions ADD COLUMN branch_id INTEGER;
ALTER TABLE photo_versions ADD COLUMN source_session_id INTEGER;
ALTER TABLE photo_versions ADD COLUMN managed_path TEXT;
ALTER TABLE photo_versions ADD COLUMN source_path TEXT;
ALTER TABLE photo_versions ADD COLUMN status TEXT DEFAULT 'active';
ALTER TABLE photo_versions ADD COLUMN is_final BOOLEAN DEFAULT 0;
ALTER TABLE photo_versions ADD COLUMN note TEXT;
```

### 5.3 edit_branches

```sql
CREATE TABLE edit_branches (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    original_photo_id INTEGER NOT NULL,
    name TEXT,
    head_version_id INTEGER,
    created_from_version_id INTEGER,
    is_default BOOLEAN DEFAULT 0,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (original_photo_id) REFERENCES photos(id) ON DELETE CASCADE,
    FOREIGN KEY (head_version_id) REFERENCES photo_versions(id) ON DELETE SET NULL,
    FOREIGN KEY (created_from_version_id) REFERENCES photo_versions(id) ON DELETE SET NULL
);
```

### 5.4 edit_sessions

```sql
CREATE TABLE edit_sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id INTEGER NOT NULL,
    original_photo_id INTEGER NOT NULL,
    input_version_id INTEGER,
    branch_id INTEGER,
    target_app TEXT NOT NULL,
    input_path TEXT NOT NULL,
    expected_stem TEXT,
    watch_dirs TEXT,
    started_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    ended_at DATETIME,
    status TEXT DEFAULT 'open',
    detected_version_id INTEGER,
    error_message TEXT,
    FOREIGN KEY (original_photo_id) REFERENCES photos(id) ON DELETE CASCADE,
    FOREIGN KEY (input_version_id) REFERENCES photo_versions(id) ON DELETE SET NULL,
    FOREIGN KEY (branch_id) REFERENCES edit_branches(id) ON DELETE SET NULL,
    FOREIGN KEY (detected_version_id) REFERENCES photo_versions(id) ON DELETE SET NULL
);
```

### 5.5 edit_candidates

用于 watcher 检测到多个候选文件时让用户确认。

```sql
CREATE TABLE edit_candidates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL,
    file_path TEXT NOT NULL,
    file_name TEXT NOT NULL,
    file_size INTEGER,
    hash TEXT,
    score REAL DEFAULT 0,
    reason TEXT,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (session_id) REFERENCES edit_sessions(id) ON DELETE CASCADE
);
```

## 6. 服务边界

### 6.1 VersionRepository

负责：

- 创建版本。
- 查询版本图谱。
- 更新 branch head。
- 设置 current version。
- 标记 final。
- 查询候选。

不负责：

- 启动外部软件。
- watcher 事件处理。
- 文件复制。

### 6.2 EditSessionService

负责：

- 创建 edit session。
- 根据 current version 计算 input path。
- 启动外部软件。
- 接收 watcher 候选。
- 完成 session。
- 创建托管快照。
- 生成新版本节点。

### 6.3 SnapshotStore

负责：

- 生成托管快照路径。
- 复制导出文件。
- 计算 hash。
- 避免同名覆盖。

### 6.4 ExportWatcher

负责：

- 监听导出目录。
- 等待文件稳定。
- 将新文件事件提交给 EditSessionService。

不负责：

- 直接写版本记录。
- 自己判断最终归属。

## 7. 关键流程

### 7.1 从当前版本打开外部软件

```mermaid
sequenceDiagram
  participant UI
  participant Cmd
  participant Session
  participant Repo
  participant App

  UI->>Cmd: start_edit_session(photo_id, app)
  Cmd->>Repo: resolve_current_input(photo_id)
  Repo-->>Cmd: input_path, input_version_id, branch_id
  Cmd->>Session: create session
  Session->>App: open input_path
  Session-->>UI: session_id
```

### 7.2 watcher 自动完成 session

```mermaid
sequenceDiagram
  participant App
  participant Watcher
  participant Session
  participant Snapshot
  participant Repo
  participant UI

  App->>Watcher: export file
  Watcher->>Session: candidate file
  Session->>Session: score candidate
  Session->>Snapshot: copy to managed path
  Snapshot-->>Session: managed_path, hash
  Session->>Repo: create version node
  Repo->>Repo: update branch head/current_version
  Session-->>UI: edit-session-completed
```

### 7.3 回退后重新修图

```mermaid
flowchart TD
  V0["原图"]
  V1["V1 A"]
  V2["V2 B"]
  V3["V3 A"]
  V4["V4 C"]
  B1["新分支 from V2"]
  V5["V5 C"]

  V0 --> V1 --> V2 --> V3 --> V4
  V2 --> B1 --> V5
```

操作：

1. 用户选中 V2。
2. 点击“从此版本继续”。
3. 系统创建新 branch。
4. 将 current version 设置为 V2。
5. 下一次打开外部软件时输入 V2。
6. 新导出版本挂到新 branch。

## 8. 前端架构

### 8.1 版本工作台

在照片详情或修图模式中增加版本工作台：

- 当前工作版本。
- 当前 branch。
- 版本图谱。
- 外部软件快捷按钮 A/B/C。
- 等待导出状态。
- 候选文件确认。
- 回退/继续修/标记最终稿。

### 8.2 版本节点信息

每个版本节点展示：

- 缩略图。
- 软件来源。
- 创建时间。
- 文件大小。
- 是否 final。
- 是否当前版本。
- 分支名。

### 8.3 合照/分类工作流衔接

修图版本图谱不依赖识别类型。单人照、合照都可以进入同样的修图版本流。

前置工作流：

```text
识别分组 -> 评分筛选 -> selected -> editing -> final
```

## 9. 风险与策略

### 9.1 外部软件导出路径不可控

策略：

- 支持项目默认导出目录。
- 支持用户自定义导出目录。
- 支持手动选择导出文件完成 session。

### 9.2 外部软件覆盖同名文件

策略：

- watcher 检测 hash 变化。
- 每次完成 session 都复制托管快照。
- 托管路径永不覆盖。

### 9.3 多个候选文件

策略：

- 文件时间晚于 session started_at。
- stem 相似。
- hash 不同于输入。
- 文件扩展名支持。
- 分数最高且唯一时自动完成。
- 否则前端弹出候选确认。

### 9.4 用户忘记从 PhotoLens 打开软件

策略：

- watcher 可记录未绑定候选。
- 前端提供“关联到当前照片/版本”入口。

### 9.5 大文件复制和 hash 成本

策略：

- 在后台任务中复制和 hash。
- UI 显示处理中状态。
- 初版可同步完成，后续再优化。

## 10. 推荐实施阶段

### Stage 1: 版本树基础

- 扩展 schema。
- 支持 parent_version_id。
- 支持 current_version_id。
- 支持 get_version_graph。
- 支持 checkout_version。

### Stage 2: edit session

- start_edit_session。
- complete_edit_session。
- 手动选择导出文件完成 session。
- 托管快照。

### Stage 3: watcher 自动完成

- watcher 不再直接写 version。
- watcher 将候选交给 session service。
- 候选打分和确认。

### Stage 4: 前端版本工作台

- 当前版本显示。
- 版本图谱。
- 外部软件按钮。
- 候选确认弹窗。
- 回退和分支。

### Stage 5: 最终稿和批量导出

- mark_version_final。
- export_final。
- 批量导出 selected/final。

