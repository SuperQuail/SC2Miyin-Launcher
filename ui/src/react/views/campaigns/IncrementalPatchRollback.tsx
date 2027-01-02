import { useEffect, useState } from "react";

import { api } from "../../../api/bridge";
import type { IncrementalPatchBackup } from "../../../api/types";
import { useCommand } from "../../lib/useCommand";
import { usePermissionGate } from "../../state/usePermission";
import { Button, Sheet } from "../../ui";

export function IncrementalPatchRollback({ slot, variantId, disabled, active, refresh, notify, label = "回退版本" }: {
  label?: string;
  slot: string;
  variantId: string;
  disabled: boolean;
  active: boolean;
  refresh: () => void;
  notify: (kind: "success" | "error", text: string) => void;
}) {
  const permission = usePermissionGate();
  const [open, setOpen] = useState(false);
  const [backups, setBackups] = useState<IncrementalPatchBackup[]>([]);
  const list = useCommand(() => api.listIncrementalPatchBackups(slot, variantId), {
    onDone: (items) => setBackups(items.filter((item) => item.can_rollback)),
  });
  const load = list.run;
  useEffect(() => { void load(); }, [load, slot, variantId]);
  const rollback = useCommand(async (backup: IncrementalPatchBackup) => {
    await permission.run(() => api.rollbackIncrementalPatch(slot, variantId, backup.id), {
      op: "rollback_incremental_patch", args: { slot, variantId, backupId: backup.id },
    });
    setOpen(false);
    refresh();
    notify("success", `已回退到 ${backup.from_version}。`);
  }, { onError: (error) => notify("error", error) });

  if (!open && !list.error && !backups.length) return null;
  return (
    <>
      <Button variant="text" disabled={disabled} onClick={() => { setOpen(true); void list.run(); }}>
        {label}
      </Button>
      {open && (
        <Sheet
          title={label}
          onClose={() => setOpen(false)}
          dismissOnBackdrop={!rollback.loading}
          actions={<Button disabled={rollback.loading} onClick={() => setOpen(false)}>关闭</Button>}
        >
          {list.loading ? <p className="sheet__text" role="status">正在读取备份…</p> : list.error ? (
            <p className="sheet__text" role="alert">无法读取备份：{list.error}</p>
          ) : backups.length === 0 ? <p className="sheet__text">当前版本没有可用的回退备份。</p> : (
            <>
              <p className="sheet__text">回退会恢复更新前的文件，并移除该次更新新增的文件。</p>
              {active && <p className="sheet__text">请先退出星际争霸 II 游戏及战役的独立外置启动器。恢复后此 Mod 仍会启用，当前版本会保留。</p>}
              <ul className="plist">
                {backups.map((backup) => (
                  <li key={backup.id} className="pitem">
                    <span className="pitem__name">{backup.to_version} → {backup.from_version}</span>
                    <Button variant="outline" disabled={disabled || rollback.loading} onClick={() => void rollback.run(backup)}>
                      回退到 {backup.from_version}
                    </Button>
                  </li>
                ))}
              </ul>
            </>
          )}
        </Sheet>
      )}
    </>
  );
}
