import { useEffect, useState } from "react";

import { MIYIN } from "../../../api/art";
import { api } from "../../../api/bridge";
import { CUSTOM_CURSOR_REPO } from "../../../api/customCursor";
import type {
  InstalledCampaign,
  Installation,
  SaveBackup,
  SaveSet,
  SlotView,
  Staged,
  UpdateCheck,
  UpdateProgress,
} from "../../../api/types";
import type { GuideId } from "../../app/guideSteps";
import { useCustomCursor } from "../../lib/customCursor";
import { useSupportTimer } from "../../lib/supportTimer";
import { TAB_DEFS, useTabMode } from "../../lib/tabMode";
import { usePermissionGate } from "../../state/usePermission";
import type { SaveIsolationState } from "../../state/useSaves";
import { useStyleMode } from "../../state/useStyle";
import { useLayoutMode } from "../../state/useLayout";
import { Button, Checkbox, Choice, Sheet } from "../../ui";
import { IncrementalPatchBackups } from "./IncrementalPatchBackups";
import { ToolsPanel } from "./ToolsPanel";
import { UpdatePanel } from "./UpdatePanel";
import "./settings.css";

/** 外壳递进来的数据与动作。React 侧不直接读外壳的全局状态。 */
export interface SettingsViewProps {
  notify: (kind: "success" | "error", text: string) => void;
  installation: Installation | null;
  libraryRoot: string;
  isDesktop: boolean;
  enhanced: boolean;
  autoGuide: boolean;
  installedCampaigns: InstalledCampaign[];
  saves: SaveSet | null;
  saveBackups: SaveBackup[];
  saveIsolation: SaveIsolationState;
  /** 隔离状态文件读不出来时的提示（后端 `Isolation.warning`），没有就是 null。 */
  saveIsolationWarning?: string | null;
  slots: SlotView[];
  libraryLoading: boolean;
  busy: boolean;
  launcherVersion: string;
  update: {
    check: UpdateCheck | null;
    staged: Staged | null;
    progress: UpdateProgress | null;
    logs: string[];
    checking: boolean;
    downloading: boolean;
  };
  actions: {
    chooseGameDirectory: () => void;
  /** 更改数据目录（重启后生效）。 */
  chooseDataRoot: () => void;
    reveal: (path: string) => void;
    collectCampaign: (dir: string) => void;
    toggleSaveIsolation: (enabled: boolean) => void;
    saveCurrentSaves: () => void;
    switchSaveProfile: (name: string) => void;
    assignSaveProfile: (name: string, slot: string | null) => void;
    backupSaves: () => void;
    restoreSaves: (name: string) => void;
    /** 挂载时刷新存档与「游戏目录里已经装着的」。 */
    refresh: () => void;
    checkUpdate: () => void;
    downloadUpdate: () => void;
    applyUpdate: () => void;
    setEnhanced: (enabled: boolean) => void;
    setAutoGuide: (enabled: boolean) => void;
    openRoom: () => void;
    openDevPage: () => void;
    replayGuide: (id: GuideId) => void;
  };
}

/**
 * 设置页（React 版，从 `views/SettingsView.vue` 整块迁过来）。
 *
 * 页面本身几乎全是说明文字与列表，真正的动作都由外壳提供 ——
 * 这里只负责把它们摆出来。原来嵌在里面的两个 Vue 面板
 * （可选工具、更新）也一并迁了过来。
 */
