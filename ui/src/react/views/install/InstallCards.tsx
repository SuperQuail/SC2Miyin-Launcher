import type { ReactNode } from "react";

import { PatchTargetSelect, patchTarget, reapplyHint } from "../campaigns/PatchTarget";
import { slotArt } from "../../../api/art";
import type { ImportMode, SlotView } from "../../../api/types";
import { Button, Choice, Field } from "../../ui";
import { autoName, fileName, tierOf, tierText, type Row } from "./installRow";

/** 冲突怎么处理（单包那张表里、清单顶上共用同一条）。 */
export function ConflictChoice({
  mode,
  onMode,
  batch = false,
}: {
  mode: ImportMode;
  onMode: (mode: ImportMode) => void;
  /** 清单上写「整批」，单包里不用。 */
  batch?: boolean;
}) {
  return (
    <div className="install__conflict">
      <Choice<ImportMode>
        label={batch ? "战役库中已有同名包，请选择批量处理方式" : "战役库中已有同名包"}
        value={mode}
        onChange={onMode}
        options={[
          { value: "overwrite", label: "更新已有 Mod", hint: "保留旧版本，可在「管理此 Mod」中切回" },
          { value: "rename", label: "重命名后导入", hint: "两份并存，可分别启用" },
        ]}
      />
    </div>
  );
}

/** 归属下拉（两种形态共用）。 */
function TargetSelect({
  row,
  slots,
  busy,
  onTarget,
}: {
  row: Row;
  slots: SlotView[];
  busy: boolean;
  onTarget: (target: string) => void;
}) {
  const name = row.preview?.inspection.name ?? fileName(row.path);
  if (row.preview?.inspection.kind === "patch") {
    return <PatchTargetSelect slots={slots} name={name} value={row.target}
      disabled={busy || row.state === "ok"} onChange={onTarget} />;
  }
  return (
    <select
      className="install__row-select"
      value={row.target}
      disabled={busy || row.state === "ok"}
      onChange={(event) => onTarget(event.target.value)}
      aria-label={"目标战役：" + name}
    >
      <option value="">请选择目标战役</option>
      {slots.map((slot) => (
        <option key={slot.slug} value={slot.slug}>
          {slot.display_name}
        </option>
      ))}
    </select>
  );
}

