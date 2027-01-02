import type { BoundPatch } from "../../../../api/types";
import { Button, Sheet } from "../../../ui";

/** 只解除当前绑定，即使最后一个引用也保留补丁。 */
export function DeletePatchSheet({
  patch,
  onClose,
  onConfirm,
}: {
  patch: BoundPatch;
  onClose: () => void;
  onConfirm: () => void;
}) {
  return (
    <Sheet
      title={"移除补丁「" + patch.name + "」？"}
      onClose={onClose}
      actions={
        <>
          <Button onClick={onClose}>取消</Button>
          <Button variant="danger" onClick={onConfirm}>
            移除
          </Button>
        </>
      }
    >
      <p className="sheet__text">
        仅从当前 Mod 移除。补丁原件将保留在补丁库中，其他 Mod 的绑定不受影响。
      </p>
      <p className="sheet__note">
        若当前 Mod 已启用，请先退出星际争霸 II 游戏及战役的独立外置启动器。移除后将自动刷新此 Mod。
      </p>
    </Sheet>
  );
}
