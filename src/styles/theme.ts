/**
 * PhotoLens 主题常量
 *
 * 集中管理所有颜色和常用样式，避免硬编码散落在各组件中。
 * 后续支持多主题时，只需在此文件扩展即可。
 */

// ─── 基础色板 ───
export const colors = {
  // 背景层级（从深到浅）
  bgPage: "#0f0f23",
  bgContent: "#16162a",
  bgCard: "#1e1e36",
  bgThumbnail: "#12122a",

  // 侧边栏
  bgSidebarStart: "#0f0f23",
  bgSidebarEnd: "#1a1a2e",
  bgHeader: "#1a1a2e",

  // 边框
  border: "#2a2a3e",
  borderCard: "#2a2a4a",

  // 主题色
  primary: "#ff6b9d",
  primaryDefault: "#1677ff",

  // 文字
  textPrimary: "#e0e0e0",
  textSecondary: "#999",
  textTertiary: "#888",
  textMuted: "#666",
  textLight: "#ccc",

  // 统计卡片色
  statRaw: "#faad14",
  statJpg: "#1890ff",
  statEdited: "#52c41a",
  statPaired: "#722ed1",

  // 操作色
  error: "#ff4d4f",
} as const;

// ─── 常用样式对象（避免组件内重复创建） ───
export const cardStyle = {
  background: colors.bgCard,
  border: `1px solid ${colors.borderCard}`,
};

export const statCardStyle = {
  background: "rgba(255, 107, 157, 0.08)",
  borderRadius: 12,
  padding: "16px 20px",
  border: "1px solid rgba(255, 107, 157, 0.15)",
};

export const pageContainerStyle = {
  minHeight: "100vh",
  background: colors.bgPage,
};

export const sidebarStyle = {
  background: `linear-gradient(180deg, ${colors.bgSidebarStart} 0%, ${colors.bgSidebarEnd} 100%)`,
  borderRight: `1px solid ${colors.border}`,
};

export const headerStyle = {
  padding: "0 24px",
  background: colors.bgHeader,
  display: "flex" as const,
  alignItems: "center" as const,
  justifyContent: "space-between" as const,
  boxShadow: "0 1px 4px rgba(0,0,0,0.3)",
  borderBottom: `1px solid ${colors.border}`,
};

export const contentStyle = {
  margin: 16,
  padding: 24,
  background: colors.bgContent,
  borderRadius: 8,
  minHeight: 360,
  border: `1px solid ${colors.border}`,
  display: "flex" as const,
  flexDirection: "column" as const,
  overflow: "hidden",
};

export const openFolderCardStyle = {
  background: "rgba(255, 107, 157, 0.08)",
  border: "1px dashed rgba(255, 107, 157, 0.4)",
  borderRadius: 12,
  marginBottom: 24,
  textAlign: "center" as const,
  cursor: "pointer" as const,
};
