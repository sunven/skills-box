import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { formatNumber } from "../i18n/format";
import { useQuery } from "@tanstack/react-query";
import { TitlebarBack } from "./app-titlebar";
import {
  asAppError,
  fallbackError,
  getClawhubSkillDetail,
} from "../lib/api";
import {
  clawhubAddress,
  clawhubInitialVersion,
  clawhubKey,
  clawhubMetricKeys,
  clawhubVersionLabelKey,
  type ClawHubAliasDetail,
  type ClawHubCoordinate,
  type ClawHubMetrics as ClawHubMetricsValue,
  type ClawHubNativeDetail,
  type ClawHubSkill,
} from "../lib/clawhub";
import { findInstalledSkill } from "../lib/marketplace";
import type { InventorySnapshot, ScopeId } from "../lib/types";
import { Button } from "./ui/button";
import { ClawHubInstallDialog } from "./clawhub-install-dialog";
import { MarketplaceContentBrowser } from "./marketplace-content-browser";
import { MutationError } from "./mutation/mutation-error";
import { OfficialLink } from "./official-link";

interface Props {
  coordinate: ClawHubCoordinate;
  summary: ClawHubSkill;
  active: boolean;
  scope: ScopeId;
  scopeLabel: string;
  snapshot?: InventorySnapshot;
  disabled: boolean;
  onBack: () => void;
  onSwitchSkillsSh: () => void;
  onView: (name: string) => void;
  onInstallOpenChange: (open: boolean) => void;
}

/**
 * Read-only ClawHub detail. Every version-scoped query is keyed by the exact
 * version and the Content browser resets on change, so the overview and
 * the file tree can never show another version's content while switching.
 */
export function ClawHubDetailPage({
  coordinate,
  summary,
  active,
  scope,
  scopeLabel,
  snapshot,
  disabled,
  onBack,
  onSwitchSkillsSh,
  onView,
  onInstallOpenChange,
}: Props) {
  const { t } = useTranslation("marketplace");
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [installOpen, setInstallOpen] = useState(false);
  const detail = useQuery({
    queryKey: ["marketplace", "clawhub", "detail", clawhubKey(coordinate)],
    queryFn: () => getClawhubSkillDetail(coordinate),
    enabled: active,
    retry: false,
    staleTime: 60_000,
  });
  useEffect(() => {
    headingRef.current?.focus({ preventScroll: true });
  }, []);
  useEffect(() => () => onInstallOpenChange(false), [onInstallOpenChange]);

  const data = detail.data;
  const native = data?.kind === "native" ? data : null;
  const name = data?.name ?? summary.name ?? coordinate.slug;
  const description = native?.description ?? summary.description;
  const metrics = native?.metrics ?? summary.metrics;
  const topics = native?.topics ?? summary.topics;
  const canonicalUrl = data?.canonicalUrl ?? summary.officialUrl;
  const installable = Boolean(
    native &&
      ((native.versions.length > 0 && native.latestVersion !== null) ||
        native.resolvedReference?.contentHash),
  );
  const installed = findInstalledSkill(
    snapshot?.skills,
    "clawhub",
    clawhubAddress(coordinate),
  );

  return (
    <>
      <TitlebarBack active={active} label={t("clawhub.detail.backToList")} onBack={onBack} />
      <main
        className="marketplace-detail-page"
        aria-labelledby="clawhub-detail-title"
        inert={installOpen}
      >
        <div className="marketplace-detail-bar">
          <div className="marketplace-detail-bar-inner">
            <span className="marketplace-detail-bar-name" title={name}>
              {name}
            </span>
            <div className="marketplace-detail-action">
              <span className="marketplace-detail-target" aria-live="polite">
                {t("clawhub.detail.installTo", { scope: scopeLabel })}
              </span>
              {installable ? (
                <Button
                  size="sm"
                  title={t("clawhub.detail.scopeTitle", { scope: scopeLabel })}
                  disabled={!snapshot || disabled}
                  onClick={() => {
                    if (installed) {
                      onView(installed.name);
                    } else {
                      setInstallOpen(true);
                      onInstallOpenChange(true);
                    }
                  }}
                >
                  {installed ? t("clawhub.detail.viewInstalled") : t("clawhub.detail.install")}
                </Button>
              ) : null}
            </div>
          </div>
        </div>
        <div className="marketplace-detail-content">
        <header className="marketplace-detail-header">
          <h1 id="clawhub-detail-title" ref={headingRef} tabIndex={-1}>
            {name}
          </h1>
          <p className="marketplace-detail-coordinate">{clawhubAddress(coordinate)}</p>
          <p className="marketplace-detail-metadata">
            <span>{t("clawhub.detail.collectedIn")}</span>
            {data?.kind === "native" && data.ownerDisplayName ? (
              <span>{t("clawhub.detail.publisher", { name: data.ownerDisplayName })}</span>
            ) : null}
          </p>
          {description ? <p className="marketplace-detail-description">{description}</p> : null}
          {topics.length ? (
            <p className="flex flex-wrap gap-1" aria-label={t("clawhub.detail.topicsAria")}>
              {topics.map((topic) => (
                <span key={topic} className="badge">
                  {topic}
                </span>
              ))}
            </p>
          ) : null}
          <div className="marketplace-detail-links">
            <ClawHubMetrics metrics={metrics} />
            <OfficialLink url={canonicalUrl} label={t("clawhub.detail.pageLink")} />
          </div>
        </header>
        {detail.isPending ? <p role="status">{t("clawhub.detail.loadingDetail")}</p> : null}
        {detail.isError ? (
          <div className="notice" role="alert">
            {data ? <p>{t("clawhub.detail.refreshFailed")}</p> : <p>{t("clawhub.detail.readFailed")}</p>}
            <MutationError
              alertRole={false}
              error={asAppError(detail.error) ?? fallbackError(t("clawhub.detail.missingEntry"))}
            />
            <Button
              variant="outline"
              size="sm"
              disabled={detail.isFetching}
              onClick={() => void detail.refetch()}
            >
              {t("clawhub.detail.retryDetail")}
            </Button>
            <OfficialLink url={canonicalUrl} label={t("clawhub.detail.pageLink")} />
          </div>
        ) : null}
        {data?.kind === "native" ? (
          <NativeBody detail={data} active={active} />
        ) : data?.kind === "alias" ? (
          <AliasBody detail={data} onSwitchSkillsSh={onSwitchSkillsSh} />
        ) : null}
      </div>
    </main>
    {installOpen && data && data.kind === "native" ? (
      <ClawHubInstallDialog
        coordinate={coordinate}
        detail={data}
        scope={scope}
        scopeLabel={scopeLabel}
        snapshot={snapshot}
        disabled={disabled}
        onClose={() => {
          setInstallOpen(false);
          onInstallOpenChange(false);
        }}
        onView={(installedName) => {
          setInstallOpen(false);
          onInstallOpenChange(false);
          onView(installedName);
        }}
      />
    ) : null}
    </>
  );
}

