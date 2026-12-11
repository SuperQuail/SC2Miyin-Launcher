import { useRef, type KeyboardEvent, type PointerEvent } from "react";

/**
 * 栏间分隔条：指针拖动改宽度，键盘 ←/→ 每次 16px，双击复位到默认宽度。
 * `direction` 为 -1 时向左拖是变宽（右侧那一栏）。
 */
export function Splitter({ label, value, min, max, fallback, direction = 1, onChange }: {
  label: string;
  value: number;
  min: number;
  max: number;
  fallback: number;
  direction?: 1 | -1;
  onChange: (width: number) => void;
}) {
  const drag = useRef<{ x: number; start: number } | null>(null);
  const clamp = (width: number) => Math.min(max, Math.max(min, Math.round(width)));

  function onPointerDown(event: PointerEvent<HTMLDivElement>) {
    if (event.button !== 0) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { x: event.clientX, start: value };
  }

  function onPointerMove(event: PointerEvent<HTMLDivElement>) {
    if (!drag.current) return;
    const delta = (event.clientX - drag.current.x) * direction;
    onChange(clamp(drag.current.start + delta));
  }

  function onPointerUp(event: PointerEvent<HTMLDivElement>) {
    if (!drag.current) return;
    drag.current = null;
    event.currentTarget.releasePointerCapture(event.pointerId);
  }

  function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (event.key === "ArrowLeft") onChange(clamp(value - 16 * direction));
    else if (event.key === "ArrowRight") onChange(clamp(value + 16 * direction));
    else if (event.key === "Home") onChange(fallback);
    else return;
    event.preventDefault();
  }

  return (
    <div
      className="pw-splitter"
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuenow={value}
      aria-valuemin={min}
      aria-valuemax={max}
      tabIndex={0}
      title="拖动调整宽度，双击恢复默认"
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onKeyDown={onKeyDown}
      onDoubleClick={() => onChange(fallback)}
    />
  );
}
