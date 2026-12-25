import { useRef } from "react";

import type { Variant } from "../../../../api/types";
import { useDismissOutside } from "../../../lib/useDismissOutside";

/**
 * 卡片就地确认整组删除。删除单独版本及最后一版的提醒只在版本管理页出现。
 *
 * 收起走 `useDismissOutside`（点到外面 / 焦点移到外面）：不能用 `onBlur` + `relatedTarget`，
 * WebKit 里鼠标按到自己的按钮上焦点不会跟过去，`relatedTarget` 为 null 会被当成「点到了外面」，
 * 还没等到 click 控件就先被收起，点了「删除整个 Mod」没有任何反应。
 */
export function DeleteVariantSheet({
  variant,
  onClose,
  onConfirm,
}: {
  variant: Variant;
  onClose: () => void;
  onConfirm: () => void;
}) {
  const group = useRef<HTMLDivElement>(null);
  useDismissOutside(group, onClose);

  return (
    <div
      ref={group}
      role="group"
      className="variant__removal"
      aria-label={"删除「" + variant.name + "」"}
      onKeyDown={(event) => { if (event.key === "Escape") onClose(); }}
    >
      <button type="button" autoFocus onClick={onClose}>取消</button>
      <button type="button" className="variant__remove-all" onClick={onConfirm}>删除整个 Mod</button>
    </div>
  );
}
