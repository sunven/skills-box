import { RotateCcw, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "./ui/button";
import { EnvironmentBadge } from "./environment-badge";
import { EnvironmentMetrics } from "./environment-metrics";
import { cn } from "../lib/utils";
import type { SourceOption } from "../lib/inventory-view";
import type { EnvReport } from "../lib/types";

interface FilterSidebarProps {
  sources: SourceOption[];
  totalSkills: number;
  activeSource: string;
  onSourceChange: (value: string) => void;
  report?: EnvReport;
  envLoading: boolean;
  envError: boolean;
  rechecking: boolean;
  onRecheck: () => void;
  onClose?: () => void;
}

interface FilterRowProps {
  label: string;
  count: number;
  active: boolean;
  onClick: () => void;
  title?: string;
}

function FilterRow({
  label,
  count,
  active,
  onClick,
  title,
}: FilterRowProps) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={active}
      title={title}
      className="filter-row"
    >
      <span className="filter-name">{label}</span>
      <span className="filter-count">{count}</span>
    </button>
  );
}

export function FilterSidebar({
  sources,
  totalSkills,
  activeSource,
  onSourceChange,
  report,
  envLoading,
  envError,
  rechecking,
  onRecheck,
  onClose,
}: FilterSidebarProps) {
  const { t } = useTranslation("app");
  return (
    <aside aria-label={t("filter.title")} className="rail">
      <div className="rail-head">
        <h2 className="rail-title">{t("filter.title")}</h2>
        {onClose ? (
          <Button
            variant="ghost"
            size="icon"
            className="rail-close size-7"
            aria-label={t("filter.closeAria")}
            onClick={onClose}
          >
            <X className="size-4" aria-hidden="true" />
          </Button>
        ) : null}
      </div>

      <div className="rail-scroll">
        <section aria-label={t("filter.source")} className="filter-group">
          <h3 className="filter-label">{t("filter.source")}</h3>
          <FilterRow
            label={t("filter.allSources")}
            count={totalSkills}
            active={activeSource === "all"}
            onClick={() => onSourceChange("all")}
          />
          {sources.length === 0 ? (
            <p className="filter-note">{t("filter.noSources")}</p>
          ) : (
            sources.map((source) => {
              const text = source.labelKey ? t(source.labelKey) : source.label;
              return (
                <FilterRow
                  key={source.value}
                  label={text}
                  count={source.count}
                  active={activeSource === source.value}
                  onClick={() => onSourceChange(source.value)}
                  title={text}
                />
              );
            })
          )}
        </section>
      </div>

      <div className="rail-foot">
        <div className="rail-foot-head">
          <span className="rail-foot-title">{t("filter.envTitle")}</span>
          <div className="flex items-center gap-1">
            <EnvironmentBadge
              report={report}
              isLoading={envLoading}
              isError={envError}
            />
            <Button
              variant="ghost"
              size="icon"
              className="size-6"
              onClick={onRecheck}
              disabled={rechecking}
              aria-label={t("filter.envRecheck")}
              title={t("filter.envRecheck")}
            >
              <RotateCcw
                className={cn("size-4", rechecking && "animate-spin")}
                aria-hidden="true"
              />
            </Button>
          </div>
        </div>
        <EnvironmentMetrics report={report} />
      </div>
    </aside>
  );
}
