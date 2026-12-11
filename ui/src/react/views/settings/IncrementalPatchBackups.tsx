import { useEffect, useState } from "react";

import { formatBytes } from "../../../api/art";
import { api } from "../../../api/bridge";
import type { IncrementalPatchBackup } from "../../../api/types";
import { useCommand } from "../../lib/useCommand";
import { usePermissionGate } from "../../state/usePermission";
import { Button, Sheet } from "../../ui";

export function IncrementalPatchBackups({ busy, notify }: {
  busy: boolean;
  notify: (kind: "success" | "error", text: string) => void;
}) {
  const permission = usePermissionGate();
  const [backups, setBackups] = useState<IncrementalPatchBackup[]>([]);
  const [confirming, setConfirming] = useState<IncrementalPatchBackup | null>(null);
  const list = useCommand(() => api.listIncrementalPatchBackups(), { onDone: setBackups });
  const { run: reload } = list;
  useEffect(() => { void reload(); }, [reload]);

  const remove = useCommand(async (backup: IncrementalPatchBackup) => {
    const { slot, variant_id: variantId, id: backupId } = backup;
    await permission.run(() => api.deleteIncrementalPatchBackup(slot, variantId, backupId), {
      op: "delete_incremental_patch_backup",
      args: { slot, variantId, backupId },
    });
    setConfirming(null);
    notify("success", "已删除增量补丁备份。");
    await reload();
  }, { onError: (error) => notify("error", error) });

  const totalBytes = backups.reduce((sum, backup) => sum + backup.size_bytes, 0);
  return (
    <section className="card panel">
      <header className="panel__head">
        <h3 className="panel__title">增量补丁备份</h3>
        {backups.length > 0 && <span className="tag">{backups.length} 份 · {formatBytes(totalBytes)}</span>}
      </header>
      {list.loading ? <p className="hint" role="status">正在读取备份…</p> : list.error ? (
        <>
          <p className="hint" role="alert">无法读取备份：{list.error}</p>
          <Button disabled={busy} onClick={() => void reload()}>重新读取</Button>
        </>
      ) : backups.length === 0 ? <p className="hint">暂无增量补丁备份。</p> : (
        <ul className="plist">
          {backups.map((backup) => (
            <li key={JSON.stringify([backup.slot, backup.variant_id, backup.id])} className="pitem">
              <span className="pitem__name">{backup.variant_name} · {backup.from_version} → {backup.to_version}</span>
              <span className="tag">{formatBytes(backup.size_bytes)}</span>
              <Button
                disabled={busy || remove.loading}
                aria-label={`删除「${backup.variant_name}」${backup.from_version} → ${backup.to_version}的备份`}
                onClick={() => setConfirming(backup)}
              >删除备份</Button>
            </li>
          ))}
        </ul>
      )}
      {confirming && (
        <Sheet
          title="删除版本备份？"
          dismissOnBackdrop={!remove.loading}
          onClose={() => setConfirming(null)}
          actions={(
            <>
              <Button disabled={remove.loading} onClick={() => setConfirming(null)}>取消</Button>
              <Button variant="primary" loading={remove.loading} disabled={busy} onClick={() => void remove.run(confirming)}>
                删除备份
              </Button>
            </>
          )}
        >
          <p className="sheet__text">
            删除后将无法通过此备份将「{confirming.variant_name}」从 {confirming.to_version} 回退到 {confirming.from_version}。
          </p>
        </Sheet>
      )}
    </section>
  );
}
