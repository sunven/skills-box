import { useDeferredValue, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Download, RefreshCw, Search, X } from "lucide-react";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { asAppError, fallbackError } from "../lib/api";
import { discoveryKey, filterDiscoveries, installationFor, installationKeys, isDiscoveryInstallable,
  type DiscoveredSkill, type DiscoveryFilter, type DiscoveryInstallSeed } from "../lib/discovery";
import type { ProjectEntry, ScopeId } from "../lib/types";
import type { useDiscovery } from "../hooks/use-discovery";
import { GLOBAL_SCOPE } from "../lib/types";
import { projectScope } from "../lib/scope";
import { ActualCliCommands } from "./cli-command-display";
import { formatEpochDateTime } from "../i18n/format";

const FILTER_KEYS = {
  uninstalled: "page.filterUninstalled",
  available: "page.filterAvailable",
  all: "page.filterAll",
  new: "page.filterNew",
  ignored: "page.filterIgnored",
} as const;

const FILTERS = ["uninstalled", "available", "all", "new", "ignored"] as const;

interface Props {
  discovery: ReturnType<typeof useDiscovery>;
  scope: ScopeId; projects: ProjectEntry[]; mutationsEnabled: boolean;
  writesDisabled?: boolean;
  onSelectScope: (scope: ScopeId) => void;
  onInstall: (seed: DiscoveryInstallSeed) => void;
  initialFilter: DiscoveryFilter;
  initialSource: string;
}
function SourceAddress({ source }: { source: string }) {
  return <span className="mono discovery-source-address" title={source.startsWith("https://") ? source : `https://github.com/${source}`}>{source}</span>;
}
export function DiscoveryPage({ discovery, scope, projects, mutationsEnabled, writesDisabled = false, onSelectScope, onInstall, initialFilter, initialSource }: Props) {
  const { t } = useTranslation("discovery");
  const { query, pending, error } = discovery;
  const data = query.data;
  const [filter, setFilter] = useState<DiscoveryFilter>(initialFilter);
  const [search, setSearch] = useState("");
  const [source, setSource] = useState(initialSource);
  const [selected, setSelected] = useState<string | null>(null);
  const deferredSearch = useDeferredValue(search);
  const visible = useMemo(() => filterDiscoveries(data?.skills ?? [], scope, filter, deferredSearch, source),
    [data?.skills, scope, filter, deferredSearch, source]);
  const detail = data?.skills.find((s) => discoveryKey(s.id) === selected);
  const displayedError = error ?? data?.error ?? (query.isError ? asAppError(query.error) ?? fallbackError(t("page.readError")) : null);
  function install(skill: DiscoveredSkill) { onInstall({ source: skill.id.source, name: skill.name }); }
  function canInstall(skill: DiscoveredSkill) {
    return mutationsEnabled && !pending && isDiscoveryInstallable(skill, scope);
  }
  function showAllNew() { setFilter("new"); setSearch(""); setSource("all"); }
  return <main className="discovery-page" aria-labelledby="discovery-title">
    <div className="discovery-content">
      <div className="discovery-heading">
        <div><h1 id="discovery-title">{t("page.title")}</h1><p className="text-muted-foreground">{t("page.subtitle")}</p></div>
        <div className="flex flex-wrap gap-2">
          <Button variant="outline" size="sm" disabled={writesDisabled || pending || data?.progress.running} onClick={() => void discovery.scan()}>
            <RefreshCw className={data?.progress.running ? "animate-spin" : ""} aria-hidden="true" />{t("page.scanNow")}
          </Button>
          <Button variant="ghost" size="sm" disabled={writesDisabled || pending || !data?.unreadCount} onClick={() => void discovery.acknowledge()}>{t("page.markAllRead")}</Button>
        </div>
      </div>
      <div className="discovery-summary" role="status">
        <span>{t("page.summary", { sources: data?.sources.length ?? 0, unread: data?.unreadCount ?? 0 })}</span>
        <Button variant="ghost" size="sm" onClick={showAllNew}>{t("page.viewAllNew")}</Button>
        {data?.progress.running ? <span>{t("page.scanning", { completed: data.progress.completed, total: data.progress.total })}</span> : null}
      </div>
      {displayedError ? <div role="alert" className="notice" data-tone="error"><p>{displayedError.message}</p>{displayedError.hint ? <p>{displayedError.hint}</p> : null}</div> : null}
      {data?.warnings.map((warning) => <p key={warning} role="status" className="notice" data-tone="warning">{warning}</p>)}
      <div className="discovery-controls">
        <label className="discovery-scope">{t("page.installTo")}
          <select aria-label={t("page.scopeSelectAria")} disabled={writesDisabled} value={scope} onChange={(e) => onSelectScope(e.target.value as ScopeId)}>
            <option value={GLOBAL_SCOPE}>{t("page.global")}</option>
            {projects.map((p) => <option key={p.id} value={projectScope(p.id)}>{p.displayName}{p.available ? "" : t("page.projectUnavailable")}</option>)}
          </select>
        </label>
        <div className="discovery-tabs" role="group" aria-label={t("page.tabsAria")}>
          {FILTERS.map((value) =>
            <Button key={value} variant={filter === value ? "outline" : "ghost"} size="sm" aria-pressed={filter === value} onClick={() => setFilter(value)}>{t(FILTER_KEYS[value])}</Button>)}
        </div>
        <label className="discovery-search"><Search className="size-4" aria-hidden="true" /><Input aria-label={t("page.searchAria")} placeholder={t("page.searchPlaceholder")} value={search} onChange={(e) => setSearch(e.target.value)} /></label>
        <select aria-label={t("page.sourceSelectAria")} value={source} onChange={(e) => setSource(e.target.value)}><option value="all">{t("page.allSources")}</option>{data?.sources.map((s) => <option key={s.source} value={s.source}>{s.source}</option>)}</select>
      </div>
      {data?.sources.length ? <details className="discovery-sources">
        <summary>{t("page.sourcesHeading")}{data.sources.some((s) => s.error || s.pausedUntil) ? t("page.sourcesRetry") : ""}</summary>
        {data.sources.map((s) => <div key={s.source} className="discovery-source-record">
          <SourceAddress source={s.source} />
          <span>{s.scanning ? t("page.scanningState") : s.pausedUntil ? t("page.rateLimited", { time: formatEpochDateTime(s.pausedUntil) }) : s.error ? t("page.scanFailed") : s.lastSuccessAt ? t("page.checked") : t("page.awaitingFirst")}{s.needsRevalidation && s.lastSuccessAt ? t("page.needsRevalidation") : ""}</span>
          <span className="text-muted-foreground">{t("page.attemptLine", { attempt: s.lastAttemptAt ? formatEpochDateTime(s.lastAttemptAt) : t("page.neverAttempted"), success: s.lastSuccessAt ? formatEpochDateTime(s.lastSuccessAt) : t("page.neverSucceeded") })}</span>
          {s.error ? <p className="text-destructive">{s.error}</p> : null}
          <ActualCliCommands origin="discovery" source={s.source} />
        </div>)}
      </details> : null}
      <div className="discovery-body">
        <section className="discovery-list" aria-label={t("page.listAria")}>
          <p className="text-muted-foreground text-xs">{t("page.showingCount", { num: visible.length })}</p>
          {query.isPending ? <p role="status">{t("page.loading")}</p> : !data?.sources.length ? <div className="discovery-empty"><p>{t("page.emptySources")}</p><p className="text-muted-foreground">{t("page.emptySourcesDesc")}</p></div> : visible.length === 0 ? <p className="discovery-empty">{t("page.noMatch")}</p> : null}
          {visible.map((skill) => <article key={discoveryKey(skill.id)} className="discovery-row" data-selected={selected === discoveryKey(skill.id) ? "true" : undefined}>
            <div className="min-w-0"><button className="discovery-name" onClick={() => { setSelected(discoveryKey(skill.id)); if (!writesDisabled) void discovery.acknowledge([skill.id]); }}>{skill.name}</button>{skill.unread ? <span className="discovery-new">{t("page.newBadge")}</span> : null}
              <p className="discovery-description">{skill.description || t("page.noDescription")}</p>
              <div className="discovery-meta"><SourceAddress source={skill.id.source} />{skill.group ? <span>{skill.group}</span> : null}<span>{t(installationKeys[installationFor(skill, scope)])}</span>
                {skill.installations.filter((s) => s.scope !== scope && s.status === "installed").map((s) => <span key={s.scope}>{t("page.installedElsewhere", { label: s.label })}</span>)}
              </div>{skill.installIssue ? <p className="text-xs text-destructive">{skill.installIssue}</p> : null}
            </div>
            <div className="discovery-row-actions"><Button size="sm" variant="outline" disabled={!canInstall(skill)} onClick={() => install(skill)} aria-label={t("page.installAria", { name: skill.name })}><Download aria-hidden="true" />{t("page.install")}</Button>
              <Button size="sm" variant="ghost" disabled={writesDisabled || pending} onClick={() => void discovery.ignore(skill.id, !skill.ignored)} aria-label={skill.ignored ? t("page.restoreAria", { name: skill.name }) : t("page.ignoreAria", { name: skill.name })}>{skill.ignored ? t("page.restore") : t("page.ignore")}</Button></div>
          </article>)}
        </section>
        {detail ? <aside className="discovery-detail" aria-label={t("page.detailAria")}>
          <div className="flex items-center justify-between gap-3"><h2>{detail.name}</h2><Button variant="ghost" size="icon" aria-label={t("page.closeDetailAria")} onClick={() => setSelected(null)}><X aria-hidden="true" /></Button></div>
          <p className="discovery-detail-description">{detail.description || t("page.noDescription")}</p>
          <dl><dt>{t("page.sourceLabel")}</dt><dd><SourceAddress source={detail.id.source} /></dd>{detail.group ? <><dt>{t("page.groupLabel")}</dt><dd>{detail.group}</dd></> : null}<dt>{t("page.firstSeen")}</dt><dd>{formatEpochDateTime(detail.firstSeenAt)}</dd></dl>
          <h3>{t("installationsHeading")}</h3><ul>{detail.installations.map((s) => <li key={s.scope}><span>{s.label}</span><span>{t(installationKeys[s.status])}</span></li>)}</ul>
          {detail.installIssue ? <p className="text-destructive">{detail.installIssue}</p> : null}
          <Button className="mt-4" disabled={!canInstall(detail)} onClick={() => install(detail)}>{t("page.installHere")}</Button>
        </aside> : null}
      </div>
    </div>
  </main>;
}
