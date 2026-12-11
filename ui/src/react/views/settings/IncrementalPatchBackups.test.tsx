import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import type { IncrementalPatchBackup } from "../../../api/types";
import { IncrementalPatchRollback } from "../campaigns/IncrementalPatchRollback";
import { IncrementalPatchBackups } from "./IncrementalPatchBackups";

const { list, remove, rollback } = vi.hoisted(() => ({ list: vi.fn(), remove: vi.fn(), rollback: vi.fn() }));
vi.mock("../../../api/bridge", () => ({
  api: { listIncrementalPatchBackups: list, deleteIncrementalPatchBackup: remove, rollbackIncrementalPatch: rollback },
}));
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const backup: IncrementalPatchBackup = {
  id: "backup", slot: "wol", variant_id: "campaign", variant_name: "战役",
  from_version: "1", to_version: "2", size_bytes: 1_000, created_at: 0, can_rollback: true,
};
const refresh = vi.fn();
const notify = vi.fn();
let root: ReturnType<typeof createRoot>;
let host: HTMLElement;
beforeEach(() => {
  vi.resetAllMocks();
  list.mockResolvedValue([backup]);
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
});
afterEach(async () => {
  await act(async () => root.unmount());
  host.remove();
});

async function click(label: string) {
  const button = [...host.querySelectorAll("button")].find((item) => item.textContent?.trim() === label);
  expect(button).toBeDefined();
  await act(async () => button?.click());
}

it("设置页确认后删除指定备份并重新读取列表", async () => {
  list.mockResolvedValueOnce([backup]).mockResolvedValueOnce([]);
  await act(async () => root.render(<IncrementalPatchBackups busy={false} notify={notify} />));
  expect(host.textContent).toContain("战役 · 1 → 2");
  await click("删除备份");
  expect(remove).not.toHaveBeenCalled();
  const confirmation = host.querySelector<HTMLButtonElement>(".sheet__actions .btn-primary");
  await act(async () => confirmation?.click());
  expect(remove).toHaveBeenCalledWith("wol", "campaign", "backup");
  expect(host.textContent).toContain("暂无增量补丁备份");
});

it("版本详情只允许回退与当前版本匹配的备份", async () => {
  list.mockResolvedValue([backup, { ...backup, id: "old", from_version: "0", can_rollback: false }]);
  await act(async () => root.render(
    <IncrementalPatchRollback slot="wol" variantId="campaign" active={false} disabled={false} refresh={refresh} notify={notify} />,
  ));
  await click("回退版本");
  expect(list).toHaveBeenCalledWith("wol", "campaign");
  expect(host.textContent).not.toContain("回退到 0");
  await click("回退到 1");
  expect(rollback).toHaveBeenCalledWith("wol", "campaign", "backup");
  expect(refresh).toHaveBeenCalledOnce();
});
