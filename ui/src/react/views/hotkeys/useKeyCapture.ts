import { useEffect, useRef, useState } from "react";
import { useRecordHotkeys } from "react-hotkeys-hook";

import { formatCombo, hasMainKey } from "./format";

/**
 * 录制一个组合键。
 *
 * react-hotkeys-hook 的 useRecordHotkeys 只负责把 keydown 记进 Set，**不会自己停**，
 * 所以这里补三件事：所有键松开时提交、Esc 取消、只按修饰键不提交。
 */
export function useKeyCapture(onCommit: (combo: string) => void, onCancel?: () => void) {
  const [keys, { start, stop, resetKeys, isRecording }] = useRecordHotkeys(false, ["escape"]);
  const keysRef = useRef(keys);
  keysRef.current = keys;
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
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        stop();
        resetKeys();
        cancelRef.current?.();
        return;
      }
      pressed.current.add(event.code);
    };
    const onKeyUp = (event: KeyboardEvent) => {
      pressed.current.delete(event.code);
      if (pressed.current.size > 0) return;
      // 等一拍，让库把最后一次 keydown 写进 Set（React 事件批处理之后）
      window.setTimeout(() => {
        if (!hasMainKey(keysRef.current)) return;
        const combo = formatCombo(keysRef.current);
        stop();
        resetKeys();
        commitRef.current(combo);
      }, 0);
    };
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("keyup", onKeyUp, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("keyup", onKeyUp, true);
    };
  }, [isRecording, stop, resetKeys]);

  return {
    isRecording,
    live,
    begin: () => {
      pressed.current.clear();
      resetKeys();
      start();
    },
    cancel: () => {
      stop();
      resetKeys();
    },
  };
}
