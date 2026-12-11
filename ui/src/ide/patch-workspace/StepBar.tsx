import Icon from "@jetbrains/ring-ui-built/components/icon/icon";
import checkmarkIcon from "@jetbrains/icons/checkmark";

import { STATE_TEXT, type Step, type StepId } from "./steps";

/**
 * 顶部分步指示：一眼看出「先建基线 → 再预览 → 再调整路径 → 最后导出」，
 * 每步都带状态（未开始 / 进行中 / 已完成），点击可跳到对应面板。
 */
export function StepBar({ steps, onJump }: { steps: Step[]; onJump: (id: StepId) => void }) {
  return (
    <nav className="pw-steps" aria-label="补丁流程">
      <ol className="pw-steps__list">
        {steps.map((step) => (
          <li key={step.id} className="pw-steps__item">
            <button
              type="button"
              className={`pw-step is-${step.state}`}
              aria-current={step.state === "active" ? "step" : undefined}
              onClick={() => onJump(step.id)}
            >
              <span className="pw-step__badge" aria-hidden="true">
                {step.state === "done" ? <Icon glyph={checkmarkIcon} /> : step.index}
              </span>
              <span className="pw-step__text">
                <span className="pw-step__title">{step.title}</span>
                <span className="pw-step__note">{STATE_TEXT[step.state]} · {step.note}</span>
              </span>
            </button>
          </li>
        ))}
      </ol>
    </nav>
  );
}
