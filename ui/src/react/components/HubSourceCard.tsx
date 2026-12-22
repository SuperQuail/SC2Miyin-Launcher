import { HubGlyph } from "../app/HubGlyph";

/**
 * 枢纽样式里的战役包来源卡（外形参考枢纽的 CampaignSourcePicker）。
 *
 * 只负责外观：真正的导入仍走原有流程（压缩包走安装页，文件夹走安装页的目录入口）。
 */
export function HubSourceCard({
  disabled,
  onArchive,
  onFolder,
}: {
  disabled?: boolean;
  onArchive: () => void;
  onFolder: () => void;
}) {
  return (
    <section className="hub-source" aria-label="导入战役包">
      <HubGlyph name="zip" className="hub-source__icon" />
      <div className="hub-source__text">
        <p className="hub-source__line">
          拖入战役包，或
          <button className="hub-link" type="button" disabled={disabled} data-guide="import-archive" onClick={onArchive}>
            选择压缩包
          </button>
          /
          <button className="hub-link" type="button" disabled={disabled} data-guide="import-folder" onClick={onFolder}>
            选择文件夹
          </button>
        </p>
        <p className="hub-source__sub">ZIP · 7z · RAR · 文件夹</p>
      </div>
    </section>
  );
}
