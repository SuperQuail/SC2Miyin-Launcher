import { useState } from "react";

import Button from "@jetbrains/ring-ui-built/components/button/button";

import { patchWorkspaceApi as api } from "./api";
import { Card } from "./widgets";
import type { WorkspaceAction } from "./useAction";

/** 忽略规则（源目录下的 .miyinignore）：读出来改，写回去再让源目录树重读一遍。 */
export function IgnoreRules({ root, action, onSaved }: {
  root: string;
  action: WorkspaceAction;
  onSaved: () => void;
}) {
  const [rules, setRules] = useState<string | null>(null);
  const busy = action.busy !== null;

  return (
    <Card
      title="忽略规则"
      actions={rules === null ? (
        <Button disabled={busy} onClick={() => void action.run("读取忽略规则", async () => {
          setRules(await api.readIgnore(root));
        })}>编辑忽略规则…</Button>
      ) : undefined}
    >
      {rules === null ? (
        <p className="pw-hint">忽略规则保存在源目录的 .miyinignore 中，用于排除不需要进入基线的文件。</p>
      ) : (
        <>
          <label className="pw-label" htmlFor="pw-ignore-rules">忽略规则（.miyinignore）</label>
          <textarea id="pw-ignore-rules" className="pw-textarea" rows={8} spellCheck={false}
            value={rules} disabled={busy} onChange={(event) => setRules(event.target.value)} />
          <div className="pw-actions">
            <Button primary disabled={busy} onClick={() => void action.run("保存忽略规则", async () => {
              await api.writeIgnore(root, rules);
              setRules(null);
              onSaved();
            })}>保存规则</Button>
            <Button disabled={busy} onClick={() => setRules(null)}>取消</Button>
          </div>
        </>
      )}
    </Card>
  );
}
