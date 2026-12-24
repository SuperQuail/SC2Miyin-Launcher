import { api } from "../../../api/bridge";
import type { PermissionApi } from "../../state/usePermission";

/** 一个槽位里可以同时启用多部自制战役。撤下某个 Mod 必须附带卡片标识。 */
export async function deactivateMod(permission: PermissionApi, slot: string, variantId: string, fingerprint?: string) {
  const expected = fingerprint ?? (await api.listVariantVersions(slot, variantId)).current.id;
  const request = { slot, variantId, expected, action: { kind: "deactivate" as const } };
  return permission.run(() => api.manageVariantVersion(request), {
    op: "manage_variant_version", args: request,
  });
}
