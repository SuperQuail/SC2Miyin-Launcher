import { useEffect, useMemo, useRef, useState } from "react";

import { Button, Sheet } from "../../ui";
import type { CampaignTab } from "./CampaignTabView";
import { planBindings, type PlanRow } from "./campaignPlan";
import { translateUnitName } from "./data";
import type { Conflict } from "./format";
import { FunctionIcon } from "./FunctionIcon";
import { HotkeyArt } from "./HotkeyArt";
import type { KeyProtection } from "./globalKeys";
import { type CampaignChoice, useRelatedCampaigns } from "./useRelatedCampaigns";
import "./campaign-tools.css";

export type CampaignTool = "conflicts" | "smart";
const TITLES = { conflicts: "战役按键冲突", smart: "智能解决" };
const PAGE_SIZE = 30;

function changeRow(row: PlanRow) {
  return (
    <div className="ct-plan__row" key={row.id}>
      <div>
        <HotkeyArt kind="unit" id={row.unit.id} group={row.unit.group} />
        <strong>{translateUnitName(row.unit.name)} · {row.command.name}</strong>
        {row.uses > 1 && <span> · 共用 {row.uses} 处</span>}
        <small>{row.id}{row.custom ? " · 已自定义" : ""}</small>
        {row.campaigns.length > 0 && <small title={row.campaigns.join("、")}>
          另有 {row.campaigns.length} 个战役共用 · {row.campaigns[0]}{row.campaigns.length > 1 ? " 等" : ""}
        </small>}
      </div>
      <span>{row.before || (row.command.missing_default && !row.custom ? "默认键未知" : "未绑定")}</span>
      {row.reason ? <span>{row.reason}</span> : <strong>→ {row.after}</strong>}
    </div>
  );
}

