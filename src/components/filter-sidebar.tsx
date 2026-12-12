import { X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "./ui/button";
import type { SourceOption } from "../lib/inventory-view";

interface FilterSidebarProps {
  sources: SourceOption[];
  totalSkills: number;
  activeSource: string;
  onSourceChange: (value: string) => void;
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
    </aside>
  );
}
