import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { asAppError, fallbackError, listClawhubVersionFiles, readClawhubVersionFile } from "../../lib/api";
import { clawhubKey, type ClawHubCoordinate } from "../../lib/clawhub";
import { Button } from "../ui/button";
import { MutationError } from "../mutation/mutation-error";
import { OfficialLink } from "../official-link";
import { BrowserFileLayout, ContentTabs, type Browser } from "./browser";
import { SkillFileBody, VersionedFilePreview } from "./preview";

export interface ClawHubContentSource {
  kind: "clawhub";
  coordinate: ClawHubCoordinate;
  version: string;
  canonicalUrl: string;
  changelog: string | null;
}

export function ClawHubContent({ source, active, browser }: {
  source: ClawHubContentSource; active: boolean; browser: Browser;
}) {
  const { t } = useTranslation("marketplace");
  const { coordinate, version, canonicalUrl, changelog } = source;
  const listing = useQuery({
    queryKey: ["marketplace", "clawhub", "files", clawhubKey(coordinate), version],
    queryFn: () => listClawhubVersionFiles(coordinate, version),
    enabled: active, retry: false, staleTime: Infinity, gcTime: 300_000,
  });
  const files = listing.data?.files ?? [];
  const hasSkillMd = files.some((file) => file.path === "SKILL.md");
  // The listing response wins; the detail-list fallback belongs to this version.
  const versionChangelog = listing.data?.changelog ?? changelog;
  const overview = useQuery({
    queryKey: ["marketplace", "clawhub", "file", clawhubKey(coordinate), version, "SKILL.md"],
    queryFn: () => readClawhubVersionFile(coordinate, version, "SKILL.md"),
    // Start in parallel, but ignore the result if the listing omits SKILL.md.
    enabled: active && (hasSkillMd || listing.isPending),
    retry: false, staleTime: Infinity, gcTime: 300_000,
  });
  const path = browser.path ?? (hasSkillMd ? "SKILL.md" : (files[0]?.path ?? ""));
  const fileLinks = { baseDir: "", onNavigate: browser.navigate };
  function refresh() {
    void listing.refetch();
    if (hasSkillMd) void overview.refetch();
  }
  const listingUnavailable = listing.isPending ? <p role="status">{t("clawhub.browser.loadingFiles")}</p>
    : listing.isError && !listing.data ? (
      <VersionError error={listing.error} canonicalUrl={canonicalUrl} pending={listing.isFetching} retry={refresh} />
    ) : undefined;
  const listingNotice = listing.isError ? (
    <p className="marketplace-file-notice" role="status">{t("clawhub.browser.listingRefreshFailed")}</p>
  ) : null;

  return <section aria-label={t("clawhub.browser.sectionAria", { version })}>
    <div className="marketplace-snapshot-notice">
      <p>{t("clawhub.browser.packNotice", { version })}</p>
      <p>{t("clawhub.browser.browseNote")}</p>
      {listing.data ? <p>{t("clawhub.browser.licenseLine", { license: listing.data.license ?? t("clawhub.browser.notProvided") })}</p> : null}
      <p>{t("clawhub.browser.refLine", { version })}</p>
      <Button variant="ghost" size="sm" disabled={listing.isFetching} onClick={refresh}>{t("clawhub.browser.refresh")}</Button>
    </div>
    {versionChangelog ? (
      <section className="marketplace-detail-overview" aria-label={t("clawhub.browser.changelogAria")}>
        <h2 className="text-[15px] font-medium">{t("clawhub.browser.changelogHeading")}</h2>
        <pre className="content-text" role="region" aria-label={t("clawhub.browser.changelogRawAria")} tabIndex={0}>{versionChangelog}</pre>
      </section>
    ) : null}
    <ContentTabs browser={browser}
      overview={
        <section className="marketplace-detail-overview" aria-label={t("clawhub.browser.overviewAria", { version })}>
          {listingUnavailable ?? <>
            {listingNotice}
            {!hasSkillMd ? <p role="status">{t("clawhub.browser.noSkillMd")}</p>
              : overview.isPending ? <p role="status">{t("clawhub.browser.readingSkillMd")}</p>
              : overview.isError && !overview.data ? (
                <VersionError error={overview.error} canonicalUrl={canonicalUrl} pending={overview.isFetching} retry={refresh} />
              ) : overview.data ? <>
                {overview.isError ? <p className="marketplace-file-notice" role="status">{t("clawhub.browser.skillMdRefreshFailed")}</p> : null}
                <SkillFileBody source="clawhub" file={overview.data} raw={browser.raw}
                  onToggleRaw={browser.toggleRaw} fileLinks={fileLinks} />
              </> : null}
          </>}
        </section>
      }
      files={listingUnavailable ?? (
        <div className="marketplace-files">
          <div className="marketplace-files-summary">
            <span>{t("clawhub.browser.filesTitle", { version })}{listing.data ? t("clawhub.browser.fileCount", { num: files.length }) : ""}</span>
            <span>{t("clawhub.browser.readOnly")}</span>
          </div>
          {listingNotice}
          {files.length === 0 ? <p className="marketplace-file-notice">{t("clawhub.browser.noFiles")}</p> : (
            <BrowserFileLayout browser={browser} files={files} path={path}>
              <ClawHubFile source={source} path={path} exists={files.some((file) => file.path === path)}
                onNavigate={browser.navigate} />
            </BrowserFileLayout>
          )}
        </div>
      )}
    />
  </section>;
}

