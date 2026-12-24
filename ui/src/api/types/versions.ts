import type { Variant } from "./campaign";

export type VersionRow = Pick<Variant, "id" | "version" | "source" | "imported_at" | "size_bytes">;

export interface VariantVersions {
  current: VersionRow;
  history: VersionRow[];
}

export interface VersionPreview {
  incremental: boolean;
  targets?: string[];
  name: string;
  registration_id: string | null;
  version: string;
  writes: number;
  deletes: number;
  bytes: number;
}

export type VersionAction =
  | { kind: "import"; preview: VersionPreview }
  | { kind: "switch" | "delete"; id: string }
  | { kind: "delete_current"; replacement: string }
  | { kind: "delete_last" }
  | { kind: "deactivate" };

export interface VersionRequest {
  slot: string;
  variantId: string;
  expected: string;
  action: VersionAction;
  path?: string;
  password?: string;
}
