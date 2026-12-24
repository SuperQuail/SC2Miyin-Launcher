import type { Variant } from "../../../../api/types";

/** 卡片就地确认整组删除。删除单独版本及最后一版的提醒只在版本管理页出现。 */
export function DeleteVariantSheet({
  variant,
  onClose,
  onConfirm,
}: {
  variant: Variant;
  onClose: () => void;
  onConfirm: () => void;
}) {
  return (
    <div
      role="group"
      className="variant__removal"
      aria-label={"删除「" + variant.name + "」"}
      onKeyDown={(event) => { if (event.key === "Escape") onClose(); }}
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) onClose();
      }}
    >
      <button type="button" autoFocus onClick={onClose}>取消</button>
      <button type="button" className="variant__remove-all" onClick={onConfirm}>删除整个 Mod</button>
    </div>
  );
}
