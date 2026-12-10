import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { formatNumber } from "../i18n/format";
import type { LeafKeys } from "../i18n/catalog";
import type { marketplace } from "../i18n/locales/zh-CN/marketplace";
import { useQuery } from "@tanstack/react-query";
import { Search } from "lucide-react";
import { TitlebarBack } from "./app-titlebar";
import { asAppError, listSkillsSh } from "../lib/api";
import { useMarketplaceSession } from "../hooks/use-marketplace-session";
import { skillsShInstallation, skillsShKey, skillsShViews, type MarketplaceInstallSeed, type SkillsShListing, type SkillsShSkill, type SkillsShView } from "../lib/skills-sh";
import type { InventorySnapshot } from "../lib/types";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { MarketplaceContentBrowser } from "./marketplace-content-browser";
import { OfficialLink } from "./official-link";

type MetricKey = Extract<LeafKeys<typeof marketplace>, `metric.${string}`>;

interface Props {
  active: boolean;
  scopeLabel: string;
  snapshot?: InventorySnapshot;
  disabled: boolean;
  gitEnabled: boolean;
  onRecheck: () => void;
  onInstall: (seed: MarketplaceInstallSeed) => void;
  onView: (name: string) => void;
  sourceSwitch?: ReactNode;
}
interface SearchState { keyword: string; view: SkillsShView; page: number }
const initialSearch: SearchState = { keyword: "", view: "all-time", page: 0 };

