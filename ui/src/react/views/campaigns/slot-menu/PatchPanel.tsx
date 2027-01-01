import { packageGroups, verifyGroup, VolumeInfo, type PackageGroup } from "../../../lib/volumes";
import { createPortal } from "react-dom";
import { useEffect, useState, type ReactNode } from "react";

import { api } from "../../../../api/bridge";
import { errorText } from "../../../../api/errors";
import type { BoundPatch, Composition } from "../../../../api/types";
import { useModDrop } from "../../../lib/packageDrop";
import { useImportProgress } from "../../../state/useImportProgress";
import { usePermissionGate } from "../../../state/usePermission";
import { Button, Sheet } from "../../../ui";
import { fileName } from "../../install/installRow";
import { ImportProgressBar } from "../../install/ImportProgressBar";
import type { CampaignsHost } from "../host";
import { importOverlay, reapplyHint } from "../PatchTarget";
import { PasswordSheet } from "../PasswordSheet";
import { DeletePatchSheet } from "./DeletePatchSheet";
import { PatchEditSheet } from "./PatchEditSheet";
import { PatchConflicts } from "./PatchConflicts";
import "./patch-panel.css";

interface Props {
  slot: string;
  variant: string;
  host?: CampaignsHost;
  notify: (kind: "info" | "success" | "error", text: string) => void;
}

export function PatchPanel(props: Props) {
  // 切换改版时丢弃旧列表、密码框和未提交的优先级。
  return <VariantPatches key={props.slot + "/" + props.variant} {...props} />;
}