export function SettingsView(props: SettingsViewProps) {
  const { installation, saves, saveIsolation, saveBackups, busy, actions } = props;
  const [layoutMode, setLayoutMode] = useLayoutMode();
  const [styleMode, setStyleMode] = useStyleMode();
  const [supportTimer, setSupportTimer] = useSupportTimer();
  const [customCursor, setCustomCursor] = useCustomCursor();
  const tabMode = useTabMode();
  /** 「安装弥音鼠标指针」正在写文件 / 注册方案。 */
  const [installingCursor, setInstallingCursor] = useState(false);
  /** 提权闸门：「全部停用」也是写盘动作。 */
  const permission = usePermissionGate();
  /** 开启隔离要二次确认：它会按战役整套替换 Banks。 */
  const [confirmIsolation, setConfirmIsolation] = useState(false);
  /** 「全部停用」是不可逆的写盘动作，先问一句。 */
  const [confirmDeactivate, setConfirmDeactivate] = useState(false);

  useEffect(() => {
    actions.refresh();
    // 只在挂载时刷一次：actions 每次渲染都是新对象
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  /** 一键撤掉启动器写进游戏目录的全部战役文件（不删库里的内容）。 */
  async function deactivateAll(): Promise<void> {
    setConfirmDeactivate(false);
    try {
      const warnings = await permission.run(() => api.deactivateAll(), {
        op: "deactivate_all",
        args: {},
      });
      actions.refresh();
      if (warnings?.length) {
        props.notify("success", "已停用全部战役；另有 " + warnings.length + " 条提示：" + warnings.join("；"));
      } else {
        props.notify("success", "已停用全部战役，游戏目录已恢复为原版。");
      }
    } catch (error) {
      props.notify("error", String(error));
    }
  }

  /** 把内置的弥音鼠标指针装到当前用户并立即启用（后端写注册表，不需要管理员权限）。 */
  async function installMiyinCursor(): Promise<void> {
    setInstallingCursor(true);
    try {
      const message = await api.installMiyinCursor();
      props.notify("success", message);
    } catch (error) {
      props.notify("error", String(error));
    } finally {
      setInstallingCursor(false);
    }
  }

  /** 在系统浏览器里打开指针项目的 GitHub 仓库。 */
  function openCursorRepo(): void {
    void api.openUrl(CUSTOM_CURSOR_REPO).catch((error) => props.notify("error", String(error)));
  }

  const rows = [
    { label: "安装根目录", value: installation?.root },
    { label: "游戏启动器", value: installation?.executable },
    { label: "版本切换器", value: installation?.switcher },
    { label: "官方战役目录", value: installation?.campaign_maps_root },
    { label: "自制战役目录", value: installation?.custom_campaigns_root },
    { label: "模组目录", value: installation?.mods_root },
    { label: "战役存档目录", value: installation?.banks_root },
    { label: "用户文档目录", value: installation?.documents_root },
  ].filter((row) => Boolean(row.value));

  return (
    <div className="page settings">
      <section className="card panel preferences">
        <div className="panel__head">
          <Checkbox name="enhanced" checked={props.enhanced} onChange={actions.setEnhanced}>
            增强模式
          </Checkbox>
          <span className="version">{props.enhanced ? "已显示全部入口，关闭后恢复标签页偏好" : "开启后显示转盘、模组、存档和开发入口"}</span>
        </div>
        <div className="panel__head">
          <Checkbox name="autoGuide" checked={props.autoGuide} onChange={actions.setAutoGuide}>
            自动显示分步引导
          </Checkbox>
        </div>
        <div className="panel__head">
          <h3 className="panel__title">重看引导</h3>
          <div className="panel__actions">
            <Button variant="tonal" onClick={() => actions.replayGuide("campaigns")}>导入 Mod</Button>
            <Button variant="tonal" disabled={props.libraryLoading} onClick={() => actions.replayGuide("manage")}>选择与启用 Mod</Button>
            <Button variant="tonal" disabled={props.libraryLoading} onClick={() => actions.replayGuide("editor")}>管理此 Mod</Button>
            <Button variant="tonal" onClick={() => actions.replayGuide("catalog")}>战役库</Button>
            <Button variant="tonal" onClick={() => actions.replayGuide("hotkeys")}>快捷键设置</Button>
          </div>
        </div>
      </section>

      <section className="card panel stylepick">
        <header className="panel__head">
          <h3 className="panel__title">界面样式</h3>
        </header>
        <div className="stylepick__options">
          {[
            { id: "default" as const, name: "默认样式", hint: "顶部页签导航，原有布局" },
            { id: "hub" as const, name: "枢纽样式", hint: "左侧导航栏、页头标题与居中内容区" },
          ].map((item) => (
            <button
              key={item.id}
              type="button"
              className={"stylepick__item" + (layoutMode === item.id ? " stylepick__item--on" : "")}
              aria-pressed={layoutMode === item.id}
              onClick={() => setLayoutMode(item.id)}
            >
              <span className="stylepick__name">{item.name}</span>
              <span className="stylepick__hint">{item.hint}</span>
            </button>
          ))}
        </div>
      </section>

      <section className="card panel stylepick">
        <header className="panel__head">
          <h3 className="panel__title">控件样式</h3>
        </header>
        <div className="stylepick__options">
          {[
            { id: "classic" as const, name: "经典", hint: "现有配色、圆角与留白" },
            { id: "ring" as const, name: "Ring UI", hint: "JetBrains 紧凑控件风格" },
          ].map((item) => (
            <button
              key={item.id}
              type="button"
              className={"stylepick__item" + (styleMode === item.id ? " stylepick__item--on" : "")}
              aria-pressed={styleMode === item.id}
              onClick={() => setStyleMode(item.id)}
            >
              <span className="stylepick__name">{item.name}</span>
              <span className="stylepick__hint">{item.hint}</span>
            </button>
          ))}
        </div>
      </section>

      <section className="card panel">
        <header className="panel__head">
          <h3 className="panel__title">标签页模式</h3>
        </header>
        <Choice
          name="tab-mode"
          value={tabMode.mode}
          options={[
            { value: "simple" as const, label: "精简模式" },
            { value: "standard" as const, label: "标准模式" },
            { value: "custom" as const, label: "自定义模式" },
          ]}
          onChange={(mode) => {
            if (props.enhanced) actions.setEnhanced(false);
            tabMode.setMode(mode);
          }}
        />
        {tabMode.mode === "custom" && (
          <div className="tabpick" role="group" aria-label="显示的标签页">
            {TAB_DEFS.map((tab) => {
              const shown = tab.required || tabMode.custom.includes(tab.id);
              return (
                <button
                  key={tab.id}
                  type="button"
                  className={
                    "tabpick__tab" +
                    (shown ? " tabpick__tab--on" : "") +
                    (tab.required ? " tabpick__tab--locked" : "")
                  }
                  aria-pressed={shown}
                  disabled={tab.required}
                  onClick={() => {
                    if (props.enhanced) actions.setEnhanced(false);
                    tabMode.setTab(tab.id, !shown);
                  }}
                >
                  {tab.label}
                </button>
              );
            })}
          </div>
        )}
      </section>

      <section className="card panel">
        <header className="panel__head">
          <h3 className="panel__title">鼠标指针</h3>
        </header>
        <div className="isolation">
          <label className="isolation__switch">
            <input
              type="checkbox"
              checked={customCursor}
              onChange={(event) => setCustomCursor(event.target.checked)}
            />
            <span>启动器内使用自定义鼠标指针</span>
          </label>
        </div>
        <p className="about__actions">
          <Button variant="tonal" disabled={installingCursor} onClick={() => void installMiyinCursor()}>
            {installingCursor ? "正在安装…" : "安装弥音鼠标指针"}
          </Button>
          <Button onClick={openCursorRepo}>打开 GitHub 仓库</Button>
        </p>
      </section>

      <section className="card panel">
        <header className="panel__head">
          <h3 className="panel__title">游戏目录</h3>
          <div className="panel__actions">
            <Button variant="outline" onClick={actions.chooseGameDirectory}>
              重新选择
            </Button>
            {installation && <Button onClick={() => actions.reveal(installation.root)}>打开目录</Button>}
          </div>
        </header>

        {rows.length > 0 ? (
          <dl className="rows">
            {rows.map((row) => (
              <div key={row.label} className="row">
                <dt>{row.label}</dt>
                <dd title={row.value ?? ""}>{row.value}</dd>
              </div>
            ))}
          </dl>
        ) : (
          <p className="hint">尚未设置游戏目录。启动器将尝试从注册表自动检测。</p>
        )}
      </section>

      <section className="card panel">
        <header className="panel__head">
          <h3 className="panel__title">战役库</h3>
          <div className="panel__actions">
            <Button variant="outline" onClick={() => actions.chooseDataRoot()}>
              更改数据目录
            </Button>
            <Button onClick={() => actions.reveal(props.libraryRoot)}>打开库目录</Button>
          </div>
        </header>
        <p className="path">{props.libraryRoot || "（未初始化）"}</p>
        <p className="hint">
          每个导入的版本都完整保存在战役库中，与游戏目录分离。
          数据目录默认位于游戏安装目录同级，也可设置在其他位置；
          更改后需重启启动器生效。
          同一战役可并存多个版本，切换时仅启用选中的版本。
        </p>
      </section>

      <IncrementalPatchBackups busy={busy} notify={props.notify} />

      <section className="card panel">
        <header className="panel__head">
          <h3 className="panel__title">首页投稿提醒</h3>
        </header>
        <div className="isolation">
          <label className="isolation__switch">
            <input
              type="checkbox"
              checked={supportTimer}
              onChange={(event) => setSupportTimer(event.target.checked)}
            />
            <span>开启投稿提醒定时器</span>
          </label>
          <p className="hint">
            默认开启。战役页的「SC2绝迹最新视频」链接会在后台定时查询哔哩哔哩上 SC2绝迹 的公开投稿。
            北京时间每日 18:01 至次日 18:00 显示「点它」，点击后本轮不再提醒。关闭后不再自动查询，点击按钮即打开投稿页。
          </p>
        </div>
      </section>

      <section className="card panel">
        <header className="panel__head">
          <h3 className="panel__title">维护</h3>
        </header>
        <p className="hint">
          移除启动器写入游戏目录的全部战役文件，索引与存档组恢复为原版；
          被移走的原始文件将按安装清单还原。若文件被游戏或编辑器占用，
          操作将暂停并指出具体文件；关闭占用该文件的程序后可重试。
        </p>
        <Button variant="outline" disabled={busy} onClick={() => setConfirmDeactivate(true)}>
          全部停用并还原游戏目录
        </Button>
      </section>

      {props.installedCampaigns.length > 0 && (
        <section className="card panel">
          <header className="panel__head">
            <h3 className="panel__title">游戏目录中已存在的战役</h3>
            <span className="version">{props.installedCampaigns.length} 个</span>
          </header>
          <p className="hint">
            这些是放入 <code>Maps/CustomCampaigns</code> 的战役，尚未加入战役库。加入战役库后即可用启动器管理版本。
          </p>
          <ul className="plist">
            {props.installedCampaigns.map((item) => (
              <li key={item.dir} className="pitem">
                <span className="pitem__name">{item.name}</span>
                <span className="tag">
                  {item.files} 个文件 · {(item.bytes / 1024 / 1024).toFixed(1)} MB
                </span>
                <Button onClick={() => actions.collectCampaign(item.dir)}>加入战役库</Button>
              </li>
            ))}
          </ul>
        </section>
      )}

      {/* 状态文件坏了：后端不再静默当「关着」，这里把它原样摆出来（别让用户以为分组凭空没了） */}
      {props.saveIsolationWarning && (
        <p
          className="m-0 rounded-[var(--radius-md)] border border-[color-mix(in_srgb,var(--warning)_45%,transparent)] bg-[var(--warning-soft)] p-4 text-[12.5px] leading-relaxed text-on-surface"
          role="alert"
        >
          <strong className="text-[var(--warning)]">存档隔离状态读取失败：</strong>
          {props.saveIsolationWarning}
        </p>
      )}

      {props.enhanced && <section className="card panel">
        <header className="panel__head">
          <h3 className="panel__title">存档</h3>
          <span className="version">我的文档 / StarCraft II / Accounts/&lt;账号&gt;/&lt;地域&gt;/Banks</span>
        </header>
        {saves?.missing ? (
          <p className="hint">尚无 Banks 进度。可加载的游戏存档请在存档页查看。</p>
        ) : saves ? (
          <p className="hint">
            当前有 {saves.files.length} 个 Banks 进度文件，共 {(saves.bytes / 1024).toFixed(0)} KB。
          </p>
        ) : null}
        {saveIsolation.enabled && saveIsolation.active && (
          <p className="hint">正在使用「{saveIsolation.active}」存档组。</p>
        )}

        <p className="my-3 rounded-lg bg-[var(--warning-soft)] p-3 text-sm" role="note">
          <strong className="text-[var(--warning)]">存档隔离仍在测试中。分组错误可能损坏进度，切换前请退出游戏并另行备份。</strong>
        </p>
        <div className="isolation">
          <label className="isolation__switch">
            <input
              type="checkbox"
              checked={saveIsolation.enabled && !saveIsolation.pending}
              disabled={busy || saveIsolation.pending}
              onChange={(event) => {
                // 开启会按战役整套替换 Banks，先弹确认；关闭会保存当前组
                if (event.target.checked) setConfirmIsolation(true);
                else actions.toggleSaveIsolation(false);
              }}
            />
            <span>按战役隔离存档</span>
          </label>
          <p className="hint">
            {saveIsolation.enabled && saveIsolation.manage_saves === false && (
              <strong>旧版仅隔离 Banks。请关闭后重新开启，以纳入游戏存档。</strong>
            )}
            默认关闭。首次开启并归组时将已有存档归入「原版」，并在数据目录的 save-original 中保留首次快照。请从战役页开始游戏，切换改版或自制战役时，进度和可加载存档一起切换。
            切换存档组时，各账号、区服的全部 .SC2Save 都按原目录保留。
            Banks 进度整套保留，原版存档不清理。游玩期间不自动清理，关闭隔离会保存当前组。
          </p>
        </div>

        <p className="about__actions">
          <Button variant="tonal" disabled={!saves || saves.missing} onClick={actions.saveCurrentSaves}>
            保存当前 Banks
          </Button>
          <Button disabled={!saves || saves.missing} onClick={actions.backupSaves}>
            备份 Banks
          </Button>
        </p>

        {saveBackups.length > 0 && (
          <>
            <p className="hint">
              共 {saveBackups.length} 组。文件数与备份、还原均针对 Banks；开启隔离后，「切换使用」同时切换可加载存档。
              <strong>切换前请退出游戏并备份存档。</strong>
            </p>
            <ul className="plist">
              {saveBackups.map((item) => (
                <li key={item.name} className="pitem pitem--save">
                  <span className="pitem__name">{item.label}</span>
                  <span className="tag">
                    {item.files} 个文件 · {(item.bytes / 1024).toFixed(0)} KB
                  </span>
                  <select
                    className="savepick"
                    value={saveIsolation.assignments[item.name] ?? ""}
                    onChange={(event) => actions.assignSaveProfile(item.name, event.target.value || null)}
                  >
                    <option value="">不归属任何战役</option>
                    {saveIsolation.assignments[item.name]?.includes("/") && (
                      <option value={saveIsolation.assignments[item.name]}>{item.label}</option>
                    )}
                    {props.slots.map((slot) => (
                      <option key={slot.slug} value={slot.slug}>
                        {slot.display_name}
                      </option>
                    ))}
                  </select>
                  <Button
                    disabled={busy || saveIsolation.active === item.name}
                    onClick={() => actions.switchSaveProfile(item.name)}
                  >
                    {saveIsolation.active === item.name ? "正在使用" : "切换使用"}
                  </Button>
                  <Button
                    disabled={busy || saveIsolation.active === item.name}
                    onClick={() => actions.restoreSaves(item.name)}
                  >
                    还原 Banks
                  </Button>
                </li>
              ))}
            </ul>
          </>
        )}
      </section>}

      {confirmDeactivate && (
        <Sheet
          title="停用全部战役？"
          onClose={() => setConfirmDeactivate(false)}
          actions={
            <>
              <Button onClick={() => setConfirmDeactivate(false)}>取消</Button>
              <Button variant="primary" disabled={busy} onClick={() => void deactivateAll()}>
                全部停用
              </Button>
            </>
          }
        >
          <p className="sheet__text">
            将从游戏目录移除启动器写入的所有战役文件，并把索引与存档组切回原版；
            被挪走的原始文件按安装清单还原。
          </p>
        </Sheet>
      )}

      {/* 开隔离前问一句：它会改写用户存档 */}
      {props.enhanced && confirmIsolation && (
        <Sheet
          title="开启「按战役隔离存档」？"
          onClose={() => setConfirmIsolation(false)}
          actions={
            <>
              <Button onClick={() => setConfirmIsolation(false)}>取消</Button>
              <Button
                variant="primary"
                disabled={busy}
                onClick={() => {
                  setConfirmIsolation(false);
                  actions.toggleSaveIsolation(true);
                }}
              >
                仍要开启
              </Button>
            </>
          }
        >
          <p className="sheet__text">
            <strong>开启隔离后，存档按战役切换。</strong>
            开启前请退出游戏并备份当前存档。现有存档归入「原版」，此后所有账号的 Banks 与 .SC2Save 随战役切换。
          </p>
        </Sheet>
      )}

      {props.enhanced && (
        <section className="card panel">
          <h3 className="panel__title">开发者</h3>
          <div className="panel__actions">
            <Button variant="primary" onClick={actions.openRoom}>进入开发者房间</Button>
            <Button variant="tonal" onClick={actions.openDevPage}>打开开发者页</Button>
          </div>
        </section>
      )}
      <ToolsPanel notify={props.notify} />

      <UpdatePanel
        notify={props.notify}
        launcherVersion={props.launcherVersion}
        check={props.update.check}
        staged={props.update.staged}
        progress={props.update.progress}
        logs={props.update.logs}
        checking={props.update.checking}
        downloading={props.update.downloading}
        checkNow={actions.checkUpdate}
        downloadNow={actions.downloadUpdate}
        applyNow={actions.applyUpdate}
      />

      <section className="card panel about">
        <img className="about__art" src={MIYIN.portrait} alt="弥音" />
        <div className="about__body">
          <header className="panel__head">
            <h3 className="panel__title">关于</h3>
            <span className="version">
              {props.launcherVersion ? "v" + props.launcherVersion : "版本未知"}
            </span>
          </header>
          <p className="hint">
            弥音启动器（MiYin Launcher）：星际争霸 II 战役与模组管理器，使用 Rust 编写。
            界面风格参考 HMCL；包格式兼容 CCM 与弥音标准格式。
          </p>
          <p className="hint">
            当前运行模式：{props.isDesktop ? "桌面版" : "浏览器演示模式（数据为示例）"}。
            {" "}构建时间：
            {typeof __MIYIN_BUILD__ === "string" ? __MIYIN_BUILD__ : "开发模式（未打包）"}。
          </p>
        </div>
      </section>
    </div>
  );
}
