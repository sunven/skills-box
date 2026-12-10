import { RefreshCw } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "./ui/button";
import { formatEpochDateTime } from "../i18n/format";
import type { ProjectHeaderView } from "../lib/workspace-view";

interface ProjectHeaderProps {
  view: ProjectHeaderView;
  refreshing: boolean;
  onRefresh: () => void;
}

/**
 * Project view header: identity, root and canonical paths, lock state and the
 * last scoped update check. Ticket 05 makes the check itself per project.
 */
export function ProjectHeader({
  view,
  refreshing,
  onRefresh,
}: ProjectHeaderProps) {
  const { t } = useTranslation("app");
  return (
    <section
      data-testid="project-header"
      className="canvas-head project-header"
      aria-label={t("projectHeader.overviewAria")}
    >
      <div className="min-w-0">
        <h1 className="canvas-title">{view.project.displayName}</h1>
        <dl className="project-meta">
          <div>
            <dt>{t("projectHeader.pathLabel")}</dt>
            <dd className="mono" title={view.root}>
              {view.root}
            </dd>
          </div>
          <div>
            <dt>canonical</dt>
            <dd className="mono" title={view.canonicalPath}>
              {view.canonicalPath}
            </dd>
          </div>
          <div>
            <dt>{t("projectHeader.lockLabel")}</dt>
            <dd
              data-testid="project-lock-state"
              data-tone={view.lockTone}
            >
              {t(view.lockLabelKey)}
            </dd>
          </div>
        </dl>
      </div>
      <div className="project-header-side">
        <span data-testid="project-last-check" className="canvas-stamp">
          {view.lastCheckAt != null
            ? t("lastCheck.checked", {
                time: formatEpochDateTime(view.lastCheckAt),
              })
            : t("lastCheck.never")}
        </span>
        <Button
          variant="outline"
          size="sm"
          disabled={refreshing}
          aria-busy={refreshing}
          onClick={onRefresh}
          title={t("projectHeader.refreshTitle")}
        >
          <RefreshCw
            className={refreshing ? "size-4 animate-spin" : "size-4"}
            aria-hidden="true"
          />
          {t("projectHeader.refresh")}
        </Button>
      </div>
    </section>
  );
}
