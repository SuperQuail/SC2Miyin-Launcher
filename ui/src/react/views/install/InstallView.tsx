import { useEffect, useRef, useState } from "react";

import { api } from "../../../api/bridge";
import { errorText } from "../../../api/errors";
import type { ImportMode, ImportPreview, SlotView } from "../../../api/types";
import { useImportProgress } from "../../state/useImportProgress";
import { usePermissionGate } from "../../state/usePermission";
import { PasswordSheet } from "../campaigns/PasswordSheet";
import { Button } from "../../ui";
import { ImportProgressBar } from "./ImportProgressBar";
import "./install.css";

import { BatchRow, ConflictChoice, SingleCard } from "./InstallCards";
import { IncrementalPatchOptions, type IncrementalPatchSelection } from "./IncrementalPatchOptions";
import { patchBackupChoice } from "../campaigns/incrementalPatchBackupChoice";
import { autoName, customName, fileName, type Row } from "./installRow";

/**
 * 导入战役包（独立一页）。
 *
 * 一次可以拖好几个包，**两种形态共用同一套校验与导入逻辑**（`install()` 一个入口）：
 * - 只有 1 个包：居中那张卡片 —— 封面 + 左标签右值的属性表，和以前一样；
 * - 2 个及以上：清单，每行一个包、各自选归属，底下「全部导入」逐行跑，一个失败不中止整批。
 *
 * **归属判定的可信度**两处都照旧摆明（AGENTS §14.7）—— 不许把推断说成确定的。
 */
