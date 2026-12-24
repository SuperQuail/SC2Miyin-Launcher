// 演示后端的平台能力：与 Windows 桌面壳一致，保证截图与演示不受影响。
import type { PlatformCapabilities } from "../types";

export const platformDemo: PlatformCapabilities = {
  os: "windows",
  privileged_worker: true,
  native_launcher: true,
  sevenzip_file_manager: true,
  self_update: true,
  battle_net: true,
};
