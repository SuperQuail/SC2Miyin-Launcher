export interface IncrementalPatchTarget {
  slot: string;
  variant_id: string;
  variant_name: string;
  current_version: string;
  target_versions: string[];
}

export interface IncrementalPatchImport {
  mod_name: string;
  available_from_versions: string[];
  targets: IncrementalPatchTarget[];
}

export interface IncrementalPatchPreview {
  from_version: string;
  to_version: string;
  write_count: number;
  delete_count: number;
  backup_bytes: number;
}

export interface IncrementalPatchBackup {
  id: string;
  slot: string;
  variant_id: string;
  variant_name: string;
  from_version: string;
  to_version: string;
  size_bytes: number;
  created_at: number;
  can_rollback: boolean;
}

export interface IncrementalPatchApply {
  path: string;
  slot: string;
  variantId: string;
  targetVersion: string;
  expectedFrom: string;
  expectedBackupBytes: number;
  keepBackup: boolean;
}
