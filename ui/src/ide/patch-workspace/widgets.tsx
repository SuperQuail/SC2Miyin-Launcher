import type { ReactNode } from "react";
import type { KeyboardEvent } from "react";

import Tag from "@jetbrains/ring-ui-built/components/tag/tag";

/** 树容器里的 ↑/↓：在可见行的名称按钮之间移动焦点。返回是否处理了这次按键。 */
export function moveRowFocus(container: HTMLElement, event: KeyboardEvent): boolean {
  if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return false;
  const rows = [...container.querySelectorAll<HTMLElement>("[data-row-name]")];
  if (!rows.length) return false;
  const index = rows.indexOf(document.activeElement as HTMLElement);
  const next = event.key === "ArrowDown"
    ? (index < 0 ? 0 : Math.min(rows.length - 1, index + 1))
    : (index <= 0 ? 0 : index - 1);
  rows[next]?.focus();
  return true;
}

/** 焦点所在行的路径（名称按钮上的 data-row-path）。 */
export function focusedRowPath(container: HTMLElement): string | null {
  const active = document.activeElement as HTMLElement | null;
  if (!active || !container.contains(active)) return null;
  return active.closest<HTMLElement>("[data-row-path]")?.dataset.rowPath ?? null;
}

/** 状态标签：只读，不进 Tab 序列（它只是标签，不是按钮）。 */
export function StatusTag({ tone = "default", children }: {
  tone?: "default" | "main" | "error" | "warning";
  children: ReactNode;
}) {
  const tagType = tone === "main" ? Tag.Type.MAIN
    : tone === "error" ? Tag.Type.ERROR
    : tone === "warning" ? Tag.Type.WARNING
    : Tag.Type.DEFAULT;
  return <Tag interactive={false} tagType={tagType}>{children}</Tag>;
}

/** 面板卡片：标题条 + 内容区。检查器、左栏与主工作区共用这一种容器。 */
export function Card({ title, actions, children, tone, id }: {
  title: string;
  actions?: ReactNode;
  children: ReactNode;
  /** 整块卡片的状态色：problem 描红边，muted 弱化。 */
  tone?: "problem" | "muted";
  id?: string;
}) {
  return (
    <section className={`pw-card${tone ? ` pw-card--${tone}` : ""}`} id={id} aria-label={title}>
      <header className="pw-card__head">
        <h2 className="pw-card__title">{title}</h2>
        {actions && <div className="pw-card__actions">{actions}</div>}
      </header>
      <div className="pw-card__body">{children}</div>
    </section>
  );
}

/** 空状态：一句结论 + 一句引导 + 一个动作。不允许只留一句裸提示。 */
export function EmptyState({ title, hint, action }: { title: string; hint: string; action?: ReactNode }) {
  return (
    <div className="pw-empty">
      <p className="pw-empty__title">{title}</p>
      <p className="pw-empty__hint">{hint}</p>
      {action && <div className="pw-empty__action">{action}</div>}
    </div>
  );
}

/** 加载态：转圈 + 一句说明。 */
export function Loading({ label }: { label: string }) {
  return (
    <p className="pw-loading" role="status">
      <span className="pw-spinner" aria-hidden="true" />
      {label}
    </p>
  );
}

/** 错误态：原因 + 可选的重试动作。 */
export function ErrorState({ label, detail, action }: { label: string; detail?: string; action?: ReactNode }) {
  return (
    <div className="pw-error" role="alert">
      <p className="pw-error__title">{label}</p>
      {detail && <p className="pw-error__detail">{detail}</p>}
      {action && <div className="pw-error__action">{action}</div>}
    </div>
  );
}