/** 只有一个包时那张卡片：封面 + 居中的属性表。 */
export function SingleCard({
  patchOptions,
  row,
  slots,
  mode,
  busy,
  checking,
  installable,
  onMode,
  onTarget,
  onName,
  onReplace,
  onUnlock,
  onInstall,
}: {
  patchOptions: ReactNode;
  row: Row;
  slots: SlotView[];
  mode: ImportMode;
  busy: boolean;
  checking: boolean;
  installable: boolean;
  onMode: (mode: ImportMode) => void;
  onTarget: (target: string) => void;
  onName: (name: string) => void;
  onReplace: () => void;
  /** 重新弹密码框（加密包）。 */
  onUnlock: () => void;
  onInstall: () => void;
}) {
  const inspection = row.preview?.inspection ?? null;
  const tier = tierOf(row.preview);
  const conflict = row.preview?.conflict ?? null;
  const patch = inspection?.kind === "patch" || !!row.incremental;
  const cover = inspection && inspection.kind !== "patch"
    ? (inspection.cover ?? slotArt(row.preview?.slot ?? row.target ?? "wol"))
    : null;
  const slotName = row.target
    ? (slots.find((slot) => slot.slug === row.target)?.display_name ?? row.target)
    : null;

  return (
    <section className={"install__card" + (patch ? " install__card--patch" : "")}>
      {cover && (
        <div className="install__cover" style={{ backgroundImage: "url(" + cover + ")" }}>
          <span className="install__cover-scrim" />
        </div>
      )}

      <div className="install__rows">
        {row.incremental ? (
          <>
            <Field label="补丁名称" row>{autoName(row)}</Field>
            {patchOptions}
          </>
        ) : !inspection ? (
          row.error ? (
            <p className="install__row-bad">✗ 无法读取此包：{row.error}</p>
          ) : (
            <p className="install__hint">{checking ? "正在校验…" : "正在读取包内容…"}</p>
          )
        ) : (
          <>
            <Field label={inspection.kind === "patch" ? "目标 Mod" : "导入到"} row
              hint={inspection.kind !== "patch" ? "所选战役决定包内地图的写入目录" :
                patchTarget(slots, row.target)?.active ? reapplyHint : "仅为选定的 Mod 启用此补丁"}>
              <TargetSelect row={row} slots={slots} busy={busy} onTarget={onTarget} />
            </Field>

            <Field
              label={inspection.kind === "patch" ? "补丁名称" : "战役名称"}
              row
              hint="导入后显示的名称，可修改"
            >
              <input
                type="text"
                value={row.name ?? autoName(row)}
                placeholder={autoName(row)}
                disabled={busy || row.state === "ok"}
                onChange={(event) => onName(event.target.value)}
                aria-label={inspection.kind === "patch" ? "补丁名称" : "战役名称"}
              />
            </Field>

            <Field label="版本" row>
              <span className="install__value">
                {inspection.version ?? "未提供"}
                <span className="install__tag">{inspection.kind === "patch" ? "补丁包" : "战役包"}</span>
              </span>
            </Field>

            <Field label="作者" row>
              <span className="install__value">{inspection.author ?? "未提供"}</span>
            </Field>

            {inspection.kind !== "patch" && <Field label="所属战役" row>
              <span className="install__value">
                {slotName ?? "无法自动识别，请手动选择所属战役"}
                {tier && <span className="install__tag">{tier === "exact" ? "确定" : "推断"}</span>}
              </span>
            </Field>}

            {inspection.kind !== "patch" && inspection.identification && (
              <p className="install__why">
                可信度：{tierText(tier)}。依据：{inspection.identification.detail}。
                {tier !== "exact" && "该结果仅为推断，如有误可在上方修改归属。"}
              </p>
            )}

            <Field label="包含内容" row>
              <span className="install__value">
                {inspection.map_count} 张地图 · {inspection.mod_count} 个模组
                {inspection.kind !== "patch" && inspection.mod_count > 0 && (
                  <span className="install__hint">（模组随战役一起导入，启用战役时写入游戏目录）</span>
                )}
              </span>
            </Field>

            {conflict && (
              <>
                <p className="install__why">
                  战役库中已存在「{conflict.existing_name}
                  {conflict.existing_version ?? ""}」，本次导入的版本为 {conflict.incoming_version ?? "未标注版本"}。
                </p>
                <ConflictChoice mode={mode} onMode={onMode} />
              </>
            )}
          </>
        )}

        {inspection?.kind === "patch" && !inspection.installable && !inspection.needs_password && (
          <span className="install__row-bad">{inspection.issues.find((issue) => issue.level === "broken")?.message ?? "补丁包无效"}</span>
        )}
        {inspection?.needs_password && (
          <p className="install__why">
            该包已加密，需输入密码后才能读取包内容。
          </p>
        )}

        {row.state === "ok" && <span className="install__row-good">✓ 已导入</span>}
        {row.state === "failed" && <span className="install__row-bad">✗ 失败：{row.failure}</span>}
      </div>

      <footer className="install__foot">
        <Button variant="text" disabled={busy} onClick={onReplace}>
          重新选择文件
        </Button>
        {inspection?.needs_password && (
          <Button variant="text" disabled={busy} onClick={onUnlock}>
            输入密码
          </Button>
        )}
        <Button variant="primary" size="lg" loading={busy} disabled={!installable} onClick={onInstall}>
          {row.incremental ? "导入更新包" : "导入"}
        </Button>
      </footer>
    </section>
  );
}