export function SkillsShPage(props: Props) {
  const { t } = useTranslation("marketplace");
  const [session, setSession] = useMarketplaceSession("skills-sh", { input: "", search: initialSearch, scroll: 0 });
  const { input, search } = session;
  const [selected, setSelected] = useState<{ skill: SkillsShSkill; metricKey: MetricKey } | null>(null);
  const listRef = useRef<HTMLElement>(null);
  const opener = useRef<HTMLButtonElement | null>(null);
  const previous = useRef<{ search: SearchState; listing: SkillsShListing } | null>(null);
  const catalog = useQuery({
    queryKey: ["marketplace", "skills-sh", "list", search.keyword, search.view, search.page],
    queryFn: () => listSkillsSh(search.keyword, search.view, search.page),
    enabled: props.active, retry: false, staleTime: 60_000,
  });
  useEffect(() => { if (catalog.data) previous.current = { search, listing: catalog.data }; }, [catalog.data, search]);
  useLayoutEffect(() => {
    if (props.active && !selected && listRef.current) {
      listRef.current.scrollTop = session.scroll;
    }
  }, [props.active, selected]);
  useLayoutEffect(() => {
    if (!selected) opener.current?.focus({ preventScroll: true });
  }, [selected]);
  const fallback = catalog.isError && !catalog.data ? previous.current : null;
  const listing = catalog.data ?? fallback?.listing;
  const shownSearch = fallback?.search ?? search;
  const shownView = skillsShViews.find((view) => view.value === shownSearch.view)!;
  const metricKey: MetricKey = shownSearch.keyword ? "metric.allTime" : shownView.metricKey;
  const metric = t(metricKey);
  function changeSearch(next: SearchState) {
    if (listRef.current) listRef.current.scrollTop = 0;
    setSession((value) => ({ ...value, search: next, scroll: 0 }));
  }
  function openDetail(skill: SkillsShSkill, button: HTMLButtonElement) {
    const scroll = listRef.current?.scrollTop ?? 0;
    setSession((value) => ({ ...value, scroll }));
    opener.current = button;
    setSelected({ skill, metricKey });
  }
  return <>
    <main ref={listRef} hidden={selected !== null} className="discovery-page" aria-labelledby="skills-sh-title"
      onScroll={(event) => { const scroll = event.currentTarget.scrollTop; setSession((value) => ({ ...value, scroll })); }}>
      <div className="discovery-content">
        <div className="discovery-heading">
          <div><h1 id="skills-sh-title">{t("title")}</h1><p className="text-muted-foreground">{t("shPage.subtitle")}</p></div>
          {props.sourceSwitch}
        </div>
        <div className="marketplace-toolbar">
          <div className="marketplace-sort" role="group" aria-label={t("shPage.boardAria")}>
            {skillsShViews.map((view) => <Button key={view.value} variant="ghost"
              aria-pressed={!search.keyword && search.view === view.value}
              onClick={() => {
                setSession((value) => ({ ...value, input: "" }));
                changeSearch({ keyword: "", view: view.value, page: 0 });
              }}>
              {t(view.labelKey)}
            </Button>)}
          </div>
        </div>
        <form className="discovery-controls" onSubmit={(event) => {
          event.preventDefault();
          if (!input.trim() || Array.from(input.trim()).length >= 2) changeSearch({ ...search, keyword: input.trim(), page: 0 });
        }}>
          <label className="discovery-search"><Search className="size-4" aria-hidden="true" />
            <Input aria-label={t("shPage.searchAria")} placeholder={t("shPage.searchPlaceholder")} value={input} maxLength={400}
              onChange={(event) => { const input = event.target.value; setSession((value) => ({ ...value, input })); }} />
          </label>
          <Button type="submit" variant="outline" title={t("shPage.searchTitle")} disabled={Boolean(input.trim()) && Array.from(input.trim()).length < 2}>{t("shPage.search")}</Button>
          <Button type="button" variant="ghost" disabled={catalog.isFetching} onClick={() => void catalog.refetch()}>{t("shPage.refresh")}</Button>
        </form>
        {catalog.isError ? <div className="notice" role="alert">
          <p>{t("shPage.requestFailed")}{listing ? t("shPage.retained", {
            label: shownSearch.keyword
              ? t("summary.search", { keyword: shownSearch.keyword })
              : t(shownView.labelKey),
            page: shownSearch.page + 1,
          }) : t("shPage.retainedNone")}</p>
          <p>{asAppError(catalog.error)?.detail}</p>
          <Button variant="outline" size="sm" onClick={() => void catalog.refetch()}>{t("shPage.retry")}</Button>
          <OfficialLink url="https://www.skills.sh/" />
        </div> : null}
        {catalog.isFetching ? <p role="status">{t("shPage.loading")}</p> : null}
        {listing ? <>
          <p className="text-xs text-muted-foreground">{shownSearch.keyword
            ? t("summary.boardSearch", { keyword: shownSearch.keyword, num: listing.skills.length })
            : t("summary.board", {
                view: t(shownView.labelKey),
                total: formatNumber(listing.total),
                page: listing.page + 1,
              })}{t("summary.metricSuffix", { metric })}</p>
          {shownSearch.keyword && listing.skills.length >= 200 ? <p role="status">{t("shPage.searchLimit")}</p> : null}
          <div className="marketplace-grid">
            {listing.skills.map((skill) => {
              const { installed } = skillsShInstallation(skill, props.snapshot);
              return <article key={skillsShKey(skill.coordinate)} className="marketplace-card">
                <button className="marketplace-card-title" onClick={(event) => openDetail(skill, event.currentTarget)}>{skill.name}</button>
                <p className="font-mono text-xs text-muted-foreground break-all">{skillsShKey(skill.coordinate)}</p>
                <p className="text-xs text-muted-foreground">{metric} {skill.installs == null ? "—" : formatNumber(skill.installs)}</p>
                {!skill.gitSource ? <p className="text-xs text-muted-foreground">{t("shPage.noInstall")}</p> : null}
                <div className="flex justify-end mt-auto">
                  {installed ? <Button variant="outline" size="sm" onClick={() => props.onView(installed.name)}>{t("shPage.installedView")}</Button>
                    : <Button variant="ghost" size="sm" onClick={(event) => openDetail(skill, event.currentTarget)}>{t("shPage.viewDetail")}</Button>}
                </div>
              </article>;
            })}
          </div>
          {!listing.skills.length ? <p className="discovery-empty">{t("shPage.noMatch")}</p> : null}
          {!shownSearch.keyword ? <div className="flex justify-between items-center mt-4">
            <Button variant="outline" disabled={catalog.isFetching || listing.page <= 0}
              onClick={() => changeSearch({ ...shownSearch, page: listing.page - 1 })}>{t("shPage.prevPage")}</Button>
            <Button variant="outline" disabled={catalog.isFetching || !listing.hasMore}
              onClick={() => changeSearch({ ...shownSearch, page: listing.page + 1 })}>{t("shPage.nextPage")}</Button>
          </div> : null}
        </> : null}
      </div>
    </main>
    {selected ? <SkillsShDetail {...props} key={skillsShKey(selected.skill.coordinate)} skill={selected.skill}
      metricKey={selected.metricKey} onBack={() => setSelected(null)} /> : null}
  </>;
}

