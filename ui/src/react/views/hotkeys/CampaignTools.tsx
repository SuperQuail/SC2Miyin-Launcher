import { useEffect, useMemo, useRef, useState } from "react";

import { Button, Sheet } from "../../ui";
import type { CampaignTab } from "./CampaignTabView";
import { planBindings, type PlanRow } from "./campaignPlan";
import { translateUnitName } from "./data";
import type { Conflict } from "./format";
import { inspectionNotes, unitLabel, unitScope } from "./campaignBindings";
import { groupConflicts, type ConflictGroup } from "./conflictGraph";
import { FunctionIcon } from "./FunctionIcon";
import { HotkeyArt } from "./HotkeyArt";
import type { KeyProtection } from "./globalKeys";
import { type CampaignChoice, useRelatedCampaigns } from "./useRelatedCampaigns";
import "./campaign-tools.css";

export type CampaignTool = "conflicts" | "review" | "smart";
const TITLES = { conflicts: "战役按键冲突", review: "待核对", smart: "智能解决" };
const PAGE_SIZE = 30;

function changeRow(row: PlanRow) {
  return (
    <div className="ct-plan__row" key={row.id}>
      <div>
        <HotkeyArt kind="unit" id={row.unit.id} group={row.unit.group} />
        <strong>{translateUnitName(unitLabel(row.unit))} · {row.command.name}</strong>
        {row.uses > 1 && <span> · 共用 {row.uses} 处</span>}
        <small>{row.id}{row.custom ? " · 已自定义" : ""}</small>
        {row.before !== row.after && row.reason && <small>{row.reason}</small>}
        {row.campaigns.length > 0 && <small title={row.campaigns.join("、")}>
          另有 {row.campaigns.length} 个版本共用 · {row.campaigns[0]}{row.campaigns.length > 1 ? " 等" : ""}
        </small>}
      </div>
      <span>{row.before || (row.command.missing_default && !row.custom ? "默认键未知" : "未绑定")}</span>
      {row.before === row.after ? <span>{row.reason}</span> : <strong>→ {row.after}</strong>}
    </div>
  );
}

