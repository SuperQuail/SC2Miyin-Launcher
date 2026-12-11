import { useEffect, useState, type FormEvent } from "react";

import addIcon from "@jetbrains/icons/add";
import arrowLeftIcon from "@jetbrains/icons/arrow-left";
import Button from "@jetbrains/ring-ui-built/components/button/button";
import Input from "@jetbrains/ring-ui-built/components/input/input";

import { api as launcher } from "../api/bridge";
import { closeWindow, isDesktop } from "./api";
import type { DevProject } from "./lib/settings";
import { startWindowDrag, WindowControls } from "./workbench/parts/Toolbar";

type ProjectManagerProps = {
  projects: DevProject[];
  activeId: string | null;
  onOpen: (id: string) => void;
  onCreate: (name: string) => void;
};

export function ProjectManager({ projects, activeId, onOpen, onCreate }: ProjectManagerProps) {
  const [name, setName] = useState("");
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!isDesktop) return;
    const sync = () => void launcher.windowIsMaximized().then(setMaximized).catch(() => {});
    sync();
    addEventListener("resize", sync);
    return () => removeEventListener("resize", sync);
  }, []);

  function create(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const projectName = name.trim();
    if (projectName) onCreate(projectName);
  }

  return (
    <div className="ide project-manager" onContextMenu={(event) => event.preventDefault()}>
      <header className="tb" data-tauri-drag-region onMouseDown={startWindowDrag}>
        <Button icon={arrowLeftIcon} href="/index.html">返回启动器</Button>
        <span className="tspacer" />
        <WindowControls
          maximized={maximized}
          onMinimize={() => { if (isDesktop) void launcher.windowMinimize(); }}
          onToggleMaximize={() => { if (isDesktop) void launcher.windowToggleMaximize().then(setMaximized).catch(() => {}); }}
          onClose={() => void closeWindow()}
        />
      </header>
      <main className="project-manager__main">
        <section className="project-manager__panel" aria-labelledby="projects-title">
          <h1 id="projects-title">项目管理</h1>
          <form className="project-manager__create" onSubmit={create}>
            <Input
              aria-label="项目名称"
              placeholder="项目名称"
              value={name}
              onChange={(event) => setName(event.target.value)}
            />
            <Button type="submit" primary icon={addIcon} disabled={!name.trim()}>新建项目</Button>
          </form>
          {projects.length > 0 ? (
            <ul className="project-manager__list">
              {projects.map((project) => (
                <li key={project.id}>
                  <span className="project-manager__name">{project.name}</span>
                  {project.id === activeId && <span className="project-manager__muted">上次打开</span>}
                  <Button aria-label={`打开项目 ${project.name}`} onClick={() => onOpen(project.id)}>打开</Button>
                </li>
              ))}
            </ul>
          ) : <p className="project-manager__muted">暂无项目。</p>}
        </section>
      </main>
    </div>
  );
}
