/** 开发者项目的本地配置。只存草稿和文件引用，基线索引仍由补丁工作区管理。 */
import type { WorkspaceSpec } from "../patch-workspace/api";

const LEGACY_SETTINGS_KEY = "miyin.dev.settings";
const PROJECT_SETTINGS_KEY = "miyin.dev.projects";

/** 表单里的包信息。 */
export type DevMeta = {
  author: string;
  version: string;
  description: string;
  tags: string;
  id: string;
  kind: string;
  campaign: string;
  mainMap: string;
  modid: string;
  mods: string;
};

export const EMPTY_META: DevMeta = {
  author: "",
  version: "",
  description: "",
  tags: "",
  id: "",
  kind: "campaign",
  campaign: "",
  mainMap: "",
  modid: "",
  mods: "",
};

export type DevSettings = {
  pkg: string;
  meta: DevMeta;
  cover: string;
  doc: string;
  picked: string[];
  extras: string[];
};

export type PatchSettings = {
  draft: WorkspaceSpec;
  version: string;
  indexPath: string;
  outputDirectory: string;
};

export type DevProject = {
  id: string;
  name: string;
  workbench: DevSettings;
  patch: PatchSettings;
};

export type ProjectSettings = {
  version: 1;
  activeId: string | null;
  projects: DevProject[];
};

export function newProject(id: string, name: string): DevProject {
  return {
    id,
    name,
    workbench: { pkg: "", meta: { ...EMPTY_META }, cover: "", doc: "", picked: [], extras: [] },
    patch: {
      draft: { mod_name: "", source_root: "", selections: [], remaps: [] },
      version: "",
      indexPath: "",
      outputDirectory: "",
    },
  };
}

export function loadProjects(): ProjectSettings {
  const empty: ProjectSettings = { version: 1, activeId: null, projects: [] };
  try {
    const raw = localStorage.getItem(PROJECT_SETTINGS_KEY);
    if (raw) {
      const saved = JSON.parse(raw) as ProjectSettings;
      if (saved?.version === 1 && Array.isArray(saved.projects)) {
        return {
          ...saved,
          projects: saved.projects.map((project) => ({
            ...project,
            patch: {
              ...project.patch,
              outputDirectory: typeof project.patch.outputDirectory === "string" ? project.patch.outputDirectory : "",
            },
          })),
        };
      }
      return empty;
    }
    const legacy = localStorage.getItem(LEGACY_SETTINGS_KEY);
    if (!legacy) return empty;
    const old = JSON.parse(legacy) as Partial<DevSettings> | null;
    if (!old || typeof old !== "object" || !Object.keys(old).length) return empty;

    const project = newProject("legacy", old.pkg?.trim() || "已迁移项目");
    project.workbench = {
      ...project.workbench,
      ...old,
      meta: { ...EMPTY_META, ...old.meta },
    };
    const settings: ProjectSettings = { version: 1, activeId: project.id, projects: [project] };
    saveProjects(settings);
    return settings;
  } catch {
    return empty;
  }
}

export function saveProjects(settings: ProjectSettings): boolean {
  try {
    localStorage.setItem(PROJECT_SETTINGS_KEY, JSON.stringify(settings));
    return true;
  } catch {
    return false;
  }
}