/** 清单里的一行。 */
export function BatchRow({
  patchOptions,
  row,
  slots,
  busy,
  onTarget,
  onName,
  onRemove,
  onUnlock,
}: {
  patchOptions: ReactNode;
  row: Row;
  slots: SlotView[];
  busy: boolean;
  onTarget: (target: string) => void;
  onName: (name: string) => void;
  onRemove: () => void;
  /** 重新弹密码框（加密包）。 */
  onUnlock: () => void;
}) {
  const inspection = row.preview?.inspection ?? null;
  const tier = tierOf(row.preview);
  const tierLabel = tierText(tier);
  const conflict = row.preview?.conflict ?? null;
  const slotName = row.target ? (slots.find((slot) => slot.slug === row.target)?.display_name ?? row.target) : null;

  return (
    <div className={"install__row" + (row.state === "ok" ? " install__row--ok" : "") + (row.state === "failed" ? " install__row--bad" : "")}>
      <div className="install__row-main">
        <span className="install__row-name">
          {row.incremental ? autoName(row) : <input
            className="install__row-name-input"
            type="text"
            value={row.name ?? autoName(row)}
            placeholder={autoName(row)}
            disabled={busy || row.state === "ok"}
            onChange={(event) => onName(event.target.value)}
            aria-label={(inspection?.kind === "patch" ? "补丁名称：" : "战役名称：") + autoName(row)}
          />}
          {row.incremental && <span className="install__tag">增量补丁</span>}
          {inspection && <span className="install__tag">{inspection.kind === "patch" ? "补丁包" : "战役包"}</span>}
          {conflict && <span className="install__tag install__tag--warn">冲突</span>}
        </span>

        {row.incremental ? patchOptions : row.error ? (
          <span className="install__row-bad">✗ 无法读取该包：{row.error}</span>
        ) : !row.preview ? (
          <span className="install__row-meta">正在校验…</span>
        ) : (
          <>
            <span className="install__row-meta">
              {inspection?.version ?? "未提供"} · {inspection?.author ?? "未提供"} ·{" "}
              {inspection?.map_count ?? 0} 张地图 · {inspection?.mod_count ?? 0} 个模组
            </span>
            {inspection?.kind === "patch" ? (
              <span className="install__row-meta">
                {patchTarget(slots, row.target)?.active ? reapplyHint : "仅为选定的 Mod 启用此补丁"}
              </span>
            ) : <span className="install__row-meta">
              所属战役：{slotName ?? "无法自动识别，请手动选择所属战役"}
              {tierLabel && <span className="install__tag">{tier === "exact" ? "确定" : "推断"}</span>}
            </span>}
            {inspection?.kind !== "patch" && inspection?.identification && (
              <span className="install__row-why">
                可信度：{tierLabel}。依据：{inspection.identification.detail}。
                {tier !== "exact" && "该结果仅为推断，如有误可在右侧修改归属。"}
              </span>
            )}
            {conflict && (
              <span className="install__row-why">
                战役库中已存在「{conflict.existing_name}
                {conflict.existing_version ?? ""}」，本次导入的版本为 {conflict.incoming_version ?? "未标注版本"}。
              </span>
            )}
          </>
        )}

        {inspection?.kind === "patch" && !inspection.installable && !inspection.needs_password && (
          <span className="install__row-bad">{inspection.issues.find((issue) => issue.level === "broken")?.message ?? "补丁包无效"}</span>
        )}
        {inspection?.needs_password && (
          <span className="install__row-bad">✗ 该包已加密，需输入密码</span>
        )}

        {row.state === "ok" && <span className="install__row-good">✓ 已导入</span>}
        {row.state === "failed" && <span className="install__row-bad">✗ 失败：{row.failure}</span>}
      </div>

      <div className="install__row-side">
        {!row.incremental && <TargetSelect row={row} slots={slots} busy={busy} onTarget={onTarget} />}
        {inspection?.needs_password && (
          <Button variant="text" disabled={busy} onClick={onUnlock}>
            输入密码
          </Button>
        )}
        {row.state !== "ok" && (
          <Button variant="text" disabled={busy} onClick={onRemove}>
            从列表移除
          </Button>
        )}
      </div>
    </div>
  );
}