export function CampaignTools({
  tool, tab, campaigns, conflicts, overrides, protection, ready, profileLabel, onTool, onPlan, onLocate,
}: {
  tool: CampaignTool;
  tab: CampaignTab;
  campaigns: CampaignChoice[];
  conflicts: Conflict[];
  overrides: Record<string, string>;
  protection: KeyProtection;
  ready: boolean;
  profileLabel: string;
  onTool: (mode: CampaignTool | null) => void;
  onPlan: (draft: CampaignTab["draft"]) => void;
  onLocate: (unit: string, button: string) => void;
}) {
  const [skipped, setSkipped] = useState(false);
  const [page, setPage] = useState(0);
  const [query, setQuery] = useState("");
  const dialog = useRef<HTMLDivElement>(null);
  const { peers, failed, count, total, checking } = useRelatedCampaigns(tab, campaigns, tool !== "conflicts");
  const plan = useMemo(
    () => tool === "conflicts" || checking ? null
      : planBindings(tab.units, overrides, tab.draft, protection, peers),
    [tool, tab.units, overrides, tab.draft, protection, peers, checking],
  );
  const names = useMemo(() => new Map(tab.units.map((u) => [u.id, translateUnitName(u.name)])), [tab.units]);
  const mixedCount = conflicts.filter((c) => c.otherScope).length;
  const globalCount = conflicts.filter((c) => c.b.global).length;
  const needle = query.trim().toLowerCase();
  const rows = useMemo(() => {
    if (!plan) return conflicts.filter((c) =>
      [c.scope, names.get(c.scope), c.otherScope, c.otherScope && names.get(c.otherScope),
        c.otherScope && "混编同屏", c.hotkey, c.a.id, c.b.id, c.a.name, c.b.name].join(" ").toLowerCase().includes(needle));
    return (skipped ? plan.skipped : plan.changes).filter((row) =>
      [row.id, row.unit.id, names.get(row.unit.id), row.command.name, row.command.button,
        row.before, row.after, row.reason, ...row.campaigns].join(" ").toLowerCase().includes(needle));
  }, [plan, skipped, conflicts, needle, names]);
  const last = Math.max(0, Math.ceil(rows.length / PAGE_SIZE) - 1);
  const current = Math.min(page, last);

  useEffect(() => {
    const active = document.activeElement;
    const focus = dialog.current?.querySelector<HTMLElement>(checking ? "button" : "input[type=search]");
    focus?.focus({ preventScroll: true });
    return () => { if (active instanceof HTMLElement) active.focus({ preventScroll: true }); };
  }, [checking]);

  function selectList(other: boolean) {
    setSkipped(other);
    setPage(0);
    setQuery("");
  }

  function conflictRow(c: Conflict) {
    const group = (id: string) => tab.units.find((u) => u.id === id)?.group;
    const sideButton = (scope: string, side: Conflict["a"]) => {
      const label = c.otherScope ? names.get(scope) + " · " + side.name : side.name;
      return (
        <button type="button" onClick={() => onLocate(scope, side.id)} title={"定位到 " + label + " · " + side.id}>
          <HotkeyArt kind="button" id={side.id} group={group(scope)} />
          {c.otherScope && <>{names.get(scope)}<br /></>}{side.name}
          <small>{c.otherScope ? scope + " · " : ""}{side.id}</small>
        </button>
      );
    };
    return (
      <div className="ct-plan__pair" key={JSON.stringify([c.scope, c.otherScope, c.hotkey, c.a.id, c.b.id, c.b.global])}>
        {c.otherScope ? <strong>混编同屏<small>无需按 Tab 切换</small></strong>
          : <strong><HotkeyArt kind="unit" id={c.scope} group={group(c.scope)} />{names.get(c.scope)}<small>{c.scope}</small></strong>}
        <kbd>{c.hotkey}</kbd>
        {sideButton(c.scope, c.a)}
        {!c.b.global && sideButton(c.otherScope ?? c.scope, c.b)}
        {c.b.global && <span className="ct-plan__protected"><FunctionIcon id={c.b.id} />全局 · {c.b.name}<small>已保护</small></span>}
      </div>
    );
  }

  if (checking) {
    return (
      <div ref={dialog} role="dialog" aria-modal="true" aria-label={TITLES[tool]}
        onKeyDown={(e) => {
          if (e.key === "Escape") onTool(null);
          if (e.key === "Tab") e.preventDefault();
        }}>
        <Sheet title={TITLES[tool]} onClose={() => onTool(null)}
          actions={<Button onClick={() => onTool(null)}>取消</Button>}>
          <p className="sheet__note" role="status">正在检查其他战役的共用按键（{count} / {total}）</p>
        </Sheet>
      </div>
    );
  }

  return (
    <div ref={dialog} role="dialog" aria-modal="true" aria-label={TITLES[tool]} onKeyDown={(event) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onTool(null);
      } else if (event.key === "Tab") {
        const items = dialog.current?.querySelectorAll<HTMLElement>("button:enabled, input:enabled");
        if (!items?.length) return;
        const first = items[0], end = items[items.length - 1];
        if (event.target === (event.shiftKey ? first : end)) {
          event.preventDefault();
          (event.shiftKey ? end : first).focus();
        }
      }
    }}>
      <Sheet title={TITLES[tool]} className="ct-plan" onClose={() => onTool(null)} actions={
        <>
          <Button onClick={() => onTool(null)}>{plan ? "取消" : "关闭"}</Button>
          {plan ? (
            <Button variant="primary" disabled={!ready || !plan.changes.length} onClick={() => onPlan(plan.draft)}>
              应用到草稿（{plan.changes.length}）
            </Button>
          ) : (
            <Button variant="primary" disabled={!ready || !conflicts.length} onClick={() => onTool("smart")}>
              智能解决
            </Button>
          )}
        </>
      }>
        <p className="ct-plan__label">{tab.label} · {profileLabel || "战役默认键"}</p>
        {plan ? (
          <>
            <div className="ct-plan__summary">
              <div>
                <strong>已知冲突 {plan.before.length} → {plan.after.length} 对</strong>
                {mixedCount > 0 && <p>其中混编同屏 {mixedCount} → {plan.after.filter((c) => c.otherScope).length} 对。切换子组后才显示的技能可以同键。</p>}
                <p>只替换冲突键，避开全局键和快捷施法键。保留自定义按键和手动草稿。</p>
              </div>
            </div>
            <p className="sheet__note">
              {total > 0 && "已检查其他 " + (total - failed.length) + " 个战役版本。"}
              应用到草稿后，点击「保存」才备份并写入热键档。共用同一条目的其他战役也会生效。
              {plan.after.length > 0 && "剩余冲突可在主界面逐项定位。"}
            </p>
            {failed.length > 0 && <p className="ct-plan__warning" role="alert">
              未能读取 {failed.join("、")}，无法排除这些战役的按键冲突。
            </p>}
          </>
        ) : (
          <p className="sheet__note">
            共 {conflicts.length} 对{mixedCount > 0 && "，混编同屏 " + mixedCount + " 对"}
            {globalCount > 0 && "，涉及全局键 " + globalCount + " 对"}。点击战役命令可定位。
          </p>
        )}
        <div className="ct-plan__filters">
          {plan && (
            <>
              <Button variant={skipped ? "text" : "tonal"} onClick={() => selectList(false)}>
                将修改 {plan.changes.length}
              </Button>
              <Button variant={skipped ? "tonal" : "text"} onClick={() => selectList(true)}>
                已保留 {plan.skipped.length}
              </Button>
            </>
          )}
          <input type="search" placeholder="搜索单位、命令或按键" aria-label="搜索单位、命令或按键" value={query}
            onChange={(event) => { setQuery(event.target.value); setPage(0); }} />
        </div>
        <div className="ct-plan__rows" key={JSON.stringify([skipped, current, needle])}>
          {rows.slice(current * PAGE_SIZE, (current + 1) * PAGE_SIZE)
            .map((row) => "scope" in row ? conflictRow(row) : changeRow(row))}
          {!rows.length && <p>{needle ? "没有匹配项" : skipped ? "没有跳过的条目" : "没有可自动修改的条目"}</p>}
        </div>
        {last > 0 && (
          <div className="ct-plan__pages">
            <Button disabled={!current} onClick={() => setPage(current - 1)}>上一页</Button>
            <span>{current + 1} / {last + 1} · 共 {rows.length} 条</span>
            <Button disabled={current === last} onClick={() => setPage(current + 1)}>下一页</Button>
          </div>
        )}
      </Sheet>
    </div>
  );
}
