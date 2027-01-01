import type { DeployConflict } from "../../../api/bridge";
import { Button, Sheet } from "../../ui";
import "./activation-dialog.css";

/** 最多列几条 —— 再多就「另有 N 个」，别让弹窗变成一面墙。 */
const SHOWN = 5;

/**
 * 部署冲突弹窗，出现时尚未写入任何文件。
 *
 * - 冲突都来自启动器托管的 Mod：只提示停用冲突 Mod，不提供删除/清空选项；
 * - 存在未托管文件：提示这类文件无法通过停用 Mod 处理，提供清空 Maps 与 Mods
 *   （移入回收站或直接删除）后继续部署。
 *
 * 所有 Mod 触发冲突时复用本弹窗。
 */
export function ActivationConflictDialog({
  conflicts,
  newCampaign,
  busy,
  onCancel,
  onDisableMods,
  onClearRecycle,
  onClearDelete,
}: {
  conflicts: DeployConflict[];
  /** 正在启用的那个 Mod / 战役名称。 */
  newCampaign: string;
  busy: boolean;
  onCancel: () => void;
  /** 停用托管冲突 Mod 并继续（仅托管冲突）。 */
  onDisableMods: () => void;
  /** 清空 Maps 与 Mods 到回收站（仅未托管文件冲突）。 */
  onClearRecycle: () => void;
  /** 直接删除 Maps 与 Mods 内容（仅未托管文件冲突）。 */
  onClearDelete: () => void;
}) {
  const hasUnmanaged = conflicts.some((item) => item.kind === "unmanaged");
  const shown = conflicts.slice(0, SHOWN);
  const rest = conflicts.length - shown.length;
  const owned = conflicts.filter((item) => item.kind === "other_mod").length;

  return (
    <Sheet
      title={"无法部署「" + newCampaign + "」：发现冲突文件"}
      onClose={onCancel}
      actions={
        hasUnmanaged ? (
          <>
            <Button disabled={busy} onClick={onCancel}>
              取消
            </Button>
            <Button variant="danger" disabled={busy} loading={busy} onClick={onClearRecycle}>
              清空并移到回收站
            </Button>
            <Button variant="danger" disabled={busy} onClick={onClearDelete}>
              清空并直接删除
            </Button>
          </>
        ) : (
          <>
            <Button disabled={busy} onClick={onCancel}>
              取消
            </Button>
            <Button variant="danger" disabled={busy} loading={busy} onClick={onDisableMods}>
              停用冲突 Mod 并继续
            </Button>
          </>
        )
      }
    >
      {hasUnmanaged ? (
        <div className="conflict__danger" role="alert">
          <strong>警告：检测到 {conflicts.length} 处冲突文件，无法直接部署。</strong>
          <p>
            其中 {conflicts.length - owned} 处不是启动器托管的文件，无法通过停用 Mod
            处理，需要清空游戏目录下的 <code>Maps</code> 和 <code>Mods</code>{" "}
            文件夹后才能继续：其中的所有地图与模组（包括其他已启用 Mod 与手动放置的文件）都会被移除。
            可选择移入回收站或直接删除，清空后会自动继续启用「{newCampaign}」。
          </p>
        </div>
      ) : (
        <div className="conflict__danger" role="alert">
          <strong>警告：检测到 {conflicts.length} 处冲突文件，无法直接部署。</strong>
          <p>
            这些文件均由启动器托管的 Mod 占用。继续将停用冲突的 Mod（只撤下它们的文件，
            不会删除 Mod 内容，之后可以重新启用），然后自动启用「{newCampaign}」。
          </p>
        </div>
      )}

      <section className="conflict__section">
        <h4 className="conflict__head">冲突的文件 · {conflicts.length} 个</h4>
        <div className="conflict__scroll">
          {shown.map((item) => (
            <div className="conflict__item" key={item.target}>
              <code className="conflict__path">{item.target}</code>
              <span className="conflict__owner">
                {item.kind === "other_mod"
                  ? "已被 " +
                    (item.owner ?? "其他 Mod") +
                    (hasUnmanaged ? " 占用" : " 占用（将停用该 Mod）")
                  : "未托管的文件，不在启动器安装记录中"}
              </span>
            </div>
          ))}
        </div>
        {rest > 0 && <p className="conflict__more">另有 {rest} 个</p>}
      </section>

      <p className="conflict__foot">
        {hasUnmanaged
          ? "取消则不做任何改动。清空 Maps 与 Mods 会同时停用其他已启用 Mod 并移除它们在地图与模组目录中的文件。"
          : "取消则不做任何改动。只会停用冲突的 Mod，不会删除它们的内容。"}
      </p>
    </Sheet>
  );
}
