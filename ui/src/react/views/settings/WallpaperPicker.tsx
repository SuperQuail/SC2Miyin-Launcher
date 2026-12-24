import { useState } from "react";

import {
  WALLPAPER_CUSTOM,
  WALLPAPER_POOL,
  WALLPAPER_RANDOM,
  wallpaperLabel,
} from "../../../api/art";
import { useWallpaper } from "../../state/useWallpaper";
import { Button } from "../../ui";

/** 设置页的壁纸选择器：随机壁纸、内置壁纸池与自定义导入。 */
export function WallpaperPicker({
  notify,
}: {
  notify: (kind: "success" | "error", text: string) => void;
}) {
  const wallpaper = useWallpaper();
  const [importing, setImporting] = useState(false);

  async function importCustom(): Promise<void> {
    const replacing = Boolean(wallpaper.customUrl);
    setImporting(true);
    try {
      if (await wallpaper.pickCustom()) {
        notify("success", replacing ? "已更换自定义壁纸" : "已导入自定义壁纸");
      }
    } catch (error) {
      notify("error", String(error));
    } finally {
      setImporting(false);
    }
  }

  return (
    <div className="wallpaper-picker">
      <div className="wallpaper-picker__grid" role="group" aria-label="壁纸">
        <button
          type="button"
          className={
            "wallpaper-picker__tile" +
            (wallpaper.mode === WALLPAPER_RANDOM ? " wallpaper-picker__tile--on" : "")
          }
          aria-pressed={wallpaper.mode === WALLPAPER_RANDOM}
          title="每次启动时从壁纸池随机抽取一张"
          onClick={() => wallpaper.select(WALLPAPER_RANDOM)}
        >
          <span className="wallpaper-picker__shot">
            <span className="wallpaper-picker__mosaic" aria-hidden="true">
              {WALLPAPER_POOL.slice(0, 4).map((item) => (
                <span key={item.id} style={{ backgroundImage: "url(" + item.url + ")" }} />
              ))}
            </span>
          </span>
          <span className="wallpaper-picker__meta">
            <span className="wallpaper-picker__name">随机</span>
            <span className="wallpaper-picker__hint">每次启动随机选取</span>
          </span>
        </button>

        {WALLPAPER_POOL.map((item) => (
          <button
            key={item.id}
            type="button"
            className={
              "wallpaper-picker__tile" +
              (wallpaper.mode === item.id ? " wallpaper-picker__tile--on" : "")
            }
            aria-pressed={wallpaper.mode === item.id}
            title={wallpaperLabel(item.id)}
            onClick={() => wallpaper.select(item.id)}
          >
            <span className="wallpaper-picker__shot">
              <span
                className="wallpaper-picker__image"
                style={{ backgroundImage: "url(" + item.url + ")" }}
                aria-hidden="true"
              />
            </span>
            <span className="wallpaper-picker__meta">
              <span className="wallpaper-picker__name">{wallpaperLabel(item.id)}</span>
            </span>
          </button>
        ))}

        <button
          type="button"
          className={
            "wallpaper-picker__tile" +
            (wallpaper.mode === WALLPAPER_CUSTOM ? " wallpaper-picker__tile--on" : "")
          }
          aria-pressed={wallpaper.mode === WALLPAPER_CUSTOM}
          title="导入本地图片作为壁纸"
          onClick={() => {
            if (wallpaper.customUrl) wallpaper.select(WALLPAPER_CUSTOM);
            else void importCustom();
          }}
        >
          <span className="wallpaper-picker__shot">
            {wallpaper.customUrl ? (
              <span
                className="wallpaper-picker__image"
                style={{ backgroundImage: "url(" + wallpaper.customUrl + ")" }}
                aria-hidden="true"
              />
            ) : (
              <span className="wallpaper-picker__plus" aria-hidden="true">
                +
              </span>
            )}
          </span>
          <span className="wallpaper-picker__meta">
            <span className="wallpaper-picker__name">自定义壁纸</span>
            <span className="wallpaper-picker__hint">
              {wallpaper.customUrl
                ? wallpaper.mode === WALLPAPER_CUSTOM
                  ? "当前使用"
                  : "点击使用"
                : "导入图片"}
            </span>
          </span>
        </button>
      </div>

      <div className="wallpaper-picker__foot">
        <Button
          variant="outline"
          disabled={wallpaper.mode !== WALLPAPER_RANDOM}
          title="从壁纸池随机更换一张（不改动当前设置）"
          onClick={wallpaper.reroll}
        >
          换一张
        </Button>
        <Button variant="outline" disabled={importing} onClick={() => void importCustom()}>
          {importing
            ? "正在导入…"
            : wallpaper.customUrl
              ? "更换自定义壁纸"
              : "导入自定义壁纸"}
        </Button>
      </div>
    </div>
  );
}
