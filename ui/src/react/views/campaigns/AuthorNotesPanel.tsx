import { useEffect, useState } from "react";

import { api } from "../../../api/bridge";
import type { AuthorNote, SlotView, Variant } from "../../../api/types";
import { copyText } from "../../lib/clipboard";
import { useCommand } from "../../lib/useCommand";
import { Button, Select } from "../../ui";
import { GameCommandsPanel } from "./GameCommandsPanel";
import type { CampaignsHost } from "./host";

interface Props {
  slot: SlotView;
  variant: Variant;
  host: CampaignsHost;
}

/** 切换或覆盖版本时连同请求状态一起重置，旧请求的结果不会出现在新版本中。 */
export function AuthorNotesPanel(props: Props) {
  const { slot, variant } = props;
  const key = JSON.stringify([slot.slug, variant.id, variant.version, variant.imported_at]);
  return (
    <>
      <Notes key={key} {...props} />
      <GameCommandsPanel key={"commands-" + key} slot={slot.slug} variantId={variant.id} notify={props.host.notify} />
    </>
  );
}

function Notes({ slot, variant, host }: Props) {
  const [notes, setNotes] = useState<AuthorNote[]>();
  const [source, setSource] = useState("");
  const [expanded, setExpanded] = useState(false);
  const { run, error } = useCommand(api.variantAuthorNotes, { onDone: setNotes });
  useEffect(() => {
    void run(slot.slug, variant.id);
  }, [run, slot.slug, variant.id]);

  const note = notes?.find((entry) => entry.source === source) ?? notes?.[0];
  const text = note?.text.replace(/\r\n/g, "\n") ?? "";
  const excerpt = text.split("\n", 5).join("\n").match(/^.{0,320}/su)?.[0] ?? "";
  const long = excerpt.length < text.length;
  async function copy(text: string) {
    if (await copyText(text)) host.notify("success", "已复制说明全文");
    else host.notify("error", "复制失败，请选中正文后按 Ctrl+C 复制。");
  }

  return (
    <section className="ve-panel">
      <header className="ve-panelhead">
        <h2 className="shrink-0">作者说明</h2>
        {note && notes && (
          <>
            {notes.length > 1 ? (
              <div className="min-w-0 max-w-96 flex-1">
                <Select
                  ariaLabel="说明来源"
                  value={note.source}
                  options={notes.map(({ source }) => ({ value: source, label: source }))}
                  onChange={(name) => { setSource(name); setExpanded(false); }}
                />
              </div>
            ) : (
              <span className="truncate" title={note.source}>{note.source}</span>
            )}
            <div className="ml-auto flex shrink-0 gap-2">
              {long && (
                <Button onClick={() => setExpanded(!expanded)}>{expanded ? "收起正文" : "展开全文"}</Button>
              )}
              <Button variant="outline" onClick={() => void copy(note.text)}>复制全文</Button>
            </div>
          </>
        )}
      </header>
      {note ? (
        <p className="m-0 select-text px-[18px] py-4 text-[13px] leading-[1.9] whitespace-pre-wrap [overflow-wrap:anywhere]">
          {long && !expanded ? excerpt + "…" : note.text}
        </p>
      ) : (
        <p className="ve-commands-status" role="status">{error ?? (notes ? "此版本暂无作者说明" : "正在读取说明…")}</p>
      )}
    </section>
  );
}
