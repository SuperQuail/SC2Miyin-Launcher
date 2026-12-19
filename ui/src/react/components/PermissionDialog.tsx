import { permissionReason, type PermissionApi } from "../state/usePermission";
import { canElevate, useCapabilities } from "../state/useCapabilities";
import { Button, Sheet } from "../ui";

/**
 * 按需提权说明（写游戏目录 / 数据根被系统拒绝时弹）。
 *
 * 两个出口：「再次提权并同意」让管理员助手重放刚才那一步（UAC 弹一次），
 * 「保持现状」关掉框 —— 这次操作失败，其余功能照常可用。
 * **必须二选一**：点遮罩不算数 —— 这背后是一次没做的写操作，不该被误点吞掉。
 */
export function PermissionDialog({ gate }: { gate: PermissionApi }) {
  const ask = gate.ask;
  // macOS 没有提权助手：不出现「再次提权」按钮，只说明权限该怎么自己处理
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
      <p className="sheet__text">系统拒绝了本次写入：{permissionReason(ask.reason)}</p>
      <p className="sheet__text">
        {elevate
          ? "启动器可临时拉起管理员助手进程完成该操作（Windows 将弹出一次 UAC 提示）。同意后启动器会立即重放该操作；本次运行中后续被拒的写操作均交由该助手执行。"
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