function SkillsShDetail({ skill, metricKey, onBack, ...props }: Props & { skill: SkillsShSkill; metricKey: MetricKey; onBack: () => void }) {
  const { t } = useTranslation("marketplace");
  const heading = useRef<HTMLHeadingElement>(null);
  const { installed, collision } = skillsShInstallation(skill, props.snapshot);
  useEffect(() => { heading.current?.focus({ preventScroll: true }); }, []);
  return <main className="marketplace-detail-page" aria-labelledby="skills-sh-detail-title">
    <TitlebarBack active={props.active} label={t("shPage.backToList")} onBack={onBack} />
    <div className="marketplace-detail-bar"><div className="marketplace-detail-bar-inner">
      <span className="marketplace-detail-bar-name">{skill.name}</span>
      <div className="marketplace-detail-action">
        <span className="marketplace-detail-target">{t("shPage.installTo", { scope: props.scopeLabel })}</span>
        <Button size="sm" disabled={!installed && (props.disabled || !props.gitEnabled || !skill.gitSource || !!collision)}
          onClick={() => installed ? props.onView(installed.name) : skill.gitSource && props.onInstall({
            source: skill.gitSource, name: skill.name, origin: "skills-sh", officialUrl: skill.officialUrl,
          })}>{installed ? t("shPage.viewInstalled") : t("shPage.install")}</Button>
      </div>
    </div></div>
    <div className="marketplace-detail-content">
      <header className="marketplace-detail-header">
        <h1 id="skills-sh-detail-title" ref={heading} tabIndex={-1}>{skill.name}</h1>
        <p className="marketplace-detail-coordinate">{skillsShKey(skill.coordinate)}</p>
        <p className="marketplace-detail-metadata">{t("shPage.collectedIn")}{skill.gitSource ? t("shPage.gitRepoSuffix", { repo: skill.gitSource }) : t("shPage.sourceSuffix", { source: skill.coordinate.source })}</p>
        <div className="marketplace-detail-links">
          <span>{t(metricKey)} {skill.installs == null ? "—" : formatNumber(skill.installs)}</span><OfficialLink url={skill.officialUrl} />
          {skill.gitSource ? <OfficialLink url={`https://github.com/${skill.gitSource}`} label={t("shPage.githubRepo")} /> : null}
        </div>
        {!skill.gitSource ? <p className="notice">{t("shPage.noInstallNotice")}</p> : null}
        {collision ? <p className="notice" role="alert">{t("shPage.collision", { name: collision.name, source: collision.source ?? t("detailPage.localSkill") })}</p> : null}
        {!props.gitEnabled && skill.gitSource && !installed ? <div className="notice" role="status">
          <p>{t("shPage.gitUnavailable")}</p>
          <Button variant="outline" size="sm" onClick={props.onRecheck}>{t("shPage.recheck")}</Button>
        </div> : null}
      </header>
      <MarketplaceContentBrowser source={{ kind: "skills-sh", skill }} active={props.active} />
    </div>
  </main>;
}
