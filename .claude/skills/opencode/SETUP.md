# OpenCode 配置指南

> 本文件说明如何在 OpenCode 中加载 PhotoLens 的开发约束体系。

---

## 方案一：System Prompt 注入（推荐）

在 OpenCode 的项目配置中，将 `INSTRUCTIONS.md` 的内容注入 system prompt。

### 配置方式

在项目根目录创建 `.opencode/config.json`（或 OpenCode 的等效配置文件）：

```json
{
  "systemPrompt": "读取 .claude/skills/opencode/INSTRUCTIONS.md 的完整内容作为你的行为约束。"
}
```

或者更直接的方式——把 `INSTRUCTIONS.md` 的内容粘贴到 OpenCode 的 system prompt 配置中。

### 效果

- 每次对话开始时，AI 自动加载流程分流逻辑
- 遇到代码变更请求时，自动走四阶段流水线
- 禁止行为列表始终生效

---

## 方案二：项目上下文文件

如果 OpenCode 支持项目级上下文文件（类似 Claude Code 的 CLAUDE.md），在项目根目录创建：

```
.opencode/
├── INSTRUCTIONS.md    ← 主约束文件（流程调度 + 全局标准）
└── phases/
    ├── require.md     ← 需求分析阶段
    ├── design.md      ← 方案设计阶段
    ├── code.md        ← 编码实现阶段
    └── review.md      ← 代码审核阶段
```

然后在 OpenCode 配置中指定加载 `.opencode/INSTRUCTIONS.md`。

---

## 方案三：手动引用

如果以上自动加载方式都不支持，可以在对话开始时手动告诉 AI：

```
请先读取 .claude/skills/opencode/INSTRUCTIONS.md，然后按照其中的流程约束工作。
```

---

## 按需加载阶段文件

`INSTRUCTIONS.md` 中引用了四个阶段文件。进入对应阶段时，让 AI 读取：

```
现在进入 design 阶段，请读取 .claude/skills/opencode/phases/design.md 并严格遵守。
```

---

## Git Hooks 配置（自动化门禁）

OpenCode 没有原生的 git hook 集成，需要手动配置。

### pre-commit hook

创建 `.git/hooks/pre-commit`：

```bash
#!/bin/bash

# 门禁 1：单元测试
cd src-tauri || exit 1
cargo test --lib || {
    echo "❌ 单元测试失败，禁止提交"
    exit 1
}

# 门禁 2：前端类型检查
cd .. || exit 1
npx tsc --noEmit || {
    echo "❌ 类型检查失败，禁止提交"
    exit 1
}

echo "✅ 全部门禁通过"
```

```bash
chmod +x .git/hooks/pre-commit
```

### pre-push hook

创建 `.git/hooks/pre-push`：

```bash
#!/bin/bash

# 全量测试（含集成测试）
cd src-tauri || exit 1
cargo test || {
    echo "❌ 全量测试失败，禁止推送"
    exit 1
}

echo "✅ 全量测试通过"
```

---

## 与 Claude Code 版本的差异

| 维度 | Claude Code | OpenCode |
|------|------------|----------|
| 约束加载 | `Skill()` 工具自动注入 | 需手动配置 system prompt |
| 阶段路由 | TRIGGER/SKIP 自动判断 | 依赖 AI 理解 INSTRUCTIONS.md 中的分流逻辑 |
| 门禁强制 | git hook + AI 双重强制 | git hook 外部强制，AI 侧靠提示词约束 |
| 多 Agent | 原生并行 spawn | 串行角色切换 |
| 成本 | Claude API（较贵） | DeepSeek API（便宜 10-50x） |

---

## DeepSeek 适配建议

DeepSeek v4 Flash 的特点：
- 擅长遵循结构化指令
- 推理能力不如 Claude Opus，但性价比极高
- 长上下文理解能力好

使用建议：
1. **INSTRUCTIONS.md 保持精简**——DeepSeek 对长 system prompt 的遵循度随长度衰减
2. **阶段文件按需加载**——不要一次性把所有阶段文件都塞进去
3. **复杂架构决策人工兜底**——design 阶段的方案对比，DeepSeek 可能深度不够，建议人工审核
4. **code 阶段效果最好**——DeepSeek 擅长按方案写代码，编码阶段是它的强项
5. **review 阶段要谨慎**——DeepSeek 的安全审查能力不如 Claude，安全敏感的代码人工复核
