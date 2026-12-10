import { useMemo, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { SkillFileContent } from "../../lib/types";
import { fileName, formatBytes, parentDir } from "../../lib/skill-content";
import { Button } from "../ui/button";
import { SkillMarkdown } from "../skill-markdown";

type VersionedSource = "skillhub" | "clawhub";

export function VersionedFilePreview({ source, path, file, unavailable, notice, onNavigate }: {
  source: VersionedSource; path: string; file: SkillFileContent | undefined;
  unavailable?: ReactNode; notice?: ReactNode; onNavigate: (path: string) => void;
}) {
  const { t } = useTranslation("marketplace");
  const [raw, setRaw] = useState(false);
  const fileLinks = useMemo(() => ({ baseDir: parentDir(path), onNavigate }), [path, onNavigate]);
  return <>
    <div className="marketplace-file-head">
      <span className="mono" title={path}>{path}</span>
      <div>
        {file ? <span>{formatBytes(file.sizeBytes)}</span> : null}
        {file?.status === "ok" && file.kind === "markdown" ? (
          <Button variant="ghost" size="sm" aria-pressed={raw} onClick={() => setRaw((value) => !value)}>
            {raw ? t("content.showRendered") : t("content.showRaw")}
          </Button>
        ) : null}
      </div>
    </div>
    <div className="marketplace-file-content">
      {unavailable ?? (file ? <>
        {notice}
        <SkillFileBody source={source} file={file} raw={raw} onToggleRaw={() => setRaw((value) => !value)} fileLinks={fileLinks} hideHead />
      </> : null)}
    </div>
  </>;
}

export function SkillFileBody({ source, file, raw, onToggleRaw, fileLinks, hideHead = false }: {
  source: VersionedSource; file: SkillFileContent; raw: boolean; onToggleRaw: () => void;
  fileLinks: { baseDir: string; onNavigate: (path: string) => void }; hideHead?: boolean;
}) {
  const { t } = useTranslation("marketplace");
  if (file.status === "too_large") {
    return <p>
      {source === "clawhub"
        ? t("content.tooLargeMeta", { limit: formatBytes(file.limitBytes), size: formatBytes(file.sizeBytes) })
        : t("content.tooLargePlain", { limit: formatBytes(file.limitBytes), size: formatBytes(file.sizeBytes) })}
    </p>;
  }
  if (file.status === "binary") return <p>{t("content.binary")}</p>;
  if (file.status === "unreadable") return <p role="alert">{file.error ?? t("content.unreadable")}</p>;
  return <>
    {hideHead ? null : (
      <div className="marketplace-detail-reading-tools">
        <span className="mono">{file.path}</span>
        <div>
          <span>{formatBytes(file.sizeBytes)}</span>
          {file.kind === "markdown" ? (
            <Button variant="ghost" size="sm" aria-pressed={raw} onClick={onToggleRaw}>
              {raw ? t("content.showRendered") : t("content.showRaw")}
            </Button>
          ) : null}
        </div>
      </div>
    )}
    {file.kind === "image" && file.dataUrl ? (
      <img src={file.dataUrl} alt={fileName(file.path)} className="content-image" draggable={false} />
    ) : file.kind === "markdown" && !raw ? (
      <SkillMarkdown content={file.content ?? ""} fileLinks={fileLinks} />
    ) : (
      <pre className="content-text" role="region" aria-label={t("content.rawAria", { path: file.path })} tabIndex={0}>{file.content}</pre>
    )}
  </>;
}
