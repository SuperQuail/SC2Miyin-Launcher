import { useCallback, useEffect, useRef, useState } from "react";

import { Gallery } from "./gallery/Gallery";
import { loadProjects, newProject, saveProjects, type DevProject, type DevSettings, type ProjectSettings } from "./lib/settings";
import { PatchWorkspace } from "./patch-workspace/PatchWorkspace";
import { ProjectManager } from "./ProjectManager";
import { Spike } from "./spike/Spike";
import { Workbench } from "./workbench/Workbench";

/** 展台和实验页独立渲染，嵌入启动器时不初始化项目或扫描游戏目录。 */
export function IdeApp() {
  const [route, setRoute] = useState(() => location.hash);

  useEffect(() => {
    const sync = () => setRoute(location.hash);
    addEventListener("hashchange", sync);
    return () => removeEventListener("hashchange", sync);
  }, []);

  if (route === "#spike") return <Spike />;
  if (route === "#gallery") return <Gallery />;
  return <ProjectApp route={route} onWorkbench={() => {
    if (location.hash) location.hash = "";
    setRoute("");
  }} />;
}

function ProjectApp({ route, onWorkbench }: { route: string; onWorkbench: () => void }) {
  const [settings, setSettings] = useState(loadProjects);
  const latest = useRef(settings);
  const [showManager, setShowManager] = useState(false);
  const [saveFailed, setSaveFailed] = useState(false);

  const persist = useCallback((next: ProjectSettings) => {
    latest.current = next;
    setSettings(next);
    setSaveFailed(!saveProjects(next));
  }, []);

  const updateProject = useCallback(<K extends "workbench" | "patch">(
    id: string,
    section: K,
    update: (previous: DevProject[K]) => DevProject[K],
  ) => {
    const previous = latest.current;
    if (id !== previous.activeId) return;
    const project = previous.projects.find((item) => item.id === id);
    if (!project) return;
    const value = update(project[section]);
    if (value === project[section]) return;
    persist({
      ...previous,
      projects: previous.projects.map((item) => item.id === id ? { ...item, [section]: value } : item),
    });
  }, [persist]);

  const saveWorkbench = useCallback((id: string, workbench: DevSettings) => {
    updateProject(id, "workbench", (previous) =>
      previous.pkg === workbench.pkg && previous.meta === workbench.meta &&
      previous.cover === workbench.cover && previous.doc === workbench.doc &&
      previous.picked === workbench.picked && previous.extras === workbench.extras ? previous : workbench,
    );
  }, [updateProject]);

  const saveIndexPath = useCallback((id: string, indexPath: string) => {
    updateProject(id, "patch", (previous) => previous.indexPath === indexPath ? previous : { ...previous, indexPath });
  }, [updateProject]);

  const saveOutputDirectory = useCallback((id: string, outputDirectory: string) => {
    updateProject(id, "patch", (previous) => previous.outputDirectory === outputDirectory ? previous : { ...previous, outputDirectory });
  }, [updateProject]);

  const savePatchDraft = useCallback((id: string, draft: DevProject["patch"]["draft"], version: string) => {
    updateProject(id, "patch", (previous) => ({ ...previous, draft, version }));
  }, [updateProject]);

  function openProject(id: string, name?: string) {
    const previous = latest.current;
    const projects = name === undefined ? previous.projects : [...previous.projects, newProject(id, name)];
    if (!projects.some((project) => project.id === id)) return;
    persist({ ...previous, activeId: id, projects });
    onWorkbench();
    setShowManager(false);
  }

  const project = settings.projects.find(({ id }) => id === settings.activeId);
  return (
    <>
      {showManager || !project ? (
        <ProjectManager
          projects={settings.projects}
          activeId={settings.activeId}
          onOpen={openProject}
          onCreate={(name) => openProject(crypto.randomUUID(), name)}
        />
      ) : route === "#patch-workspace" ? (
        <PatchWorkspace
          key={project.id}
          projectId={project.id}
          initial={project.patch}
          onIndexPath={saveIndexPath}
          onOutputDirectory={saveOutputDirectory}
          onDraft={savePatchDraft}
          onProjects={() => setShowManager(true)}
        />
      ) : (
        <Workbench
          key={project.id}
          projectId={project.id}
          initial={project.workbench}
          onSave={saveWorkbench}
          onProjects={() => setShowManager(true)}
        />
      )}
      {saveFailed && <div className="project-save-error" role="alert">项目设置未能保存。重新打开页面时可能丢失本次更改。</div>}
    </>
  );
}
