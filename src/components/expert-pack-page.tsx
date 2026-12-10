import { SkillMarkdown } from "./skill-markdown";
import { useEffect, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { ArrowLeft, ArrowRight, Search } from "lucide-react";
import {
  asAppError,
  forgetExpertPack,
  getExpertPack,
  listExpertPacks,
  listLocalPacks,
} from "../lib/api";
import type { AppError, InventorySnapshot, ScopeId } from "../lib/types";
import type {
  MarketplaceCoordinate,
  MarketplaceSkill,
} from "../lib/marketplace";
import { localPacksQueryKey, type PackListing } from "../lib/expert-packs";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { MutationError } from "./mutation/mutation-error";
import { MarketplaceDetailPage } from "./marketplace-detail-page";
import { ExpertPackInstallDialog } from "./expert-pack-install-dialog";
import { TitlebarBack } from "./app-titlebar";
import { joinNames } from "../i18n/format";
export interface ExpertPackPageProps {
  scope: ScopeId;
  scopeLabel: string;
  snapshot?: InventorySnapshot;
  disabled: boolean;
  onView: (name: string) => void;
  onInstallOpenChange: (open: boolean) => void;
  initialSlug?: string;
}
export function ExpertPackPage({
  scope,
  scopeLabel,
  snapshot,
  disabled,
  onView,
  onInstallOpenChange,
  initialSlug,
}: ExpertPackPageProps) {
  const { t } = useTranslation("expert");
  const [input, setInput] = useState("");
  const [search, setSearch] = useState({ keyword: "", page: 1 });
  const [slug, setSlug] = useState<string | null>(initialSlug ?? null);
  const [install, setInstall] = useState(false);
  const [member, setMember] = useState<MarketplaceSkill | null>(null);
  const [tab, setTab] = useState<"local" | "upstream">(
    initialSlug ? "local" : "upstream",
  );
  const [workflowRaw, setWorkflowRaw] = useState(false);
  const [forget, setForget] = useState(false);
  const [forgetting, setForgetting] = useState(false);
  const [forgetError, setForgetError] = useState<AppError | null>(null);
  const previous = useRef<PackListing | undefined>(undefined);
  const heading = useRef<HTMLHeadingElement>(null);
  const action = useRef<HTMLButtonElement>(null);
  const client = useQueryClient();
  const localQuery = useQuery({
    queryKey: localPacksQueryKey(scope),
    queryFn: () => listLocalPacks(scope),
    retry: false,
  });
  const local = localQuery.data?.find((p) => p.snapshot.slug === slug);
  const catalog = useQuery({
    queryKey: ["expertPacks", "list", search.keyword, search.page],
    queryFn: () => listExpertPacks(search.keyword, search.page),
    retry: false,
    staleTime: 60_000,
    enabled: !slug,
  });
  const remote = useQuery({
    queryKey: ["expertPacks", "detail", slug],
    queryFn: () => getExpertPack(slug!),
    enabled: !!slug,
    retry: false,
    staleTime: 60_000,
  });
  useEffect(() => {
    if (catalog.data) previous.current = catalog.data;
  }, [catalog.data]);
  useEffect(() => {
    heading.current?.focus();
  }, [slug]);
  useEffect(() => () => onInstallOpenChange(false), [onInstallOpenChange]);
  const listing =
    catalog.data ?? (catalog.isError ? previous.current : undefined);
  const detail = remote.data;
  const title =
    detail?.displayName ?? local?.snapshot.displayName ?? slug ?? t("titleFallback");
  function select(next: string, localTab = false) {
    setSlug(next);
    setTab(localTab ? "local" : "upstream");
    setWorkflowRaw(false);
    setForget(false);
    setForgetError(null);
  }
  function openMember(coordinate: MarketplaceCoordinate) {
    setMember({
      coordinate,
      name: coordinate.slug,
      publisher: coordinate.namespace,
      description: "",
      version: "",
      officialUrl: `https://skillhub.cn/skills/${coordinate.namespace}/${coordinate.slug}`,
      stars: null,
      downloads: null,
    });
  }
  function closeInstall() {
    setInstall(false);
    onInstallOpenChange(false);
    action.current?.focus();
  }
  const agentNames = (ids: string[]) =>
    joinNames(
      ids.map(
        (id) =>
          snapshot?.installTargets.find((a) => a.id === id)?.displayName ?? id,
      ),
    );
  if (member)
    return (
      <MarketplaceDetailPage
        summary={member}
        scope={scope}
        scopeLabel={scopeLabel}
        snapshot={snapshot}
        disabled={disabled}
        onView={onView}
        onBack={() => setMember(null)}
        onInstallOpenChange={onInstallOpenChange}
      />
    );
  return (
    <>
      <main className="discovery-page" inert={install} aria-label={t("mainAria")}>
        <div className="discovery-content space-y-5">
          {slug ? (
            <>
              <TitlebarBack
                label={t("backToList")}
                onBack={() => {
                  setSlug(null);
                  setForget(false);
                }}
              />
              <div className="flex items-center justify-end gap-4">
                <div className="flex items-center gap-3">
                  <span className="text-sm text-muted-foreground">
                    {scopeLabel}
                  </span>
                  <Button
                    ref={action}
                    disabled={
                      disabled ||
                      localQuery.isPending ||
                      localQuery.isError ||
                      !!local?.complete ||
                      (!local &&
                        (!detail ||
                          !!detail.installError ||
                          detail.members.some((m) => m.error)))
                    }
                    onClick={() => {
                      setInstall(true);
                      onInstallOpenChange(true);
                    }}
                  >
                    {local?.complete
                      ? t("install.done")
                      : local
                        ? t("install.topUp")
                        : t("install.pack")}
                  </Button>
                </div>
              </div>
              <header>
                <h1 ref={heading} tabIndex={-1}>
                  {title}
                </h1>
                <p className="text-muted-foreground mt-2">
                  {detail?.summary ?? local?.snapshot.summary}
                </p>
              </header>
              <MutationError error={asAppError(localQuery.error)} />
              <div
                className="marketplace-sort"
                role="group"
                aria-label={t("sourceGroupAria")}
              >
                <Button
                  variant="ghost"
                  aria-pressed={tab === "upstream"}
                  onClick={() => setTab("upstream")}
                >
                  {t("upstreamTab")}
                </Button>
                <Button
                  variant="ghost"
                  aria-pressed={tab === "local"}
                  disabled={!local}
                  onClick={() => setTab("local")}
                >
                  {local
                    ? local.complete
                      ? t("localTabComplete")
                      : t("localTabIncomplete")
                    : t("localTab")}
                </Button>
              </div>
              {tab === "local" && local ? (
                <>
                  <div className="panel-well space-y-2">
                    <p>
                      {local.complete
                        ? t("localStatus.complete")
                        : t("localStatus.incomplete")}{" "}
                      · {scopeLabel}
                    </p>
                    <p>{t("originalTargets", { names: agentNames(local.snapshot.agents) })}</p>
                    <p className="text-sm text-muted-foreground">
                      {t("snapshotNote")}
                    </p>
                  </div>
                  <div className="pack-table-wrap">
                    <table className="pack-table">
                      <thead>
                        <tr>
                          <th>{t("col.skill")}</th>
                          <th>{t("col.status")}</th>
                          <th>{t("col.attach")}</th>
                        </tr>
                      </thead>
                      <tbody>
                        {local.skills.map((skill) => {
                          const saved = local.snapshot.members.find(
                            (m) => m.name === skill.name,
                          );
                          return (
                            <tr key={skill.name}>
                              <td>
                                <Button
                                  variant="ghost"
                                  size="sm"
                                  disabled={
                                    !snapshot?.skills.some(
                                      (s) => s.name === skill.name,
                                    )
                                  }
                                  onClick={() => onView(skill.name)}
                                >
                                  {skill.name}
                                </Button>
                                <small>
                                  {saved
                                    ? `@${saved.coordinate.namespace}/${saved.coordinate.slug}`
                                    : t("workflowEntry")}
                                </small>
                              </td>
                              <td>
                                {skill.conflict
                                  ? t("status.conflict")
                                  : skill.present
                                    ? t("status.installed")
                                    : t("status.missing")}
                                {skill.modified && <small>{t("status.modified")}</small>}
                                {saved && (
                                  <small>
                                    {skill.version ?? t("status.notInstalled")}
                                    {skill.versionChanged
                                      ? t("snapshotVersion", { version: saved.version })
                                      : ""}
                                  </small>
                                )}
                              </td>
                              <td>
                                {skill.missingAgents.length
                                  ? t("missingAgents", { names: agentNames(skill.missingAgents) })
                                  : t("targetsComplete")}
                                <small>
                                  {t("actual", {
                                    names: agentNames(skill.attachedAgents) || t("none"),
                                  })}
                                </small>
                              </td>
                            </tr>
                          );
                        })}
                      </tbody>
                    </table>
                  </div>
                  <details open>
                    <summary>
                      {t("confirmedWorkflow", { name: local.snapshot.workflowName })}
                    </summary>
                    <pre className="pack-document">
                      {local.snapshot.installedWorkflow}
                    </pre>
                  </details>
                  <details>
                    <summary>{t("originalWorkflow")}</summary>
                    <pre className="pack-document">
                      {local.snapshot.originalWorkflow}
                    </pre>
                  </details>
                  {!forget ? (
                    <Button
                      variant="outline"
                      disabled={disabled}
                      onClick={() => setForget(true)}
                    >
                      {t("forget")}
                    </Button>
                  ) : (
                    <div className="panel-well space-y-3">
                      <p>
                        {t("forgetNote")}
                      </p>
                      <div className="flex gap-2">
                        <Button
                          disabled={disabled || forgetting}
                          onClick={async () => {
                            setForgetting(true);
                            onInstallOpenChange(true);
                            setForgetError(null);
                            try {
                              await forgetExpertPack(
                                scope,
                                local.snapshot.slug,
                              );
                              await client.invalidateQueries({
                                queryKey: localPacksQueryKey(scope),
                              });
                              setForget(false);
                              setTab("upstream");
                            } catch (e) {
                              setForgetError(asAppError(e));
                            } finally {
                              setForgetting(false);
                              onInstallOpenChange(false);
                            }
                          }}
                        >
                          {t("forgetConfirm")}
                        </Button>
                        <Button
                          variant="ghost"
                          disabled={forgetting}
                          onClick={() => setForget(false)}
                        >
                          {t("cancel")}
                        </Button>
                      </div>
                      <MutationError error={forgetError} />
                    </div>
                  )}
                </>
              ) : (
                <>
                  {remote.isPending && <p role="status">{t("loadingDetail")}</p>}
                  {remote.isError && (
                    <div className="notice" role="alert">
                      <p>
                        {t("upstreamUnavailable")}
                        {local ? t("localStillVisible") : ""}
                      </p>
                      <MutationError error={asAppError(remote.error)} />
                      <Button
                        variant="outline"
                        onClick={() => void remote.refetch()}
                      >
                        {t("retry")}
                      </Button>
                    </div>
                  )}
                  {detail && (
                    <>
                      <MutationError error={detail.installError} />
                      <h2 className="font-medium">
                        {t("allMembers", { num: detail.members.length })}
                      </h2>
                      <div className="pack-members">
                        {detail.members.map((m, index) => (
                          <div
                            className="panel-well"
                            key={`${m.slug}:${index}`}
                          >
                            <Button
                              variant="ghost"
                              disabled={!m.coordinate}
                              onClick={() =>
                                m.coordinate && openMember(m.coordinate)
                              }
                            >
                              {m.coordinate
                                ? `@${m.coordinate.namespace}/${m.coordinate.slug}`
                                : m.slug}
                            </Button>
                            <MutationError error={m.error} />
                          </div>
                        ))}
                      </div>
                      <section aria-label={t("workflowSectionAria")}>
                        <div className="flex items-center justify-between gap-3 mb-3">
                          <h2 className="font-medium">{t("workflowHeading")}</h2>
                          <Button
                            variant="ghost"
                            size="sm"
                            aria-pressed={workflowRaw}
                            onClick={() => setWorkflowRaw((value) => !value)}
                          >
                            {workflowRaw ? t("showRendered") : t("showRaw")}
                          </Button>
                        </div>
                        {workflowRaw ? (
                          <pre
                            className="pack-document"
                            role="region"
                            aria-label={t("workflowRawAria")}
                            tabIndex={0}
                          >
                            {detail.workflow}
                          </pre>
                        ) : (
                          <SkillMarkdown content={detail.workflow} />
                        )}
                      </section>
                    </>
                  )}
                </>
              )}
            </>
          ) : (
            <>
              <header className="discovery-heading">
                <div>
                  <h1>{t("heading")}</h1>
                  <p className="text-muted-foreground">
                    {t("headingSub")}
                  </p>
                </div>
              </header>
              <MutationError error={asAppError(localQuery.error)} />
              {!!localQuery.data?.length && (
                <section aria-label={t("localSectionAria")}>
                  <h2 className="font-medium mb-3">
                    {t("localHeading", { scope: scopeLabel })}
                  </h2>
                  <div className="pack-local-list">
                    {localQuery.data.map((p) => (
                      <Button
                        key={p.snapshot.slug}
                        variant="outline"
                        onClick={() => select(p.snapshot.slug, true)}
                      >
                        {p.snapshot.displayName} ·{" "}
                        {p.complete ? t("complete") : t("incomplete")}
                      </Button>
                    ))}
                  </div>
                </section>
              )}
              <form
                className="discovery-controls"
                onSubmit={(e) => {
                  e.preventDefault();
                  setSearch({ keyword: input.trim(), page: 1 });
                }}
              >
                <label className="discovery-search">
                  <Search className="size-4" />
                  <Input
                    aria-label={t("searchAria")}
                    value={input}
                    onChange={(e) => setInput(e.target.value)}
                    placeholder={t("searchPlaceholder")}
                  />
                </label>
                <Button type="submit">{t("search")}</Button>
              </form>
              {catalog.isPending && <p role="status">{t("loadingList")}</p>}
              {catalog.isError && (
                <div className="notice" role="alert">
                  <p>
                    {t("listError")}{listing ? t("staleResults") : ""}
                  </p>
                  <MutationError error={asAppError(catalog.error)} />
                  <Button
                    variant="outline"
                    onClick={() => void catalog.refetch()}
                  >
                    {t("retry")}
                  </Button>
                </div>
              )}
              {listing && (
                <>
                  <p className="text-sm text-muted-foreground">
                    {t("total", { num: listing.total })}
                  </p>
                  <div className="pack-catalog">
                    {listing.packs.map((p) => (
                      <button
                        className="pack-card"
                        key={p.slug}
                        onClick={() => select(p.slug)}
                      >
                        <span className="pack-card-title">{p.displayName}</span>
                        <span className="text-muted-foreground">
                          {p.summary}
                        </span>
                        <span className="text-sm">
                          {t("memberCount", { num: p.memberCount })}{" "}
                          <ArrowRight className="size-4 inline" />
                        </span>
                      </button>
                    ))}
                  </div>
                  {!listing.packs.length && <p>{t("noMatches")}</p>}
                  <div className="flex justify-between items-center">
                    <Button
                      variant="outline"
                      disabled={catalog.isFetching || listing.page <= 1}
                      onClick={() =>
                        setSearch((s) => ({ ...s, page: listing.page - 1 }))
                      }
                    >
                      <ArrowLeft />
                      {t("prevPage")}
                    </Button>
                    <span>{t("page", { page: listing.page })}</span>
                    <Button
                      variant="outline"
                      disabled={
                        catalog.isFetching ||
                        listing.page * listing.pageSize >= listing.total
                      }
                      onClick={() =>
                        setSearch((s) => ({ ...s, page: listing.page + 1 }))
                      }
                    >
                      {t("nextPage")}
                      <ArrowRight />
                    </Button>
                  </div>
                </>
              )}
            </>
          )}
        </div>
      </main>
      {install && slug && (
        <ExpertPackInstallDialog
          slug={slug}
          title={title}
          scope={scope}
          scopeLabel={scopeLabel}
          inventory={snapshot}
          local={local}
          disabled={disabled}
          onClose={closeInstall}
        />
      )}
    </>
  );
}
