import { ExpertPackPage } from "./expert-pack-page";
import { formatNumber } from "../i18n/format";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useQuery } from "@tanstack/react-query";
import { ArrowLeft, ArrowRight, Search } from "lucide-react";
import { asAppError, listMarketplaceCategories, listMarketplaceSkills } from "../lib/api";
import { findInstalledSkill, marketplaceAddress, marketplaceApiKeyOptions, marketplaceKey, marketplaceSortOptions, type MarketplaceSkill, type MarketplaceListing, type MarketplaceSort, type MarketplaceApiKeyFilter } from "../lib/marketplace";
import type { InventorySnapshot, ScopeId } from "../lib/types";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { MarketplaceStats } from "./marketplace-stats";
import { MarketplaceDetailPage } from "./marketplace-detail-page";
import { SkillsShPage } from "./skills-sh-page";
import { ClawHubPage } from "./clawhub-page";
import { readMarketplaceSource, rememberMarketplaceSource, type MarketplaceInstallSeed, type MarketplaceSourceId } from "../lib/skills-sh";
import { useMarketplaceSession } from "../hooks/use-marketplace-session";

interface Props {
  active?: boolean;
  gitEnabled: boolean;
  gitInstallOpen: boolean;
  onRecheck: () => void;
  onGitInstall: (seed: MarketplaceInstallSeed) => void;
  initialPack?: { slug: string; key: number };
  scope: ScopeId;
  scopeLabel: string;
  onInstallOpenChange: (open: boolean) => void;
  snapshot?: InventorySnapshot;
  disabled: boolean;
  onView: (name: string) => void;
  sourceSwitch?: ReactNode;
}
function MarketplaceSkillsPage({ active = true, scope, scopeLabel, snapshot, disabled, onView, onInstallOpenChange, sourceSwitch }: Props) {
  const { t } = useTranslation("marketplace");
  const [input, setInput] = useMarketplaceSession("skillhub-input", "");
  const [search, setSearch] = useMarketplaceSession<{
    keyword: string;
    page: number;
    sort: MarketplaceSort;
    category: string;
    apiKey: MarketplaceApiKeyFilter;
  }>("skillhub-search", { keyword: "", page: 1, sort: "score", category: "", apiKey: "all" });
  const [selected, setSelected] = useState<MarketplaceSkill | null>(null);
  const listRef = useRef<HTMLElement>(null);
  const [savedScroll, setSavedScroll] = useMarketplaceSession("skillhub-scroll", 0);
  const listScroll = useRef(savedScroll);
  const opener = useRef<HTMLButtonElement | null>(null);
  function openDetail(skill: MarketplaceSkill, button: HTMLButtonElement) {
    listScroll.current = listRef.current?.scrollTop ?? 0;
    opener.current = button;
    setSelected(skill);
  }
  useLayoutEffect(() => {
    if (active && !selected && listRef.current) {
      listRef.current.scrollTop = listScroll.current;
    }
  }, [active, selected]);
  useLayoutEffect(() => {
    if (!selected) opener.current?.focus({ preventScroll: true });
  }, [selected]);
  const previous = useRef<{
    search: typeof search;
    listing: MarketplaceListing;
  } | null>(null);
  const categories = useQuery({
    queryKey: ["marketplace", "categories"],
    queryFn: listMarketplaceCategories,
    enabled: active,
    retry: false,
    staleTime: 600_000,
  });
  const catalog = useQuery({
    queryKey: ["marketplace", "list", search.keyword, search.page, search.sort, search.category, search.apiKey],
    queryFn: () => listMarketplaceSkills(search.keyword, search.page, search.sort, search.category, search.apiKey),
    enabled: active,
    retry: false,
    staleTime: 60_000,
  });
  useEffect(() => {
    if (catalog.data) previous.current = { search, listing: catalog.data };
  }, [catalog.data, search]);
  const fallback = catalog.isError && !catalog.data ? previous.current : null;
  const listing = catalog.data ?? fallback?.listing;
  const shownSearch = fallback?.search ?? search;
  const shownSortLabelKey = marketplaceSortOptions.find(
    (option) => option.value === shownSearch.sort,
  )!.labelKey;
  const shownCategoryLabel = categories.data?.find(
    (category) => category.key === shownSearch.category,
  )?.name ?? shownSearch.category;
  const shownApiKeyLabelKey = marketplaceApiKeyOptions.find(
    (option) => option.value === shownSearch.apiKey,
  )!.labelKey;
  return (
    <>
    <main ref={listRef} hidden={selected !== null} className="discovery-page" aria-labelledby="marketplace-title"
      onScroll={(event) => { listScroll.current = event.currentTarget.scrollTop; setSavedScroll(listScroll.current); }}>
      <div className="discovery-content">
        <div className="discovery-heading">
          <div>
            <h1 id="marketplace-title">{t("title")}</h1>
            <p className="text-muted-foreground">
              {t("page.subtitle")}
            </p>
          </div>
          {sourceSwitch}
        </div>
        <div className="marketplace-toolbar">
          <div className="marketplace-sort" role="group" aria-label={t("page.sortAria")}>
            {marketplaceSortOptions.map((option) => (
              <Button
                key={option.value}
                type="button"
                variant="ghost"
                aria-pressed={search.sort === option.value}
                onClick={() => setSearch((s) => ({ ...s, sort: option.value, page: 1 }))}
              >
                {t(option.labelKey)}
              </Button>
            ))}
          </div>
          <div className="marketplace-filters">
            <select
              className="marketplace-filter-select"
              aria-label={t("page.categoryAria")}
              value={search.category}
              disabled={!categories.data}
              onChange={(e) => {
                const category = e.target.value;
                setSearch((s) => ({ ...s, category, page: 1 }));
              }}
            >
              <option value="">{categories.isPending ? t("page.categoryLoading") : t("page.allCategories")}</option>
              {categories.data?.map((category) => (
                <option key={category.key} value={category.key}>{category.name}</option>
              ))}
            </select>
            <select
              className="marketplace-filter-select"
              aria-label={t("page.apiKeyAria")}
              value={search.apiKey}
              onChange={(e) => {
                const apiKey = e.target.value as MarketplaceApiKeyFilter;
                setSearch((s) => ({ ...s, apiKey, page: 1 }));
              }}
            >
              {marketplaceApiKeyOptions.map((option) => (
                <option key={option.value} value={option.value}>{t(option.labelKey)}</option>
              ))}
            </select>
          </div>
        </div>
        {categories.isError ? (
          <div className="notice" role="alert">
            <p>{t("page.categoryError")}</p>
            <Button variant="outline" size="sm" onClick={() => void categories.refetch()}>
              {t("page.retryCategory")}
            </Button>
          </div>
        ) : null}
        <form
          className="discovery-controls"
          onSubmit={(e) => {
            e.preventDefault();
            setSearch((s) => ({ ...s, keyword: input.trim(), page: 1 }));
          }}
        >
          <label className="discovery-search">
            <Search className="size-4" aria-hidden="true" />
            <Input
              aria-label={t("page.searchAria")}
              placeholder={t("page.searchPlaceholder")}
              value={input}
              onChange={(e) => setInput(e.target.value)}
            />
          </label>
          <Button type="submit" variant="outline">
            {t("page.search")}
          </Button>
          <Button
            type="button"
            variant="ghost"
            disabled={catalog.isFetching}
            onClick={() => void catalog.refetch()}
          >
            {t("page.refresh")}
          </Button>
        </form>
        {catalog.isError ? (
          <div className="notice" role="alert">
            <p>
              {t("page.requestFailed")}
              {listing
                ? t("page.retained", {
                    label: shownSearch.keyword || t("summary.default"),
                    page: shownSearch.page,
                    detail:
                      t(shownSortLabelKey) +
                      (shownSearch.category
                        ? t("summary.suffix", { label: shownCategoryLabel })
                        : "") +
                      (shownSearch.apiKey !== "all"
                        ? t("summary.suffix", { label: t(shownApiKeyLabelKey) })
                        : ""),
                  })
                : t("page.retainedNone")}
            </p>
            <p>{asAppError(catalog.error)?.detail}</p>
            <Button
              variant="outline"
              size="sm"
              onClick={() => void catalog.refetch()}
            >
              {t("page.retry")}
            </Button>
          </div>
        ) : null}
        {catalog.isFetching ? <p role="status">{t("page.loading")}</p> : null}
        {listing ? (
          <>
            <p className="text-xs text-muted-foreground">
              {shownSearch.keyword
                ? t("summary.search", { keyword: shownSearch.keyword })
                : t("summary.default")}
              {t("summary.page", {
                sort: t(shownSortLabelKey),
                total: formatNumber(listing.total),
                page: listing.page,
              })}
              {shownSearch.category
                ? t("summary.suffix", { label: shownCategoryLabel })
                : null}
              {shownSearch.apiKey !== "all"
                ? t("summary.suffix", { label: t(shownApiKeyLabelKey) })
                : null}
            </p>
            <div className="marketplace-grid">
              {listing.skills.map((skill) => {
                const installed = findInstalledSkill(
                  snapshot?.skills,
                  "skillhub",
                  marketplaceAddress(skill.coordinate),
                );
                return (
                  <article
                    key={marketplaceKey(skill.coordinate)}
                    className="marketplace-card"
                  >
                    <button
                      className="marketplace-card-title"
                      onClick={(event) => openDetail(skill, event.currentTarget)}
                    >
                      {skill.name}
                    </button>
                    <p className="font-mono text-xs text-muted-foreground break-all">
                      {marketplaceAddress(skill.coordinate)}
                    </p>
                    <p className="marketplace-description">
                      {skill.description || t("summary.noDescription")}
                    </p>
                    <MarketplaceStats stars={skill.stars} downloads={skill.downloads} />
                    <div className="flex items-center justify-between gap-2 mt-auto">
                      <span className="text-xs text-muted-foreground">
                        {skill.version}
                      </span>
                      {installed ? (
                        <Button
                          variant="outline"
                          size="sm"
                          onClick={() => onView(installed.name)}
                        >
                          {t("page.installedView")}
                        </Button>
                      ) : (
                        <Button
                          variant="ghost"
                          size="sm"
                          onClick={(event) => openDetail(skill, event.currentTarget)}
                        >
                          {t("page.viewDetail")}
                        </Button>
                      )}
                    </div>
                  </article>
                );
              })}
            </div>
            {listing.skills.length === 0 ? (
              <p className="discovery-empty">
                {t("page.noMatch")}
              </p>
            ) : null}
            <div className="flex justify-between items-center mt-4">
              <Button
                variant="outline"
                disabled={catalog.isFetching || search.page <= 1}
                onClick={() => setSearch((s) => ({ ...s, page: s.page - 1 }))}
              >
                <ArrowLeft />
                {t("page.prevPage")}
              </Button>
              <span className="text-sm">{t("page.pageInfo", { page: search.page })}</span>
              <Button
                variant="outline"
                disabled={
                  catalog.isFetching ||
                  catalog.isError ||
                  search.page * listing.pageSize >= listing.total
                }
                onClick={() => setSearch((s) => ({ ...s, page: s.page + 1 }))}
              >
                {t("page.nextPage")}
                <ArrowRight />
              </Button>
            </div>
          </>
        ) : null}
      </div>
    </main>
    {selected ? (
      <MarketplaceDetailPage
        active={active}
        key={marketplaceKey(selected.coordinate)}
        summary={selected}
        scope={scope}
        scopeLabel={scopeLabel}
        snapshot={snapshot}
        disabled={disabled}
        onBack={() => setSelected(null)}
        onView={onView}
        onInstallOpenChange={onInstallOpenChange}
      />
    ) : null}
    </>
  );
}

