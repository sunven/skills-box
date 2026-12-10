import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { asAppError, getSkillsShSnapshot } from "../../lib/api";
import { skillsShKey, type SkillsShSkill, type SkillsShSnapshot } from "../../lib/skills-sh";
import { formatBytes, parentDir } from "../../lib/skill-content";
import { Button } from "../ui/button";
import { SkillMarkdown } from "../skill-markdown";
import { BrowserFileLayout, BrowserSession, ContentTabs, type Browser } from "./browser";

export function SkillsShContent({ skill, active }: { skill: SkillsShSkill; active: boolean }) {
  const { t } = useTranslation("marketplace");
  const content = useQuery({
    queryKey: ["marketplace", "skills-sh", "snapshot", skillsShKey(skill.coordinate)],
    queryFn: () => getSkillsShSnapshot(skill.coordinate), enabled: active, retry: false, staleTime: 60_000, gcTime: 300_000,
  });
  return <>
    <div className="marketplace-snapshot-notice">
      <p>{t("skillsShContent.snapshotTitle")}</p>
      <p>{t("skillsShContent.snapshotNote")}</p>
      <Button variant="ghost" size="sm" disabled={content.isFetching} onClick={() => void content.refetch()}>{t("skillsShContent.refresh")}</Button>
    </div>
    {content.isPending ? <p role="status">{t("skillsShContent.loading")}</p> : null}
    {content.isError ? <div role="alert" className="notice">
      <p>{t("skillsShContent.readFailed")}{content.data?.files ? t("skillsShContent.keptLast") : t("skillsShContent.noneYet")}</p>
      <p>{asAppError(content.error)?.message}</p>
      <Button variant="outline" size="sm" onClick={() => void content.refetch()}>{t("skillsShContent.retry")}</Button>
    </div> : null}
    {content.data?.files ? (
      <BrowserSession key={content.dataUpdatedAt} kind="skills-sh">
        {(browser) => <SnapshotContent snapshot={content.data!} browser={browser} />}
      </BrowserSession>
    ) : content.data ? <p className="notice">{t("skillsShContent.noSnapshot")}{skill.gitSource ? t("skillsShContent.gitNote") : ""}</p> : null}
  </>;
}

function SnapshotContent({ snapshot, browser }: { snapshot: SkillsShSnapshot; browser: Browser }) {
  const { t } = useTranslation("marketplace");
  const files = snapshot.files ?? [];
  const path = browser.path ?? "SKILL.md";
  const shownPath = browser.tab === "overview" ? "SKILL.md" : path;
  const file = files.find((file) => file.path === shownPath);
  const markdown = /\.(md|markdown)$/i.test(shownPath);
  const content = (
    <BrowserFileLayout browser={browser} files={files} path={path} showTree={browser.tab === "files"}>
      <div className="marketplace-file-head"><span className="mono">{shownPath}</span><div>
        {file ? <span>{formatBytes(file.sizeBytes)}</span> : null}
        {file?.contents != null && markdown ? (
          <Button variant="ghost" size="sm" aria-pressed={browser.raw} onClick={browser.toggleRaw}>
            {browser.raw ? t("content.showRendered") : t("content.showRaw")}
          </Button>
        ) : null}
      </div></div>
      <div className="marketplace-file-content">
        {!file ? <p role="status">{t("skillsShContent.missingFile")}</p>
          : file.contents === null ? <p>{t("skillsShContent.notPreviewable")}</p>
          : markdown && !browser.raw ? <SkillMarkdown content={file.contents} fileLinks={{ baseDir: parentDir(shownPath), onNavigate: browser.navigate }} />
          : <pre className="content-text" role="region" aria-label={t("content.rawAria", { path: shownPath })} tabIndex={0}>{file.contents}</pre>}
      </div>
    </BrowserFileLayout>
  );
  return <ContentTabs browser={browser} overview={content} files={content} />;
}
