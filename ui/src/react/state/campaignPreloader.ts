import type { SlotView } from "../../api/types";

function idle() {
  return new Promise<void>((resolve) => {
    if (typeof requestIdleCallback === "function") requestIdleCallback(() => resolve(), { timeout: 1500 });
    else setTimeout(resolve, 100);
  });
}

/** 首次载入只记录已装版本。后续导入或覆盖的版本在后台逐个预读，失败留待打开战役时重试。 */
export function campaignPreloader(load: (slot: string, id: string, mode: "preload") => Promise<unknown>) {
  let previous: Map<string, string> | undefined;
  let pending = Promise.resolve();
  return (slots: SlotView[]) => {
    const next = new Map<string, string>();
    for (const slot of slots) {
      for (const v of slot.variants) {
        const key = JSON.stringify([slot.slug, v.id]);
        const stamp = JSON.stringify([v.imported_at, v.version, v.size_bytes, v.map_count, v.mod_count]);
        next.set(key, stamp);
        if (!previous || previous.get(key) === stamp) continue;
        pending = pending.then(async () => {
          if (previous?.get(key) !== stamp) return;
          await idle();
          if (previous?.get(key) !== stamp) return;
          await load(slot.slug, v.id, "preload");
        }).catch(() => {});
      }
    }
    previous = next;
  };
}
