import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { PackageDropContext, useModDrop } from "../lib/packageDrop";
import { useShellEffects } from "./useShellEffects";

type Payload = { type: "enter" | "leave" | "over" } | { type: "drop"; paths: string[] };
const mocks = vi.hoisted(() => ({
  send: (_e: { payload: Payload }) => {},
  stop: vi.fn(),
  nav: { view: "campaigns", openInstall: vi.fn() },
  library: { setDroppedPackages: vi.fn() },
  notify: vi.fn(),
}));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: (listen: typeof mocks.send) => {
      mocks.send = listen;
      return Promise.resolve(mocks.stop);
    },
  }),
}));
vi.mock("../state/AppState", () => ({
  useAppState: () => ({
    isDesktop: true,
    installation: { bootstrap: vi.fn() },
    nav: mocks.nav, library: mocks.library, notify: mocks.notify,
    merge: { check: vi.fn() }, update: { autoCheckUpdate: vi.fn() }, ensureTools: vi.fn(),
  }),
}));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
const receive = vi.fn();
let root: ReturnType<typeof createRoot>;

function Panel({ name }: { name: string }) {
  useModDrop({ kind: "version", name, accept: (path) => receive(name, path) });
  return null;
}

function Shell({ name }: { name?: string }) {
  const { dragging, receiver } = useShellEffects();
  return (
    <PackageDropContext.Provider value={receiver}>
      {name && <Panel key={name} name={name} />}
      {dragging?.detail}
    </PackageDropContext.Provider>
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  mocks.nav.view = "campaigns";
  const container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  expect(mocks.stop).toHaveBeenCalledOnce();
  document.body.innerHTML = "";
});

async function show(name?: string) {
  await act(async () => root.render(<Shell name={name} />));
}

async function emit(payload: Payload) {
  await act(async () => mocks.send({ payload }));
}

it("桌面拖放事件只交给活跃的 Mod 面板，离开时不写入", async () => {
  await show("测试战役");
  await emit({ type: "enter" });
  await emit({ type: "over" });
  expect(document.body.textContent).toContain("测试战役");
  await emit({ type: "leave" });
  expect(receive).not.toHaveBeenCalled();
  await emit({ type: "over" });
  await emit({ type: "drop", paths: ["D:/版本.zip"] });
  expect(receive).toHaveBeenCalledExactlyOnceWith("测试战役", "D:/版本.zip");
  expect(mocks.nav.openInstall).not.toHaveBeenCalled();
  expect(mocks.library.setDroppedPackages).not.toHaveBeenCalled();
});

it("拖动中切换 Mod 或返回列表时拒绝跨目标投递", async () => {
  await show("甲");
  await emit({ type: "enter" });
  await show("乙");
  await emit({ type: "drop", paths: ["a.zip"] });
  await emit({ type: "enter" });
  await show();
  await emit({ type: "drop", paths: ["b.zip"] });
  expect(mocks.notify).toHaveBeenCalledTimes(2);
  expect(receive).not.toHaveBeenCalled();
  expect(mocks.nav.openInstall).not.toHaveBeenCalled();
});

it("管理页之外仍可批量拖入，保留自制战役归属，在安装页仅追加", async () => {
  mocks.nav.view = "custom";
  await show();
  await emit({ type: "drop", paths: ["a.7z", " ", "b.rar"] });
  expect(mocks.nav.openInstall).toHaveBeenCalledExactlyOnceWith("custom");
  expect(mocks.library.setDroppedPackages).toHaveBeenLastCalledWith(["a.7z", "b.rar"]);
  mocks.nav.view = "install";
  await emit({ type: "drop", paths: ["c.zip"] });
  expect(mocks.nav.openInstall).toHaveBeenCalledOnce();
  expect(mocks.library.setDroppedPackages).toHaveBeenLastCalledWith(["c.zip"]);
});

it("整组乱序分卷按一个更新包接收，混入另一包则拒绝", async () => {
  const volumes = await import("../lib/volumes");
  const resolve = vi.spyOn(volumes, "packageGroups").mockResolvedValueOnce([
    { path: "包.7z.001", bytes: 100, count: 2, stamp: "1", error: null },
  ]);
  await show("分卷测试");
  await emit({ type: "enter" });
  await emit({ type: "drop", paths: ["包.7z.002", "包.7z.001"] });
  expect(receive).toHaveBeenCalledExactlyOnceWith("分卷测试", "包.7z.001");
  await emit({ type: "drop", paths: ["包.zip", "其他.zip"] });
  expect(receive).toHaveBeenCalledOnce();
  expect(mocks.notify).toHaveBeenCalledOnce();
  resolve.mockRestore();
});
