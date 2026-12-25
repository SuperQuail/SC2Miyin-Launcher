import type { ReactNode } from "react";

import type { TabId } from "../lib/tabMode";

/** 枢纽样式侧栏导航的线性图标（24 视窗，描边随 currentColor）。 */
export type HubIconName = TabId | "collapse" | "expand";

const PATHS: Record<HubIconName, ReactNode> = {
  campaigns: (
    <>
      <path d="M5 21V4" />
      <path d="M5 4h11l-2 4 2 4H5" />
    </>
  ),
  custom: (
    <>
      <path d="M12 3l1.8 4.2L18 9l-4.2 1.8L12 15l-1.8-4.2L6 9l4.2-1.8z" />
      <path d="M18 15v4" />
      <path d="M16 17h4" />
    </>
  ),
  hotkeys: (
    <>
      <rect x="3" y="6" width="18" height="12" rx="2" />
      <path d="M7 10h.01M11 10h.01M15 10h.01M7 14h10" />
    </>
  ),
  catalog: (
    <>
      <path d="M6 4h12a2 2 0 0 1 2 2v14H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z" />
      <path d="M8 8h7M8 12h7" />
    </>
  ),
  wheel: (
    <>
      <circle cx="12" cy="12" r="8" />
      <circle cx="12" cy="12" r="2.5" />
      <path d="M12 4v5.5M12 14.5V20M4 12h5.5M14.5 12H20" />
    </>
  ),
  bilibili: (
    <>
      <rect x="3" y="6" width="18" height="12" rx="3" />
      <path d="M8 3l3 3M16 3l-3 3" />
      <path d="M8.5 11v2M15.5 11v2" />
    </>
  ),
  mods: (
    <>
      <path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z" />
      <path d="M12 12l8-4.5M12 12v9M12 12L4 7.5" />
    </>
  ),
  saves: (
    <>
      <path d="M5 4h11l3 3v13H5z" />
      <path d="M8 4v5h6V4" />
      <path d="M8 20v-6h8v6" />
    </>
  ),
  settings: (
    <>
      <path d="M4 7h10M18 7h2M4 17h2M10 17h10" />
      <circle cx="16" cy="7" r="2" />
      <circle cx="8" cy="17" r="2" />
    </>
  ),
  dev: (
    <>
      <path d="M5 7l5 5-5 5" />
      <path d="M12 17h7" />
    </>
  ),
  collapse: <path d="M11 7l-5 5 5 5M17 7l-5 5 5 5" />,
  expand: <path d="M13 7l5 5-5 5M7 7l5 5-5 5" />,
};

export function HubIcon({ name }: { name: HubIconName }) {
  return (
    <svg className="hub-icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      {PATHS[name]}
    </svg>
  );
}
