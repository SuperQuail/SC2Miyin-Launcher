import { useEffect, useState } from "react";

import { errorText } from "../../../api/errors";
import { MIYIN } from "../../../api/art";
import { api } from "../../../api/bridge";
import type {
  InstalledCampaign,
  Installation,
  SaveBackup,
  SaveIsolation,
  SaveSet,
  SlotView,
  Staged,
  UpdateCheck,
  UpdateProgress,
} from "../../../api/types";
import { useDevMode } from "../../lib/devMode";
import { useSupportTimer } from "../../lib/supportTimer";
import { usePermissionGate } from "../../state/usePermission";
import { useStyleMode } from "../../state/useStyle";
import { Button, Sheet } from "../../ui";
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
  installedCampaigns: InstalledCampaign[];
  saves: SaveSet | null;
  saveBackups: SaveBackup[];
  saveIsolation: SaveIsolation;
  /** 隔离状态文件读不出来时的提示（后端 `Isolation.warning`），没有就是 null。 */
  saveIsolationWarning?: string | null;
  slots: SlotView[];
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
    /** 进开发者房间（控件的展示台）。 */
    openRoom: () => void;
    /** 进开发者页（ide.html，独立的 React 入口）。 */
    openDevPage: () => void;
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
  const [styleMode, setStyleMode] = useStyleMode();
  const [devMode, setDevMode] = useDevMode();
  const [supportTimer, setSupportTimer] = useSupportTimer();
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
    <div className="page">
      <section className="card panel stylepick">
        <header className="panel__head">
          <h3 className="panel__title">界面样式</h3>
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
          <p className="hint">尚未设置游戏目录。启动器会先尝试从注册表自动检测。</p>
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
          导入的每个版本都完整保存在战役库中，与游戏目录分离。
          数据目录默认在游戏安装目录同级，也可以放在任意位置（例如另一块盘）；
          更改后需要重启启动器生效，当前这份库不会被移动。
          同一个战役可以并存多个版本，切换时只启用选中的那一份。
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
            默认开启。战役页的点赞按钮会在后台定时查询哔哩哔哩上 SC2绝迹 的公开投稿，只读取最新视频信息，不会点赞或登录；
            北京时间每天 18:01 至午夜显示「点它」。关闭后不再自动查询，点击按钮直接打开投稿页。
            无法连接到目标服务器时只会按无结果处理，不会弹出错误，也不影响启动器的其他功能。
          </p>
        </div>
      </section>

      <section className="card panel">
        <header className="panel__head">
          <h3 className="panel__title">安装与安全</h3>
        </header>
        <ul className="notes">
          <li>
            <strong>导入前可先预检。</strong>
            打开压缩包时只做检查：确认是否为战役包、是否包含危险路径、解压后的大小。此步骤不写入任何文件。
          </li>
          <li>
            <strong>失败不会留下未完成的数据。</strong>
            内容先解压到临时目录，校验完整后才写入战役库；中途失败会自动清理。
          </li>
          <li>
            <strong>切换只操作启动器写入的文件。</strong>
            启用某个改版时，逐个记录写入的文件；切回原版时只删除这些文件。
            遇到同名原版文件会先备份，切回时还原。不会删除原版目录中的文件。
          </li>
          <li>
            <strong>只写入游戏安装目录。</strong>
            所有写入都限制在游戏安装目录内，不会修改其他位置。
          </li>
          <li>
            <strong>中文编码自动识别。</strong>
            包内说明文字会自动识别编码，简繁中文均可正常显示。
          </li>
        </ul>
      </section>

      <section className="card panel">
        <header className="panel__head">
          <h3 className="panel__title">维护</h3>
        </header>
        <p className="hint">
          一键撤掉启动器写进游戏目录的全部战役文件（历史上多装 / 半装的也一起清），
          索引与存档组回到原版；被移走的原始文件将按安装清单还原。若文件被游戏或编辑器占用，
          操作将暂停并指出具体文件；关闭占用该文件的程序后可重试。
          <strong>不会删除战役库里的内容。</strong>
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
            这些是直接放入 <code>Maps/CustomCampaigns</code> 的战役，尚未加入战役库。加入战役库后即可用启动器管理版本。
            <strong>加入战役库不会删除原目录。</strong>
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

      <section className="card panel">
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
          <p className="hint">正在使用「{saveIsolation.active}」分组。</p>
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

        {/* 按战役隔离：**默认关着**，用户主动打开才生效。开关只留在这里，分组列表就在下方。 */}
        <div className="isolation">
          <label className="isolation__switch">
            <input
              type="checkbox"
              checked={saveIsolation.enabled}
              disabled={busy}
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
              <strong>旧版仅隔离 Banks。请先关闭，再重新开启以纳入游戏存档。</strong>
            )}
            默认关闭。开启时将已有存档归入「原版」。请从战役页开始游戏，切换改版或自制战役时，进度和可加载存档一起切换。
            切换存档组时，所有账号的全部 .SC2Save 都随组完整保存与恢复，不会自动删除。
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
              共 {saveBackups.length} 组。文件数、备份和还原仅统计或处理 Banks。开启隔离后，「切换使用」同时切换可加载存档。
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
      </section>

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
            这会从游戏目录移除启动器写入的所有战役文件，并把索引与存档组切回原版；
            被挪走过的原始文件会按安装清单还原。<strong>战役库里的内容不会被删除。</strong>
          </p>
        </Sheet>
      )}

      {/* 开隔离前问一句：它会改写用户存档 */}
      {confirmIsolation && (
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
            <strong>开启隔离会按战役切换存档。</strong>
            开启前请退出游戏并自行备份。当前存档归入「原版」，之后 Banks 和 .SC2Save 随战役切换。
            切换存档组时，所有账号的全部 .SC2Save 都完整保留，不会自动删除。
            Banks 进度整套保留，原版存档不清理。
          </p>
        </Sheet>
      )}

      <section className="card panel">
        <header className="panel__head">
          <h3 className="panel__title">开发者</h3>
          <span className="version">实验</span>
        </header>

        <div className="isolation">
          <label className="isolation__switch">
            <input
              type="checkbox"
              checked={devMode}
              onChange={(event) => setDevMode(event.target.checked)}
            />
            <span>开发者模式</span>
          </label>
          <p className="hint">
            开启后此处会显示两个入口。该设置只保存在本机，更换设备后需重新开启；不会影响普通用户。
          </p>
        </div>

        {devMode ? (
          <>
            <p className="hint">
              <strong>开发者房间</strong>用于展示所有控件：新控件需先在房间中确认外观与交互，之后才能用于正式界面。
            </p>
            <p className="hint">
              <strong>开发者页</strong>是面向包作者的工作台：扫描游戏目录、勾选要打包的内容、按行读取文本文件。
              地图和模组等二进制文件会提示无法直接打开及可用的打开方式。版本管理尚未接入，对应区域标记为「示例」。
            </p>
            <p className="about__actions">
              <Button variant="primary" onClick={actions.openRoom}>
                进入开发者房间
              </Button>
              <Button variant="tonal" onClick={actions.openDevPage}>
                打开开发者页
              </Button>
            </p>
          </>
        ) : (
          <p className="hint">打开「开发者模式」后，这里会出现「开发者房间」与「开发者页」两个入口。</p>
        )}
      </section>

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
            弥音启动器（MiYin Launcher）：星际争霸 II 战役与 Mod 管理器，使用 Rust 编写。
            界面风格参考 HMCL；包格式兼容 CCM 与弥音标准格式。
          </p>
          <p className="about__actions">
            <Button variant="tonal" onClick={() => {
              void api.openUrl("https://github.com/SuperQuail/NeoBot/").catch(error => props.notify("error", errorText(error)));
            }}>为 NeoBot 添加星标支持作者</Button>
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
