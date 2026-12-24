import type { LauncherApi, Variant, VersionRow } from "../types";
import { demoslots, demoInstalledIn, setDemoInstalled } from "./fixtures";

const history = new WeakMap<Variant, VersionRow[]>();
let sequence = 0;

function find(slug: string, id: string) {
  const slot = demoslots.find((item) => item.slug === slug);
  const variant = slot?.variants.find((item) => item.id === id);
  if (!slot || !variant) throw new Error("改版不存在，请刷新战役库。");
  const rows = history.get(variant) ?? [];
  history.set(variant, rows);
  const { version, source, imported_at, size_bytes } = variant;
  const current = { id: JSON.stringify([id, version, imported_at]), version, source, imported_at, size_bytes };
  return { slot, variant, rows, current };
}

export const versionsDemo: Pick<LauncherApi,
  "listVariantVersions" | "previewVariantVersion" | "manageVariantVersion"> = {
  async listVariantVersions(slot, id) {
    const { current, rows } = find(slot, id);
    return { current, history: [...rows] };
  },
  async previewVariantVersion(slot, id) {
    const { variant } = find(slot, id);
    return {
      name: variant.name, incremental: false, registration_id: variant.registration_id,
      version: `2.1.${++sequence}`, writes: 9, deletes: 0, bytes: variant.size_bytes + 1024,
    };
  },
  async manageVariantVersion({ slot, variantId, action, expected }) {
    const { slot: target, variant, rows, current } = find(slot, variantId);
    if (current.id !== expected) throw new Error("当前版本已变化，请刷新后重试。");
    if (action.kind === "deactivate") {
      setDemoInstalled(slot, demoInstalledIn(slot).filter((id) => id !== variantId));
      if (target.active === variantId) target.active = null;
      return [];
    }
    if (action.kind === "delete_last") {
      setDemoInstalled(slot, demoInstalledIn(slot).filter((id) => id !== variantId));
      if (target.active === variantId) target.active = null;
      target.variants = target.variants.filter((v) => v !== variant);
      return [];
    }
    let next: VersionRow;
    if (action.kind === "import") {
      next = { ...current, version: action.preview.version, imported_at: Math.floor(Date.now() / 1000),
        source: "demo-update.zip", size_bytes: action.preview.bytes };
    } else {
      const id = action.kind === "delete_current" ? action.replacement : action.id;
      const index = rows.findIndex((item) => item.id === id);
      if (index < 0) throw new Error("历史版本不存在，请刷新后重试。");
      next = rows.splice(index, 1)[0];
      if (action.kind === "delete") return [];
    }
    if (action.kind !== "delete_current") rows.unshift({ ...current, id: String(++sequence) });
    Object.assign(variant, next, { id: variantId });
    return [];
  },
};