export function InstallView({
  entry = "campaign",
  slots,
  droppedPackages,
  consumeDropped,
  notify,
  onBack,
  onInstalled,
}: {
  /** 战役包还是自制战役包 —— 交给后端预检时按哪套规则认归属。 */
  entry?: "campaign" | "custom";
  slots: SlotView[];
  /** 拖进来的包（可能是好几个）。 */
  droppedPackages: string[];
  consumeDropped: () => void;
  notify: (kind: "info" | "success" | "warning" | "error", message: string) => void;
  onBack: () => void;
  onInstalled: (slot: string) => void;
}) {
  /** 提权闸门：装包是写盘动作，被拒时先弹说明（读包那一步不受影响）。 */
  const permission = usePermissionGate();
  const [rows, setRows] = useState<Row[]>([]);
  /**
   * 行的编号来源（同一个文件可以加两次）。
   *
   * 用 ref 而不是 state：同一拍里连加两个包（连点两次「添加包」）时，
   * state 里那个值还没更新，两行会拿到同一个编号 —— 于是 patch() 一次改两行。
   */
  const rowSeq = useRef(0);
  const previewSeq = useRef(0);
  const previewRequests = useRef(new Map<number, number>());
  const [mode, setMode] = useState<ImportMode>("overwrite");
  const [checking, setChecking] = useState(false);
  const [busy, setBusy] = useState(false);
  /** 正在装哪个包、批量里排第几 —— 底部进度条上那行字。 */
  const [progressLabel, setProgressLabel] = useState<{
    name: string;
    count: number;
    total: number;
  } | null>(null);
  /** 当前这个包自己的安装进度；结束时停一会儿再收起。 */
  const importProgress = useImportProgress();
  /** 正在问密码的那一行（`wrong` = 上一次填的密码不对）。 */
  const [asking, setAsking] = useState<{ id: number; wrong: boolean } | null>(null);

  /** 新的一行。 */
  function makeRow(path: string): Row {
    rowSeq.current += 1;
    return {
      id: rowSeq.current,
      path,
      preview: null,
      incremental: null,
      error: null,
      target: "",
      name: null,
      state: "idle",
      failure: null,
      password: null,
    };
  }

  /** 补一行 / 改一行。 */
  function patch(id: number, changes: Partial<Row>): void {
    setRows((current) => current.map((row) => (row.id === id ? { ...row, ...changes } : row)));
  }

  /**
   * 预检一个包（不写任何文件）。
   *
   * 加密包会带着已有密码再问一次；后端说还缺（或密码错）就把密码框弹出来 ——
   * 这一步**不是错误**，所以 `error` 要清掉。
   */
  async function inspect(row: Row): Promise<ImportPreview | null> {
    try {
      const incremental = await api.inspectIncrementalPatch(row.path);
      if (incremental) {
        patch(row.id, { preview: null });
        const selection = { info: incremental, targetIndex: 0, version: "", preview: null, backupChoice: null };
        void previewPatch(row, selection, 0);
        return null;
      }
      const preview = await api.prepareImport(row.path, entry, row.password);
      patch(row.id, { preview, target: preview.slot ?? "", error: null });
      if (preview.inspection.needs_password) {
        setAsking({ id: row.id, wrong: row.password !== null });
      }
      return preview;
    } catch (error) {
      patch(row.id, { error: errorText(error) });
      return null;
    }
  }

  async function previewPatch(row: Row, selection: IncrementalPatchSelection, targetIndex: number, targetVersion?: string) {
    const target = selection.info.targets[targetIndex];
    // 核心按路线顺序返回可达版本，终点即最高可达版本。
    const version = targetVersion ?? target?.target_versions.at(-1) ?? "";
    const next = { ...selection, targetIndex, version, preview: null, backupChoice: null };
    patch(row.id, { incremental: next, error: null });
    if (!target || !version) return;
    const request = ++previewSeq.current;
    previewRequests.current.set(row.id, request);
    try {
      const preview = await api.previewIncrementalPatch(row.path, target.slot, target.variant_id, version);
      if (previewRequests.current.get(row.id) === request) patch(row.id, { incremental: { ...next, preview } });
    } catch (error) {
      if (previewRequests.current.get(row.id) === request) patch(row.id, { error: errorText(error) });
    } finally {
      if (previewRequests.current.get(row.id) === request) previewRequests.current.delete(row.id);
    }
  }

  /** 正在问密码的那一行。 */
  async function unlock(password: string): Promise<void> {
    const target = asking;
    const row = target && rows.find((item) => item.id === target.id);
    if (!row) return;

    patch(row.id, { password });
    const preview = await inspect({ ...row, password });
    if (preview && !preview.inspection.needs_password) {
      setAsking(null);
    } else {
      setAsking({ id: row.id, wrong: true });
    }
  }

  /** 逐个预检；一个包无法识别不影响别的包。 */
  async function inspectAll(paths: string[]): Promise<void> {
    const fresh = paths.map((path) => makeRow(path));
    setRows(fresh);
    setMode("overwrite");
    setChecking(true);
    try {
      for (const row of fresh) await inspect(row);
    } finally {
      setChecking(false);
    }
  }

  // 拖进来的包：全部预检，然后把它们从外壳的暂存里取走（免得切页又预检一遍）
  useEffect(() => {
    if (droppedPackages.length === 0) return;
    consumeDropped();
    void inspectAll(droppedPackages);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [droppedPackages]);

  /** 再添一个包（文件对话框一次只给一个；拖进来才能一次多个）。 */
  async function add(): Promise<void> {
    const path = await api.pickPackage();
    if (path) await addPath(path);
  }

  /** 从**文件夹**导入（作者直接发的、已经解开的包）。 */
  async function addFolder(): Promise<void> {
    const path = await api.pickPackageFolder();
    if (path) await addPath(path);
  }

  async function addPath(path: string): Promise<void> {
    const row = makeRow(path);
    setRows((current) => [...current, row]);
    setChecking(true);
    try {
      await inspect(row);
    } finally {
      setChecking(false);
    }
  }

  function remove(id: number): void {
    previewRequests.current.delete(id);
    setRows((current) => current.filter((row) => row.id !== id));
  }

  /** 能装的那些行：预检成功、还没装过、**加密包先解锁**（没解锁别让人以为点了就会装）。 */
  const installable = rows.filter(
    (row) => row.state !== "ok" && (row.incremental
      ? keepBackupFor(row) !== null
      : row.preview !== null && !row.preview.inspection.needs_password),
  );
  const anyConflict = rows.some((row) => row.preview?.conflict);

  function patchTargetEnabled(selection: IncrementalPatchSelection): boolean {
    const target = selection.info.targets[selection.targetIndex];
    if (!target) return false;
    return slots.find((slot) => slot.slug === target.slot)?.enabled_variants?.includes(target.variant_id) ?? false;
  }

  function keepBackupFor(row: Row): boolean | null {
    const selected = row.incremental;
    if (!selected || patchTargetEnabled(selected)) return null;
    return selected?.preview ? patchBackupChoice(selected.preview.backup_bytes, selected.backupChoice) : null;
  }

  function patchOptions(row: Row) {
    const selection = row.incremental;
    if (!selection || row.state === "ok") return null;
    return <IncrementalPatchOptions
      selection={selection}
      disabled={busy}
      targetEnabled={patchTargetEnabled(selection)}
      error={row.error}
      onTarget={(index) => void previewPatch(row, selection, index)}
      onVersion={(version) => void previewPatch(row, selection, selection.targetIndex, version)}
      onBackupChoice={(backupChoice) => patch(row.id, { incremental: { ...selection, backupChoice } })}
    />;
  }

  /**
   * 导入 —— **两种形态唯一的入口**。
   *
   * **每份独立成败**：一个包失败只记在它自己那一行，后面的照装 ——
   * 拖进来一批却因为第三个包坏了就全停下，是最烦人的那种。
   */
  async function install(): Promise<void> {
    const queue = rows.filter((row) => row.state !== "ok" && (!row.incremental || keepBackupFor(row) !== null));
    if (queue.length === 0) {
      notify("warning", "请先添加要导入的战役包");
      return;
    }

    setBusy(true);
    const failures: string[] = [];
    let installed = 0;
    let lastSlot = "";
    let lastName = "";

    try {
      for (let index = 0; index < queue.length; index += 1) {
        const row = queue[index];
        const name = customName(row) ?? autoName(row);

        if (row.incremental) {
          const selected = row.incremental;
          const preview = selected.preview;
          const keepBackup = keepBackupFor(row);
          const target = selected.info.targets[selected.targetIndex];
          if (!preview || !target || keepBackup === null) continue;
          const confirmed = {
            slot: target.slot, variantId: target.variant_id, targetVersion: preview.to_version,
            expectedFrom: preview.from_version, expectedBackupBytes: preview.backup_bytes, keepBackup,
          };
          try {
            await permission.run(() => api.applyIncrementalPatch({ path: row.path, ...confirmed }), {
              op: "apply_incremental_patch", args: { path: row.path, confirmed },
            });
            installed += 1;
            lastSlot = target.slot;
            lastName = name;
            patch(row.id, { state: "ok", failure: null });
          } catch (error) {
            const why = errorText(error);
            failures.push(name + "：" + why);
            patch(row.id, { state: "failed", failure: why, incremental: { ...selected, preview: null, backupChoice: null }, error: why });
          }
          continue;
        }

        if (!row.preview) {
          const why = row.error ?? "校验未通过";
          failures.push(name + "：" + why);
          patch(row.id, { state: "failed", failure: why });
          continue;
        }
        if (row.preview.inspection.needs_password) {
          const why = "该包已加密，请先输入密码";
          failures.push(name + "：" + why);
          patch(row.id, { state: "failed", failure: why });
          continue;
        }
        if (!row.target && row.preview.inspection.kind !== "patch") {
          const why = "尚未选择目标战役，请选择后重试";
          failures.push(name + "：" + why);
          patch(row.id, { state: "failed", failure: why });
          continue;
        }

        try {
          const custom = customName(row);
          setProgressLabel({ name, count: index + 1, total: queue.length });
          importProgress.reset();
          if (row.preview.inspection.kind === "patch") {
            await permission.run(() => api.importPatch(row.path, row.password), {
              op: "import_patch", args: { path: row.path, password: row.password },
            });
          } else await permission.run(
            () => api.importPackageWith(row.path, row.target, mode, row.password, custom),
            {
              op: "import_package",
              args: { path: row.path, slot: row.target, mode, password: row.password, name: custom },
            },
          );
          installed += 1;
          lastSlot = row.target;
          lastName = name;
          patch(row.id, { state: "ok", failure: null });
          importProgress.settle("done");
        } catch (error) {
          const why = errorText(error);
          failures.push(name + "：" + why);
          patch(row.id, { state: "failed", failure: why });
          importProgress.settle("failed");
        }
      }
    } finally {
      setBusy(false);
    }

    if (failures.length === 0) {
      notify("success", installed === 1 ? "已导入：" + lastName : "已导入 " + installed + " 个包");
    } else if (installed === 0) {
      notify("error", "全部导入失败：" + failures.join("；"));
    } else {
      notify("warning", "成功 " + installed + " 个，失败 " + failures.length + " 个：" + failures.join("；"));
    }

    // 全成功才回来源页（老行为）；有失败就留在这一页，用户能看见哪一份红了再重试
    const hasPendingPatch = rows.some((row) => row.state !== "ok" && row.incremental && !queue.includes(row));
    if (installed > 0 && failures.length === 0 && !hasPendingPatch) onInstalled(lastSlot);
  }

  const single = rows.length === 1 ? rows[0] : null;
  /** 正在问密码的那一行（找不到就说明它被移除了）。 */
  const locked = asking ? (rows.find((row) => row.id === asking.id) ?? null) : null;

  return (
    <div className="install">
      <header className="install__head">
        <Button variant="outline" onClick={onBack}>
          ← 返回
        </Button>
        <h2 className="install__title">导入战役包</h2>
        <Button variant="text" onClick={onBack}>
          关闭
        </Button>
      </header>

      {rows.length === 0 && (
        <>
          <button className="install__drop" type="button" onClick={() => void add()} disabled={busy}>
            <span className="install__drop-title">将战役包拖放到此处</span>
            <span className="install__drop-hint">
              可一次拖放多个包批量导入，也可点击选择文件（支持 zip / 7z / rar；加密包会提示输入密码）。
              此步骤仅进行校验，不会写入任何文件。
            </span>
          </button>
          <div className="install__drop-more">
            <Button variant="text" disabled={busy} onClick={() => void addFolder()}>
              或从文件夹导入（适用于已解压的包）
            </Button>
          </div>
        </>
      )}

      {/* 只有一个包：居中属性表（用户选的「A · 对齐 HMCL」那版） */}
      {single && (
        <SingleCard
          patchOptions={patchOptions(single)}
          row={single}
          slots={slots}
          mode={mode}
          busy={busy}
          checking={checking}
          installable={installable.length > 0}
          onMode={setMode}
          onTarget={(target) => patch(single.id, { target })}
          onName={(name) => patch(single.id, { name })}
          onReplace={() => remove(single.id)}
          onUnlock={() => setAsking({ id: single.id, wrong: single.password !== null })}
          onInstall={() => void install()}
        />
      )}

      {/* 两个及以上：清单 */}
      {rows.length >= 2 && (
        <section className="install__card">
          <div className="install__rows">
            <div className="install__list-head">
              <span className="install__list-title">
                待导入
                <span className="install__tag">{rows.length}</span>
              </span>
              {checking && <span className="install__hint">正在逐个校验…</span>}
            </div>

            {anyConflict && <ConflictChoice mode={mode} onMode={setMode} batch />}

            <div className="install__list">
              {rows.map((row) => (
                <BatchRow
                  patchOptions={patchOptions(row)}
                  key={row.id}
                  row={row}
                  slots={slots}
                  busy={busy}
                  onTarget={(target) => patch(row.id, { target })}
                  onName={(name) => patch(row.id, { name })}
                  onRemove={() => remove(row.id)}
                  onUnlock={() => setAsking({ id: row.id, wrong: row.password !== null })}
                />
              ))}
            </div>
          </div>

          <footer className="install__foot">
            <div className="install__foot-left">
              <Button variant="text" disabled={busy} onClick={() => void add()}>
                ＋ 添加包
              </Button>
              <Button variant="text" disabled={busy} onClick={() => void addFolder()}>
                ＋ 从文件夹
              </Button>
            </div>
            <Button
              variant="primary"
              size="lg"
              loading={busy}
              disabled={installable.length === 0}
              onClick={() => void install()}
            >
              全部导入（{installable.length}）
            </Button>
          </footer>
        </section>
      )}

      {/* 加密包：预检回 needs_password 时弹这里，填完重新预检 */}
      {asking && locked && (
        <PasswordSheet
          source={fileName(locked.path)}
          wrong={asking.wrong}
          onCancel={() => setAsking(null)}
          onSubmit={unlock}
        />
      )}

      {/* 导入进度：钉在页面底部，导入进行时出现，结束停一会儿再收起（useImportProgress 管） */}
      {(busy || importProgress.outcome !== null) && progressLabel && (
        <div className="install__progress-rail">
          <ImportProgressBar
            stage={importProgress.stage}
            percent={importProgress.percent}
            files={importProgress.files}
            totalFiles={importProgress.totalFiles}
            bytes={importProgress.bytes}
            outcome={importProgress.outcome}
            label={"正在导入「" + progressLabel.name + "」"}
            count={progressLabel.count}
            total={progressLabel.total}
          />
        </div>
      )}
    </div>
  );
}
