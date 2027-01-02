import type { ReactNode } from "react";

import "./disclosure.css";

/** 折叠面板：原生 details/summary，键盘与读屏行为白给。 */
export function Disclosure({ title, children, open, onToggle }: {
  title: ReactNode;
  children: ReactNode;
  open?: boolean;
  onToggle?: (open: boolean) => void;
}) {
  return (
    <details className="disclosure" open={open} onToggle={(event) => onToggle?.(event.currentTarget.open)}>
      <summary className="disclosure__summary">{title}</summary>
      <div className="disclosure__body">{children}</div>
    </details>
  );
}
