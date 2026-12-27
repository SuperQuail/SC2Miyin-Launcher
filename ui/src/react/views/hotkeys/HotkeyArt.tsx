import { createContext, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api } from "../../../api/bridge";
import type { HotkeyIconRequest } from "../../../api/types";
import type { CampaignTab } from "./CampaignTabView";
import { iconForText } from "./commandArt";
import { FunctionIcon } from "./FunctionIcon";

type Listener = (url: string) => void;

/** 只请求视窗附近的贴图。同一帧按 ID 合并，至多一批在读，滚走的待处理项可以取消。 */
function iconSource(slot?: string, variant?: string) {
  const cache = new Map<string, string | null>();
  const waiting = new Map<string, { item: HotkeyIconRequest; listeners: Set<Listener> }>();
  const pending = new Set<string>();
  const watches = new Map<Element, () => void>();
  let observer: IntersectionObserver | undefined;
  let running = false;

  async function flush() {
    if (running) return;
    running = true;
    while (pending.size) {
      const keys = [...pending].slice(0, 48);
      const batch = keys.map((key) => {
        pending.delete(key);
        return waiting.get(key)!;
      });
      const result = await api.hotkeyIcons(batch.map((b) => b.item), slot, variant).catch(() => []);
      keys.forEach((key, i) => {
        const url = result[i] ?? null;
        cache.set(key, url);
        waiting.delete(key);
        if (url) batch[i].listeners.forEach((show) => show(url));
      });
    }
    running = false;
  }

  function subscribe(node: Element, key: string, item: HotkeyIconRequest, show: Listener) {
    function load() {
      observer?.unobserve(node);
      watches.delete(node);
      if (cache.has(key)) {
        const url = cache.get(key);
        if (url) show(url);
        return;
      }
      let request = waiting.get(key);
      if (!request) {
        request = { item, listeners: new Set() };
        waiting.set(key, request);
        pending.add(key);
        if (!running && pending.size === 1) queueMicrotask(flush);
      }
      request.listeners.add(show);
    }
    if (cache.has(key) || typeof IntersectionObserver === "undefined") load();
    else {
      observer ??= new IntersectionObserver((records) => {
        for (const entry of records) if (entry.isIntersecting) watches.get(entry.target)?.();
      }, { rootMargin: "140px" });
      watches.set(node, load);
      observer.observe(node);
    }
    return () => {
      observer?.unobserve(node);
      watches.delete(node);
      const request = waiting.get(key);
      request?.listeners.delete(show);
      if (request && !request.listeners.size && pending.delete(key)) waiting.delete(key);
    };
  }

  return { subscribe, disconnect: () => observer?.disconnect() };
}

type Source = ReturnType<typeof iconSource>;
const ArtContext = createContext<{ game: Source; campaign: Source } | null>(null);

export function HotkeyArtProvider({ tab, children }: { tab: CampaignTab | null; children: ReactNode }) {
  const game = useMemo(() => iconSource(), []);
  const campaign = useMemo(() => iconSource(tab?.slot, tab?.variantId), [tab?.slot, tab?.variantId, tab?.units]);
  const sources = useMemo(() => ({ game, campaign }), [game, campaign]);
  useEffect(() => () => game.disconnect(), [game]);
  useEffect(() => () => campaign.disconnect(), [campaign]);
  return <ArtContext.Provider value={sources}>{children}</ArtContext.Provider>;
}

export function HotkeyArt({ kind, id, group, name }: HotkeyIconRequest & { name?: string }) {
  const sources = useContext(ArtContext);
  const source = group === undefined ? sources?.game : sources?.campaign;
  const node = useRef<HTMLSpanElement>(null);
  const [loaded, setLoaded] = useState<{ key: string; source: Source; url: string }>();
  const target = kind === "button" ? id.split("/")[0] : group === undefined ? id.replace(/^[^_]+_/, "") : id;
  const key = JSON.stringify([kind, target, group]);
  useEffect(() => {
    if (source && node.current && target) {
      return source.subscribe(node.current, key, { kind, id: target, group },
        (url) => setLoaded({ key, source, url }));
    }
  }, [source, key, kind, target, group]);
  const url = loaded?.source === source && loaded?.key === key ? loaded.url
    : kind === "button" ? iconForText(target) : null;
  return (
    <span ref={node} className={"hk-art hk-art--" + kind} aria-hidden="true" title={url ? undefined : name ?? id}>
      {url ? <img src={url} alt="" draggable={false} /> : <FunctionIcon id={kind === "unit" ? "Unit" : "Ability"} />}
    </span>
  );
}

export function UnitLabel({ id, group, name, conflict, count }: {
  id: string; group?: string; name: string; conflict: boolean; count: number;
}) {
  return (
    <>
      <HotkeyArt id={id} kind="unit" group={group} name={name} />
      <span className="ct__unit-name" title={name}>{name}</span>
      <span className="ct__unit-meta">{count}</span>
      <StatusMark conflict={conflict} />
    </>
  );
}

export function StatusMark({ conflict }: { conflict: boolean }) {
  const label = conflict ? "按键冲突" : "未发现冲突";
  return <span className="hk-status" role="img" aria-label={label} title={label}>{conflict ? "!" : "✓"}</span>;
}