export function CampaignTools({
  tool, tab, campaigns, conflicts, review, overrides, protection, ready, profileLabel, onTool, onPlan, onLocate,
}: {
  tool: CampaignTool;
  tab: CampaignTab;
  campaigns: CampaignChoice[];
  conflicts: Conflict[];
  review: Conflict[];
  overrides: Record<string, string>;
  protection: KeyProtection;
  ready: boolean;
  profileLabel: string;
  onTool: (mode: CampaignTool | null) => void;
  onPlan: (draft: CampaignTab["draft"]) => void;
  onLocate: (unit: string, button: string) => void;
}) {
  const [skipped, setSkipped] = useState(tool === "review" && !review.length);
  const [page, setPage] = useState(0);
  const [query, setQuery] = useState("");
  const dialog = useRef<HTMLDivElement>(null);
  const { peers, failed, count, total, checking } = useRelatedCampaigns(tab, campaigns, tool === "smart");
  const plan = useMemo(
    () => tool !== "smart" || checking ? null
      : planBindings(tab.units, overrides, tab.draft, protection, peers),
    [tool, tab.units, overrides, tab.draft, protection, peers, checking],
  );
  const byScope = useMemo(() => new Map(tab.units.map((u) => [unitScope(u), u])), [tab.units]);
  const names = useMemo(() => new Map(tab.units.map((u) => [unitScope(u), translateUnitName(unitLabel(u))])), [tab.units]);
  const groups = useMemo(() => {
    const rows = tool !== "review" ? conflicts
      : skipped ? inspectionNotes(tab.units, overrides, tab.draft) : review;
    return groupConflicts(rows, tab.units);
  }, [tool, skipped, review, conflicts, tab.units, overrides, tab.draft]);
  const after = useMemo(() => groupConflicts(plan?.after ?? [], tab.units), [plan, tab.units]);
  const mixedCount = groups.filter((g) => g.first.otherScope).length;
  const globalCount = groups.filter((g) => g.members.some((m) => m.global)).length;
  const needle = query.trim().toLowerCase();
  const rows = useMemo(() => {
    if (!plan) return groups.filter(({ first: c, members, pairs }) =>
      [c.otherScope && "混编同屏", c.hotkey, c.review, c.missing && "缺键",
        ...members.flatMap((m) => [names.get(m.scope), m.name, m.id]),
        ...pairs.flatMap((p) => [p.scope, p.otherScope, ...(byScope.get(p.scope)?.maps ?? [])])]
        .join(" ").toLowerCase().includes(needle));
    return (skipped ? plan.skipped : plan.changes).filter((row) =>
      [row.id, row.unit.id, names.get(unitScope(row.unit)), row.command.name, row.command.button,
        row.before, row.after, row.reason, ...row.campaigns].join(" ").toLowerCase().includes(needle));
  }, [plan, skipped, groups, needle, names, byScope]);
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

  function conflictRow({ first: c, members, pairs }: ConflictGroup) {
    const unit = byScope.get(c.scope);
    const scopes = new Set(pairs.map((pair) => pair.scope));
    const maps = new Set([...scopes].flatMap((scope) => byScope.get(scope)?.maps ?? []));
    return (
      <div className="ct-plan__pair" key={JSON.stringify([c.scope, c.otherScope, c.card, c.context, c.hotkey, c.review, members])}>
        {c.otherScope ? <strong>{c.review ? "混编待核对" : "混编同屏"}<small>{c.review ? "需实测 Tab 切换" : "同页不同格"}</small></strong>
          : <strong title={[...maps].join("、")}>
            <HotkeyArt kind="unit" id={unit?.id ?? c.scope} group={unit?.group} />
            {scopes.size > 1 && unit ? translateUnitName(unit.name) : names.get(c.scope)}
            <small>{unit?.id ?? c.scope}{scopes.size > 1 && " · " + maps.size + " 关"}</small>
          </strong>}
        <kbd>{c.missing ? "缺键" : c.hotkey}</kbd>
        <div className="ct-plan__members">
          {members.map(({ id, scope, name, global }) => {
            const label = c.otherScope ? names.get(scope) + " · " + name : name;
            return global ? (
              <span key={"global/" + id} className="ct-plan__protected">
                <FunctionIcon id={id} />全局 · {name}<small>已保护</small>
              </span>
            ) : (
              <button type="button" key={scope + "/" + id} onClick={() => onLocate(scope, id)}
                title={"定位到 " + label + " · " + id}>
                <HotkeyArt kind="button" id={id} group={byScope.get(scope)?.group} />
                {c.otherScope && <>{names.get(scope)}<br /></>}{name}
                <small>{id}</small>
              </button>
            );
          })}
          {c.review && <small>{c.review}</small>}
        </div>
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
            <Button variant="primary" disabled={!ready || !plan.changes.length || !!failed.length} onClick={() => onPlan(plan.draft)}>
              应用到草稿（{plan.changes.length}）
            </Button>
          ) : tool === "review" ? null : (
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
                <strong>已知冲突 {groups.length} → {after.length} 组</strong>
                {mixedCount > 0 && <p>其中混编同屏 {mixedCount} → {after.filter((g) => g.first.otherScope).length} 组。切换子组后才显示的技能可以同键。</p>}
                <p>只处理明确冲突和确认缺键。保留手动设置，避开全局键和快捷施法键。</p>
              </div>
            </div>
            <p className="sheet__note">
              {total > 0 && "已检查其他 " + (total - failed.length) + " 个战役版本。"}
              应用到草稿后，点击「保存」才备份并写入热键档。共用同一条目的其他战役也会生效。
              {plan.after.length > 0 && "剩余冲突可在主界面逐项定位。"}
            </p>
            {failed.length > 0 && <p className="ct-plan__warning" role="alert">
              未能读取 {failed.join("、")}，无法核对共用绑定。已禁止应用，请重试。
            </p>}
          </>
        ) : tool === "review" ? (
          <p className="sheet__note">{skipped
            ? "这里列出显示条件、默认键或绑定来源不明的命令。未知不代表缺键。"
            : "以下同键或缺键情况尚不能确认。"}智能解决保留原键，点击命令可定位。</p>
        ) : (
          <p className="sheet__note">
            共 {groups.length} 组{mixedCount > 0 && "，混编同屏 " + mixedCount + " 组"}
            {globalCount > 0 && "，涉及全局键 " + globalCount + " 组"}。点击战役命令可定位。
          </p>
        )}
        <div className="ct-plan__filters">
          {tool === "review" && <>
            <Button variant={skipped ? "text" : "tonal"} onClick={() => selectList(false)}>同键与缺键</Button>
            <Button variant={skipped ? "tonal" : "text"} onClick={() => selectList(true)}>条件与默认键</Button>
          </>}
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
            .map((row) => "first" in row ? conflictRow(row) : changeRow(row))}
          {!rows.length && <p>{needle ? "没有匹配项" : tool === "review" ? "暂无待核对项" : skipped ? "没有跳过的条目" : "没有可自动修改的条目"}</p>}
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
