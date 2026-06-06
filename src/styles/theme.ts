/**
 * PhotoLens — Multi-theme Color System
 *
 * dark  — "Ink & Light" Darkroom: deep ink-black + warm amber
 * anime — "Sakura Night": deep indigo + pink/purple accents
 * light — "Clean Studio": white/gray + teal accents
 */

export type ThemeName = "dark" | "anime" | "light";

const darkColors: Record<string, string> = {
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
};

const animeColors = {
  bgPage: "#0e0b1a",
  bgContent: "#151225",
  bgCard: "#1a1730",
  bgThumbnail: "#12101f",

  bgSidebarStart: "#100e1f",
  bgSidebarEnd: "#0e0b1a",
  bgHeader: "#151225",

  border: "#2a2545",
  borderCard: "#302b50",

  primary: "#e06c9f",
  primaryHover: "#f085b3",
  primaryMuted: "rgba(224, 108, 159, 0.12)",
  primaryDefault: "#e06c9f",

  textPrimary: "#e8e4f0",
  textSecondary: "#9590a8",
  textTertiary: "#6e698a",
  textMuted: "#4e4a6a",
  textLight: "#cdc8e0",

  statRaw: "#e06c9f",
  statJpg: "#6ba3d6",
  statEdited: "#7ab87a",
  statPaired: "#b48edb",

  success: "#7ab87a",
  error: "#e05555",
  warning: "#e0a85c",
};

const lightColors = {
  bgPage: "#f5f5f7",
  bgContent: "#ffffff",
  bgCard: "#ffffff",
  bgThumbnail: "#eaeaed",

  bgSidebarStart: "#ffffff",
  bgSidebarEnd: "#f5f5f7",
  bgHeader: "#ffffff",

  border: "#e0e0e4",
  borderCard: "#e8e8ec",

  primary: "#2a9d8f",
  primaryHover: "#3ab5a5",
  primaryMuted: "rgba(42, 157, 143, 0.10)",
  primaryDefault: "#2a9d8f",

  textPrimary: "#1a1a1e",
  textSecondary: "#6b6b70",
  textTertiary: "#9a9aa0",
  textMuted: "#b0b0b8",
  textLight: "#404045",

  statRaw: "#2a9d8f",
  statJpg: "#4a8ec2",
  statEdited: "#5aaa5a",
  statPaired: "#8a7ab8",

  success: "#5aaa5a",
  error: "#d44040",
  warning: "#c89030",
};

const themeMap: Record<ThemeName, typeof darkColors> = {
  dark: darkColors,
  anime: animeColors,
  light: lightColors,
};

type ColorScheme = typeof darkColors;

let _currentTheme: ThemeName = "anime";
let _colors: ColorScheme = themeMap.anime;

export const colors: ColorScheme = new Proxy({} as ColorScheme, {
  get(_, prop) {
    return (_colors as Record<string, unknown>)[prop as string];
  },
});

export function getColors(theme: ThemeName): ColorScheme {
  return themeMap[theme] ?? darkColors;
}

export function applyTheme(theme: ThemeName) {
  _currentTheme = theme;
  _colors = getColors(theme);

  const root = document.documentElement;
  root.setAttribute("data-theme", theme);

  const c = _colors;
  root.style.setProperty("--pl-bg-page", c.bgPage);
  root.style.setProperty("--pl-bg-content", c.bgContent);
  root.style.setProperty("--pl-bg-card", c.bgCard);
  root.style.setProperty("--pl-bg-sidebar", c.bgSidebarStart);
  root.style.setProperty("--pl-bg-thumbnail", c.bgThumbnail);
  root.style.setProperty("--pl-border", c.border);
  root.style.setProperty("--pl-border-card", c.borderCard);
  root.style.setProperty("--pl-primary", c.primary);
  root.style.setProperty("--pl-primary-hover", c.primaryHover);
  root.style.setProperty("--pl-primary-muted", c.primaryMuted);
  root.style.setProperty("--pl-text-primary", c.textPrimary);
  root.style.setProperty("--pl-text-secondary", c.textSecondary);
  root.style.setProperty("--pl-text-tertiary", c.textTertiary);
  root.style.setProperty("--pl-text-muted", c.textMuted);
  root.style.setProperty("--pl-text-light", c.textLight);
  root.style.setProperty("--pl-error", c.error);
}

export function currentThemeName(): ThemeName {
  return _currentTheme;
}

export const cardStyle = {
  get background() { return _colors.bgCard; },
  get border() { return `1px solid ${_colors.borderCard}`; },
  borderRadius: 10,
};

export const statCardStyle = {
  get background() { return `${_colors.primaryMuted}`; },
  borderRadius: 10,
  padding: "14px 18px",
  get border() { return `1px solid ${_colors.primaryMuted}`; },
};

export const pageContainerStyle = {
  height: "100%",
  get background() { return _colors.bgPage; },
};

export const sidebarStyle = {
  get background() { return _colors.bgSidebarStart; },
  get borderRight() { return `1px solid ${_colors.border}`; },
};

export const headerStyle = {
  padding: "0 20px",
  get background() { return _colors.bgHeader; },
  display: "flex" as const,
  alignItems: "center" as const,
  justifyContent: "space-between" as const,
  boxShadow: "0 1px 0 0 rgba(255,255,255,0.03)",
  get borderBottom() { return `1px solid ${_colors.border}`; },
  height: 48,
};

export const contentStyle = {
  margin: 12,
  padding: 20,
  get background() { return _colors.bgContent; },
  borderRadius: 10,
  minHeight: 360,
  get border() { return `1px solid ${_colors.border}`; },
  display: "flex" as const,
  flexDirection: "column" as const,
  overflow: "hidden",
};

export const openFolderCardStyle = {
  get background() { return `${_colors.primaryMuted}`; },
  get border() { return `1px dashed ${_colors.primaryMuted}`; },
  borderRadius: 12,
  marginBottom: 24,
  textAlign: "center" as const,
  cursor: "pointer" as const,
};
