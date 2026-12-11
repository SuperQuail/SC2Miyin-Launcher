import { useEffect, useMemo, useState } from "react";

import Button from "@jetbrains/ring-ui-built/components/button/button";
import updateIcon from "@jetbrains/icons/update";

import { isDesktop } from "../api";
import { patchWorkspaceApi as api, type AggregateManifest, type PatchAsset } from "./api";
import { DEMO_ASSETS, DEMO_PLAN } from "./demo";
import { Card, EmptyState, ErrorState, Loading, StatusTag } from "./widgets";
import type { WorkspaceAction } from "./useAction";

type ScanResult = { directory: string; revision: number; assets: PatchAsset[]; error?: string };
type PlanResult = { inputs: string[]; plan: AggregateManifest | null; error?: string };

/**
 * 聚合资产源：扫描输出目录里的补丁 ZIP，可再手动添加；列出补丁版本链并导出聚合包。
 * 导出补丁时 `scanRevision` 会加一，目录会被重新扫描一遍。
 */
export function AggregatePanel({ action, outputDirectory, scanRevision }: {
  action: WorkspaceAction;
  outputDirectory: string;
  scanRevision: number;
}) {
  const [manual, setManual] = useState<string[]>([]);
  const [excluded, setExcluded] = useState<{ directory: string; paths: string[] } | null>(null);
  const [folderScan, setFolderScan] = useState<ScanResult | null>(null);
  const [planResult, setPlanResult] = useState<PlanResult | null>(null);
  const [refresh, setRefresh] = useState(0);
  const revision = scanRevision + refresh;
  const scan = folderScan?.directory === outputDirectory && folderScan.revision === revision ? folderScan : null;
  const scanning = isDesktop && !!outputDirectory && !scan;
  const busy = action.busy !== null;

  useEffect(() => {
    if (!isDesktop) {
      setFolderScan({ directory: outputDirectory, revision, assets: DEMO_ASSETS });
      return;
    }
    if (!outputDirectory) return;
    let active = true;
    void api.scanOutputDirectory(outputDirectory).then(
      (assets) => { if (active) setFolderScan({ directory: outputDirectory, revision, assets }); },
      (error) => { if (active) setFolderScan({ directory: outputDirectory, revision, assets: [], error: String(error) }); },
    );
    return () => { active = false; };
  }, [outputDirectory, revision]);

  const inputs = useMemo(() => {
    const skipped = new Set(excluded?.directory === outputDirectory ? excluded.paths : []);
    return [...new Set([...(scan?.assets ?? []).map(({ path }) => path).filter((path) => !skipped.has(path)), ...manual])];
  }, [excluded, manual, outputDirectory, scan]);

  useEffect(() => {
    if (scanning || !inputs.length) return;
    if (!isDesktop) {
      setPlanResult({ inputs, plan: DEMO_PLAN });
      return;
    }
    let active = true;
    void api.planAggregate(inputs, []).then(
      (plan) => { if (active) setPlanResult({ inputs, plan }); },
      (error) => { if (active) setPlanResult({ inputs, plan: null, error: String(error) }); },
    );
    return () => { active = false; };
  }, [inputs, scanning]);

  const result = planResult?.inputs === inputs ? planResult : null;
  const plan = result?.plan;
  const assets = new Map(scan?.assets.map((asset) => [asset.path, asset]));
  const patches = new Map(plan?.patches.map((patch) => [patch.path, patch]));

  function choosePatches() {
    void action.run("选择补丁", async () => {
      const paths = await api.pickInputs();
      if (paths.length) setManual((previous) => [...new Set([...previous, ...paths])]);
    });
  }

  function removePatch(path: string) {
    setManual((previous) => previous.filter((input) => input !== path));
    if (assets.has(path)) {
      setExcluded((previous) => ({
        directory: outputDirectory,
        paths: [...(previous?.directory === outputDirectory ? previous.paths : []), path],
      }));
    }
  }

  function exportPlan() {
    if (scanning || !plan) return;
    void action.run("导出聚合包", async () => {
      const dest = await api.pickExport(`patch-aggregate-${plan.to_version}.zip`);
      if (!dest) return;
      const exported = await api.exportAggregate(inputs, [], dest);
      setPlanResult({ inputs, plan: exported });
      action.setMessage({ text: `已导出聚合包：${dest}` });
    });
  }

  return (
    <Card
      title="聚合资产源"
      actions={
        <>
          {outputDirectory && (
            <Button short icon={updateIcon} title="重新扫描输出目录" aria-label="重新扫描输出目录"
              disabled={busy || scanning || !isDesktop}
              onClick={() => { setExcluded(null); setRefresh((previous) => previous + 1); }} />
          )}
          <Button disabled={busy || !isDesktop} onClick={choosePatches}>添加补丁 ZIP…</Button>
        </>
      }
    >
      {!isDesktop && <p className="pw-note">以下为演示数据。</p>}
      {scanning && <Loading label="正在扫描输出目录…" />}
      {scan?.error && <ErrorState label="无法扫描输出目录" detail={scan.error} />}
      {scan && !scan.error && !scan.assets.length && (
        <EmptyState
          title="输出目录中没有增量补丁"
          hint="导出补丁后会自动出现在此处，也可手动添加已有的补丁 ZIP。"
          action={<Button disabled={busy || !isDesktop} onClick={choosePatches}>添加补丁 ZIP…</Button>}
        />
      )}
      {!scanning && !scan && !outputDirectory && inputs.length === 0 && (
        <EmptyState
          title="尚未设置输出目录"
          hint="在上方「导出」中设置输出目录后，此处会列出其中的补丁；也可直接手动添加补丁 ZIP。"
          action={<Button disabled={busy || !isDesktop} onClick={choosePatches}>添加补丁 ZIP…</Button>}
        />
      )}
      {inputs.length > 0 && (
        <ul className="pw-list" aria-label="聚合补丁列表">
          {inputs.map((path) => {
            const asset = assets.get(path);
            return (
              <li key={path}>
                <span className="pw-path" title={path}>
                  {path}
                  {asset && <span className="pw-muted"> · {asset.mod_name} · {asset.from_version} → {asset.to_version}</span>}
                </span>
                <Button disabled={busy} aria-label={`移除补丁 ${path}`} onClick={() => removePatch(path)}>移除</Button>
              </li>
            );
          })}
        </ul>
      )}
      {result?.error && <ErrorState label="无法规划聚合补丁" detail={result.error} />}
      {!scanning && !result && inputs.length > 0 && <Loading label="正在分析补丁元数据…" />}
      {plan && (
        <div className="pw-aggregate">
          <p className="pw-hint">{plan.mod_name} · 目标版本 {plan.to_version} · {plan.patches.length} 个补丁</p>
          <ol className="pw-chain" aria-label="应用顺序">
            {plan.plans.map((chain) => (
              <li key={chain.from_version}>
                {[chain.from_version, ...chain.patches.map((path) => patches.get(path)?.to_version ?? path)].map((version, index) => (
                  <span key={`${chain.from_version}:${index}`} className="pw-chain__step">
                    {index > 0 && <span className="pw-chain__arrow" aria-hidden="true">→</span>}
                    <StatusTag>{version}</StatusTag>
                  </span>
                ))}
              </li>
            ))}
          </ol>
        </div>
      )}
      <div className="pw-actions">
        <Button primary disabled={busy || scanning || !isDesktop || !plan} loader={action.busy === "导出聚合包"}
          onClick={exportPlan}>导出聚合包…</Button>
      </div>
    </Card>
  );
}