function ClawHubFile({ source, path, exists, onNavigate }: {
  source: ClawHubContentSource; path: string; exists: boolean; onNavigate: (path: string) => void;
}) {
  const { t } = useTranslation("marketplace");
  const { coordinate, version, canonicalUrl } = source;
  const query = useQuery({
    queryKey: ["marketplace", "clawhub", "file", clawhubKey(coordinate), version, path],
    queryFn: () => readClawhubVersionFile(coordinate, version, path),
    enabled: exists, retry: false, staleTime: Infinity, gcTime: 300_000,
  });
  return <VersionedFilePreview source="clawhub" path={path} file={query.data} onNavigate={onNavigate}
    unavailable={!exists ? (
      <div className="notice">
        <p role="status">{t("clawhub.browser.missingFile")}</p>
        <OfficialLink url={canonicalUrl} label={t("clawhub.browser.pageLink")} />
      </div>
    ) : query.isPending ? <p role="status">{t("clawhub.browser.readingFile")}</p>
      : query.isError && !query.data ? (
        <div className="marketplace-file-notice" role="alert">
          <p>{t("clawhub.browser.cannotReadFile")}</p>
          <MutationError alertRole={false} error={asAppError(query.error) ?? fallbackError(t("clawhub.browser.readFailed"))} />
          <Button variant="outline" size="sm" disabled={query.isFetching} onClick={() => void query.refetch()}>{t("clawhub.browser.retryFile")}</Button>
          <OfficialLink url={canonicalUrl} label={t("clawhub.browser.pageLink")} />
        </div>
      ) : undefined}
    notice={query.isError ? <p className="marketplace-file-notice" role="status">{t("clawhub.browser.fileRefreshFailed")}</p> : null}
  />;
}

function VersionError({ error, canonicalUrl, pending, retry }: {
  error: unknown; canonicalUrl: string; pending: boolean; retry: () => void;
}) {
  const { t } = useTranslation("marketplace");
  return <div className="notice" role="alert">
    <p>{t("clawhub.browser.cannotReadVersion")}</p>
    <MutationError alertRole={false} error={asAppError(error) ?? fallbackError(t("clawhub.browser.versionMissing"))} />
    <Button variant="outline" size="sm" disabled={pending} onClick={retry}>{t("clawhub.browser.retryVersion")}</Button>
    <OfficialLink url={canonicalUrl} label={t("clawhub.browser.pageLink")} />
  </div>;
}
