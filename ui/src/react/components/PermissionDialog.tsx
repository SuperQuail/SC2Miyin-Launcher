import { permissionReason, type PermissionApi } from "../state/usePermission";
import { canElevate, useCapabilities } from "../state/useCapabilities";
import { Button, Sheet } from "../ui";

/**
 * 按需提权说明（写入游戏目录或数据目录被系统拒绝时弹出）。
 *
 * 两个出口：「再次提权并同意」由管理员助手重放该操作（UAC 提示一次），
 * 「保持现状」关闭对话框：该操作失败，其余功能照常可用。
 * **必须二选一**：点击遮罩不计为选择，该写入操作尚未执行，不应因误点而被忽略。
 */
export function PermissionDialog({ gate }: { gate: PermissionApi }) {
  const ask = gate.ask;
  // macOS 不提供提权助手：不显示「再次提权」按钮，只说明需自行处理的权限
  const elevate = canElevate(useCapabilities());
  if (!ask) return null;

  return (
    <Sheet
      title="需要管理员权限才能写入游戏目录或数据目录"
      dismissOnBackdrop={false}
      actions={
        <>
          <Button onClick={gate.keepAsIs}>保持现状</Button>
          {elevate && (
            <Button variant="primary" loading={ask.busy} onClick={() => void gate.elevate()}>
              再次提权并同意
            </Button>
          )}
        </>
      }
    >
      <p className="sheet__text">系统拒绝了该写入：{permissionReason(ask.reason)}</p>
      <p className="sheet__text">
        {elevate
          ? "启动器可临时启动管理员助手进程完成该操作（Windows 将弹出一次 UAC 提示）。同意后立即重放该操作；当前运行期间后续被拒的写操作均由该助手执行。"
          : "macOS 暂不支持提权助手；写入被拒时请检查目标目录的权限。"}
      </p>
      {ask.failure && (
        <>
          <p className="sheet__text permission__failure">提权失败：{ask.failure}</p>
          <p className="sheet__note">可再次点击「再次提权并同意」，或选择「保持现状」。</p>
        </>
      )}
    </Sheet>
  );
}
