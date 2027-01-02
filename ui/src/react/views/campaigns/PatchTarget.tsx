import { api } from "../../../api/bridge";
import type { SlotView } from "../../../api/types";
import type { PermissionApi } from "../../state/usePermission";

export type PatchSlot = Pick<SlotView, "slug" | "display_name"> &
  Partial<Pick<SlotView, "variants" | "enabled_variants">>;

export const reapplyHint =
  "当前 Mod 已启用。请先退出星际争霸 II 游戏及战役的独立外置启动器，弥音会自动应用补丁变更。";

export function patchTarget(slots: PatchSlot[], key: string) {
  for (const slot of slots) {
    const variant = slot.variants?.find((item) => slot.slug + "/" + item.id === key);
    if (variant) return { slot: slot.slug, variant: variant.id, active: slot.enabled_variants?.includes(variant.id) };
  }
  return null;
}

/** 同一个目标随提权请求重放，避免先入库、再依赖返回值绑定。 */
export function importOverlay(
  permission: PermissionApi, path: string, password: string | null,
  slot: string, variant: string, name: string | null = null,
) {
  return permission.run(() => api.importPatch(path, password, slot, variant, name), {
    op: "import_patch", args: { path, password, slot, variant, name },
  });
}

export function PatchTargetSelect({ slots, value, disabled, name, onChange }: {
  slots: PatchSlot[];
  value: string;
  disabled: boolean;
  name: string;
  onChange: (value: string) => void;
}) {
  const available = slots.filter((slot) => slot.variants?.length);
  return (
    <select
      className="install__row-select"
      aria-label={"目标 Mod：" + name}
      value={value}
      disabled={disabled || !available.length}
      onChange={(event) => onChange(event.target.value)}
    >
      <option value="">{available.length ? "请选择目标 Mod" : "请先导入目标 Mod"}</option>
      {available.map((slot) => (
        <optgroup key={slot.slug} label={slot.display_name}>
          {slot.variants?.map((item) => (
            <option key={item.id} value={slot.slug + "/" + item.id}>
              {item.name}{item.version && " · " + item.version}{item.name !== item.id && "（" + item.id + "）"}
              {slot.enabled_variants?.includes(item.id) && " · 已启用"}
            </option>
          ))}
        </optgroup>
      ))}
    </select>
  );
}
