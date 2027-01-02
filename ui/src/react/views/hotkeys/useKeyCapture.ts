import { useCallback, useEffect, useRef, useState } from "react";

import { formatCombo, hasMainKey } from "./format";

/**
 * 录制一个组合键。
 *
 * 录制期间由这里独占键盘事件：所有键（含 Esc）都会记录并在按键全部松开后提交，
 * 不把 Esc 当作取消，因此可以把快捷键设为 Esc。取消只通过界面上的「取消」按钮。
 * 只按修饰键不提交。
 */
/** 把 KeyboardEvent.code 归一化成与 format.ts / react-hotkeys-hook 一致的键名。 */
function normalizeCode(code: string): string {
  const mapped: Record<string, string> = {
    esc: "escape",
    return: "enter",
    left: "arrowleft",
    right: "arrowright",
    up: "arrowup",
    down: "arrowdown",
    ShiftLeft: "shift",
    ShiftRight: "shift",
    AltLeft: "alt",
    AltRight: "alt",
    MetaLeft: "meta",
    MetaRight: "meta",
    OSLeft: "meta",
    OSRight: "meta",
    ControlLeft: "ctrl",
    ControlRight: "ctrl",
  };
  const trimmed = code.trim();
  return (mapped[trimmed] ?? trimmed).toLowerCase().replace(/key|digit|numpad/, "");
}

export function useKeyCapture(onCommit: (combo: string) => void, onCancel?: () => void) {
  const [keys, setKeys] = useState<string[]>([]);
  const [isRecording, setIsRecording] = useState(false);
  const keysRef = useRef<string[]>([]);
  keysRef.current = keys;
  // 取消、重录或卸载后，让已排队的 keyup 提交失效。
  const session = useRef(0);
  useEffect(() => () => { session.current++; }, []);
  const pressed = useRef(new Set<string>());
  const commitRef = useRef(onCommit);
  commitRef.current = onCommit;
  const cancelRef = useRef(onCancel);
  cancelRef.current = onCancel;
  const [live, setLive] = useState("");

  useEffect(() => {
    setLive(isRecording ? formatCombo(keys) : "");
  }, [keys, isRecording]);

  useEffect(() => {
    if (!isRecording) {
      pressed.current.clear();
      return;
    }
    const onKeyDown = (event: KeyboardEvent) => {
      if (!event.code) return;
      // 独占键盘：阻止 Esc 等按键被弹窗关闭或页面快捷键截获，同时照常记录。
      event.preventDefault();
      event.stopPropagation();
      event.stopImmediatePropagation();
      pressed.current.add(event.code);
      const key = normalizeCode(event.code);
      setKeys((current) => {
        if (current.includes(key)) return current;
        const next = [...current, key];
        keysRef.current = next;
        return next;
      });
    };
    const onKeyUp = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();
      event.stopImmediatePropagation();
      pressed.current.delete(event.code);
      if (pressed.current.size > 0) return;
      // 延后执行，等本次 state 更新落定后再提交
      const recording = session.current;
      window.setTimeout(() => {
        if (session.current !== recording || pressed.current.size) return;
        if (!hasMainKey(keysRef.current)) return;
        const combo = formatCombo(keysRef.current);
        session.current++;
        setIsRecording(false);
        setKeys([]);
        commitRef.current(combo);
      }, 0);
    };
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("keyup", onKeyUp, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("keyup", onKeyUp, true);
    };
  }, [isRecording]);

  const cancel = useCallback(() => {
    session.current++;
    pressed.current.clear();
    setIsRecording(false);
    setKeys([]);
    cancelRef.current?.();
  }, []);

  return {
    isRecording,
    live,
    begin: () => {
      session.current++;
      pressed.current.clear();
      setKeys([]);
      setIsRecording(true);
    },
    cancel,
  };
}
