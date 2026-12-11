import { eligibleAnnouncements, type StartupAnnouncement } from "./announcements";

const seenKey = "miyin.startup-announcements.seen.v1";
const startupKey = "miyin.startup-announcements.shown.v1";

function read(storage: Storage, key: string): Set<string> {
  try {
    const value: unknown = JSON.parse(storage.getItem(key) ?? "[]");
    if (Array.isArray(value)) return new Set(value.filter((id): id is string => typeof id === "string"));
  } catch {
    // Malformed or inaccessible storage must not prevent startup.
  }
  return new Set();
}

function remember(storage: Storage, key: string, id: string): void {
  const ids = read(storage, key);
  ids.add(id);
  storage.setItem(key, JSON.stringify([...ids]));
}

// This also covers rerenders and remounts even when Web Storage is unavailable.
const shownInDocument = new Set<string>();

export function startupQueue(announcements: StartupAnnouncement[], version: string): StartupAnnouncement[] {
  let seen = new Set<string>();
  const shown = new Set(shownInDocument);
  try {
    seen = read(window.localStorage, seenKey);
  } catch { /* Access to localStorage itself may be blocked. */ }
  try {
    for (const id of read(window.sessionStorage, startupKey)) shown.add(id);
  } catch { /* Access to sessionStorage itself may be blocked. */ }
  return eligibleAnnouncements(announcements, version, seen, shown);
}

export function recordShown({ id, frequency }: StartupAnnouncement): void {
  shownInDocument.add(id);
  try {
    // Unlike module state, this survives the launcher → IDE → launcher navigation.
    remember(window.sessionStorage, startupKey, id);
  } catch { /* Still remembered for this document. */ }
  if (frequency === "once") {
    try {
      remember(window.localStorage, seenKey, id);
    } catch { /* Still remembered for this startup. */ }
  }
}
