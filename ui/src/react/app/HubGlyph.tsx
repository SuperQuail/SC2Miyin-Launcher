import type { ReactNode } from "react";

/** 枢纽样式页面里用的小图标（24 视窗，描边随 currentColor）。 */
export type HubGlyphName =
  | "refresh"
  | "play"
  | "exchange"
  | "restore"
  | "trash"
  | "info"
  | "folder"
  | "zip"
  | "edit"
  | "export"
  | "check"
  | "plus"
  | "tools"
  | "external";

const PATHS: Record<HubGlyphName, ReactNode> = {
  refresh: (
    <>
      <path d="M20 11a8 8 0 1 0-2.3 5.7" />
      <path d="M20 4v7h-7" />
    </>
  ),
  play: <path d="M7 5v14l11-7z" />,
  exchange: (
    <>
      <path d="M7 7h12M15 3l4 4-4 4" />
      <path d="M17 17H5M9 13l-4 4 4 4" />
    </>
  ),
  restore: (
    <>
      <path d="M4 4v6h6" />
      <path d="M20 12a8 8 0 1 1-2.3-5.7L20 9" />
    </>
  ),
  trash: (
    <>
      <path d="M4 7h16M10 11v6M14 11v6" />
      <path d="M5 7l1 13h12l1-13M9 7V4h6v3" />
    </>
  ),
  info: (
    <>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 8h.01M12 12v5" />
    </>
  ),
  folder: (
    <path d="M3 6a2 2 0 0 1 2-2h4l2 3h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
  ),
  zip: (
    <>
      <path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z" />
      <path d="M14 3v5h5" />
      <path d="M11 9h2M11 12h2M11 15h2" />
    </>
  ),
  edit: (
    <>
      <path d="M4 20h4l10-10-4-4L4 16z" />
      <path d="M14 6l4 4" />
    </>
  ),
  export: (
    <>
      <path d="M12 15V3M8 7l4-4 4 4" />
      <path d="M4 15v4a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-4" />
    </>
  ),
  check: <path d="M5 12l5 5L20 7" />,
  plus: <path d="M12 5v14M5 12h14" />,
  tools: (
    <>
      <path d="M4 7h9M17 7h3M4 17h3M11 17h9" />
      <circle cx="15" cy="7" r="2" />
      <circle cx="9" cy="17" r="2" />
    </>
  ),
  external: (
    <>
      <path d="M14 4h6v6M20 4l-9 9" />
      <path d="M18 13v5a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h5" />
    </>
  ),
};

export function HubGlyph({ name, className }: { name: HubGlyphName; className?: string }) {
  return (
    <svg
      className={"hub-glyph" + (className ? " " + className : "")}
      viewBox="0 0 24 24"
      aria-hidden="true"
      focusable="false"
    >
      {PATHS[name]}
    </svg>
  );
}
