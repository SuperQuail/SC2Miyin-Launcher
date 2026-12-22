import { useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

import type { SlotView } from "../../api/types";
import { navigate, setParams, useRoute, type ViewId } from "../lib/router";
import { Button } from "../ui";
import type { EditorPage } from "../views/campaigns/host";
import { guides, type GuideId, type GuideStep } from "./guideSteps";
import "./guide.css";

function initialStep(id: GuideId) {
  try {
    // 旧的八步引导只覆盖导入、战役库和快捷键。
    const legacy = (id === "campaigns" || id === "catalog" || id === "hotkeys")
      && localStorage.getItem("miyin.guide.complete");
    return legacy || localStorage.getItem(`miyin.guide.${id}.complete`) ? -1 : 0;
  } catch {
    return 0;
  }
}

/** 进度由外壳保留，刷新战役库或临时打开弹窗不会重置步骤。 */
export function useGuides(slots: SlotView[]) {
  const [sample, setSample] = useState<{ id: "manage" | "editor"; index: number } | null>(null);
  const [editor, setEditor] = useState<EditorPage | null>(null);
  const [automatic, setAutomatic] = useState(() => {
    try { return localStorage.getItem("miyin.guide.auto") !== "0"; }
    catch { return true; }
  });
  const initial = (enabled: boolean) => enabled ? ({
    campaigns: initialStep("campaigns"),
    manage: initialStep("manage"),
    editor: initialStep("editor"),
    catalog: initialStep("catalog"),
    hotkeys: initialStep("hotkeys"),
  }) : { campaigns: -1, manage: -1, editor: -1, catalog: -1, hotkeys: -1 };
  const [progress, setProgress] = useState(() => initial(automatic));

  function toggleAutomatic(enabled: boolean) {
    setAutomatic(enabled);
    setProgress(initial(enabled));
    try { localStorage.setItem("miyin.guide.auto", enabled ? "1" : "0"); }
    catch { /* 仅保留本次会话的选择。 */ }
  }

  function move(id: GuideId, index: number) {
    if (sample?.id === id) {
      setSample(index < 0 ? null : { id, index });
      return;
    }
    if (id === "editor" && editor && index >= 0) {
      editor.select(index);
      return;
    }
    if (index < 0) {
      try {
        localStorage.setItem(`miyin.guide.${id}.complete`, "1");
      } catch {
        // 本地存储不可用时仍记住本次会话。
      }
    }
    setProgress(current => ({ ...current, [id]: index }));
  }

  function replay(id: GuideId) {
    const needsMod = id === "manage" || id === "editor";
    const slot = needsMod ? slots.find(item => item.variants.length) : undefined;
    const variant = slot?.variants[0].id;
    setSample(needsMod && !slot ? { id, index: 0 } : null);
    if (!needsMod || slot) setProgress(current => ({ ...current, [id]: 0 }));
    if (id === "campaigns" || needsMod) {
      navigate({
        view: slot?.slug === "custom" ? "custom" : "campaigns",
        slot: slot?.slug,
        variant: id === "editor" ? variant : "",
        guideMod: id === "manage" ? variant : "",
      });
    } else {
      navigate({ view: id });
    }
  }

  return { progress, move, replay, sample, editor, setEditor, automatic, toggleAutomatic };
}

const blockers = '.sheet, dialog[open], [aria-modal="true"], .ctx, .ve-menu, [role="listbox"], .hk-recorder';

function findTarget(step: GuideStep, selected: HTMLElement | null) {
  if (selected && !step.targets.length) return selected;
  for (const selector of step.targets) {
    const targets = document.querySelectorAll<HTMLElement>(selector);
    if (!targets.length) continue;
    if (!selected) return targets[0];
    // 自制战役可能同时显示多张卡片。仅指向本卡片内的入口或选中后唯一的操作栏入口。
    const card = selected.closest(".variant, .hub-vcard");
    const own = card?.querySelector<HTMLElement>(selector);
    if (own) return own;
    if (targets.length === 1 && !targets[0].closest(".variant, .hub-vcard")) return targets[0];
  }
  return null;
}

/** 等待异步加载的控件，跟随当前页切换，并避开页面自身的弹层。 */
function useTarget(step: GuideStep | undefined, modId?: string) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const [blocked, setBlocked] = useState(false);
  const [ready, setReady] = useState<string>();

  useLayoutEffect(() => {
    if (!step && !modId) return;
    let current: HTMLElement | null = null;
    function sync() {
      const selected = modId ? Array.from(document.querySelectorAll<HTMLElement>(
        '[data-guide-mod][aria-pressed="true"]',
      )).find(card => card.dataset.guideMod === modId) ?? null : null;
      setReady(selected?.dataset.guideMod);
      const hidden = Boolean(document.querySelector(blockers) || (modId && !selected));
      setBlocked(hidden);
      const target = hidden || !step ? null : findTarget(step, selected);
      if (target !== current || (target && !target.classList.contains("tour-target"))) {
        current?.classList.remove("tour-target");
        current = target;
        current?.classList.add("tour-target");
        current?.scrollIntoView?.({ block: current === selected ? "center" : "nearest", inline: "nearest" });
      }
      setAnchor(target);
    }
    sync();
    const observer = new MutationObserver(sync);
    observer.observe(document.body, {
      subtree: true, childList: true, attributes: true,
      attributeFilter: ["open", "aria-expanded", "aria-pressed", "aria-selected", "data-guide", "data-guide-mod"],
    });
    return () => {
      observer.disconnect();
      current?.classList.remove("tour-target");
    };
  }, [step, modId]);
  return { anchor, blocked: blocked || Boolean(modId && ready !== modId) };
}

