import { useEffect, useState } from "react";

import { patchWorkspaceApi as api, type TrackedPath } from "./api";

export type SourceChildren = { entries: TrackedPath[] | null; error: string };

/** 源目录树的一层直属条目。目录切换时先回到「读取中」，避免把上一层的条目当成本层的。 */
export function useSourceChildren(root: string, parent: string, revision = 0): SourceChildren {
  const [state, setState] = useState<SourceChildren>({ entries: null, error: "" });
  useEffect(() => {
    let live = true;
    setState({ entries: null, error: "" });
    void api.listSourceChildren(root, parent).then(
      (entries) => { if (live) setState({ entries, error: "" }); },
      (reason: unknown) => { if (live) setState({ entries: null, error: String(reason) }); },
    );
    return () => { live = false; };
  }, [root, parent, revision]);
  return state;
}
