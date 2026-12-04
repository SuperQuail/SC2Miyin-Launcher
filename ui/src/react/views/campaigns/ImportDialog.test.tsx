import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react-dom/test-utils";
import { afterEach, expect, it, vi } from "vitest";

import type { ImportPreview } from "../../../api/types";
import { ImportDialog } from "./ImportDialog";

const prepareImport = vi.fn<(_path: string, _entry: string, _secret: string | null) => Promise<ImportPreview>>();
vi.mock("../../../api/bridge", () => ({
  api: {
    prepareImport: (path: string, entry: string, secret: string | null) => prepareImport(path, entry, secret),
    importPackageWith: vi.fn(),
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

it("展示 companion_issue，但不阻止内容安装", async () => {
  prepareImport.mockResolvedValue({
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
  });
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
  expect(host.textContent).toContain("控制面板不可用不会阻止战役内容导入");
  const confirm = [...host.querySelectorAll<HTMLButtonElement>("button")].find(
    (button) => button.textContent === "确认导入",
  );
  expect(confirm?.disabled).toBe(false);
});
