import { formatBytes } from "../../../api/art";
import type { IncrementalPatchImport, VersionPreview } from "../../../api/types";
import { Button, Field, Select } from "../../ui";

export interface IncrementalPatchSelection {
  info: IncrementalPatchImport;
  targetIndex: number;
  version: string;
  preview: VersionPreview | null;
  expected: string | null;
}

export function IncrementalPatchOptions({ selection, disabled, targetEnabled, error, onTarget, onVersion }: {
  selection: IncrementalPatchSelection;
  disabled: boolean;
  targetEnabled: boolean;
  error: string | null;
  onTarget: (index: number) => void;
  onVersion: (version: string) => void;
}) {
  const { info, targetIndex, version, preview } = selection;
  const target = info.targets[targetIndex];
  if (!target) {
    return (
      <p className="install__row-bad" role="alert">
        战役库中没有适用的「{info.mod_name}」版本。适用的起始版本为 {info.available_from_versions.join("、")}。
      </p>
    );
  }

  return (
    <>
      <Field label="更新对象" row>
        {info.targets.length === 1 ? target.variant_name : (
          <Select
            ariaLabel="更新对象"
            value={String(targetIndex)}
            options={info.targets.map((item, index) => ({
              value: String(index), label: `${item.variant_name}（${item.current_version}）`, hint: item.slot,
            }))}
            disabled={disabled}
            onChange={(value) => onTarget(Number(value))}
          />
        )}
      </Field>
      <Field label="当前版本" row>{target.current_version}</Field>
      <Field label="目标版本" row>
        <Select
          ariaLabel="目标版本"
          value={version}
          options={target.target_versions.map((item) => ({ value: item, label: item }))}
          disabled={disabled}
          onChange={onVersion}
        />
      </Field>
      {targetEnabled && <p className="install__hint" role="status">操作前请退出星际争霸 II 游戏及战役的独立外置启动器。更新后保持此 Mod 启用。</p>}
      {preview ? (
        <>
          <Field label="文件变更" row>写入 {preview.writes} 项，删除 {preview.deletes} 项</Field>
          <Field label="写入大小" row>{formatBytes(preview.bytes)}</Field>
          <p className="install__hint">将保留当前版本，可在「管理此 Mod」中切回。</p>
        </>
      ) : error ? (
        <div>
          <p className="install__row-bad" role="alert">无法生成补丁预览：{error}</p>
          <Button disabled={disabled} onClick={() => onVersion(version)}>重新预览</Button>
        </div>
      ) : <p className="install__hint" role="status">正在计算补丁预览…</p>}
    </>
  );
}
