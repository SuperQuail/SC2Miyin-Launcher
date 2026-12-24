import { invoke } from "@tauri-apps/api/core";
import { api } from "../../api/bridge";
import { formatBytes } from "../../api/art";
import { Button } from "../ui";

export interface PackageGroup {
  path: string;
  count: number;
  bytes: number;
  stamp: string;
  error: string | null;
}

export function packageGroups(paths: string[]): Promise<PackageGroup[]> {
  if ("__TAURI_INTERNALS__" in window) return invoke("package_groups", { paths });
  return Promise.resolve(paths.map(path => ({ path, count: 0, bytes: 0, stamp: "", error: null })));
}

export async function verifyGroup(group?: PackageGroup) {
  if (!group?.stamp) return;
  const [now] = await packageGroups([group.path]);
  if (now.error) throw new Error(now.error);
  if (now.stamp !== group.stamp) throw new Error("分卷已变动，请重新检测。");
}

export function VolumeInfo({ group, retry, busy, status, retryLabel = "重新检测" }: {
  group?: PackageGroup; retry: () => void; busy: boolean; status?: string; retryLabel?: string;
}) {
  if (!group?.stamp && !group?.error) return null;
  const folder = group.path.replace(/[\\/][^\\/]+$/, "");
  return <div className="ve-drop-tip" style={{ overflowWrap: "anywhere" }}>
    分卷 · 已找到 {group.count} 卷 · {formatBytes(group.bytes)} · {group.error || status || "已识别"}
    <Button variant="text" disabled={busy} onClick={retry}>{retryLabel}</Button>
    <Button variant="text" onClick={() => void api.revealPath(folder.length === 2 ? folder + "\\" : folder)}>打开所在文件夹</Button>
  </div>;
}
