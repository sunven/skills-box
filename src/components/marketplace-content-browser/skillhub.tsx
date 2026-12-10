import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { asAppError, listMarketplaceFiles, readMarketplaceFile } from "../../lib/api";
import { marketplaceKey, type MarketplaceDetail } from "../../lib/marketplace";
import { Button } from "../ui/button";
import { SkillMarkdown } from "../skill-markdown";
import { BrowserFileLayout, ContentTabs, type Browser } from "./browser";
import { VersionedFilePreview } from "./preview";

export function SkillHubContent({ detail, browser }: { detail: MarketplaceDetail; browser: Browser }) {
  const { t } = useTranslation("marketplace");
  return <ContentTabs browser={browser}
    overview={
      <section className="marketplace-detail-overview" aria-label={t("skillhubContent.overviewAria")}>
        <div className="marketplace-detail-reading-tools">
          <span>SKILL.md</span>
          <Button variant="ghost" size="sm" aria-pressed={browser.raw} onClick={browser.toggleRaw}>
            {browser.raw ? t("content.showRendered") : t("content.showRaw")}
          </Button>
        </div>
        {browser.raw ? <pre className="marketplace-detail-source" role="region" aria-label={t("content.rawAria", { path: "SKILL.md" })} tabIndex={0}>{detail.markdown}</pre>
          : <SkillMarkdown content={detail.markdown} fileLinks={{ baseDir: "", onNavigate: browser.navigate }} />}
      </section>
    }
    files={<SkillHubFiles detail={detail} browser={browser} />}
  />;
}

function SkillHubFiles({ detail, browser }: { detail: MarketplaceDetail; browser: Browser }) {
  const { t } = useTranslation("marketplace");
  const { coordinate, version } = detail;
  const listing = useQuery({
    queryKey: ["marketplace", "files", marketplaceKey(coordinate), version],
    queryFn: () => listMarketplaceFiles(coordinate, version),
    enabled: browser.tab === "files", retry: false, staleTime: Infinity, gcTime: 300_000,
  });
  const path = browser.path ?? "SKILL.md";
  if (browser.tab !== "files") return null;
  return <div className="marketplace-files">
    <div className="marketplace-files-summary">
      <span>{t("skillhubContent.versionFiles", { version })}{listing.data ? t("skillhubContent.fileCount", { num: listing.data.files.length }) : ""}</span>
      <span>{t("skillhubContent.readOnly")}</span>
    </div>
    {listing.isPending ? <p role="status" className="marketplace-file-notice">{t("skillhubContent.loadingFiles")}</p>
      : listing.isError ? <FileError error={listing.error} label={t("skillhubContent.retryList")} retry={() => void listing.refetch()} pending={listing.isFetching} />
      : listing.data?.files.length === 0 ? <p className="marketplace-file-notice">{t("skillhubContent.noFiles")}</p>
      : listing.data ? (
        <BrowserFileLayout browser={browser} files={listing.data.files} path={path}>
          <SkillHubFile key={path} detail={detail} path={path}
            exists={listing.data.files.some((file) => file.path === path)} onNavigate={browser.navigate} />
        </BrowserFileLayout>
      ) : null}
  </div>;
}

function SkillHubFile({ detail, path, exists, onNavigate }: {
  detail: MarketplaceDetail; path: string; exists: boolean; onNavigate: (path: string) => void;
}) {
  const { t } = useTranslation("marketplace");
  const query = useQuery({
    queryKey: ["marketplace", "file", marketplaceKey(detail.coordinate), detail.version, path],
    queryFn: () => readMarketplaceFile(detail.coordinate, detail.version, path),
    enabled: exists, retry: false, staleTime: Infinity, gcTime: 300_000,
  });
  return <VersionedFilePreview source="skillhub" path={path} file={query.data} onNavigate={onNavigate}
    unavailable={!exists ? <p role="status">{t("skillhubContent.missingFile")}</p>
      : query.isPending ? <p role="status">{t("skillhubContent.readingFile")}</p>
      : query.isError ? <FileError error={query.error} label={t("skillhubContent.retryFile")} retry={() => void query.refetch()} pending={query.isFetching} />
      : undefined} />;
}

function FileError({ error, label, retry, pending }: { error: unknown; label: string; retry: () => void; pending: boolean }) {
  const { t } = useTranslation("marketplace");
  const message = asAppError(error)?.message ?? (error instanceof Error ? error.message : t("skillhubContent.fileError"));
  return <div role="alert" className="marketplace-file-notice">
    <p>{message}</p>
    <Button variant="outline" size="sm" disabled={pending} onClick={retry}>{label}</Button>
  </div>;
}
