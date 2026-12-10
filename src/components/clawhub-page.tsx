import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { Search } from "lucide-react";
import { asAppError, listClawhubSkills, searchClawhubSkills } from "../lib/api";
import type { AppError, InventorySnapshot, ScopeId } from "../lib/types";
import {
  CLAWHUB_OFFICIAL_URL,
  clawhubAddress,
  clawhubKey,
  clawhubSorts,
  type ClawHubSearch,
  type ClawHubSkill,
  type ClawHubSort,
} from "../lib/clawhub";
import { useMarketplaceSession } from "../hooks/use-marketplace-session";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { ClawHubDetailPage, ClawHubMetrics } from "./clawhub-detail-page";
import { OfficialLink } from "./official-link";

interface Props {
  active: boolean;
  onSwitchSkillsSh: () => void;
  scope: ScopeId;
  scopeLabel: string;
  snapshot?: InventorySnapshot;
  disabled: boolean;
  onView: (name: string) => void;
  onInstallOpenChange: (open: boolean) => void;
  sourceSwitch?: ReactNode;
}
interface Session {
  sort: ClawHubSort;
  scroll: number;
  input: string;
  submitted: string | null;
  searchScroll: number;
}

const initialSession: Session = {
  sort: "recommended",
  scroll: 0,
  input: "",
  submitted: null,
  searchScroll: 0,
};

