import { useEffect, useRef } from "react";

import type { SlotView } from "../../api/types";
import { setParams, useRoute } from "../lib/router";

const pendingKey = "miyin.guide.manage.pending";

interface NewMod {
  slot: string;
  id: string;
}

function readPending(): NewMod | null {
  try {
    const item: unknown = JSON.parse(localStorage.getItem(pendingKey) ?? "null");
    if (item && typeof item === "object" && "slot" in item && typeof item.slot === "string" &&
      "id" in item && typeof item.id === "string") return { slot: item.slot, id: item.id };
  } catch {
    // 本地存储不可用时仍能跟随这一轮导入。
  }
  return null;
}

function remember(item: NewMod | null) {
  try {
    if (item) localStorage.setItem(pendingKey, JSON.stringify(item));
    else localStorage.removeItem(pendingKey);
  } catch {
    // 只影响跨启动恢复。
  }
}

/** 等待整批操作结束再指向第一份成功安装的 Mod。预检、增量包和普通补丁不会调用这里。 */
export function useFirstMod(slots: SlotView[], completed: boolean) {
  const route = useRoute();
  const pending = useRef<NewMod | null | undefined>(undefined);
  if (pending.current === undefined) pending.current = readPending();

  useEffect(() => {
    const item = pending.current;
    if (!item) return;
    if (!completed) {
      if (route.view === "install" || !slots.length) return;
      const found = slots.find((s) => s.slug === item.slot)?.variants.some((v) => v.id === item.id);
      if (found && route.guideMod !== item.id) {
        setParams({
          view: item.slot === "custom" ? "custom" : "campaigns",
          slot: item.slot, variant: "", guideMod: item.id, entry: "",
        });
      }
    }
    pending.current = null;
    remember(null);
  }, [completed, route, slots]);

  return (slot: string, id: string) => {
    if (completed || pending.current || !id) return;
    const item = { slot, id };
    pending.current = item;
    remember(item);
  };
}
