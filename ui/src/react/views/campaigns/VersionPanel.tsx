import { packageGroups, verifyGroup, VolumeInfo, type PackageGroup } from "../../lib/volumes";
import { useEffect, useRef, useState } from "react";

import { formatBytes, formatDate } from "../../../api/art";
import { api } from "../../../api/bridge";
import type { SlotView, Variant, VariantVersions, VersionAction, VersionRow } from "../../../api/types";
import { useModDrop } from "../../lib/packageDrop";
import { useCommand } from "../../lib/useCommand";
import { usePermissionGate } from "../../state/usePermission";
import { Button, Select, Sheet } from "../../ui";
import { PasswordSheet } from "./PasswordSheet";
import { deactivateMod } from "./deactivateMod";
import type { CampaignsHost } from "./host";
import "./variant-editor.css";
import "./version-panel.css";

interface Props {
  slot: SlotView;
  variant: Variant;
  host: CampaignsHost;
  onRemoved: () => void;
  initialPackagePath?: string;
}

interface Pending {
  action: VersionAction;
  title: string;
  message: string;
  confirm: string;
  path?: string;
  password?: string;
}

function label(row: VersionRow) {
  return row.version || row.source || "未标注版本";
}

/** 切换卡片时隔离未完成的查询和确认框。 */
export function VersionPanel(props: Props) {
  return <VersionList key={JSON.stringify([props.slot.slug, props.variant.id])} {...props} />;
}

