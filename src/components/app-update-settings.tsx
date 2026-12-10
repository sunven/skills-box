import ReactMarkdown from "react-markdown";
import { useTranslation } from "react-i18next";
import { Download, RefreshCw } from "lucide-react";
import type { AppUpdateModel } from "../hooks/use-app-update";
import { APP_RELEASE_URL } from "../lib/app-update";
import type { AppUpdatePhase } from "../lib/app-update";
import { openExternalUrl } from "../lib/api";
import { Button } from "./ui/button";
import type { LeafKeys } from "../i18n/catalog";
import type { settings } from "../i18n/locales/zh-CN/settings";

type AppUpdateLeafKey = Extract<LeafKeys<typeof settings>, `appUpdate.${string}`>;

const PHASE_KEYS = {
  idle: "appUpdate.phaseIdle",
  checking: "appUpdate.phaseChecking",
  current: "appUpdate.phaseCurrent",
  available: "appUpdate.phaseAvailable",
  downloading: "appUpdate.phaseDownloading",
  verifying: "appUpdate.phaseVerifying",
  ready: "appUpdate.phaseReady",
  installing: "appUpdate.phaseInstalling",
  installed: "appUpdate.phaseInstalled",
  restarting: "appUpdate.phaseRestarting",
  error: "appUpdate.phaseError",
} as const satisfies Record<AppUpdatePhase, AppUpdateLeafKey>;

export function AppUpdateSettings({ update }: { update: AppUpdateModel }) {
  const { t } = useTranslation("settings");
  const state = update.state;
  const phase = state?.phase ?? "idle";
  const enabled = state?.enabled ?? false;
  const total = state?.totalBytes;
  const percent = total && total > 0 ? Math.min(100, Math.round((state!.downloadedBytes / total) * 100)) : null;
  const progress = phase === "downloading" || phase === "verifying";
  const buttonLabel = phase === "ready"
    ? t("appUpdate.installRestart")
    : phase === "installed"
      ? t("appUpdate.restart")
      : phase === "error"
        ? t("appUpdate.retryUpdate")
        : t("appUpdate.updateTo", {
            version: state?.candidate?.version ?? t("appUpdate.versionFallback"),
          });
  return (
    <div className="app-update-settings">
      <p className="text-muted-foreground">
        {t("appUpdate.currentLabel")}
        <span className="num">{state?.currentVersion ?? t("appUpdate.versionReading")}</span>
      </p>
      <p role="status">
        {!enabled && state ? t("appUpdate.devNote") : t(PHASE_KEYS[phase])}
      </p>
      <p className="text-[12px] text-muted-foreground">{t("appUpdate.autoNote")}</p>
      <div className="mt-4 flex flex-wrap gap-2">
        <Button variant="outline" disabled={!update.canCheck}
          onClick={update.check} aria-busy={phase === "checking"}>
          <RefreshCw aria-hidden="true" />
          {t("appUpdate.checkButton")}
        </Button>
        {state?.candidate ? <Button disabled={update.busy} onClick={update.update}>
          <Download aria-hidden="true" />{buttonLabel}
        </Button> : null}
        <Button variant="ghost" onClick={() => void openExternalUrl(APP_RELEASE_URL)}>
          {t("appUpdate.releasesButton")}
        </Button>
      </div>
      {progress ? <div className="mt-4" role="status">
        <p>
          {phase === "verifying"
            ? t("appUpdate.verifyNote")
            : percent === null
              ? t("appUpdate.downloadedKb", {
                  num: Math.round((state?.downloadedBytes ?? 0) / 1024),
                })
              : t("appUpdate.downloadedPercent", { percent })}
        </p>
        <progress className="app-update-progress" aria-label={t("appUpdate.progressAria")} max={100} value={phase === "verifying" ? 100 : percent ?? undefined} />
      </div> : null}
      {update.critical ? (
        <p className="notice mt-4" role="status">{t("appUpdate.criticalNote")}</p>
      ) : null}
      {update.error ? <div className="notice mt-4" data-tone="negative" role="alert">
        <div>
          <p>{update.error.message}</p>{update.error.hint ? <p className="mt-1">{update.error.hint}</p> : null}
        </div>
      </div> : null}
      {state?.candidate ? <div className="app-update-notes mt-6">
        <h3 className="font-medium">
          {t("appUpdate.versionHeading", { version: state.candidate.version })}
        </h3>
        {state.candidate.notes ? <ReactMarkdown skipHtml components={{
          a: ({ href, children }) => <a href={href} onClick={(event) => {
            event.preventDefault();
            if (href?.startsWith("https://")) void openExternalUrl(href);
          }}>{children}</a>,
          img: () => null,
        }}>{state.candidate.notes}</ReactMarkdown> : (
          <p className="mt-2 text-muted-foreground">{t("appUpdate.noNotes")}</p>
        )}
      </div> : null}
    </div>
  );
}

export function AppUpdateReminder({ update, onView }: { update: AppUpdateModel; onView: () => void }) {
  const { t } = useTranslation("settings");
  if (!update.showReminder) return null;
  return (
    <aside className="app-update-reminder" aria-label={t("appUpdate.reminderAria")} role="status">
      <p className="font-medium">
        {t("appUpdate.reminderTitle", { version: update.state?.candidate?.version ?? "" })}
      </p>
      <div className="mt-3 flex gap-2">
        <Button size="sm" onClick={onView}>{t("appUpdate.reminderView")}</Button>
        <Button size="sm" variant="ghost" aria-label={t("appUpdate.reminderCloseAria")} onClick={update.dismiss}>
          {t("appUpdate.reminderDismiss")}
        </Button>
      </div>
    </aside>
  );
}
