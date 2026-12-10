import { useTranslation } from "react-i18next";
import { environmentSummary } from "../lib/environment-display";
import type { EnvReport } from "../lib/types";

interface EnvironmentBadgeProps {
  report?: EnvReport;
  isLoading: boolean;
  isError: boolean;
}

export function EnvironmentBadge({
  report,
  isLoading,
  isError,
}: EnvironmentBadgeProps) {
  const { t } = useTranslation("environment");
  if (isLoading) {
    return (
      <span className="env-badge" data-testid="environment-badge">
        <span className="env-dot" data-tone="muted" />
        {t("summary.checking")}
      </span>
    );
  }

  if (isError || !report) {
    return (
      <span className="env-badge" data-testid="environment-badge">
        <span className="env-dot" data-tone="destructive" />
        {t("summary.none")}
      </span>
    );
  }

  const summary = environmentSummary(report, t);
  return (
    <span className="env-badge" data-testid="environment-badge">
      <span className="env-dot" data-tone={summary.tone} />
      {summary.label}
    </span>
  );
}
