import { AlertTriangle, Loader2, RotateCcw } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "./ui/button";
import { asAppError, isLockError } from "../lib/api";
import type { AppError, EnvReport } from "../lib/types";

interface EnvironmentBannerProps {
  report?: EnvReport;
  isLoading: boolean;
  error: unknown;
  rechecking: boolean;
  onRecheck: () => void;
}

function errorText(error: unknown, unknownError: string): string {
  const appError = asAppError(error);
  if (!appError) return unknownError;
  return appError.detail
    ? `${appError.message} · ${appError.detail}`
    : appError.message;
}

function RecheckButton({
  rechecking,
  onRecheck,
}: {
  rechecking: boolean;
  onRecheck: () => void;
}) {
  const { t } = useTranslation("environment");
  return (
    <Button variant="outline" size="sm" onClick={onRecheck} disabled={rechecking}>
      {rechecking ? (
        <Loader2 className="size-4 animate-spin" aria-hidden="true" />
      ) : (
        <RotateCcw className="size-4" aria-hidden="true" />
      )}
      {t("banner.recheck")}
    </Button>
  );
}

export function EnvironmentBanner({
  report,
  isLoading,
  error,
  rechecking,
  onRecheck,
}: EnvironmentBannerProps) {
  const { t } = useTranslation("environment");
  if (isLoading && !report && !error) {
    return (
      <div
        role="status"
        className="flex items-center gap-2 border-b border-border bg-background px-6 py-2 text-[13px] text-muted-foreground"
      >
        <Loader2 className="size-4 animate-spin" aria-hidden="true" />
        {t("banner.checking")}
      </div>
    );
  }

  if (error) {
    return (
      <div
        role="alert"
        className="border-b border-destructive/25 bg-destructive-soft px-6 py-3"
      >
        <div className="flex items-start gap-3">
          <AlertTriangle
            className="mt-0.5 size-4 shrink-0 text-destructive"
            aria-hidden="true"
          />
          <div className="min-w-0 flex-1">
            <p className="text-[13px] font-medium text-destructive">
              {t("banner.checkFailed")}
            </p>
            <p className="mt-0.5 break-words text-[13px] text-destructive/90">
              {errorText(error, t("banner.unknownError"))}
            </p>
            <p className="mt-1 text-[13px] text-destructive/80">
              {t("banner.readOnlyNote")}
            </p>
          </div>
          <RecheckButton rechecking={rechecking} onRecheck={onRecheck} />
        </div>
      </div>
    );
  }

  const issues: AppError[] = report?.issues ?? [];
  if (issues.length === 0) return null;

  const onlyLockIssues = issues.every((issue) => isLockError(issue));
  return (
    <div
      role="alert"
      className="border-b border-destructive/25 bg-destructive-soft px-6 py-3"
    >
      <div className="flex items-start gap-3">
        <AlertTriangle
          className="mt-0.5 size-4 shrink-0 text-destructive"
          aria-hidden="true"
        />
        <div className="min-w-0 flex-1">
          <p className="text-[13px] font-medium text-destructive">
            {onlyLockIssues ? t("banner.lockDisabled") : t("banner.envDisabled")}
          </p>
          <ul className="mt-1 space-y-1">
            {issues.map((issue, index) => (
              <li
                key={`${issue.code ?? issue.message}-${index}`}
                className="text-[13px] text-destructive/90"
              >
                <span className="font-medium">{issue.message}</span>
                {issue.detail ? (
                  <span className="break-words text-destructive/80">
                    {" "}
                    · {issue.detail}
                  </span>
                ) : null}
                {issue.hint ? (
                  <span className="block text-destructive/80">{issue.hint}</span>
                ) : null}
              </li>
            ))}
          </ul>
        </div>
        <RecheckButton rechecking={rechecking} onRecheck={onRecheck} />
      </div>
    </div>
  );
}
