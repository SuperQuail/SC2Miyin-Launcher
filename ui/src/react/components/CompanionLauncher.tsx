import { useId, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";

import { api } from "../../api/bridge";
import type { CompanionRunning, Variant } from "../../api/types";
import { companionPanelIssue, defaultCompanionLauncher, hasCompanionPanel, openCompanionPanel } from "../lib/companion";
import { canHostNativeLauncher, useCapabilities } from "../state/useCapabilities";
import { useCommand } from "../lib/useCommand";
import "./companion-launcher.css";

type Action = "native" | "web" | "browser" | "spawn" | "stop-native" | "stop-web";
type MenuItem = { action: Action; label: string; disabled?: boolean; title?: string };

export function CompanionLauncher({
  slot,
  variant,
  active,
  disabled = false,
  notify,
  onCompanion,
  onCompanionBrowser,
  onCompanionStop,
  running,
  cover = false,
}: {
  slot: string;
  variant: Variant;
  active: boolean;
  disabled?: boolean;
  notify: (kind: "info" | "error", text: string) => void;
  onCompanion?: () => void | Promise<void>;
  onCompanionBrowser?: () => void | Promise<void>;
  onCompanionStop?: () => void | Promise<void>;
  running?: CompanionRunning | null;
  cover?: boolean;
}) {
  const companion = variant.companion;
  // 托管原生启动器只在 Windows 提供：能力表说不行就不出现这些入口
  const nativeLauncher = canHostNativeLauncher(useCapabilities());
  const primary = companion ? defaultCompanionLauncher(companion) : null;
  const panelIssue = companion && hasCompanionPanel(companion) ? companionPanelIssue(companion) : undefined;
  const inactiveHint = active ? undefined : "启用此版本后方可打开启动器。";
  const launch = useCommand(async (action: Action) => {
    switch (action) {
      case "web":
        return onCompanion ? onCompanion() : openCompanionPanel(notify, slot, variant.id);
      case "browser":
        return onCompanionBrowser?.();
      case "stop-web":
        return onCompanionStop?.();
      case "native":
        return api.openNativeLauncher(slot, variant.id);
      case "spawn":
        return api.spawnNativeLauncher(slot, variant.id);
      case "stop-native":
        return api.stopNativeLauncher();
    }
  }, { onError: (text) => notify("error", text) });

  const items: MenuItem[] = [];
  if (cover && companion && hasCompanionPanel(companion)) {
    const title = inactiveHint ?? panelIssue;
    if (primary !== "web") {
      items.push({ action: "web", label: "在弥音中打开 Web 控制面板", disabled: !active, title });
    }
    if (onCompanionBrowser) {
      items.push({ action: "browser", label: "在浏览器中打开", disabled: !active, title });
    }
  }
  if (cover && companion?.exe && nativeLauncher) {
    if (primary !== "native") {
      items.push({ action: "native", label: "在弥音中打开原生启动器", disabled: !active, title: inactiveHint });
    }
    items.push({ action: "spawn", label: "作为独立进程打开", disabled: !active, title: inactiveHint });
    items.push({ action: "stop-native", label: "结束启动器子进程" });
  }
  if (cover && running && onCompanionStop) {
    items.push({ action: "stop-web", label: "结束控制面板后端" });
  }
  const showMenu = cover && Boolean(items.length || running || panelIssue);

  const effectivePrimary = primary === "native" && !nativeLauncher ? null : primary;
  if (!effectivePrimary && !showMenu) return null;
  const button = effectivePrimary && (
    <button
      type="button"
      className="btn btn-success companion-launcher__primary"
      disabled={!active || disabled || launch.loading}
      aria-busy={launch.loading || undefined}
      title={inactiveHint ?? (effectivePrimary === "web" ? panelIssue : undefined)}
      onClick={() => void launch.run(effectivePrimary)}
    >
      {cover ? "打开启动器" : "启动启动器"}
    </button>
  );
  if (!cover) return button;

  return (
    <div className="companion-launcher" onClick={(event) => event.stopPropagation()} onDoubleClick={(event) => event.stopPropagation()}>
      {button}
      {showMenu && (
        <CompanionLauncherMenu
          items={items}
          running={running}
          issue={panelIssue}
          busy={launch.loading}
          onPick={(action) => void launch.run(action)}
        />
      )}
    </div>
  );
}

function CompanionLauncherMenu({ items, running, issue, busy, onPick }: {
  items: MenuItem[];
  running?: CompanionRunning | null;
  issue?: string;
  busy: boolean;
  onPick: (action: Action) => void;
}) {
  const [open, setOpen] = useState(false);
  const id = useId();
  const trigger = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const focusLast = useRef(false);
  const hasStatus = Boolean(running || issue);

  useLayoutEffect(() => {
    const anchor = trigger.current;
    const popup = menu.current;
    if (!open || !anchor || !popup) return;
    const rect = anchor.getBoundingClientRect();
    const margin = 8;
    const gap = 4;
    popup.style.left = `${Math.max(margin, Math.min(rect.right - popup.offsetWidth, window.innerWidth - popup.offsetWidth - margin))}px`;
    const below = rect.bottom + gap;
    popup.style.top = `${below + popup.offsetHeight + margin <= window.innerHeight
      ? below : Math.max(margin, rect.top - popup.offsetHeight - gap)}px`;
    const options = popup.querySelectorAll<HTMLButtonElement>("[role=menuitem]");
    (options[focusLast.current ? options.length - 1 : 0] ?? popup).focus();

    function dismissOutside(event: Event): void {
      const target = event.target;
      if (target instanceof Node && (anchor?.contains(target) || popup?.contains(target))) return;
      setOpen(false);
    }
    function dismissOnResize(): void {
      if (popup?.contains(document.activeElement)) anchor?.focus();
      setOpen(false);
    }
    document.addEventListener("pointerdown", dismissOutside, true);
    document.addEventListener("focusin", dismissOutside);
    window.addEventListener("scroll", dismissOnResize, true);
    window.addEventListener("resize", dismissOnResize);
    return () => {
      document.removeEventListener("pointerdown", dismissOutside, true);
      document.removeEventListener("focusin", dismissOutside);
      window.removeEventListener("scroll", dismissOnResize, true);
      window.removeEventListener("resize", dismissOnResize);
    };
  }, [open]);

  function close(): void {
    setOpen(false);
    trigger.current?.focus();
  }

  function navigate(event: KeyboardEvent<HTMLDivElement>): void {
    if (event.key === "Escape" || event.key === "Tab") {
      if (event.key === "Escape") event.preventDefault();
      event.stopPropagation();
      close();
      return;
    }
    if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) return;
    event.preventDefault();
    event.stopPropagation();
    const options = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>("[role=menuitem]"));
    const current = options.findIndex((option) => option === document.activeElement);
    const last = options.length - 1;
    if (event.key === "Home") options[0]?.focus();
    else if (event.key === "End") options[last]?.focus();
    else if (event.key === "ArrowDown") options[current < last ? current + 1 : 0]?.focus();
    else options[current > 0 ? current - 1 : last]?.focus();
  }

  return (
    <>
      <button
        ref={trigger}
        className="btn btn-outline companion-launcher__more"
        type="button"
        aria-label="更多启动器操作"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        title={issue ?? (running ? `后端运行中 · ${running.url}` : undefined)}
        onClick={() => {
          focusLast.current = false;
          setOpen(!open);
        }}
        onKeyDown={(event) => {
          if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
          event.preventDefault();
          event.stopPropagation();
          focusLast.current = event.key === "ArrowUp";
          setOpen(true);
        }}
      >
        <span aria-hidden="true">⋯</span>
        {running && <span className="companion-launcher__running" aria-hidden="true" />}
      </button>
      {open && createPortal(
        <div
          className="companion-launcher-menu"
          id={id}
          ref={menu}
          role="menu"
          aria-label="启动器操作"
          aria-describedby={hasStatus ? `${id}-status` : undefined}
          tabIndex={-1}
          onKeyDown={navigate}
          onContextMenu={(event) => {
            event.preventDefault();
            event.stopPropagation();
          }}
        >
          {hasStatus && (
            <div className="companion-launcher-menu__status" id={`${id}-status`} role="presentation">
              {running && <div>后端运行中 · {running.url.replace(/^https?:\/\//, "")}</div>}
              {issue && <div>{issue}</div>}
            </div>
          )}
          {items.map(({ action, label, disabled, title }) => (
            <button
              key={action}
              type="button"
              role="menuitem"
              tabIndex={-1}
              aria-disabled={disabled || busy || undefined}
              title={title}
              onClick={() => {
                if (disabled || busy) return;
                close();
                onPick(action);
              }}
            >
              {label}
            </button>
          ))}
        </div>,
        document.body,
      )}
    </>
  );
}
