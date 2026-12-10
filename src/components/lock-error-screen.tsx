import { AlertTriangle, RefreshCw } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "./ui/button";
import type { AppError } from "../lib/types";

interface LockErrorScreenProps {
  error: AppError;
  onRetry: () => void;
  retrying: boolean;
}

export function LockErrorScreen({
  error,
  onRetry,
  retrying,
}: LockErrorScreenProps) {
  const { t } = useTranslation("app");
  return (
    <section
      role="alert"
      aria-label={t("lockError.aria")}
      className="flex flex-1 items-center justify-center overflow-auto p-8"
    >
      <div className="max-w-xl text-center">
        <AlertTriangle
          className="mx-auto size-6 text-destructive"
          aria-hidden="true"
        />
        <h2 className="mt-3 text-[18px] font-medium text-destructive">
          {t("lockError.title")}
        </h2>
        <p className="mt-2 text-sm text-foreground">{error.message}</p>
        {error.detail ? (
          <p className="mono mt-1 break-words text-muted-foreground">
            {error.code ? `${error.code} · ` : ""}
            {error.detail}
          </p>
        ) : null}
        {error.hint ? (
          <p className="mt-2 text-[13px] text-muted-foreground">
            {error.hint}
          </p>
        ) : null}
        <p className="mx-auto mt-4 max-w-md rounded-md border border-destructive/25 bg-destructive-soft px-3 py-2 text-[13px] leading-relaxed text-destructive">
          {t("lockError.body")}
        </p>
        <div className="mt-4 flex items-center justify-center gap-2">
          <Button variant="outline" size="sm" onClick={onRetry} disabled={retrying}>
            <RefreshCw
              className={retrying ? "size-4 animate-spin" : "size-4"}
              aria-hidden="true"
            />
            {t("lockError.retry")}
          </Button>
        </div>
      </div>
    </section>
  );
}
