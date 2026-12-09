import { useId, useRef } from "react";
import { useTranslation } from "react-i18next";
import { ChevronDown, Folder, FolderPen, Globe2, Plus, X } from "lucide-react";
import { Badge } from "./ui/badge";
import type { ProjectEntry, ScopeId } from "../lib/types";
import { GLOBAL_SCOPE } from "../lib/types";
import type { ScopeProjectView } from "../lib/workspace-view";

interface ScopeSwitcherProps {
  disabled?: boolean;
  purpose?: "skills" | "plugins" | "agents";
  activeScope: ScopeId;
  projects: ScopeProjectView[];
  warnings: string[];
  notice?: string | null;
  onSelect: (scope: ScopeId) => void;
  onAddProject: () => void;
  onRelocate: (project: ProjectEntry) => void;
  onForget: (project: ProjectEntry) => void;
}

function ProjectRow({
  entry,
  onSelect,
  onRelocate,
  onForget,
}: {
  entry: ScopeProjectView;
  onSelect: (scope: ScopeId) => void;
  onRelocate: (project: ProjectEntry) => void;
  onForget: (project: ProjectEntry) => void;
}) {
  const { t } = useTranslation("scope");
  const { project } = entry;
  const unavailable = entry.unavailable;
  const failed = entry.error;
  return (
    <div className="scope-project" data-active={entry.active ? "true" : "false"}>
      <button
        type="button"
        aria-label={t("switchToProjectNamed", { name: project.displayName })}
        aria-pressed={entry.active}
        title={project.root}
        onClick={() => onSelect(entry.scope)}
        className="filter-row scope-project-row"
      >
        <Folder className="size-4 shrink-0" aria-hidden="true" />
        <span className="scope-project-text">
          <span className="filter-name">{project.displayName}</span>
          <span className="scope-project-path mono">{project.root}</span>
        </span>
        <span className="scope-project-badges">
          {entry.updateCount > 0 ? (
            <Badge
              className="scope-badge"
              data-testid="scope-update-badge"
              aria-label={t("updateCount", { count: entry.updateCount })}
            >
              {entry.updateCount}
            </Badge>
          ) : null}
          {unavailable ? (
            <Badge
              className="scope-badge"
              variant="warning"
              data-testid="scope-unavailable-badge"
            >
              {t("unavailable")}
            </Badge>
          ) : null}
          {failed ? (
            <Badge
              className="scope-badge"
              variant="destructive"
              data-testid="scope-error-badge"
            >
              {t("error")}
            </Badge>
          ) : null}
        </span>
      </button>
      <span className="scope-project-actions">
        {unavailable ? (
          <button
            type="button"
            className="scope-icon-button"
            aria-label={t("relocateNamed", { name: project.displayName })}
            title={t("relocate")}
            onClick={() => onRelocate(project)}
          >
            <FolderPen className="size-4" aria-hidden="true" />
          </button>
        ) : null}
        <button
          type="button"
          className="scope-icon-button"
          aria-label={t("forgetNamed", { name: project.displayName })}
          title={t("forgetTitle")}
          onClick={() => onForget(project)}
        >
          <X className="size-4" aria-hidden="true" />
        </button>
      </span>
    </div>
  );
}

/** Header scope controls with the registered projects in a native popover. */
export function ScopeSwitcher({
  disabled = false,
  purpose = "skills",
  activeScope,
  projects,
  warnings,
  notice,
  onSelect,
  onAddProject,
  onRelocate,
  onForget,
}: ScopeSwitcherProps) {
  const { t } = useTranslation("scope");
  const menuId = useId();
  const menuRef = useRef<HTMLDivElement>(null);
  const activeProject = projects.find((entry) => entry.active);
  const closeMenu = () => menuRef.current?.hidePopover?.();
  const selectScope = (scope: ScopeId) => {
    closeMenu();
    onSelect(scope);
  };

  return (
    <section aria-label={t("label")} className="scope-switcher">
      <fieldset className="contents" disabled={disabled}>
      <button
        type="button"
        aria-label={t("switchToGlobal")}
        aria-pressed={activeScope === GLOBAL_SCOPE}
        onClick={() => selectScope(GLOBAL_SCOPE)}
        className="scope-tab"
        title={t(purpose !== "skills" ? "globalPurpose.user" : "globalPurpose.skills")}
      >
        <Globe2 className="size-4 shrink-0" aria-hidden="true" />
        {t("global")}
      </button>
      <button
        type="button"
        aria-label={t("switchToProject")}
        aria-pressed={activeScope !== GLOBAL_SCOPE}
        aria-haspopup="dialog"
        popoverTarget={menuId}
        className="scope-tab"
        title={
          activeProject
            ? `${activeProject.project.displayName} · ${activeProject.project.root}`
            : t("selectProject")
        }
      >
        <Folder className="size-4 shrink-0" aria-hidden="true" />
        {t("project")}
        <ChevronDown className="size-4 shrink-0" aria-hidden="true" />
      </button>

      <div
        ref={menuRef}
        id={menuId}
        popover="auto"
        role="dialog"
        aria-label={t("selectProject")}
        className="scope-menu"
      >
        <h3 className="filter-label">{t("project")}</h3>
        {projects.length === 0 ? (
          <p className="filter-note">{t("noProjects")}</p>
        ) : (
          projects.map((entry) => (
            <ProjectRow
              key={entry.project.id}
              entry={entry}
              onSelect={selectScope}
              onRelocate={(project) => {
                closeMenu();
                onRelocate(project);
              }}
              onForget={(project) => {
                closeMenu();
                onForget(project);
              }}
            />
          ))
        )}
        <button
          type="button"
          aria-label={t("addProject")}
          onClick={() => {
            closeMenu();
            onAddProject();
          }}
          className="scope-add-button"
        >
          <Plus className="size-4" aria-hidden="true" />
          {t("addProject")}
        </button>
      </div>
      {notice || warnings.length > 0 ? (
        <div className="scope-feedback">
          {notice ? (
            <p role="alert" className="filter-note text-destructive">
              {notice}
            </p>
          ) : null}
          {warnings.map((warning) => (
            <p key={warning} role="alert" className="filter-note text-destructive">
              {warning}
            </p>
          ))}
        </div>
      ) : null}
      </fieldset>
    </section>
  );
}