function VersionList({ slot, variant, host, onRemoved, initialPackagePath }: Props) {
  const permission = usePermissionGate();
  const slug = slot.slug;
  const id = variant.id;
  const enabled = slot.enabled_variants?.includes(id) ?? slot.active === id;
  const [versions, setVersions] = useState<VariantVersions>();
  const [group, setGroup] = useState<PackageGroup>();
  const [pending, setPending] = useState<Pending>();
  const list = useCommand(() => api.listVariantVersions(slug, id), { onDone: setVersions });
  const load = list.run;
  useEffect(() => {
    setPending(undefined);
    void load();
  }, [load, variant.version, variant.imported_at]);

  const [locked, setLocked] = useState<boolean>();
  const preview = useCommand(async (initial?: string, selected?: string, password?: string) => {
    const input = initial ?? await api.pickPackage();
    if (!input || !versions) return;
    const [source] = await packageGroups([input]);
    setGroup(source);
    setPending(undefined);
    if (source.error) throw new Error(source.error);
    const path = source.path;
    if (/\.sc2mod$/i.test(path)) throw new Error("单个 .SC2Mod 文件请在「补丁管理」中导入。");
    setLocked(undefined);
    const info = await (password ? api.previewVariantVersion(slug, id, path, selected, password) : selected ? api.previewVariantVersion(slug, id, path, selected)
      : api.previewVariantVersion(slug, id, path)).catch(error => {
        if (String(error) !== "VERSION_PASSWORD") throw error;
        setLocked(!!password);
      });
    if (!info) return;
    const change = info.incremental
      ? `弥音增量 · 写入 ${info.writes} 项 · 删除 ${info.deletes} 项`
      : `完整包 · ${info.registration_id || "按名称匹配"}`;
    const target = info.name === variant.name ? info.name : `${variant.name}（包名：${info.name}）`;
    setPending({
      action: { kind: "import", preview: info }, path, password,
      title: "导入更新包", confirm: "导入并切换",
      message: `${target} · ${label(versions.current)} → ${info.version}\n${change} · ${formatBytes(info.bytes)}\n当前版本将保留，可随时切回。`,
    });
  }, { onError: (error) => host.notify("error", error) });

  const consumed = useRef<string>();
  const inspect = preview.run;
  useEffect(() => {
    if (!initialPackagePath || !versions || consumed.current === initialPackagePath) return;
    consumed.current = initialPackagePath;
    void inspect(initialPackagePath);
  }, [initialPackagePath, inspect, versions]);

  const deactivate = useCommand(async () => {
    if (!enabled || !versions) return;
    const warnings = await deactivateMod(permission, slug, id, versions.current.id);
    await host.refresh();
    if (warnings?.length) host.notify("info", warnings.join("\n"));
    else host.notify("success", "已停用此 Mod，版本和存档均已保留。");
  }, { onError: (error) => {
    host.notify("error", error);
    host.refresh();
  } });

  const apply = useCommand(async () => {
    if (!pending || !versions) return;
    const { action, path } = pending;
    if (path) await verifyGroup(group);
    const request = { slot: slug, variantId: id, expected: versions.current.id, action, path, ...(pending.password ? { password: pending.password } : {}) };
    const warnings = await permission.run(() => api.manageVariantVersion(request), {
      op: "manage_variant_version", args: request,
    });
    setPending(undefined);
    setGroup(undefined);
    await host.refresh();
    if (action.kind === "delete_last") onRemoved();
    else await load();
    if (warnings?.length) host.notify("info", warnings.join("\n"));
    else host.notify("success", action.kind === "import" ? (enabled ? "更新成功，已保持启用。旧版本仍可切回。" : "已导入更新包并保留原版本。") :
      action.kind === "switch" ? "已切换版本。" : action.kind === "delete_last" ? "已删除整个 Mod。" : "已删除所选版本。");
  }, { onError: (error) => {
    setPending(undefined);
    host.notify("error", error);
    void load();
  } });

  function remove(row: VersionRow) {
    if (!versions) return;
    const current = row === versions.current;
    const replacement = versions.history[0];
    if (current && !replacement) {
      setPending({
        action: { kind: "delete_last" }, title: "删除最后一个版本", confirm: "删除整个 Mod",
        message: `「${variant.name}」仅剩 ${label(row)}。删除最后一个版本等于删除整个 Mod，包括该 Mod 的版本备份。玩家存档将保留。`,
      });
    } else if (current) {
      setPending({
        action: { kind: "delete_current", replacement: replacement.id },
        title: "删除当前版本", confirm: "切换并删除",
        message: `将删除「${variant.name}」的 ${label(row)}。请选择接替的版本。`,
      });
    } else {
      setPending({
        action: { kind: "delete", id: row.id }, title: "删除历史版本", confirm: "确认删除",
        message: `将删除「${variant.name}」的 ${label(row)}（${formatBytes(row.size_bytes)}）。当前版本与玩家存档将保留。`,
      });
    }
  }

  const busy = host.busy || apply.loading || preview.loading || list.loading || deactivate.loading;
  useModDrop({
    kind: "version",
    name: variant.name,
    blocked: busy || pending ? "请先完成当前操作。"
      : !versions || list.error ? "请先重新读取版本列表。" : undefined,
    accept: (source) => void inspect(source),
  });
  const danger = pending?.action.kind.startsWith("delete");
  const stopButton = (
    <Button variant="outline" disabled={busy || !versions || !!list.error}
      loading={deactivate.loading} onClick={() => void deactivate.run()}>停用此 Mod</Button>
  );
  return (
    <section className="ve-panel version-panel">
      <header className="ve-panelhead">
        <h2>版本管理</h2>
        {versions && <span>共 {versions.history.length + 1} 个版本</span>}
        <Button variant="primary" disabled={busy || !versions || !!list.error}
          loading={preview.loading} onClick={() => void preview.run()}>导入更新包</Button>
      </header>
      <p className="ve-drop-tip">可直接拖入完整更新包或弥音增量包。确认后保留当前版本，随时可以切回。</p>
      {locked !== undefined && group && <PasswordSheet source={group.path.split(/[\\/]/).pop() || group.path}
        wrong={locked} onCancel={() => setLocked(undefined)}
        onSubmit={async password => { await inspect(group.path, undefined, password); }} />}
      <VolumeInfo group={group} busy={busy} retry={() => void inspect(group?.path)} status={preview.error || (pending?.path ? "预检通过" : undefined)} />
      {enabled && !pending && (
        <div className="version-panel__notice">
          <span>更新或切换版本后会保持启用。操作前请退出星际争霸 II 游戏及战役的独立外置启动器。</span>
          {stopButton}
        </div>
      )}
      {list.error ? (
        <p className="ve-state" role="alert">{list.error} <Button onClick={() => void load()}>重试</Button></p>
      ) : !versions ? <p className="ve-state" role="status">正在读取版本…</p> : (
        <ul className="ve-list">
          {[versions.current, ...versions.history].map((row) => (
            <li key={row.id} className="ve-list__row">
              <div className="version-panel__label">
                <strong className="ve-list__name" title={label(row)}>{label(row)}</strong>
                <span className="ve-list__meta" title={row.source ?? ""}>{formatDate(row.imported_at)} · {row.source ?? "本地版本"}</span>
              </div>
              <span className="ve-list__meta" title="版本文件大小，共享载荷按完整大小计入">{formatBytes(row.size_bytes)}</span>
              {row === versions.current ? <span className="ve-badge is-on">当前版本</span> : (
                <Button variant="outline" disabled={busy} onClick={() => setPending({
                  action: { kind: "switch", id: row.id }, title: "切换版本", confirm: "确认切换",
                  message: `${variant.name} · ${label(versions.current)} → ${label(row)}\n当前版本将保留，可随时切回。`,
                })}>切换</Button>
              )}
              <Button disabled={busy} title={`删除 ${label(row)}`} onClick={() => remove(row)}>删除</Button>
            </li>
          ))}
        </ul>
      )}
      {pending && versions && (
        <Sheet title={pending.title} dismissOnBackdrop={!busy} onClose={() => { if (!busy) setPending(undefined); }}
          actions={<>
            <Button disabled={busy} onClick={() => setPending(undefined)}>取消</Button>
            <Button variant={danger ? "danger" : "primary"} disabled={busy} loading={apply.loading}
              onClick={() => void apply.run()}>{enabled && pending.action.kind === "import" ? "更新并保持启用" : pending.confirm}</Button>
          </>}>
          <p className="sheet__text">{pending.message}</p>
          {enabled && pending.action.kind !== "delete" && pending.action.kind !== "delete_last" && (
            <p className="sheet__text">请先退出星际争霸 II 游戏及战役的独立外置启动器。弥音会同步替换游戏目录里的文件，保持此 Mod 启用。</p>
          )}
          {pending.action.kind === "import" && (pending.action.preview.targets?.length ?? 0) > 1 && (
            <Select ariaLabel="目标版本" disabled={busy} value={pending.action.preview.version}
              options={(pending.action.preview.targets ?? []).map((value) => ({ value, label: value }))}
              onChange={(selected) => void preview.run(pending.path, selected)} />
          )}
          {pending.action.kind === "delete_current" && (
            <Select ariaLabel="接替的版本" disabled={apply.loading} value={pending.action.replacement}
              options={versions.history.map((row) => ({ value: row.id, label: label(row), hint: row.source ?? undefined }))}
              onChange={(replacement) => setPending({ ...pending, action: { kind: "delete_current", replacement } })} />
          )}
        </Sheet>
      )}
    </section>
  );
}
