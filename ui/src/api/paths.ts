import { isMac } from "./webview";

/** 当前平台的路径分隔符：mac 是 `/`，Windows 是 `\`。 */
export const pathSeparator = isMac ? "/" : "\\";

/**
 * 用给定分隔符拼接路径段（空段跳过）。只做字符串拼接，不解析 `..`，不补起始根路径。
 *
 * 供界面中「根目录 + 子目录」的场景使用：这类字符串最终都要交给 Rust 侧 `open` /
 * `reveal`，分隔符错误时在 macOS 上会得到**名字中携带反斜杠的无效路径**。
 */
export function joinWith(separator: string, ...parts: string[]): string {
  return parts.filter((part) => part.length > 0).join(separator);
}

/** 按当前平台的分隔符拼路径段。 */
export function joinPath(...parts: string[]): string {
  return joinWith(pathSeparator, ...parts);
}
