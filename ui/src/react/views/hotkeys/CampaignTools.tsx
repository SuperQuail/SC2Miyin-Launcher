import { useEffect, useMemo, useRef, useState } from "react";

import { Button, Sheet } from "../../ui";
import type { CampaignTab } from "./CampaignTabView";
import { GRID_KEYS, planBindings, type PlanMode, type PlanRow } from "./campaignPlan";
import { translateUnitName } from "./data";
import type { Conflict } from "./format";
import { type CampaignChoice, useRelatedCampaigns } from "./useRelatedCampaigns";
import "./campaign-tools.css";

export type CampaignTool = "conflicts" | PlanMode;
const TITLES = { conflicts: "战役按键冲突", smart: "智能解决", grid: "网格键位" };
const PAGE_SIZE = 30;

function changeRow(row: PlanRow) {
  return (
    <div className="ct-plan__row" key={row.id}>
      <div>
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
  tool, tab, campaigns, conflicts, overrides, ready, profileLabel, onTool, onPlan, onLocate,
}: {
  tool: CampaignTool;
  tab: CampaignTab;
  campaigns: CampaignChoice[];
  conflicts: Conflict[];
  overrides: Record<string, string>;
  ready: boolean;
  profileLabel: string;
  onTool: (mode: CampaignTool | null) => void;
  onPlan: (draft: CampaignTab["draft"]) => void;
  onLocate: (unit: string, button: string) => void;
}) {
  const [replaceCustom, setReplaceCustom] = useState(false);
  const [skipped, setSkipped] = useState(false);
  const [page, setPage] = useState(0);
  const [query, setQuery] = useState("");
  const dialog = useRef<HTMLDivElement>(null);
  const { peers, failed, count, total, checking } = useRelatedCampaigns(tab, campaigns, tool !== "conflicts");
  const plan = useMemo(
    () => tool === "conflicts" || checking ? null
      : planBindings(tool, tab.units, overrides, tab.draft, replaceCustom, peers),
    [tool, tab.units, overrides, tab.draft, replaceCustom, peers, checking],
  );
  const names = useMemo(() => new Map(tab.units.map((u) => [u.id, translateUnitName(u.name)])), [tab.units]);
  const needle = query.trim().toLowerCase();
  const rows = useMemo(() => {
    if (!plan) return conflicts.filter((c) =>
      [c.scope, names.get(c.scope), c.hotkey, c.a.id, c.b.id, c.a.name, c.b.name].join(" ").toLowerCase().includes(needle));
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
    return (
      <div className="ct-plan__pair" key={JSON.stringify([c.scope, c.hotkey, c.a.id, c.b.id])}>
        <strong>{names.get(c.scope)}<small>{c.scope}</small></strong>
        <kbd>{c.hotkey}</kbd>
        {[c.a, c.b].map((side) => (
          <button type="button" key={side.id} onClick={() => onLocate(c.scope, side.id)}
            title={"定位到 " + side.name + " · " + side.id}>
            {side.name}<small>{side.id}</small>
          </button>
        ))}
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
              {tool === "grid" && (
                <div className="ct-plan__keys" aria-label="按命令卡三行五列排列">
                  {[...GRID_KEYS].map((key) => <kbd key={key}>{key}</kbd>)}
                </div>
              )}
              <div>
                <strong>已知冲突 {plan.before.length} → {plan.after.length} 对</strong>
                <p>{tool === "smart"
                  ? "只替换冲突键，优先采用格位键。保留已有改键和手动草稿。"
                  : "按命令卡位置设置主键。保留备用键，跳过位置不明确或会引入新冲突的条目。"}</p>
                {tool === "grid" && (
                  <label>
                    <input type="checkbox" checked={replaceCustom} onChange={(event) => {
                      setReplaceCustom(event.target.checked);
                      selectList(false);
                    }} /> 允许替换已保存的自定义主键，包括已解绑项
                  </label>
                )}
              </div>
            </div>
            <p className="sheet__note">
              {total > 0 && "已检查其他 " + (total - failed.length) + " 个战役版本。"}
              应用到草稿后，点击“保存”才会备份并写入热键档。共用同一条目的其他战役也会生效。
              {plan.after.length > 0 && "剩余冲突可在主界面逐项定位。"}
            </p>
            {failed.length > 0 && <p className="ct-plan__warning" role="alert">
              未能读取 {failed.join("、")}，无法排除这些战役的按键冲突。
            </p>}
          </>
        ) : (
          <p className="sheet__note">
            共 {conflicts.length} 对。仅比较同一单位、同一张命令卡上不同格位的已知按键，含备用键。点击任一命令即可定位。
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
        <div className="ct-plan__rows" key={JSON.stringify([skipped, current, needle, replaceCustom])}>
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
