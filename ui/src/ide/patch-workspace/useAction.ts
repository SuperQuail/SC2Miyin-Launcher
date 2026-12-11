import { useRef, useState } from "react";

/** Serialize actions while a native dialog or a filesystem operation is in flight. */
export function useAction() {
  const pending = useRef(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState<{ text: string; error?: boolean } | null>(null);

  async function run(label: string, action: () => Promise<void>) {
    if (pending.current) return;
    pending.current = true;
    setBusy(label);
    setMessage(null);
    try {
      await action();
    } catch (error) {
      setMessage({ text: `${label}失败：${String(error)}`, error: true });
    } finally {
      pending.current = false;
      setBusy(null);
    }
  }

  return { busy, message, setMessage, run };
}

export type WorkspaceAction = ReturnType<typeof useAction>;
