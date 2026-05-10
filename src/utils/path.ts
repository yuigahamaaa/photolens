/**
 * 路径校验工具
 *
 * 防止目录遍历攻击和敏感路径访问
 */

/** 不安全的路径模式 */
const UNSAFE_PATTERNS = [
  /\.\./,         // 目录遍历
  /^~/,           // shell 展开
  /\0/,           // null 字节注入
];

/** 敏感系统目录前缀 */
const SENSITIVE_PREFIXES = [
  "/etc",
  "/proc",
  "/sys",
  "C:\\Windows",
  "C:\\Program Files",
];

/**
 * 校验用户输入的文件路径是否安全
 * @returns true 表示安全，false 表示有风险
 */
export function isPathSafe(path: string): boolean {
  if (!path || !path.trim()) return false;

  // 检查不安全模式
  if (UNSAFE_PATTERNS.some((p) => p.test(path))) return false;

  // 检查敏感目录（Windows 路径统一转小写比较）
  const normalized = path.replace(/\\/g, "/").toLowerCase();
  if (SENSITIVE_PREFIXES.some((prefix) => normalized.startsWith(prefix.toLowerCase()))) return false;

  return true;
}

/**
 * 校验路径，不安全时抛出错误
 */
export function assertPathSafe(path: string): void {
  if (!isPathSafe(path)) {
    throw new Error(`不安全的路径: ${path}`);
  }
}