export function ClawHubMetrics({ metrics }: { metrics: ClawHubMetricsValue }) {
  const { t } = useTranslation("marketplace");
  const items = clawhubMetricKeys.flatMap(({ key, labelKey }) => {
    const count = metrics[key];
    return count === null ? [] : [{ key, label: t(labelKey), count }];
  });
  if (items.length === 0) {
    return (
      <div className="marketplace-stats" role="group" aria-label={t("clawhub.detail.metricsAria")}>
        <span>{t("clawhub.detail.noMetrics")}</span>
      </div>
    );
  }
  return (
    <div className="marketplace-stats" role="group" aria-label={t("clawhub.detail.metricsAria")}>
      {items.map(({ key, label, count }) => (
        <span
          key={key}
          role="group"
          aria-label={t("stats.description", { label, value: formatNumber(count) })}
        >
          {label} {formatNumber(count)}
        </span>
      ))}
    </div>
  );
}

function NativeBody({ detail, active }: { detail: ClawHubNativeDetail; active: boolean }) {
  const { t } = useTranslation("marketplace");
  const initial = clawhubInitialVersion(detail);
  const [selected, setSelected] = useState<string | null>(initial);
  const selectedVersion =
    selected && detail.versions.some((version) => version.version === selected)
      ? selected
      : initial;
  const changelog =
    detail.versions.find((version) => version.version === selectedVersion)?.changelog ?? null;

  return (
    <>
      {detail.versions.length === 0 ? (
        <div className="notice" role="status">
          <p>{t("clawhub.detail.repoNotice")}</p>
          <p>{t("clawhub.detail.commitNote")}</p>
          {detail.resolvedReference ? (
            <>
              <p>
                {t("clawhub.detail.resolvedRef", {
                  ref: `${detail.resolvedReference.repo}@${detail.resolvedReference.commit}:${detail.resolvedReference.path}`,
                })}
              </p>
            </>
          ) : (
            <p>{t("clawhub.detail.refUnavailable")}</p>
          )}
          <OfficialLink url={detail.canonicalUrl} label={t("clawhub.detail.pageLink")} />
        </div>
      ) : (
        <>
          <div className="marketplace-toolbar">
            <label className="marketplace-filter-select">
              {t("clawhub.detail.versionLabel")}
              <select
                aria-label={t("clawhub.detail.versionSelectAria")}
                value={selectedVersion ?? ""}
                onChange={(event) => setSelected(event.target.value)}
              >
                {detail.versions.map((version) => (
                  <option key={version.version} value={version.version}>
                    {t(clawhubVersionLabelKey(version.version === detail.latestVersion), {
                      version: version.version,
                    })}
                  </option>
                ))}
              </select>
            </label>
            {detail.versionsTruncated ? (
              <span className="text-xs text-muted-foreground">
                {t("clawhub.detail.versionsTruncated", { num: detail.versions.length })}
              </span>
            ) : null}
          </div>
          {selectedVersion ? (
            <MarketplaceContentBrowser
              source={{ kind: "clawhub", coordinate: detail.coordinate, version: selectedVersion,
                canonicalUrl: detail.canonicalUrl, changelog }}
              active={active}
            />
          ) : null}
        </>
      )}
    </>
  );
}

function AliasBody({
  detail,
  onSwitchSkillsSh,
}: {
  detail: ClawHubAliasDetail;
  onSwitchSkillsSh: () => void;
}) {
  const { t } = useTranslation("marketplace");
  return (
    <div className="notice" role="status">
      <p>{t("clawhub.detail.aliasNotice")}</p>
      <p>
        {t("clawhub.detail.aliasNote")}
        {detail.repository ? t("clawhub.detail.aliasRepo", { repo: detail.repository }) : ""}
      </p>
      <div className="marketplace-detail-links">
        {detail.sourceUrl ? <OfficialLink url={detail.sourceUrl} label={t("clawhub.detail.skillsShPage")} /> : null}
        <Button variant="outline" size="sm" onClick={onSwitchSkillsSh}>
          {t("clawhub.detail.switchToSkillsSh")}
        </Button>
      </div>
    </div>
  );
}

