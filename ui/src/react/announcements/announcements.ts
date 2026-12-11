export interface AnnouncementSpan {
  text: string;
  color?: string;
  backgroundColor?: string;
  bold?: boolean;
  italic?: boolean;
  underline?: boolean;
  href?: string;
}

export type AnnouncementBlock =
  | { type: "paragraph" | "heading"; spans: AnnouncementSpan[]; align?: "end" }
  | { type: "list"; ordered: boolean; items: AnnouncementSpan[][] };

export interface StartupAnnouncement {
  id: string;
  title: string;
  titleColor?: string;
  frequency: "once" | "each-startup";
  minVersion?: string;
  maxVersion?: string;
  closeColor?: string;
  blocks: AnnouncementBlock[];
}

function object(value: unknown): Record<string, unknown> | undefined {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}

function hex(value: unknown): string | undefined {
  return typeof value === "string" && /^#(?:[0-9a-f]{3}|[0-9a-f]{6})$/i.test(value) ? value : undefined;
}

function webUrl(value: unknown): string | undefined {
  if (typeof value !== "string" || !/^https?:\/\//i.test(value)) return;
  try {
    const url = new URL(value);
    if ((url.protocol === "https:" || url.protocol === "http:") && !url.username && !url.password) {
      return url.href;
    }
  } catch {
    // A malformed link is displayed as ordinary text.
  }
}

function parseSpans(value: unknown): AnnouncementSpan[] {
  if (!Array.isArray(value)) return [];
  return value.flatMap((raw) => {
    const span = object(raw);
    if (typeof span?.text !== "string" || !span.text) return [];
    return [{
      text: span.text,
      color: hex(span.color),
      backgroundColor: hex(span.backgroundColor),
      bold: span.bold === true,
      italic: span.italic === true,
      underline: span.underline === true,
      href: webUrl(span.href),
    }];
  });
}

function parseBlocks(value: unknown): AnnouncementBlock[] {
  if (!Array.isArray(value)) return [];
  return value.flatMap((raw): AnnouncementBlock[] => {
    const block = object(raw);
    if (block?.type === "heading" || block?.type === "paragraph") {
      const spans = parseSpans(block.spans);
      return spans.length ? [{ type: block.type, spans, ...(block.align === "end" ? { align: "end" as const } : {}) }] : [];
    }
    if (block?.type === "list" && Array.isArray(block.items)) {
      const items = block.items.map(parseSpans).filter((item) => item.length);
      return items.length ? [{ type: "list", ordered: block.ordered === true, items }] : [];
    }
    return [];
  });
}

const number = "(?:0|[1-9][0-9]*)";
const preIdentifier = "[a-z0-9-]+(?:\\.[a-z0-9-]+)*";
const versionPattern = new RegExp(
  `^v?(${number})\\.(${number})\\.(${number})(?:(a|b|rc)(${number})|-(${preIdentifier}))?(?:\\+${preIdentifier})?$`,
  "i",
);
const compactLabels: Record<string, string> = { a: "alpha", b: "beta", rc: "rc" };

type Version = { core: bigint[]; pre: string[] };

/** HSCL's compact release tags and their SemVer counterparts have equal precedence. */
function parseVersion(value: unknown): Version | undefined {
  if (typeof value !== "string") return;
  const match = versionPattern.exec(value.trim());
  if (!match) return;
  const [, major, minor, patch, compact, iteration, semverPre] = match;
  const pre = compact ? [compactLabels[compact.toLowerCase()], iteration] : semverPre?.split(".") ?? [];
  if (!pre.every((part) => /^[a-z0-9-]+$/i.test(part) && !/^0[0-9]+$/.test(part))) return;
  return { core: [BigInt(major), BigInt(minor), BigInt(patch)], pre };
}

function compare(a: bigint | string, b: bigint | string): number {
  return a === b ? 0 : a < b ? -1 : 1;
}

function compareVersions(a: Version, b: Version): number {
  for (let i = 0; i < a.core.length; i += 1) {
    const order = compare(a.core[i], b.core[i]);
    if (order) return order;
  }
  if (!a.pre.length || !b.pre.length) return Number(!a.pre.length) - Number(!b.pre.length);
  for (let i = 0; i < Math.min(a.pre.length, b.pre.length); i += 1) {
    const x = a.pre[i];
    const y = b.pre[i];
    const xNumeric = /^[0-9]+$/.test(x);
    const yNumeric = /^[0-9]+$/.test(y);
    const order = xNumeric && yNumeric ? compare(BigInt(x), BigInt(y))
      : xNumeric !== yNumeric ? Number(yNumeric) - Number(xNumeric) : compare(x, y);
    if (order) return order;
  }
  return compare(BigInt(a.pre.length), BigInt(b.pre.length));
}

export function parseStartupAnnouncements(value: unknown): StartupAnnouncement[] {
  if (!Array.isArray(value)) return [];
  const ids = new Set<string>();
  return value.flatMap((raw): StartupAnnouncement[] => {
    const item = object(raw);
    if (!item) return [];
    const { id, title, frequency, minVersion, maxVersion } = item;
    if (
      typeof id !== "string" || !/^[a-z0-9][a-z0-9._-]*$/.test(id) || ids.has(id) ||
      typeof title !== "string" || !title.trim() ||
      (frequency !== "once" && frequency !== "each-startup")
    ) return [];
    const min = parseVersion(minVersion);
    const max = parseVersion(maxVersion);
    if (minVersion !== undefined && !min || maxVersion !== undefined && !max) return [];
    if (min && max && compareVersions(min, max) > 0) return [];
    const blocks = parseBlocks(item.blocks);
    if (!blocks.length) return [];

    ids.add(id);
    return [{
      id, title, frequency, blocks,
      titleColor: hex(item.titleColor),
      minVersion: typeof minVersion === "string" ? minVersion : undefined,
      maxVersion: typeof maxVersion === "string" ? maxVersion : undefined,
      closeColor: hex(item.closeColor),
    }];
  });
}

export function eligibleAnnouncements(
  announcements: StartupAnnouncement[],
  version: string | undefined,
  seen: ReadonlySet<string>,
  shownThisStartup: ReadonlySet<string>,
): StartupAnnouncement[] {
  const current = parseVersion(version);
  return announcements.filter(({ id, frequency, minVersion, maxVersion }) => {
    if (shownThisStartup.has(id) || (frequency === "once" && seen.has(id))) return false;
    if (!minVersion && !maxVersion) return true;
    if (!current) return false;
    const min = parseVersion(minVersion);
    const max = parseVersion(maxVersion);
    return (!min || compareVersions(current, min) >= 0) && (!max || compareVersions(current, max) <= 0);
  });
}
