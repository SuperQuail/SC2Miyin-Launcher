import { useEffect, useState } from "react";

import { api } from "../../../api/bridge";
import type { GameCommand, GameCommands } from "../../../api/types";
import { copyText } from "../../lib/clipboard";
import { useCommand } from "../../lib/useCommand";
import { Button, Disclosure, Field } from "../../ui";
import type { CampaignsHost } from "./host";
import "./game-commands.css";

interface Props {
  slot: string;
  variantId: string;
  notify: CampaignsHost["notify"];
}

function matches(item: GameCommand, query: string) {
  return !query || [item.command, ...item.aliases, item.usage, item.description, item.scope]
    .some((part) => part.toLowerCase().includes(query));
}

/** 只在打开「说明与指令」时挂载。扫描与说明正文各自加载，互不阻塞。 */
export function GameCommandsPanel({ slot, variantId, notify }: Props) {
  const [result, setResult] = useState<GameCommands>();
  const [keyword, setKeyword] = useState("");
  const { run, loading, error } = useCommand(api.variantGameCommands, {
    onDone(data) {
      if (!data.commands.length) setKeyword("");
      setResult(data);
    },
  });
  useEffect(() => {
    void run(slot, variantId, false);
  }, [run, slot, variantId]);

  async function copy(command: string, usage: string) {
    const hint = usage ? "，使用时需在游戏中补充" + usage : "";
    if (await copyText(command)) notify("success", "已复制 " + command + hint);
    else notify("error", "复制失败，请选中指令后按 Ctrl+C 复制。");
  }

  const query = keyword.trim().toLowerCase();
  const filtered = result?.commands.filter((item) => matches(item, query)) ?? [];
  const player = filtered.filter((item) => !item.developer);
  const developer = filtered.filter((item) => item.developer);

  function group(items: GameCommand[], debug: boolean) {
    if (!items.length) return null;
    const title = debug ? "开发者调试指令" : "作弊码与玩法指令";
    return (
      <Disclosure
        key={title + (query ? "-search" : "")}
        title={<><strong>{title}</strong><span className="ve-commands-count">{items.length}</span></>}
        open={!debug || !!query}
      >
        {debug && <p className="ve-commands-warning">部分指令仅在测试环境或指定关卡生效，也可能改动存档。使用前请先备份。</p>}
        <ul className="ve-list">
          {items.map(({ command, aliases, scope, description, usage }, index) => (
            <li className="ve-list__row ve-command" key={index}>
              <div className="ve-command-name">
                <code>{command}</code>
                {usage && <span className="ve-command-usage">〈{usage}〉</span>}
                {aliases.length > 0 && (
                  <div className="ve-command-aliases">
                    别名
                    {aliases.map((alias) => (
                      <Button key={alias} title={"复制别名 " + alias} onClick={() => void copy(alias, usage)}>
                        <span className="sr-only">复制别名 </span>{alias}
                      </Button>
                    ))}
                  </div>
                )}
              </div>
              <div className="ve-command-effect">
                {description || <span className="ve-command-unknown">用途未确认</span>}
                {scope && <span className="ve-command-scope">{scope}</span>}
              </div>
              <Button variant="tonal" title={"复制指令 " + command} onClick={() => void copy(command, usage)}>
                复制<span className="sr-only">指令 {command}</span>
              </Button>
            </li>
          ))}
        </ul>
      </Disclosure>
    );
  }

  const hasCommands = !!result?.commands.length;
  return (
    <section className="ve-panel ve-commands" aria-label="游戏内指令">
      <header className="ve-panelhead">
        <h2>游戏内指令</h2>
        {hasCommands && (
          <Field>
            <input
              type="search" aria-label="搜索游戏内指令" placeholder="搜索指令、效果或关卡"
              value={keyword} onChange={(event) => setKeyword(event.target.value)}
            />
          </Field>
        )}
        <Button
          variant="outline" loading={loading}
          onClick={() => void run(slot, variantId, true)}
        >
          {error ? "重试" : "重新扫描"}
        </Button>
      </header>
      {error && (
        <p role="alert" className="ve-commands-status">
          {error}{result && "（仍显示上次扫描结果）"}
        </p>
      )}
      {!result && !error && <p role="status" className="ve-commands-status">正在查找游戏内指令…</p>}
      {result?.partial && (
        <p role="status" className="ve-commands-status">部分文件未能完整读取，指令可能不全。</p>
      )}
      {result && !filtered.length && (
        <p role="status" className="ve-commands-status">
          {hasCommands ? "未找到匹配的指令。" : "此版本未识别到游戏内指令。"}
        </p>
      )}
      {filtered.length > 0 && (
        <div className="ve-command-groups">
          {group(player, false)}
          {group(developer, true)}
        </div>
      )}
    </section>
  );
}
