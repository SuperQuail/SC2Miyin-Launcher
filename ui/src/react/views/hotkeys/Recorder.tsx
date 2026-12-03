import { KeyCaps } from "./KeyCaps";

/** 录制条：显示当前按下的组合，Esc 或「取消」退出。 */
export function Recorder({ live, onCancel }: { live: string; onCancel: () => void }) {
  return (
    <div className="hk-recorder" role="status">
      <span className="hk-recorder__dot" aria-hidden="true" />
      <span className="hk-recorder__label">录制中</span>
      {live ? <KeyCaps combo={live} /> : <span className="hk-recorder__idle">等待按键</span>}
      <span className="hk-recorder__hint">Esc 取消</span>
      <button className="hk-recorder__cancel" type="button" onClick={onCancel}>
        取消
      </button>
    </div>
  );
}
