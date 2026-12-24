import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, expect, it, vi } from "vitest";

import { api } from "../../../api/bridge";
import type { ImportPreview, Variant } from "../../../api/types";
import { ImportDialog } from "./ImportDialog";

const prepareImport = vi.fn<(_path: string, _entry: string, _secret: string | null) => Promise<ImportPreview>>();
vi.mock("../../../api/bridge", () => ({
  api: {
    prepareImport: (path: string, entry: string, secret: string | null) => prepareImport(path, entry, secret),
    importPackageWith: vi.fn(),
    importPatch: vi.fn(),
  },
}));
vi.mock("../../state/usePermission", () => ({
  usePermissionGate: () => ({ run: (action: () => Promise<unknown>) => action() }),
}));
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const mounted: Array<() => Promise<void>> = [];
afterEach(async () => {
  for (const unmount of mounted.splice(0)) await unmount();
  document.body.innerHTML = "";
  prepareImport.mockReset();
});

function demoPreview(): ImportPreview {
  return {
    path: "D:\\demo.zip",
    source: "metadata",
    slot: "custom",
    conflict: null,
    inspection: {
      path: "D:\\demo.zip",
      installable: true,
      needs_password: false,
      format: "miyin",
      name: "演示",
      author: null,
      version: "1",
      description: null,
      campaign_type: { other: "custom" },
      kind: "campaign",
      id: null,
      requires: [],
      priority: null,
      payloads: [],
      identification: null,
      cover: null,
      tags: [],
      suggested_slot: "custom",
      content_root: "",
      suggested_dir_name: "demo",
      map_count: 1,
      mod_count: 0,
      entry_count: 1,
      unpacked_bytes: 1,
      issues: [],
      companion_issue: {
        level: "warning",
        code: "COMPANION_MANIFEST_INVALID",
        message: "控制面板清单无法解析",
        hint: "战役内容仍可正常导入",
      },
    },
  };
}

it("展示 companion_issue，但不阻止内容安装", async () => {
  prepareImport.mockResolvedValue(demoPreview());
  const host = document.createElement("div");
  document.body.appendChild(host);
  const root = createRoot(host);
  await act(async () => {
    root.render(
      createElement(ImportDialog, {
        entry: "custom",
        slots: [{ slug: "custom", display_name: "自制战役" }],
        droppedPackage: "D:\\demo.zip",
        consumeDropped: () => undefined,
        notify: vi.fn(),
        refresh: vi.fn(),
        onImported: vi.fn(),
      }),
    );
  });
  mounted.push(async () => {
    await act(async () => root.unmount());
    host.remove();
  });

  expect(host.textContent).toContain("控制面板清单无法解析");
  expect(host.textContent).toContain("战役内容仍可正常导入");
  const confirm = [...host.querySelectorAll<HTMLButtonElement>("button")].find(
    (button) => button.textContent === "确认导入",
  );
  expect(confirm?.disabled).toBe(false);
});

it("更新入口误选普通补丁时重新选择目标，不替换原战役", async () => {
  const base = demoPreview();
  prepareImport.mockResolvedValue({
    ...base, path: "overlay.zip", slot: null, source: "manual",
    inspection: { ...base.inspection, kind: "patch", name: "补丁", companion_issue: null },
  });
  const host = document.createElement("div");
  document.body.appendChild(host);
  const root = createRoot(host);
  await act(async () => {
    root.render(createElement(ImportDialog, {
      mode: "update", slot: "wol", variantId: "a",
      slots: [{ slug: "wol", display_name: "自由之翼", variants: [{ id: "b", name: "B" } as Variant] }],
      droppedPackage: "overlay.zip", consumeDropped: vi.fn(), notify: vi.fn(), refresh: vi.fn(), onImported: vi.fn(),
    }));
  });
  mounted.push(async () => { await act(async () => root.unmount()); });
  const confirm = host.querySelector<HTMLButtonElement>(".btn-primary")!;
  const select = host.querySelector<HTMLSelectElement>("select")!;
  expect(confirm.disabled).toBe(true);
  expect(host.textContent).not.toContain("删除现有");
  await act(async () => {
    select.value = "wol/b";
    select.dispatchEvent(new Event("change", { bubbles: true }));
  });
  await act(async () => confirm.click());
  expect(api.importPatch).toHaveBeenCalledWith("overlay.zip", null, "wol", "b", null);
});