export function MarketplacePage(props: Props) {
  const { t } = useTranslation("marketplace");
  const [tab, setTab] = useState<"skills" | "packs">(props.initialPack ? "packs" : "skills");
  const [source, setSource] = useState<MarketplaceSourceId>(() =>
    props.initialPack ? "skillhub" : readMarketplaceSource(),
  );
  const [visited, setVisited] = useState(() => new Set<MarketplaceSourceId>([source]));
  const [installOpen, setInstallOpen] = useState(false);
  const notifyInstallOpen = props.onInstallOpenChange;
  const onInstallOpenChange = useCallback((open: boolean) => {
    setInstallOpen(open);
    notifyInstallOpen(open);
  }, [notifyInstallOpen]);
  const selectSource = useCallback((id: MarketplaceSourceId) => {
    setSource(id);
    rememberMarketplaceSource(id);
    setVisited((previous) => new Set([...previous, id]));
  }, []);
  const busy = installOpen || props.gitInstallOpen;
  // Expert packs belong to SkillHub only, so the skills/expert-pack switch is
  // only rendered while SkillHub is the active source. Other sources always
  // show their skills panel, and the tab state is kept for the next return.
  const effectiveTab = source === "skillhub" ? tab : "skills";
  const sourceSwitch = <div className="marketplace-sources" role="group" aria-label={t("page.sourcesAria")} inert={busy}>
    {(["skillhub", "skills-sh", "clawhub"] as const).map((id) => <button key={id} type="button"
      aria-pressed={source === id} onClick={() => selectSource(id)}>{id === "skillhub" ? "SkillHub" : id === "skills-sh" ? "skills.sh" : "ClawHub"}</button>)}
  </div>;
  return <div className="marketplace-workspace" inert={props.gitInstallOpen}>
    {source === "skillhub" ? <div className="marketplace-kind-tabs" role="group" aria-label={t("page.kindAria")} inert={busy}>
      <Button variant="ghost" aria-pressed={tab === "skills"} onClick={() => setTab("skills")}>{t("page.tabSkills")}</Button>
      <Button variant="ghost" aria-pressed={tab === "packs"} onClick={() => setTab("packs")}>{t("page.tabPacks")}</Button>
    </div> : null}
    <div hidden={effectiveTab !== "skills"} className="marketplace-source-panel">
      {visited.has("skillhub") ? <div hidden={source !== "skillhub"} className="marketplace-source-panel">
        <MarketplaceSkillsPage {...props} sourceSwitch={sourceSwitch} active={effectiveTab === "skills" && source === "skillhub"} onInstallOpenChange={onInstallOpenChange} />
      </div> : null}
      {visited.has("skills-sh") ? <div hidden={source !== "skills-sh"} className="marketplace-source-panel">
        <SkillsShPage {...props} sourceSwitch={sourceSwitch} active={effectiveTab === "skills" && source === "skills-sh"} onInstall={props.onGitInstall} />
      </div> : null}
      {visited.has("clawhub") ? <div hidden={source !== "clawhub"} className="marketplace-source-panel">
        <ClawHubPage
          sourceSwitch={sourceSwitch}
          active={effectiveTab === "skills" && source === "clawhub"}
          onSwitchSkillsSh={() => selectSource("skills-sh")}
          scope={props.scope}
          scopeLabel={props.scopeLabel}
          snapshot={props.snapshot}
          disabled={props.disabled}
          onView={props.onView}
          onInstallOpenChange={props.onInstallOpenChange}
        />
      </div> : null}
    </div>
    {effectiveTab === "packs" ? <ExpertPackPage key={props.initialPack?.key ?? "catalog"} {...props} initialSlug={props.initialPack?.slug} onInstallOpenChange={onInstallOpenChange} /> : null}
  </div>;
}
