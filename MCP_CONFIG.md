# MCP 配置说明

## 目录

- [MCP 配置结构](#mcp-配置结构)
- [为什么是 JSON 配置而不是 CLI？](#为什么是-json-配置而不是-cli)
- [OpenCode 配置](#opencode-配置)
- [会话持久化与后台进程](#会话持久化与后台进程)

---

## MCP 配置结构

MCP（Model Context Protocol）采用 JSON 配置格式，结构如下：

```json
{
  "mcpServers": {
    "server-name": {
      "command": "node",
      "args": [
        "/path/to/mcp-server.js",
        "--config",
        "/path/to/config.json"
      ]
    }
  }
}
```

**字段说明**：
- `mcpServers`: 服务器配置对象，key 为服务器名称
- `command`: 启动命令（如 `node`、`python` 等）
- `args`: 命令参数列表

---

## 为什么是 JSON 配置而不是 CLI？

### 设计原因

| 维度 | JSON 配置 | CLI 方式 | 为什么选 JSON |
|------|----------|----------|---------------|
| **结构化** | ✅ 键值对清晰 | ❌ 需约定参数顺序/长字符串 | 嵌套配置、多服务器场景更易读 |
| **持久性** | ✅ 文件可版本控制 | ❌ 命令难以归档 | 便于团队共享、环境迁移 |
| **可读性** | ✅ 支持注释、字段名自解释 | ❌ 参数名与值不直观 | 新手也能看懂每个配置的含义 |
| **完整性** | ✅ 一次性加载所有配置 | ❌ 需分多次启动/传入 | 复杂配置不易遗漏 |

### 场景对比

**多服务器场景（JSON）**：
```json
{
  "mcpServers": {
    "filesystem": { "command": "node", "args": ["fs-mcp.js"] },
    "github": { "command": "python", "args": ["github-mcp.py"] },
    "browser": { "command": "deno", "args": ["browser-mcp.ts"] }
  }
}
```

**多服务器场景（等效 CLI）**：
```bash
# 你需要记住这个长命令，或者每次复制粘贴
claude mcp add \
  --name filesystem \
  --command node \
  --args fs-mcp.js && \
claude mcp add \
  --name github \
  --command python \
  --args github-mcp.py && \
claude mcp add \
  --name browser \
  --command deno \
  --args browser-mcp.ts
```

JSON 配置更适合作为**"基础设施级"**的持久化方式。

---

## OpenCode 配置

### OpenCode 是什么

OpenCode 是基于 DeepSeek API 的 AI 编程助手（性价比更高，成本为 Claude 的 1/10-1/50）。

### 本项目的 OpenCode 约束体系

项目已预置 OpenCode 的开发流程约束，位于：

```
.claude/skills/opencode/
├── INSTRUCTIONS.md       # 主流程调度
├── SETUP.md             # 配置指南
└── phases/              # 四阶段详细约束
    ├── require.md       # 需求分析
    ├── design.md        # 方案设计
    ├── code.md          # 编码实现
    └── review.md        # 代码审核
```

### 在 OpenCode 中加载

在 OpenCode 项目配置中，将 `INSTRUCTIONS.md` 内容注入 system prompt：

```
请先读取 .claude/skills/opencode/INSTRUCTIONS.md，然后按照其中的四阶段流程约束工作。
```

### 与 Claude Code 的差异

| 维度 | Claude Code | OpenCode |
|------|------------|----------|
| 约束加载 | `Skill()` 工具自动注入 | 需手动配置 system prompt |
| 阶段路由 | TRIGGER/SKIP 自动判断 | 依赖 AI 理解 INSTRUCTIONS.md |
| 成本 | Claude API | DeepSeek API（便宜 10-50x）|

---

## 会话持久化与后台进程

### 核心问题：切换会话、暂停继续，会有后台进程保持持久连接吗？

**答案**：是，但需要理解 Trae 的进程管理模型。

### Trae 进程模型

```
┌─────────────────────────────────────────────────┐
│     Trae IDE 进程（主进程）                     │
│  ┌───────────────────────────────────────────┐  │
│  │  Session 1（当前会话）                   │  │
│  │  └── MCP Servers（子进程）               │  │
│  │       ├── ssh-remote mcp server          │  │
│  │       ├── browser mcp server             │  │
│  │       └── filesystem mcp server          │  │
│  └───────────────────────────────────────────┘  │
│  ┌───────────────────────────────────────────┐  │
│  │  Session 2（暂停的会话）                  │  │
│  │  └── MCP Servers（休眠中？保持？）       │  │
│  └───────────────────────────────────────────┘  │
└─────────────────────────────────────────────────┘
```

### 实际行为（基于 Trae 的设计）

| 操作 | MCP 进程状态 |
|------|--------------|
| 打开新会话 | 启动新的 MCP 子进程 |
| 切换会话 | 当前会话的 MCP 保持运行，另一个会话的 MCP 也保持 |
| 暂停/继续 | **不会杀掉 MCP 进程**，继续复用 |
| 关闭 Trae IDE | **所有 MCP 子进程都会终止** |

### 证据

在你的环境中可以看到：
```
/Users/wanghaizhi/.trae-cn/mcps/
├── s_myagent-15154805/
├── s_photoManager-5dccd5d5/
└── s_ssh-tool-17142348/
```

每个会话有独立的 MCP 状态目录。

### 长任务的执行

如果 MCP 内部启动了后台任务（如文件监听、后台扫描）：

- **MCP 服务器内部自己保持任务**：只要 MCP 进程没被终止，任务继续执行
- **切换会话时**：如果 MCP 进程被复用，则任务继续
- **完全关闭 Trae 后重新打开**：MCP 进程被重启，任务需要重新开始

---

## 总结

1. **MCP 用 JSON**：这是 MCP 协议的标准配置格式，适合结构化持久化
2. **OpenCode**：本项目已预置完整的 OpenCode 约束体系，按 `SETUP.md` 配置即可
3. **会话持久化**：不重启 Trae 的情况下，MCP 后台进程保持；关闭 Trae 则全部终止
