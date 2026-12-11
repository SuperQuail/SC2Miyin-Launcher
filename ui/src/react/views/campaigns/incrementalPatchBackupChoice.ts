/** 是否保留版本备份的询问阈值，采用十进制 MB。 */
export const PATCH_BACKUP_PROMPT_BYTES = 50_000_000;

/** 小型备份自动保留。达到阈值时须明确选择，才能应用补丁。 */
export function patchBackupChoice(bytes: number, choice: boolean | null): boolean | null {
  return bytes < PATCH_BACKUP_PROMPT_BYTES ? true : choice;
}