export function ClawHubPage({
  active,
  onSwitchSkillsSh,
  scope,
  scopeLabel,
  snapshot,
  disabled,
  onView,
  onInstallOpenChange,
  sourceSwitch,
}: Props) {
  const { t } = useTranslation("marketplace");
  const [session, setSession] = useMarketplaceSession("clawhub", initialSession);
  const listRef = useRef<HTMLElement>(null);
  const opener = useRef<HTMLElement | null>(null);
  const [selected, setSelected] = useState<ClawHubSkill | null>(null);
  const catalog = useInfiniteQuery({
    queryKey: ["marketplace", "clawhub", "list", session.sort],
    queryFn: ({ pageParam }) => listClawhubSkills(session.sort, pageParam),
    initialPageParam: null as string | null,
    getNextPageParam: (lastPage, _pages, _lastPageParam, pageParams) => {
      // A repeated cursor would loop upstream; never request the same page twice.
      const cursor = lastPage.nextCursor;
      return cursor && !pageParams.includes(cursor) ? cursor : undefined;
    },
    enabled: active,
  });
  const search = useQuery({
    queryKey: ["marketplace", "clawhub", "search", session.submitted],
    queryFn: () => searchClawhubSkills(session.submitted!),
    enabled: active && session.submitted !== null,
    retry: false,
  });
  useLayoutEffect(() => {
    if (!active || !listRef.current) return;
    // Restore the position of whichever view is showing. Scrolling updates the
    // session but must not re-run this effect.
    listRef.current.scrollTop = session.submitted ? session.searchScroll : session.scroll;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [active, session.submitted, selected]);
  useLayoutEffect(() => {
    if (!selected) opener.current?.focus({ preventScroll: true });
  }, [selected]);
  function openDetail(skill: ClawHubSkill, button: HTMLElement) {
    opener.current = button;
    setSelected(skill);
  }
  const skills = useMemo(() => {
    const seen = new Set<string>();
    const combined: ClawHubSkill[] = [];
    for (const page of catalog.data?.pages ?? []) {
      for (const skill of page.skills) {
        const identity = `${skill.coordinate.namespace}/${skill.coordinate.slug}`;
        if (seen.has(identity)) continue;
        seen.add(identity);
        combined.push(skill);
      }
    }
    return combined;
  }, [catalog.data]);
  const previous = useRef<{ sort: ClawHubSort; skills: ClawHubSkill[] } | null>(null);
  useEffect(() => {
    if (catalog.data) previous.current = { sort: session.sort, skills };
  }, [catalog.data, session.sort, skills]);
  const previousSearch = useRef<{ keyword: string; result: ClawHubSearch } | null>(null);
  useEffect(() => {
    if (search.data && session.submitted) {
      previousSearch.current = { keyword: session.submitted, result: search.data };
    }
  }, [search.data, session.submitted]);

  const listError = catalog.isError ? asAppError(catalog.error) : null;
  const searchError = search.isError ? asAppError(search.error) : null;
  const noticeError = session.submitted ? searchError : listError;
  const rateLimited = noticeError?.code === "marketplace.rate_limited";
  const retryAfter = rateLimited ? Math.max(1, noticeError?.retryAfterSeconds ?? 5) : 0;
  const [cooldownUntil, setCooldownUntil] = useState(0);
  // Re-render once when the Retry-After window elapses so the countdown and
  // the retry button's disabled state update without a polling interval.
  const [, forceTick] = useState(0);
  useEffect(() => {
    setCooldownUntil(rateLimited ? Date.now() + retryAfter * 1000 : 0);
  }, [rateLimited, retryAfter, noticeError?.detail]);
  useEffect(() => {
    if (cooldownUntil <= Date.now()) return;
    const timer = setTimeout(() => forceTick((value) => value + 1), cooldownUntil - Date.now() + 20);
    return () => clearTimeout(timer);
  }, [cooldownUntil]);
  const coolingDown = cooldownUntil > Date.now();

  // A failed list query keeps its own successful pages; a failed *new* sort
  // falls back to the last successful list and labels it with that old sort.
  const shown = catalog.data ? { sort: session.sort, skills } : previous.current;
  // A failed search keeps the last successful result under its old keyword.
  const retained = !search.data && search.isError ? previousSearch.current : null;
  const searchResult = search.data ?? retained?.result;
  const searchKeyword = search.data ? session.submitted : retained?.keyword ?? session.submitted;
  const sortLabel = (sort: ClawHubSort) =>
    t(clawhubSorts.find((option) => option.value === sort)!.labelKey);

  function submitSearch() {
    const keyword = session.input.trim();
    if (!keyword) {
      setSession((value) => ({ ...value, input: "", submitted: null }));
      return;
    }
    if (listRef.current) listRef.current.scrollTop = 0;
    if (keyword === session.submitted) void search.refetch();
    setSession((value) => ({ ...value, submitted: keyword, searchScroll: 0 }));
  }
  function refresh() {
    void (session.submitted ? search.refetch() : catalog.refetch());
  }

  return (
    <>
    <main
      ref={listRef}
      hidden={selected !== null}
      className="discovery-page"
      aria-labelledby="clawhub-title"
      onScroll={(event) => {
        const scroll = event.currentTarget.scrollTop;
        setSession((value) =>
          value.submitted
            ? { ...value, searchScroll: scroll }
            : { ...value, scroll },
        );
      }}
    >
      <div className="discovery-content">
        <div className="discovery-heading">
          <div>
            <h1 id="clawhub-title">{t("title")}</h1>
            <p className="text-muted-foreground">
              {t("clawhub.page.subtitle")}
            </p>
          </div>
          {sourceSwitch}
        </div>
        <div className="marketplace-toolbar">
          <div className="marketplace-sort" role="group" aria-label={t("clawhub.page.sortAria")}>
            {clawhubSorts.map((option) => (
              <Button
                key={option.value}
                type="button"
                variant="ghost"
                aria-pressed={session.sort === option.value}
                disabled={session.submitted !== null}
                onClick={() => {
                  if (listRef.current) listRef.current.scrollTop = 0;
                  setSession((value) => ({ ...value, sort: option.value, scroll: 0 }));
                }}
              >
                {t(option.labelKey)}
              </Button>
            ))}
          </div>
          <Button
            type="button"
            variant="ghost"
            disabled={session.submitted ? search.isFetching : catalog.isFetching}
            onClick={refresh}
          >
            {session.submitted ? t("clawhub.page.refreshSearch") : t("clawhub.page.refreshCatalog")}
          </Button>
        </div>
        <form
          className="discovery-controls"
          onSubmit={(event) => {
            event.preventDefault();
            submitSearch();
          }}
        >
          <label className="discovery-search">
            <Search className="size-4" aria-hidden="true" />
            <Input
              aria-label={t("clawhub.page.searchAria")}
              placeholder={t("clawhub.page.searchPlaceholder")}
              title={t("clawhub.page.searchTitle")}
              value={session.input}
              maxLength={200}
              onChange={(event) => {
                const input = event.target.value;
                setSession((value) => ({ ...value, input }));
              }}
            />
          </label>
          <Button type="submit" variant="outline">
            {t("clawhub.page.search")}
          </Button>
          {session.submitted ? (
            <Button
              type="button"
              variant="ghost"
              onClick={() => setSession((value) => ({ ...value, input: "", submitted: null }))}
            >
              {t("clawhub.page.clearSearch")}
            </Button>
          ) : null}
        </form>
        {session.submitted ? (
          <p className="text-xs text-muted-foreground">
            {t("clawhub.page.aliasFilterNote")}
          </p>
        ) : null}
        {!session.submitted && listError ? (
          <ClawHubRequestNotice
            kind="list"
            error={listError}
            retained={
              shown
                ? t("clawhub.page.retainedCatalog", {
                    sort: sortLabel(shown.sort),
                    num: shown.skills.length,
                  })
                : null
            }
            rateLimited={rateLimited}
            cooldownSeconds={
              coolingDown ? Math.ceil((cooldownUntil - Date.now()) / 1000) : 0
            }
            onRetry={refresh}
          />
        ) : null}
        {session.submitted && searchError ? (
          <ClawHubRequestNotice
            kind="search"
            error={searchError}
            retained={
              retained
                ? t("clawhub.page.retainedSearch", {
                    keyword: retained.keyword,
                    num: retained.result.returned,
                  })
                : null
            }
            rateLimited={rateLimited}
            cooldownSeconds={
              coolingDown ? Math.ceil((cooldownUntil - Date.now()) / 1000) : 0
            }
            onRetry={refresh}
          />
        ) : null}
        {!session.submitted && catalog.isPending ? <p role="status">{t("clawhub.page.loadingCatalog")}</p> : null}
        {session.submitted && search.isPending ? <p role="status">{t("clawhub.page.searching")}</p> : null}
        {!session.submitted && shown ? (
          <>
            <p className="text-xs text-muted-foreground">
              {t("clawhub.page.loadedNote", { sort: sortLabel(shown.sort), num: shown.skills.length })}
            </p>
            <div className="marketplace-grid">
              {shown.skills.map((skill) => (
                <ClawHubCard
                  key={clawhubKey(skill.coordinate)}
                  skill={skill}
                  onOpen={(button) => openDetail(skill, button)}
                />
              ))}
            </div>
            {shown.skills.length === 0 ? (
              <p className="discovery-empty">{t("clawhub.page.emptyCatalog")}</p>
            ) : null}
            {catalog.data && catalog.hasNextPage ? (
              <div className="flex justify-end mt-4">
                <Button
                  type="button"
                  variant="outline"
                  disabled={catalog.isFetchingNextPage || coolingDown}
                  onClick={() => void catalog.fetchNextPage()}
                >
                  {catalog.isFetchingNextPage ? t("clawhub.page.loadingMore") : t("clawhub.page.loadMore")}
                </Button>
              </div>
            ) : null}
          </>
        ) : null}
        {session.submitted && searchResult ? (
          <>
            <p className="text-xs text-muted-foreground">
              {t("clawhub.page.searchSummary", {
                keyword: searchKeyword ?? "",
                returned: searchResult.returned,
                limit: searchResult.limit,
              })}
            </p>
            {searchResult.upstreamReturned >= searchResult.limit ? (
              <p role="status">
                {t("clawhub.page.searchLimited")}
              </p>
            ) : null}
            {searchResult.filteredAliases > 0 ? (
              <p className="text-xs text-muted-foreground">
                {t("clawhub.page.filteredAliases", { num: searchResult.filteredAliases })}
              </p>
            ) : null}
            {searchResult.filteredOthers > 0 ? (
              <p className="text-xs text-muted-foreground">
                {t("clawhub.page.filteredOthers", { num: searchResult.filteredOthers })}
              </p>
            ) : null}
            <div className="marketplace-grid">
              {searchResult.skills.map((skill) => (
                <ClawHubCard
                  key={clawhubKey(skill.coordinate)}
                  skill={skill}
                  onOpen={(button) => openDetail(skill, button)}
                />
              ))}
            </div>
            {searchResult.skills.length === 0 ? (
              <p className="discovery-empty">{t("clawhub.page.noSearchMatch")}</p>
            ) : null}
          </>
        ) : null}
      </div>
    </main>
    {selected ? (
      <ClawHubDetailPage
        key={clawhubKey(selected.coordinate)}
        coordinate={selected.coordinate}
        summary={selected}
        active={active}
        scope={scope}
        scopeLabel={scopeLabel}
        snapshot={snapshot}
        disabled={disabled}
        onBack={() => setSelected(null)}
        onSwitchSkillsSh={onSwitchSkillsSh}
        onView={onView}
        onInstallOpenChange={onInstallOpenChange}
      />
    ) : null}
    </>
  );
}

function ClawHubRequestNotice({
  kind,
  error,
  retained,
  rateLimited,
  cooldownSeconds,
  onRetry,
}: {
  kind: "list" | "search";
  error: AppError;
  retained: string | null;
  rateLimited: boolean;
  cooldownSeconds: number;
  onRetry: () => void;
}) {
  const { t } = useTranslation("marketplace");
  const subject = kind === "search" ? t("clawhub.page.subjectSearch") : t("clawhub.page.subjectList");
  return (
    <div className="notice" role="alert">
      {rateLimited ? (
        <>
          <p>
            {t("clawhub.page.rateLimitedLine", {
              subject,
              retained: retained ?? t("clawhub.page.retainedNone"),
            })}
          </p>
          <p>{error.detail ?? error.message}</p>
          <p>
            {cooldownSeconds > 0
              ? t("clawhub.page.backoff", { seconds: cooldownSeconds })
              : t("clawhub.page.backoffDone")}
          </p>
        </>
      ) : (
        <>
          <p>
            {t("clawhub.page.failedLine", {
              subject,
              retained: retained ?? t("clawhub.page.retainedNone"),
            })}
          </p>
          <p>{error.detail ?? error.message}</p>
        </>
      )}
      <Button variant="outline" size="sm" disabled={cooldownSeconds > 0} onClick={onRetry}>
        {t("clawhub.page.retry")}
      </Button>
      <OfficialLink url={CLAWHUB_OFFICIAL_URL} label={t("clawhub.page.officialSite")} />
    </div>
  );
}

function ClawHubCard({
  skill,
  onOpen,
}: {
  skill: ClawHubSkill;
  onOpen: (button: HTMLElement) => void;
}) {
  const { t } = useTranslation("marketplace");
  return (
    <article className="marketplace-card">
      <h3 className="break-all">
        <button
          className="marketplace-card-title"
          onClick={(event) => onOpen(event.currentTarget)}
        >
          {skill.name ?? skill.coordinate.slug}
        </button>
      </h3>
      <p className="font-mono text-xs text-muted-foreground break-all">
        {clawhubAddress(skill.coordinate)}
      </p>
      {skill.description ? <p className="marketplace-description">{skill.description}</p> : null}
      {skill.topics.length ? (
        <p className="flex flex-wrap gap-1">
          {skill.topics.map((topic) => (
            <span key={topic} className="badge">
              {topic}
            </span>
          ))}
        </p>
      ) : null}
      {skill.official ? <span className="badge">{t("clawhub.page.officialBadge")}</span> : null}
      <ClawHubMetrics metrics={skill.metrics} />
      <div className="flex justify-end mt-auto">
        <Button variant="ghost" size="sm" onClick={(event) => onOpen(event.currentTarget)}>
          {t("clawhub.page.viewDetail")}
        </Button>
      </div>
    </article>
  );
}
