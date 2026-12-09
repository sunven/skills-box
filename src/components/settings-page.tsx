import { useEffect, useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { formatNumber } from "../i18n/format";
import { ExternalLink, KeyRound, Settings2, Download, Database, ShieldCheck, Languages } from "lucide-react";
import type { AppUpdateModel } from "../hooks/use-app-update";
import { AppDataSettings } from "./app-data-settings";
import { AppUpdateSettings } from "./app-update-settings";
import { SkillAutoUpdateSettings } from "./skill-auto-update-settings";
import {
  asAppError, clearGitHubToken, fallbackError, getGitHubSettings, getLocale,
  openExternalUrl, saveGitHubToken, setLocale, testGitHubAuth,
} from "../lib/api";
import type { AppError, GitHubAuthTestResult, GitHubTokenSource, SupportedLocale } from "../lib/types";
import { formatEpochDateTime } from "../lib/update-view";
import { GLOBAL_SCOPE } from "../lib/types";
import { useInventoryQuery } from "../hooks/use-inventory";
import { ExtraAgentSettings } from "./extra-agent-settings";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import i18n from "../i18n";

export const githubSettingsQueryKey = ["github-settings"] as const;
export const localeQueryKey = ["locale"] as const;
const sourceLabelKeys = {
  settings: "tokenSource.settings",
  environment: "tokenSource.environment",
  anonymous: "tokenSource.anonymous",
} as const satisfies Record<GitHubTokenSource, string>;

export type SettingsSection = "github" | "agents" | "updates" | "auto-update" | "data" | "language";
export function SettingsPage({ onAgentsChanged, appUpdate, initialSection = "github" }: {
  onAgentsChanged: () => void; appUpdate: AppUpdateModel; initialSection?: SettingsSection;
}) {
  const { t } = useTranslation("settings");
  const [activeSection, setActiveSection] = useState<SettingsSection>(initialSection);
  useEffect(() => setActiveSection(initialSection), [initialSection]);
  const panelRef = useRef<HTMLDivElement>(null);
  const queryClient = useQueryClient();
  const settings = useQuery({ queryKey: githubSettingsQueryKey, queryFn: getGitHubSettings });
  const locale = useQuery({ queryKey: localeQueryKey, queryFn: getLocale });
  const changeLocale = useMutation({
    mutationFn: async (preference: SupportedLocale | null) => {
      const state = await setLocale(preference);
      // Copy the backend already produced keeps its language; only later copy
      // and the renderer follow the new one.
      await i18n.changeLanguage(state.locale);
      document.documentElement.lang = state.locale;
      return state;
    },
    onSuccess: (state) => queryClient.setQueryData(localeQueryKey, state),
  });
  const inventory = useInventoryQuery(GLOBAL_SCOPE, activeSection === "agents");
  // Keep drafts outside React Query: mutation variables would retain a token.
  const [token, setToken] = useState("");
  const [pending, setPending] = useState<"save" | "clear" | "test" | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [test, setTest] = useState<GitHubAuthTestResult | null>(null);
  const generation = useRef(0);
  useEffect(() => () => { generation.current += 1; }, []);

  async function runOperation<T>(
    pendingAction: "save" | "clear" | "test",
    action: () => Promise<T>,
    onFreshResult: (result: T) => void,
    failureMessage: string,
  ) {
    const run = ++generation.current;
    setPending(pendingAction);
    setError(null);
    setNotice(null);
    setTest(null);
    try {
      const result = await action();
      if (generation.current === run) onFreshResult(result);
    } catch (failure) {
      if (generation.current === run) setError(asAppError(failure) ?? fallbackError(failureMessage));
    } finally {
      if (generation.current === run) setPending(null);
    }
  }

  async function changeToken(action: "save" | "clear") {
    await runOperation(
      action,
      async () => {
        const status = await (action === "save" ? saveGitHubToken(token) : clearGitHubToken());
        queryClient.setQueryData(githubSettingsQueryKey, status);
        return status;
      },
      () => {
        setToken("");
        setNotice(t(action === "save" ? "github.savedNotice" : "github.deletedNotice"));
      },
      t("github.saveFailed"),
    );
  }

  async function testAuth() {
    await runOperation("test", testGitHubAuth, setTest, t("github.testFailed"));
  }

  const readError = settings.isError
    ? asAppError(settings.error) ?? fallbackError(t("github.readFailedDetail"))
    : null;
  const displayedError = error ?? readError;
  const status = settings.data;
  const inventoryError = inventory.isError
    ? asAppError(inventory.error) ?? fallbackError(t("extraAgent.readFailed"))
    : null;

  function handleAgentsChanged() {
    void inventory.refetch();
    onAgentsChanged();
  }

  function selectSection(section: SettingsSection) {
    setActiveSection(section);
    if (panelRef.current) panelRef.current.scrollTop = 0;
  }

  return (
    <main className="settings-page" aria-labelledby="settings-title">
      <nav className="settings-menu" aria-label={t("menuLabel")}>
        <p className="settings-menu-title">{t("title")}</p>
        <button type="button" aria-current={activeSection === "github" ? "page" : undefined}
          aria-controls="github-settings" onClick={() => selectSection("github")}>
          <KeyRound className="size-4" aria-hidden="true" />{t("section.github")}
        </button>
        <button type="button" aria-current={activeSection === "agents" ? "page" : undefined}
          aria-controls="extra-agent-settings" onClick={() => selectSection("agents")}>
          <Settings2 className="size-4" aria-hidden="true" />{t("section.extraAgent")}
        </button>
        <button type="button" aria-current={activeSection === "updates" ? "page" : undefined}
          aria-controls="app-update-settings" onClick={() => selectSection("updates")}>
          <Download className="size-4" aria-hidden="true" />{t("section.appUpdate")}
        </button>
        <button type="button" aria-current={activeSection === "auto-update" ? "page" : undefined}
          aria-controls="skill-auto-update-settings" onClick={() => selectSection("auto-update")}>
          <ShieldCheck className="size-4" aria-hidden="true" />{t("section.skillAutoUpdate")}
        </button>
        <button type="button" aria-current={activeSection === "data" ? "page" : undefined}
          aria-controls="app-data-settings" onClick={() => selectSection("data")}>
          <Database className="size-4" aria-hidden="true" />{t("section.appData")}
        </button>
        <button type="button" aria-current={activeSection === "language" ? "page" : undefined}
          aria-controls="language-settings" onClick={() => selectSection("language")}>
          <Languages className="size-4" aria-hidden="true" />{t("language.label")}
        </button>
      </nav>
      <div ref={panelRef} className="settings-panel">
        <div className="settings-content">
          <h1 id="settings-title">{t("title")}</h1>
          <section id="app-update-settings" className="settings-card" aria-labelledby="app-update-title" hidden={activeSection !== "updates"}>
            <h2 id="app-update-title">{t("section.appUpdate")}</h2>
            <AppUpdateSettings update={appUpdate} />
          </section>
          <fieldset className="contents" disabled={appUpdate.critical}>
          <section id="app-data-settings" className="settings-card" aria-labelledby="app-data-title" hidden={activeSection !== "data"}>
            <AppDataSettings active={activeSection === "data"} critical={appUpdate.critical} />
          </section>
          <section id="skill-auto-update-settings" className="settings-card" aria-labelledby="skill-auto-update-settings-title" hidden={activeSection !== "auto-update"}>
            <div className="flex items-center gap-2">
              <ShieldCheck className="size-4 text-muted-foreground" aria-hidden="true" />
              <h2 id="skill-auto-update-settings-title">{t("section.skillAutoUpdate")}</h2>
            </div>
            <SkillAutoUpdateSettings />
          </section>
          <section id="github-settings" className="settings-card" aria-labelledby="github-settings-title" hidden={activeSection !== "github"}>
            <div className="flex items-center gap-2">
              <KeyRound className="size-4 text-muted-foreground" aria-hidden="true" />
              <h2 id="github-settings-title">{t("section.github")}</h2>
            </div>
            <p className="text-muted-foreground">{t("github.description")}</p>
            <div className="settings-source" role="status">
              {settings.isPending ? t("github.reading") : status ? t("github.currentSource", { source: t(sourceLabelKeys[status.effectiveSource]) }) : t("github.readFailed")}
              {status?.hasEnvironmentToken ? <p className="mt-1 text-muted-foreground">{t("github.envDetected")}</p> : null}
            </div>
            <form onSubmit={(event) => { event.preventDefault(); if (!pending && token.trim()) void changeToken("save"); }}>
              <label htmlFor="github-token" className="mb-2 block font-medium">{t("github.tokenLabel")}</label>
              <Input id="github-token" type="password" autoComplete="off" spellCheck={false}
                value={token} disabled={pending !== null}
                placeholder={t(status?.hasSavedToken ? "github.placeholderSaved" : "github.placeholderNew")}
                onChange={(event) => { setToken(event.target.value); setNotice(null); }}
                aria-describedby="github-token-help" />
              <p id="github-token-help" className="mt-2 text-[12px] text-muted-foreground">{t("github.tokenHelp")}</p>
              <div className="mt-4 flex flex-wrap gap-2">
                <Button type="submit" disabled={!token.trim() || pending !== null} aria-busy={pending === "save"}>{pending === "save" ? t("github.saving") : t("github.save")}</Button>
                <Button type="button" variant="outline" disabled={pending !== null || (!status?.hasSavedToken && !settings.isError)}
                  aria-busy={pending === "clear"} onClick={() => void changeToken("clear")}>{t("github.deleteSaved")}</Button>
                <Button type="button" variant="ghost" onClick={() => {
                  void openExternalUrl("https://github.com/settings/personal-access-tokens/new").catch((failure) => {
                    setError(asAppError(failure) ?? fallbackError(t("github.openTokenPageFailed")));
                  });
                }}>{t("github.createToken")} <ExternalLink aria-hidden="true" /></Button>
              </div>
            </form>
            <div className="settings-test">
              <Button variant="outline" disabled={pending !== null || !status || settings.isError}
                aria-busy={pending === "test"} onClick={() => void testAuth()}>{pending === "test" ? t("github.testing") : t("github.testCurrent")}</Button>
              <p className="mt-2 text-[12px] text-muted-foreground">{t("github.testHelp")}</p>
              {test ? <div className="notice mt-3" role="status" data-tone="positive">
                <p>{t(test.source === "anonymous" ? "github.anonymousSuccess" : "github.authSuccess")} · {t(sourceLabelKeys[test.source])}</p>
                <p className="num">{t("github.remainingQuota", { remaining: formatNumber(test.remaining), limit: formatNumber(test.limit) })}</p>
                <p>{t("github.quotaResetAt", { time: formatEpochDateTime(test.resetAtEpochMs) })}</p>
              </div> : null}
            </div>
            {notice ? <p className="notice" role="status">{notice}</p> : null}
            {displayedError ? <div className="notice" data-tone="negative" role="alert">
              <p>{displayedError.message}</p>
              {displayedError.hint ? <p className="mt-1">{displayedError.hint}</p> : null}
            </div> : null}
            <p className="text-[12px] text-muted-foreground">{t("github.envNote")}</p>
          </section>
          <section id="extra-agent-settings" className="settings-card" aria-labelledby="extra-agent-settings-title" hidden={activeSection !== "agents"}>
            <div className="flex items-center gap-2">
              <Settings2 className="size-4 text-muted-foreground" aria-hidden="true" />
              <h2 id="extra-agent-settings-title">{t("section.extraAgent")}</h2>
            </div>
            <p className="text-muted-foreground">{t("extraAgent.description")}</p>
            {inventoryError ? <div className="notice" data-tone="negative" role="alert">
              <p>{inventoryError.message}</p>
              {inventoryError.hint ? <p className="mt-1">{inventoryError.hint}</p> : null}
              <Button className="mt-3" variant="outline" disabled={inventory.isFetching}
                onClick={() => void inventory.refetch()}>{t("extraAgent.reread")}</Button>
            </div> : inventory.data ? <ExtraAgentSettings
              agents={inventory.data.agents}
              skills={inventory.data.skills}
              warnings={inventory.data.warnings}
              onChanged={handleAgentsChanged}
            /> : <p className="text-muted-foreground" role="status">{t("extraAgent.reading")}</p>}
          </section>
          </fieldset>
          <section id="language-settings" className="settings-card" aria-labelledby="language-settings-title" hidden={activeSection !== "language"}>
            <div className="flex items-center gap-2">
              <Languages className="size-4 text-muted-foreground" aria-hidden="true" />
              <h2 id="language-settings-title">{t("language.label")}</h2>
            </div>
            <select
              id="language-select"
              className="settings-select"
              aria-labelledby="language-settings-title"
              value={locale.data?.preference ?? "system"}
              disabled={locale.isPending || changeLocale.isPending}
              onChange={(event) => {
                const value = event.target.value;
                changeLocale.mutate(value === "system" ? null : (value as SupportedLocale));
              }}
            >
              <option value="system">{t("language.followSystem")}</option>
              <option value="zh-CN">{t("language.zhCn")}</option>
              <option value="en">{t("language.en")}</option>
            </select>
            {changeLocale.isError ? <p className="notice" data-tone="negative" role="alert">
              {asAppError(changeLocale.error)?.message ?? t("language.saveFailed")}
            </p> : null}
          </section>
        </div>
      </div>
    </main>
  );
}