function VariantPatches({ slot, variant, host, notify }: Props) {
  const permission = usePermissionGate();
  const [patches, setPatches] = useState<BoundPatch[]>([]);
  const [available, setAvailable] = useState<BoundPatch[]>([]);
  const [composition, setComposition] = useState<Composition | null>(null);
  const [editing, setEditing] = useState<BoundPatch | null>(null);
  const [removing, setRemoving] = useState<BoundPatch | null>(null);
  const [choosing, setChoosing] = useState(false);
  const [group, setGroup] = useState<PackageGroup>();
  const [locked, setLocked] = useState<{ path: string; wrong: boolean } | null>(null);
  const [busy, setBusy] = useState(true);
  const [installing, setInstalling] = useState(false);
  const importProgress = useImportProgress();
  const current = host?.slots.find((item) => item.slug === slot);
  const active = current?.enabled_variants?.includes(variant) ?? (current ? current.active === variant : undefined);
  const name = current?.variants.find((item) => item.id === variant)?.name ?? variant;

  async function loadPatches() {
    try {
      const [bound, other] = await Promise.all([api.listBindings(slot, variant), api.listAvailablePatches(slot, variant)]);
      setPatches(bound);
      setAvailable(other);
      setComposition(null);
      setComposition(bound.some((item) => item.enabled) ? await api.previewComposition(slot, variant) : null);
    } catch (error) {
      notify("error", errorText(error));
    }
  }

  useEffect(() => {
    void loadPatches().finally(() => setBusy(false));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [slot, variant]);

  async function guard(action: () => Promise<unknown>, message?: string) {
    if (busy) return;
    setBusy(true);
    try {
      if (await action() === false) return;
      await loadPatches();
      if (message) notify("success", message);
    } catch (error) {
      notify("error", errorText(error));
    } finally {
      setBusy(false);
    }
  }

  function configure(patchId: string, enabled: boolean | null, priority: number | null) {
    void guard(() => permission.run(() => api.configurePatch(slot, variant, patchId, enabled, priority), {
      op: "configure_patch", args: { slot, variant, patchId, enabled, priority },
    }));
  }

  function attach(item: BoundPatch, add: boolean) {
    setChoosing(false);
    setRemoving(null);
    void guard(() => permission.run(
      () => add ? api.bindPatch(slot, variant, item.id) : api.unbindPatch(slot, variant, item.id),
      { op: add ? "bind_patch" : "unbind_patch", args: { slot, variant, patchId: item.id } },
    ), "已" + (add ? "启用" : "移除") + "补丁「" + item.name + "」");
  }

  function pick(kind: "file" | "folder", path?: string, password: string | null = null) {
    setChoosing(false);
    return guard(async () => {
      const input = path ?? await api.pickModSource(kind);
      if (!input) return false;
      const [pack] = await packageGroups([input]);
      setGroup(pack);
      if (pack.error) throw new Error(pack.error);
      const source = pack.path;
      if (kind === "file" && !/\.sc2mod$/i.test(source)) {
        // 后端预检一次列包即可排除增量包并识别是否需要密码。
        const { inspection } = await api.prepareImport(source, "campaign", password);
        if (inspection.needs_password) {
          setLocked({ path: source, wrong: password !== null });
          return false;
        }
        const broken = inspection.issues?.find(issue => issue.level === "broken");
        if (pack.stamp && broken) throw new Error(broken.message);
      }
      setLocked(null);
      await verifyGroup(pack);
      setInstalling(true);
      importProgress.reset();
      try {
        await importOverlay(permission, source, password, slot, variant);
        importProgress.settle("done");
      } catch (error) {
        importProgress.settle("failed");
        throw error;
      } finally {
        setInstalling(false);
      }
      setGroup(undefined);
    }, "补丁已导入并为当前 Mod 启用");
  }

  useModDrop({
    kind: "patch", name,
    blocked: busy || host?.busy ? "当前操作还未完成，请稍后再拖入补丁。" : undefined,
    accept: (source) => void pick("file", source),
  });

  return (
    <section className="patches">
      <div className="patches__head">
        <h3 className="patches__title">补丁<span className="patches__count">{patches.length}</span></h3>
        <Button variant="primary" loading={busy} onClick={() => setChoosing(true)}>导入补丁</Button>
      </div>
      <p className="ve-drop-tip">
        可直接拖入一个补丁压缩包、文件夹或 .SC2Mod 文件。导入后仅对此 Mod 自动启用。
      </p>
      <VolumeInfo group={group} busy={busy} retryLabel="重新检测并导入" retry={() => void pick("file", group?.path)} />
      {active && <p className="patch-panel__note">{reapplyHint}</p>}
      {composition && <PatchConflicts composition={composition} />}
      {patches.length ? (
        <ul className="plist">
          {patches.map((item) => (
            <li key={item.id} className={"pitem" + (item.enabled ? "" : " pitem--off")}>
              <input className="pitem__check" type="checkbox" checked={item.enabled} disabled={busy}
                aria-label={"启用 " + item.name} onChange={(event) => configure(item.id, event.target.checked, null)} />
              <span className="pitem__name" title={item.id}>
                {item.name}{item.file_overlay && " · 逐文件覆盖"}
              </span>
              <label className="pitem__priority">
                优先级
                <input type="number" className="pitem__input" defaultValue={item.priority}
                  disabled={busy} title="数值越大，覆盖优先级越高"
                  onKeyDown={(event) => {
                    if (event.key === "Enter") event.currentTarget.blur();
                    if (event.key === "Escape") event.currentTarget.value = String(item.priority);
                  }}
                  onBlur={({ currentTarget }) => {
                    const priority = currentTarget.valueAsNumber;
                    currentTarget.value = String(item.priority);
                    if (Number.isSafeInteger(priority) && priority !== item.priority) configure(item.id, null, priority);
                  }}
                  key={item.priority}
                />
              </label>
              <Button disabled={busy} onClick={() => setEditing(item)}>重命名</Button>
              <Button disabled={busy} onClick={() => setRemoving(item)}>移除</Button>
            </li>
          ))}
        </ul>
      ) : !busy && <p className="patches__empty">暂无补丁</p>}

      {createPortal(<>
        {choosing && (
          <Sheet title="导入补丁" onClose={() => setChoosing(false)} actions={<Button onClick={() => setChoosing(false)}>取消</Button>}>
            <p className="sheet__text">选择来源，或拖入一个补丁。只为「{name}」启用。</p>
            <p className="sheet__text">逐文件覆盖补丁需要对应的展开地图或模组。未涉及的文件会保留。</p>
            <div className="patch-panel__sources">
              <Button variant="tonal" onClick={() => void pick("file")}>压缩包或 .SC2Mod 文件</Button>
              <Button variant="outline" onClick={() => void pick("folder")}>文件夹</Button>
            </div>
            {available.length > 0 && <>
              <h4>从补丁库选择</h4>
              <ul className="patch-panel__available">
                {available.map((item) => (
                  <li key={item.id}>
                    <span>{item.name}{item.id !== item.name && "（" + item.id + "）"}{item.file_overlay && " · 逐文件覆盖"}{item.matched && " · 依赖匹配"}</span>
                    <Button onClick={() => attach(item, true)}>启用</Button>
                  </li>
                ))}
              </ul>
            </>}
          </Sheet>
        )}
        {locked && <PasswordSheet source={fileName(locked.path)} wrong={locked.wrong}
          onCancel={() => setLocked(null)} onSubmit={(password) => pick("file", locked.path, password)} />}
        {editing && <PatchEditSheet patch={editing} notify={notify} onSaved={loadPatches} onClose={() => setEditing(null)} />}
        {removing && <DeletePatchSheet patch={removing} onClose={() => setRemoving(null)} onConfirm={() => attach(removing, false)} />}
      </>, document.body) as unknown as ReactNode}

      {(installing || importProgress.outcome !== null) && (
        <div className="global-progress-rail">
          <ImportProgressBar
            stage={importProgress.stage}
            percent={importProgress.percent}
            files={importProgress.files}
            totalFiles={importProgress.totalFiles}
            bytes={importProgress.bytes}
            outcome={importProgress.outcome}
            label="正在安装补丁"
            titleDone="补丁安装完成"
            titleFailed="补丁安装失败"
          />
        </div>
      )}
    </section>
  );
}
