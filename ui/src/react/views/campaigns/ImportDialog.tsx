import { useEffect, useState, type ReactNode } from "react";

import { formatBytes } from "../../../api/art";
import { api } from "../../../api/bridge";
import { errorText } from "../../../api/errors";
import type { ImportMode, ImportPreview, PackageInspection } from "../../../api/types";
import { useImportProgress } from "../../state/useImportProgress";
import { usePermissionGate } from "../../state/usePermission";
import { Button } from "../../ui";
import { ImportProgressBar } from "../install/ImportProgressBar";
import { importOverlay, patchTarget, PatchTargetSelect, reapplyHint, type PatchSlot } from "./PatchTarget";
import { PasswordSheet } from "./PasswordSheet";
import "./import-dialog.css";

/**
 * 导入战役包对话框。
 *
 * 选文件（或拖入）→ 预检 → 确认 → 进库。战役列表页与某个战役的菜单页都用它：
 * 后者带 `mode="update"` + `slot` + `variantId`，表示替换现有版本。
 *
 * 外壳通过 `importNonce` 传递一次「开始」的信号，对话框不暴露任何对外方法。
 */
import { packageGroups, verifyGroup, VolumeInfo, type PackageGroup } from "../../lib/volumes";
export function ImportDialog({
  entry = "campaign",
  mode = "import",
  slot = "",
  variantId = "",
  importNonce = 0,
  slots,
  droppedPackage,
  consumeDropped,
  notify,
  refresh,
  onImported,
  onBusy,
}: {
  /** 从哪个入口打开；`custom` 表示「自制战役」页，该入口不判断包属于哪部原版战役。 */
  entry?: "campaign" | "custom";
  /** `update` 表示更新某个战役：删除现有版本后安装新版本。 */
  mode?: "import" | "update";
  /** 更新模式下指定的目标战役；有值即按该战役更新，不依赖包的识别结果。 */
  slot?: string;
  /** 更新模式下指定的已安装版本；空串表示由后端按包的身份查找。 */
  variantId?: string;
  /** 每次 +1 就打开一次文件选择器（外壳按钮的入口）。 */
  importNonce?: number;
  slots: PatchSlot[];
  /** 被拖进窗口的包路径。 */
  droppedPackage: string | null;
  consumeDropped: () => void;
  notify: (kind: "info" | "success" | "error", text: string) => void;
  /** 库变了，让外壳重新读一遍槽位。 */
  refresh: () => void;
  /** 导入/更新完成，去这个槽位的菜单页。 */
  onImported: (slot: string) => void;
  /** 是否正在执行；外壳借此禁用「导入战役包」按钮并切换文案。 */
  onBusy?: (busy: boolean) => void;
}) {
  const isCustomEntry = entry === "custom";
  /** 界面上怎么称呼这一条：「改版」或「版本」（AGENTS §14.2）。 */
  const entryNoun = isCustomEntry ? "版本" : "改版";
  const isUpdate = mode === "update";
  /** 提权闸门：导入 / 更新是写盘动作（预检那一步不拦）。 */
  const permission = usePermissionGate();

  /** 正在处理的导入：选好文件、预检完、等用户确认。 */
  const [pending, setPending] = useState<{ preview: ImportPreview; slot: string; mode: ImportMode } | null>(null);
  const [importing, setImporting] = useState(false);
  const [progressLabel, setProgressLabel] = useState<string | null>(null);
  const importProgress = useImportProgress();
  // 忙碌状态要通知外壳（用于禁用「导入战役包」按钮）；放在副作用里上报，
  // 避免在渲染过程中通知父组件。
  useEffect(() => {
    onBusy?.(importing);
  }, [importing, onBusy]);

  /** 二次确认弹窗是否打开（高置信度归属被修改时）。 */
  const [overrideOpen, setOverrideOpen] = useState(false);

  /** 加密包用过的密码（没加密就是 null）。 */
  const [password, setPassword] = useState<string | null>(null);
  /** 密码框开着没有；`passwordWrong` 表示上一次填的不对。 */
  const [asking, setAsking] = useState(false);
  const [passwordWrong, setPasswordWrong] = useState(false);

  const inspection: PackageInspection | null = pending?.preview.inspection ?? null;
  const preview: ImportPreview | null = pending?.preview ?? null;
  const isPatch = inspection?.kind === "patch";
  const companionIssue = inspection?.companion_issue ?? null;

  /** 自动识别失败时才提示用户选择归属；归属始终可手动修改。 */
  const needsTarget = !isCustomEntry && pending !== null && pending.preview.slot === null;

  /**
   * 要显示给用户看的预检提示。
   *
   * 自制战役入口滤掉「归属」相关的若干条：该页的归属由用户确定，
   * 再提示「包内没有声明归属，已按地图文件名判定为自由之翼」会造成误导。
   */
  const aboutBelonging = new Set(["NO_METADATA", "CAMPAIGN_IDENTIFIED", "CAMPAIGN_UNKNOWN"]);
  const shownIssues = (inspection?.issues ?? []).filter(
    (issue) =>
      (!isCustomEntry || !aboutBelonging.has(issue.code)) &&
      issue.code !== inspection?.companion_issue?.code,
  );

  const pendingName = inspection?.name ?? inspection?.suggested_dir_name ?? "未命名战役";

  /** 信息来源的措辞：自动识别只是推测，不表述为确定结果。 */
  const sourceLabel = (() => {
    if (preview?.source === "metadata") return "包内声明的资料片";
    if (preview?.source === "inferred") return "自动识别";
    return "未能识别";
  })();

  const identification = inspection?.identification ?? null;
  const evidenceText = identification?.detail ? "依据：" + identification.detail : "";

  /**
   * 高置信度归属：包内明确声明了资料片，或证据链给出的是精确证据。
   * 地图名前缀等启发式证据不计入，用户改到其他战役属正常操作。
   */
  const highConfidence = (() => {
    if (!preview || preview.slot === null) return false;
    if (preview.source === "metadata") return true;
    return identification != null && identification.evidence !== "map_name_prefix";
  })();

  /** 用户把归属改到了别处。 */
  const targetChanged =
    pending !== null && preview?.slot != null && pending.slot !== preview.slot;

  /**
   * 需要二次确认的情形：高置信度归属被用户改到其他战役。只提示，不禁止。
   */
  const overrideWarning = !isCustomEntry && highConfidence && targetChanged;

  const nameOf = (slug: string | null | undefined): string => {
    if (!slug) return "";
    return slots.find((item) => item.slug === slug)?.display_name ?? slug;
  };
  const identifiedName = nameOf(preview?.slot);
  const chosenName = nameOf(pending?.slot);

  /** 冲突时的版本关系说明。 */
  const conflictText = (() => {
    const conflict = preview?.conflict;
    if (!conflict) return "";
    const labels: Record<string, string> = {
      newer: "较新版本",
      same: "相同版本",
      older: "较旧版本",
      unknown: "无法比较",
    };
    const incoming = conflict.incoming_version ?? "未标注版本";
    const existing = conflict.existing_version ?? "未标注版本";
    return (
      "战役库已有「" + conflict.existing_name + "」" + existing +
      "，本次导入 " + incoming + "（" + labels[conflict.relation] + "）"
    );
  })();

  /**
   * 预检一个包 —— 选文件与拖入走同一条路径。
   *
   * 加密包会带上已有密码询问；后端仍报缺少密码（或密码错误）时打开密码框。
   */
  const [group, setGroup] = useState<PackageGroup>();
  async function prepare(path: string, secret: string | null = password): Promise<void> {
    setImporting(true);
    try {
      const [pack] = await packageGroups([path]);
      setGroup(pack);
      setPending(null);
      if (pack.error) throw new Error(pack.error);
      const result = await api.prepareImport(pack.path, entry, secret);
      setPending({
        preview: result,
        // 更新模式：目标优先用调用方点明的；否则采信识别结果。自制战役入口由入口定死。
        slot: result.inspection.kind === "patch" ? "" : slot || (isCustomEntry ? "custom" : (result.slot ?? "")),
        mode: "rename",
      });
      if (result.inspection.needs_password) {
        setPasswordWrong(secret !== null);
        setAsking(true);
      } else {
        setAsking(false);
      }
    } catch (error) {
      notify("error", errorText(error));
    } finally {
      setImporting(false);
    }
  }

  /** 用户提交密码：保存后带着密码重新预检。 */
  async function applyPassword(secret: string): Promise<void> {
    const path = pending?.preview.path;
    if (!path) return;
    setPassword(secret);
    await prepare(path, secret);
  }

  /** 选择压缩包并预检。 */
  async function pickAndPrepare(): Promise<void> {
    try {
      const path = await api.pickPackage();
      if (!path) return;
      // 换包时清空上个包留下的密码：密码与包绑定
      setPassword(null);
      await prepare(path, null);
    } catch (error) {
      notify("error", errorText(error));
    }
  }

  // 外壳按钮触发时取一次文件；importNonce 为 0 时不触发。
  useEffect(() => {
    if (importNonce > 0) void pickAndPrepare();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [importNonce]);

  // 拖进来的包：交给同一套预检流程，处理完通知外壳清掉
  useEffect(() => {
    if (!droppedPackage) return;
    consumeDropped();
    setPassword(null);
    void prepare(droppedPackage, null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [droppedPackage]);

  const targetMod = isPatch && pending ? patchTarget(slots, pending.slot) : null;
  async function confirmPatchImport(): Promise<void> {
    if (!pending || !targetMod) return;
    setImporting(true);
    setProgressLabel("正在安装补丁");
    importProgress.reset();
    try {
      await verifyGroup(group);
      await importOverlay(permission, pending.preview.path, password, targetMod.slot, targetMod.variant);
      importProgress.settle("done");
      setPending(null);
      setGroup(undefined);
      notify("success", "补丁已导入。" + (targetMod.active ? "已同步应用到此 Mod。" : ""));
      refresh();
      onImported(targetMod.slot);
    } catch (error) {
      importProgress.settle("failed");
      notify("error", errorText(error));
    } finally {
      setImporting(false);
    }
  }

  /** 真正执行导入（或更新）。 */
  async function doImport(): Promise<void> {
    const current = pending;
    if (!current || !current.slot) return;
    const target = current.slot;

    setImporting(true);
    setProgressLabel(isPatch ? "正在安装补丁" : "正在导入包");
    importProgress.reset();
    try {
      await verifyGroup(group);
      // 更新：删除旧版本并安装新版本，相关记录由后端迁移
      if (isUpdate) {
        const result = await permission.run(
          () =>
            api.updateVariantFromPackage(
              target,
              variantId || null,
              current.preview.path,
              password,
            ),
          {
            op: "update_variant_from_package",
            args: {
              slot: target,
              variantId: variantId || null,
              path: current.preview.path,
              password,
            },
          },
        );
        setPending(null);
        setGroup(undefined);
        refresh();
        // 走助手重放时可能拿不到结果，此时改用不带名称的提示。
        importProgress.settle("done");
        notify("success", result ? "已更新「" + result.variant.name + "」" : "已更新");

        // 模组由启动器自动管理，这里只提示新包新增的模组
        if (result && result.addedMods.length > 0) {
          notify("info", "新包包含 " + result.addedMods.length + " 个新模组，启动器会自动管理");
        }
        if (result && result.warnings.length > 0) {
          notify("info", result.warnings[0]);
        }
        onImported(target);
        return;
      }

      const created = await permission.run(
        () => api.importPackageWith(current.preview.path, target, current.mode, password),
        {
          op: "import_package",
          args: {
            path: current.preview.path,
            slot: target,
            mode: current.mode,
            password,
          },
        },
      );

      importProgress.settle("done");
      setPending(null);
      setGroup(undefined);
      refresh();
      notify("success", created ? "已导入「" + created.variant.name + "」" : "已导入");
      if (created?.warnings.length) notify("info", created.warnings[0]);
      onImported(target);
    } catch (error) {
      importProgress.settle("failed");
      notify("error", errorText(error));
    } finally {
      setImporting(false);
    }
  }

  /** 确认导入。 */
  async function confirmImport(): Promise<void> {
    if (!pending || !pending.slot) return;
    // 高置信度归属被改到其他战役：先二次确认，避免装错。更新模式不适用。
    if (overrideWarning && !isUpdate) {
      setOverrideOpen(true);
      return;
    }
    await doImport();
  }

  return (
    <div className="campaigns-import">
      {progressLabel && (importing || importProgress.outcome !== null) && (
        <div className="global-progress-rail">
          <ImportProgressBar
            stage={importProgress.stage}
            percent={importProgress.percent}
            files={importProgress.files}
            totalFiles={importProgress.totalFiles}
            bytes={importProgress.bytes}
            outcome={importProgress.outcome}
            label={progressLabel}
            titleDone={isPatch ? "补丁安装完成" : "导入完成"}
            titleFailed={isPatch ? "补丁安装失败" : "导入失败"}
          />
        </div>
      )}
      {group && <VolumeInfo group={group} busy={importing} retry={() => { setPassword(null); void prepare(group.path, null); }}
        status={pending?.preview.inspection.needs_password ? "等待密码" : pending?.preview.inspection.installable ? "已预检" : undefined} />}
      {/* 导入预览 */}
      {pending && (
        <section className="import">
          <div className="import__head">
            <div>
              <div className="import__title">
                {isUpdate && !isPatch ? "将更新：" : "将导入："}
                {pendingName}
                {inspection?.version && <span className="tag">v{inspection.version}</span>}
                <span className={"tag" + (isPatch ? " tag--patch" : "")}>
                  {isPatch ? "补丁包" : "战役包"}
                </span>
              </div>
              <div className="import__meta">
                {inspection?.map_count ?? 0} 张地图 · {formatBytes(inspection?.unpacked_bytes ?? 0)}
                {inspection?.author && <> · {inspection.author}</>}
              </div>
            </div>

            {/* 来源与依据；自制战役入口不显示，归属由用户确定。 */}
            {isPatch ? null : isCustomEntry ? (
              <div className="import__target">
                <div className="import__source">按自制战役导入</div>
                <div className="import__evidence">此页导入的包均归为自制战役</div>
              </div>
            ) : (
              <div className="import__target">
                <div className="import__source">{sourceLabel}</div>
                {evidenceText && <div className="import__evidence">{evidenceText}</div>}
              </div>
            )}
          </div>

          {/* 补丁包走另一条路 */}
          {isPatch ? (
            <div className="import__field">
              <span className="import__label">目标 Mod</span>
              <PatchTargetSelect slots={slots} value={pending.slot} disabled={importing} name={pendingName}
                onChange={(value) => setPending({ ...pending, slot: value })} />
              {targetMod?.active && <span className="import__note">{reapplyHint}</span>}
            </div>
          ) : (
            <>
              {/* 自制战役入口 / 更新：归属已定，不显示选择器 */}
              {isCustomEntry || isUpdate ? (
                <div className="import__field">
                  <span className="import__label">{isUpdate ? "更新：" : "导入到："}</span>
                  <span className="import__fixed">{isUpdate ? chosenName : "自制战役"}</span>
                </div>
              ) : (
                <div className="import__field">
                  <span className="import__label">导入到：</span>
                  <div className="targets">
                    {slots.map((item) => (
                      <button
                        key={item.slug}
                        className={"target" + (pending.slot === item.slug ? " target--on" : "")}
                        type="button"
                        onClick={() => setPending({ ...pending, slot: item.slug })}
                      >
                        {item.display_name}
                      </button>
                    ))}
                  </div>
                  {needsTarget && (
                    <span className="import__ask">自动识别未能判断归属，请手动选择</span>
                  )}
                </div>
              )}

              {/* 高置信度归属被改到其他战役：说明后果，但不禁止 */}
              {overrideWarning && (
                <div className="warn">
                  此包<strong>明确</strong>属于「{identifiedName}」，当前选择为「{chosenName}」。
                  选择错误可能导致战役内无法找到关卡。
                </div>
              )}

              {/* 冲突：覆盖更新或重命名后导入（更新模式不询问） */}
              {preview?.conflict && !isUpdate && (
                <div className="conflict">
                  <div className="conflict__text">{conflictText}</div>
                  <div className="targets">
                    <button
                      className={"target" + (pending.mode === "overwrite" ? " target--on" : "")}
                      type="button"
                      onClick={() => setPending({ ...pending, mode: "overwrite" })}
                    >
                      覆盖更新
                    </button>
                    <button
                      className={"target" + (pending.mode === "rename" ? " target--on" : "")}
                      type="button"
                      onClick={() => setPending({ ...pending, mode: "rename" })}
                    >
                      重命名后导入（两个{entryNoun}并存）
                    </button>
                  </div>
                </div>
              )}
            </>
          )}

          {(shownIssues.length > 0 || companionIssue) && (
            <ul className="issues">
              {shownIssues.map((issue) => (
                <li key={issue.code} className={"issue issue--" + issue.level}>
                  {issue.message}
                </li>
              ))}
              {companionIssue && (
                <li key={"companion:" + companionIssue.code} className={"issue issue--" + companionIssue.level}>
                  {companionIssue.message}
                  {companionIssue.hint ? ` ${companionIssue.hint}` : ""}
                </li>
              )}
            </ul>
          )}

          <div className="import__actions">
            {isUpdate && !isPatch && (
              <p className="import__note">
                更新时将<strong>删除现有{entryNoun}并安装新{entryNoun}</strong>。若当前已启用，需先切换为原版战役，
                安装完成后启用新{entryNoun}。
              </p>
            )}
            <Button onClick={() => { setPending(null); setGroup(undefined); }}>取消</Button>
            {/* 关闭密码框后仍可重新打开，无需取消重来 */}
            {inspection?.needs_password && (
              <Button onClick={() => setAsking(true)}>输入密码</Button>
            )}
            {isPatch ? (
              <Button
                variant="primary"
                disabled={importing || !targetMod || !inspection?.installable}
                onClick={() => void confirmPatchImport()}
              >
                {importing ? "导入中…" : "导入补丁"}
              </Button>
            ) : (
              <Button
                variant="primary"
                disabled={importing || !pending.slot || !inspection?.installable}
                onClick={() => void confirmImport()}
              >
                {importing ? "处理中…" : isUpdate ? "确认更新" : "确认导入"}
              </Button>
            )}
          </div>
        </section>
      )}

      {/* 加密包：预检回 needs_password 时弹这里，填完重新预检 */}
      {asking && pending && (
        <PasswordSheet
          source={pending.preview.path.split(/[\\/]/).pop() ?? "待导入的压缩包"}
          wrong={passwordWrong}
          onCancel={() => setAsking(false)}
          onSubmit={applyPassword}
        />
      )}

      {/* 强改归属的二次确认 */}
      {overrideOpen && (
        <SheetFrame title={"确认改为「" + chosenName + "」？"} onClose={() => setOverrideOpen(false)}>
          <div className="sheet__badge sheet__badge--warn">
            <svg className="sheet__icon" viewBox="0 0 24 24" aria-hidden="true">
              <path d="M12 3.5 2.5 20h19L12 3.5Z" />
              <path d="M12 10v4.5" />
              <path d="M12 17.4v.1" />
            </svg>
          </div>
          <p className="sheet__text">
            此包属于 <strong>{identifiedName}</strong>。
            <br />
            <br />
            导入到其他战役会将地图写入游戏无法读取的目录，
            <strong>进入游戏后可能无法找到地图</strong>。
          </p>
          <div className="sheet__actions">
            <Button
              onClick={() => {
                setOverrideOpen(false);
                void doImport();
              }}
            >
              仍然导入
            </Button>
            <Button
              variant="primary"
              onClick={() => {
                if (pending && preview?.slot) setPending({ ...pending, slot: preview.slot });
                setOverrideOpen(false);
              }}
            >
              改回 {identifiedName}
            </Button>
          </div>
        </SheetFrame>
      )}
    </div>
  );
}

/**
 * 这两处弹窗沿用 base.css 的 `.sheet` 结构：壳里还有预警徽标，
 * 用 `Sheet` 控件会把它挤到标题下面。这里只把标记收在一处。
 */
function SheetFrame({
  title,
  onClose,
  children,
}: {
  title: string;
  onClose: () => void;
  children: ReactNode;
}) {
  return (
    <div className="sheet" onClick={(event) => event.target === event.currentTarget && onClose()}>
      <div className="sheet__card">
        <h3 className="sheet__title">{title}</h3>
        {children}
      </div>
    </div>
  );
}
