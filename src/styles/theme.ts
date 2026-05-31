/**
 * PhotoLens — "Ink & Light" Darkroom Theme
 *
 * Deep ink-black backgrounds with warm amber accents.
 * Inspired by the photographic darkroom process.
 */

export const colors = {
  bgPage: "#0a0a0c",
  bgContent: "#111114",
  bgCard: "#161619",
  bgThumbnail: "#0d0d10",

  bgSidebarStart: "#0c0c0f",
  bgSidebarEnd: "#0a0a0c",
  bgHeader: "#111114",

  border: "#1f1f24",
  borderCard: "#222228",

  primary: "#d4a853",
  primaryHover: "#e4bc6a",
  primaryMuted: "rgba(212, 168, 83, 0.12)",
  primaryDefault: "#d4a853",

  textPrimary: "#e8e4dc",
  textSecondary: "#8a8680",
  textTertiary: "#6b6760",
  textMuted: "#4a4740",
  textLight: "#c8c4bc",

  statRaw: "#d4a853",
  statJpg: "#6ba3d6",
  statEdited: "#7ab87a",
  statPaired: "#9b8ec4",

  success: "#7ab87a",
  error: "#d45c5c",
  warning: "#d4a853",
} as const;

export const cardStyle = {
  background: colors.bgCard,
  border: `1px solid ${colors.borderCard}`,
  borderRadius: 10,
};

export const statCardStyle = {
  background: "rgba(212, 168, 83, 0.06)",
  borderRadius: 10,
  padding: "14px 18px",
  border: "1px solid rgba(212, 168, 83, 0.10)",
};

export const pageContainerStyle = {
  height: "100%",
  background: colors.bgPage,
};

export const sidebarStyle = {
  background: colors.bgSidebarStart,
  borderRight: `1px solid ${colors.border}`,
};

export const headerStyle = {
  padding: "0 20px",
  background: colors.bgHeader,
  display: "flex" as const,
  alignItems: "center" as const,
  justifyContent: "space-between" as const,
  boxShadow: "0 1px 0 0 rgba(255,255,255,0.03)",
  borderBottom: `1px solid ${colors.border}`,
  height: 48,
};

export const contentStyle = {
  margin: 12,
  padding: 20,
  background: colors.bgContent,
  borderRadius: 10,
  minHeight: 360,
  border: `1px solid ${colors.border}`,
  display: "flex" as const,
  flexDirection: "column" as const,
  overflow: "hidden",
};

export const openFolderCardStyle = {
  background: "rgba(212, 168, 83, 0.04)",
  border: "1px dashed rgba(212, 168, 83, 0.25)",
  borderRadius: 12,
  marginBottom: 24,
  textAlign: "center" as const,
  cursor: "pointer" as const,
};