export function Guide({ paused, view, guides: state }: {
  paused: boolean;
  view: ViewId;
  guides: ReturnType<typeof useGuides>;
}) {
  const route = useRoute();
  const card = useRef<HTMLElement>(null);
  const home = view === "campaigns" && (!route.slot || route.slot === "custom");
  const modId = route.slot && (route.slot === "custom" ? view === "custom" : view === "campaigns")
    ? route.guideMod : undefined;
  const sample = home ? state.sample : null;
  const editor = state.editor;
  const id = editor ? "editor" : modId ? "manage" : sample ? sample.id
    : view === "catalog" || view === "hotkeys" || home ? view : null;
  const index = editor && state.progress.editor >= 0 ? editor.index
    : sample ? sample.index : id ? state.progress[id] : -1;
  const guide = id && guides[id];
  const step = !paused && guide ? guide.steps[index] : undefined;
  const { anchor, blocked } = useTarget(step, paused || editor ? undefined : modId);

  useLayoutEffect(() => {
    if (!sample && state.sample) state.move(state.sample.id, -1);
    if (paused || !modId) return;
    // 在导入引导中直接点击了「管理此 Mod」，返回列表时不再重复介绍入口。
    if (editor) {
      if (editor.variantId === modId) {
        if (state.progress.manage >= 0) state.move("manage", -1);
        setParams({ guideMod: "" });
      }
      return;
    }
    if (blocked) return;
    // 直接跟随导入操作时，不再回放尚未点完的导入步骤。
    if (state.progress.campaigns >= 0) state.move("campaigns", -1);
    if (state.progress.manage < 0) setParams({ guideMod: "" });
  }, [paused, blocked, modId, sample, editor, state]);

  useLayoutEffect(() => {
    const element = card.current;
    if (!element || !anchor || editor) return;
    const position = () => {
      const rect = anchor.getBoundingClientRect();
      element.classList.toggle("tour--left", rect.left + rect.width / 2 > innerWidth / 2);
      element.classList.toggle("tour--top", rect.top + rect.height / 2 > innerHeight / 2);
    };
    position();
    window.addEventListener("resize", position);
    window.addEventListener("scroll", position, true);
    return () => {
      window.removeEventListener("resize", position);
      window.removeEventListener("scroll", position, true);
    };
  }, [anchor, step, blocked, editor]);

  if (!id || !step || !guide || blocked) return null;
  const last = index === guide.steps.length - 1;
  const content = (
    <aside className="card tour" aria-label={guide.name + "引导"} ref={card}>
      <div aria-live="polite" aria-atomic="true">
        <small>{guide.name}　{index + 1} / {guide.steps.length}</small>
        <h3>{step.title}</h3>
        {!anchor && <span className="tour__example">示意　{step.example}</span>}
        <p>{step.text}</p>
      </div>
      <footer>
        <Button onClick={() => state.move(id, -1)}>跳过</Button>
        {index > 0 && <Button variant="outline" onClick={() => state.move(id, index - 1)}>上一步</Button>}
        <Button variant="primary" onClick={() => state.move(id, last ? -1 : index + 1)}>
          {last ? "完成引导" : "下一步"}
        </Button>
      </footer>
    </aside>
  );
  // 管理页的按钮和列表分布在两侧，把讲解放在页签下方，避免小窗口遮挡操作。
  return editor ? createPortal(content, editor.outlet) : content;
}
