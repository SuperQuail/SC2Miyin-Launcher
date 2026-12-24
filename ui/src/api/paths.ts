import { isMac } from "./webview";

/** 当前平台的路径分隔符：mac 是 `/`，Windows 是 `\`。 */
export const pathSeparator = isMac ? "/" : "\\";

/**
 * 用给定分隔符拼路径段（空段跳过）。只拼字符串，不解析 `..`、不补开头的根。
 *
 * 给界面里那几处「根目录 + 子目录」用：这类字符串最后都要交给 Rust 侧去 `open` /
 * `reveal`，分隔符错了在 mac 上就是一个**名字里带反斜杠的不存在路径**。
 */
export function joinWith(separator: string, ...parts: string[]): string {
  return parts.filter((part) => part.length > 0).join(separator);
}

/** 按当前平台的分隔符拼路径段。 */
export function joinPath(...parts: string[]): string {
  return joinWith(pathSeparator, ...parts);
}
