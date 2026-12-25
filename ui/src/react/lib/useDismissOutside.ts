import { useEffect, useRef, type RefObject } from "react";

/**
 * 点到容器外、或键盘把焦点移到容器外时收起（就地确认框、下拉菜单共用）。
 *
 * 不靠 `onBlur` 里的 `relatedTarget` 判断「点到了外面」：WebKit（macOS 上的 WKWebView、Safari）
 * 里鼠标按到 `<button>` 上不会把焦点给它，点容器**自己的**按钮时 `relatedTarget` 同样是 null，
 * 失焦先把控件收起，随后的 click 就落空 —— 表现为「点删除没反应」。所以鼠标走 `pointerdown`、
 * 键盘走 `focusin`，两种都只看事件目标在不在容器里。
 */
export function useDismissOutside(ref: RefObject<HTMLElement | null>, onDismiss: () => void): void {
  // 回调放进 ref：组件每次渲染给的都是新函数，不该因此反复摘挂监听
  const dismiss = useRef(onDismiss);
  dismiss.current = onDismiss;

  useEffect(() => {
    function outside(event: Event): void {
      const target = event.target;
      if (target instanceof Node && ref.current?.contains(target)) return;
      dismiss.current();
    }
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("focusin", outside);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("focusin", outside);
    };
  }, [ref]);
}
