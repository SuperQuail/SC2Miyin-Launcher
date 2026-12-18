import { useEffect, useState } from "react";

import type { ViewId } from "../lib/router";

const completeKey = "miyin.guide.complete";
type Step = { view: ViewId; title: string; text: string; selector?: string };

const steps: Step[] = [
  {
    view: "campaigns", title: "战役 · 导入战役包",
    text: "先确认游戏目录，再点「导入战役包」或将压缩包拖入窗口。在预览中核对战役归属与版本，确认后再安装。",
    selector: ".section-head__actions .btn-primary, .empty__actions .btn-primary",
  },
  {
    view: "campaigns", title: "切换改版",
    text: "点开战役封面，选中已导入的改版并启用。多个版本可以共存，也可以随时切回原版。切换前请退出游戏。",
    selector: ".grid .slot",
  },
  {
    view: "custom", title: "自制战役",
    text: "独立战役包从这里导入。启用后会写入 Maps/CustomCampaigns，选择关卡即可启动游戏。",
  },
  {
    view: "hotkeys", title: "快捷键设置",
    text: "选择游戏热键档，按种族或战役查找指令。改完记得保存，再切换到其他战役。",
  },
  {
    view: "catalog", title: "战役库",
    text: "试着搜索「真实比例虫心」或「Kit」，再点左侧分类缩小范围。展开同名作品可比较版本，右侧可查看玩法、资源和实况。",
    selector: ".atlas input",
  },
  {
    view: "mods", title: "模组",
    text: "这里可以管理独立模组，检查启用状态与冲突。战役改版仍在「战役」页切换。",
  },
  {
    view: "saves", title: "存档",
    text: "查看各个游戏账号下的存档和 Banks 进度文件。退出游戏后重新扫描，可以看到最新记录。",
  },
  {
    view: "settings", title: "设置",
    text: "在这里更改游戏目录、管理更新和存档隔离。开启隔离前请备份并阅读保留规则。「开发」是面向制作者的实验工具。",
  },
];

export function Guide({ paused, view, go }: { paused: boolean; view: ViewId; go: (id: ViewId) => void }) {
  const [index, setIndex] = useState(() => {
    try {
      return localStorage.getItem(completeKey) ? -1 : 0;
    } catch {
      return 0;
    }
  });
  const step = paused ? undefined : steps[index];

  useEffect(() => {
    if (!step || step.view !== view) return;
    const target = (step.selector && document.querySelector(step.selector))
      || document.querySelector(`.tabs [data-view="${view}"]`);
    target?.classList.add("tour-target");
    target?.scrollIntoView?.({ block: "nearest" });
    return () => target?.classList.remove("tour-target");
  }, [step, view]);

  if (!step) return null;

  function move(next: number) {
    if (next === steps.length) {
      try {
        localStorage.setItem(completeKey, "1");
      } catch {
        // 禁用了本地存储时，当前会话仍可正常结束引导。
      }
      setIndex(-1);
      go("campaigns");
    } else {
      setIndex(next);
      go(steps[next].view);
    }
  }

  return (
    <aside className={"card tour" + (index < 2 ? " tour-start" : "")} aria-label="新手引导">
      <small>弥音入门　{index + 1} / {steps.length}</small>
      <h3>{step.title}</h3>
      <p>{step.text}</p>
      <div>
        <button onClick={() => setIndex(-1)}>稍后再学</button>
        {index > 0 && <button onClick={() => move(index - 1)}>上一步</button>}
        <button className="btn btn-primary" onClick={() => move(view === step.view ? index + 1 : index)}>
          {view !== step.view ? "前往此页" : index === steps.length - 1 ? "完成引导" : "下一步"}
        </button>
      </div>
    </aside>
  );
}
