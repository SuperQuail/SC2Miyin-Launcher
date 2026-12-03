import { Button } from "../../ui";

/** 页头：标题 + 刷新游戏热键档 / 打开游戏档案。 */
export function HotkeysHeader({
  onRefresh,
  onGame,
  loading,
}: {
  onRefresh: () => void;
  onGame: () => void;
  loading: boolean;
}) {
  return (
    <header className="hotkeys__head">
      <div className="hotkeys__intro">
        <h1 className="hotkeys__title">快捷键设置</h1>
      </div>
      <div className="hotkeys__actions">
        <Button variant="outline" loading={loading} onClick={onRefresh}>
          刷新
        </Button>
        <Button variant="outline" onClick={onGame}>
          游戏档案
        </Button>
      </div>
    </header>
  );
}
