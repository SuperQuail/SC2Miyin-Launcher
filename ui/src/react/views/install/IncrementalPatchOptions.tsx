import { useId } from "react";

import type { IncrementalPatchImport, IncrementalPatchPreview } from "../../../api/types";
import { Button, Choice, Field, Select } from "../../ui";
import { PATCH_BACKUP_PROMPT_BYTES, patchBackupChoice } from "../campaigns/incrementalPatchBackupChoice";

export interface IncrementalPatchSelection {
  info: IncrementalPatchImport;
  targetIndex: number;
  version: string;
  preview: IncrementalPatchPreview | null;
  backupChoice: boolean | null;
}

export function IncrementalPatchOptions({ selection, disabled, targetEnabled, error, onTarget, onVersion, onBackupChoice }: {
  selection: IncrementalPatchSelection;
  disabled: boolean;
  targetEnabled: boolean;
  error: string | null;
  onTarget: (index: number) => void;
  onVersion: (version: string) => void;
  onBackupChoice: (choice: boolean) => void;
}) {
  const group = useId();
  const { info, targetIndex, version, preview, backupChoice } = selection;
  const target = info.targets[targetIndex];
  if (!target) {
    return (
      <p className="install__row-bad" role="alert">
        战役库中没有适用的「{info.mod_name}」版本。适用的起始版本为 {info.available_from_versions.join("、")}。
      </p>
    );
  }

  const needsChoice = preview !== null && preview.backup_bytes >= PATCH_BACKUP_PROMPT_BYTES;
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
      {targetEnabled && <p className="install__row-bad" role="status">请先停用此战役，再应用增量补丁。</p>}
      {preview ? (
        <>
          <Field label="文件变更" row>写入 {preview.write_count} 项，删除 {preview.delete_count} 项</Field>
          <Field label="备份体积" row>
            <span>{preview.backup_bytes.toLocaleString("zh-CN")} 字节</span>
          </Field>
          {needsChoice ? (
            <Choice<"" | "keep" | "skip">
              label="是否保留版本备份？"
              name={group}
              value={patchBackupChoice(preview.backup_bytes, backupChoice) === null ? "" : backupChoice ? "keep" : "skip"}
              options={[
                { value: "keep", label: "保留备份" },
                { value: "skip", label: "不保留备份", hint: "更新成功后将无法回退此次更新" },
              ]}
              disabled={disabled}
              onChange={(value) => onBackupChoice(value === "keep")}
            />
          ) : <p className="install__hint">将自动保留版本备份。</p>}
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
