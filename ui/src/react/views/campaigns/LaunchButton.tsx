import { useState } from "react";
import { createPortal } from "react-dom";
import { api } from "../../../api/bridge";
import { errorText } from "../../../api/errors";
import { navigate } from "../../lib/router";
import { Button, Sheet } from "../../ui";
import type { CampaignsHost } from "./host";
import { officialSlots } from "./useCampaigns";
import "./launch-button.css";

/** 隔离中有多种进度时，首页不能猜测玩家要开的战役。 */
export function LaunchButton({ host }: {
  host: Pick<CampaignsHost, "notify" | "launch" | "slots" | "loading" | "busy">;
}) {
  const [choosing, setChoosing] = useState(false);
  const [checking, setChecking] = useState(false);
  const busy = checking || host.busy || host.loading;
  async function start() {
    if (busy) return;
    setChecking(true);
    try {
      const state = await api.saveIsolation();
      if (state.warning) {
        host.notify("error", state.warning);
      } else if (state.enabled && (Object.keys(state.assignments).length || host.slots.some((slot) => slot.active))) {
        setChoosing(true);
      } else {
        host.launch();
      }
    } catch (error) {
      host.notify("error", errorText(error));
    } finally {
      setChecking(false);
    }
  }
  return <>
    <Button variant="primary" size="lg" disabled={busy} loading={checking} onClick={() => void start()}>开始游戏</Button>
    {choosing && createPortal(
      <Sheet title="选择本次游玩的战役" onClose={() => setChoosing(false)}
        actions={<Button onClick={() => setChoosing(false)}>取消</Button>}>
        <p className="sheet__text">弥音会载入对应的存档。进入游戏后，请选择同一部战役。</p>
        <div className="campaign-launch">
          {officialSlots(host.slots).map((slot) => {
            const current = slot.variants.find((v) => slot.active === v.id);
            return (
              <button key={slot.slug} type="button" disabled={busy} onClick={() => {
                setChoosing(false);
                host.launch(slot.slug);
              }}>
                <strong>{slot.display_name}</strong>
                <span>{current?.name ?? "原版战役"}</span>
              </button>
            );
          })}
          {host.slots.some((s) => s.slug === "custom" && s.variants.length > 0) &&
            <button type="button" disabled={busy} onClick={() => {
              setChoosing(false);
              navigate({ view: "custom", slot: "", variant: "", guideMod: "" });
            }}>
              <strong>自制战役</strong><span>前往选择地图 →</span>
            </button>}
        </div>
      </Sheet>, document.body,
    )}
  </>;
}
