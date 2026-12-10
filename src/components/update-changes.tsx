import { memo, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { formatDateTime } from "../i18n/format";
import { FileWarning, Loader2 } from "lucide-react";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import { shortHash } from "../lib/inventory-view";
import type { LeafKeys } from "../i18n/catalog";
import type { update } from "../i18n/locales/zh-CN/update";
import type { AppError } from "../lib/types";
import type {
  ChangeKind,
  UpdateChangeFile,
  UpdateChangePreview,
} from "../lib/types";

type ChangeLeafKey = Extract<LeafKeys<typeof update>, `changes.${string}`>;

const CHANGE_KEYS = {
  added: "changes.kindAdded",
  modified: "changes.kindModified",
  removed: "changes.kindRemoved",
} as const satisfies Record<ChangeKind, ChangeLeafKey>;

const CHANGE_VARIANTS: Record<ChangeKind, "success" | "warning" | "destructive"> = {
  added: "success",
  modified: "warning",
  removed: "destructive",
};

function selectDefault(files: UpdateChangeFile[]): string | null {
  return (
    files.find((file) => file.path === "SKILL.md")?.path ??
    files[0]?.path ??
    null
  );
}

// The file list can hold thousands of rows; selection must only repaint the
// two affected entries.
const ChangeFileRow = memo(function ChangeFileRow({
  entry,
  selected,
  onSelect,
}: {
  entry: UpdateChangeFile;
  selected: boolean;
  onSelect: (path: string) => void;
}) {
  const { t } = useTranslation("update");
  return (
    <button
      type="button"
      className="update-change-file"
      data-selected={selected ? "true" : "false"}
      title={entry.path}
      onClick={() => onSelect(entry.path)}
    >
      <Badge variant={CHANGE_VARIANTS[entry.change]}>
        {t(CHANGE_KEYS[entry.change])}
      </Badge>
      <span className="update-change-path">{entry.path}</span>
    </button>
  );
});

export function UpdateChangesView({
  preview,
  loading,
  error,
  onRetry,
  onBack,
  onCancelPreparation,
}: {
  preview: UpdateChangePreview | null;
  loading: boolean;
  error: AppError | null;
  onRetry: () => void;
  onBack: () => void;
  onCancelPreparation: () => void;
}) {
  const { t } = useTranslation("update");
  const [selected, setSelected] = useState<string | null>(null);
  useEffect(() => {
    setSelected(preview ? selectDefault(preview.files) : null);
  }, [preview]);

  const file = useMemo(
    () => preview?.files.find((entry) => entry.path === selected) ?? null,
    [preview, selected],
  );

  if (loading) {
    return (
      <div className="update-changes" data-testid="update-changes-loading">
        <div className="notice">
          <Loader2 className="mt-0.5 size-4 shrink-0 animate-spin" aria-hidden="true" />
          <div>
            <p className="font-medium">{t("changes.preparing")}</p>
            <p className="mt-0.5">{t("changes.preparingNote")}</p>
          </div>
        </div>
        <div className="flex justify-end gap-2">
          <Button variant="ghost" size="sm" onClick={onCancelPreparation}>
            {t("changes.cancelPrepare")}
          </Button>
        </div>
      </div>
    );
  }

  if (error) {
    return (
      <div className="update-changes" data-testid="update-changes-error">
        <div className="notice" data-tone="warning">
          <FileWarning className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
          <div>
            <p className="font-medium">{t("changes.prepareFailed")}</p>
            <p className="mt-0.5">{error.message}</p>
            {error.detail ? (
              <p className="mt-0.5 text-muted-foreground">{error.detail}</p>
            ) : null}
          </div>
        </div>
        <div className="flex justify-end gap-2">
          <Button variant="ghost" size="sm" onClick={onBack}>
            {t("dialog.backToConfirm")}
          </Button>
          <Button size="sm" onClick={onRetry}>
            {t("changes.retry")}
          </Button>
        </div>
      </div>
    );
  }

  if (!preview) return null;

  const { stats } = preview;
  const total = stats.added + stats.modified + stats.removed;
  return (
    <div className="update-changes" data-testid="update-changes">
      <div className="panel-well space-y-1" data-testid="update-changes-evidence">
        <div className="kv-row">
          <span className="text-muted-foreground">{t("changes.directionLabel")}</span>
          <strong>{t("changes.direction")}</strong>
        </div>
        <div className="kv-row">
          <span className="text-muted-foreground">{t("dialog.source")}</span>
          <strong className="font-mono">
            {preview.source}
            {preview.reference ? `#${preview.reference}` : ""}
          </strong>
        </div>
        <div className="kv-row">
          <span className="text-muted-foreground">{t("changes.evidenceLabel")}</span>
          <strong data-testid="update-changes-target">{preview.evidence.label}</strong>
        </div>
        <div className="kv-row">
          <span className="text-muted-foreground">{t("changes.fingerprintLabel")}</span>
          <strong className="font-mono" title={preview.targetFingerprint}>
            {shortHash(preview.targetFingerprint, 16)}
          </strong>
        </div>
        <div className="kv-row">
          <span className="text-muted-foreground">{t("changes.generatedLabel")}</span>
          <strong>{formatDateTime(preview.generatedAt)}</strong>
        </div>
      </div>

      {preview.stagingCommand ? (
        <div className="notice" data-testid="update-changes-staging">
          <div>
            <p className="font-medium">{t("changes.commandLabel")}</p>
            <pre className="batch-command mt-1">
              <code>{preview.stagingCommand}</code>
            </pre>
            <p className="mt-1 text-muted-foreground">{t("changes.commandNote")}</p>
          </div>
        </div>
      ) : null}

      <div className="update-changes-stats" data-testid="update-changes-stats">
        <span>
          {t("changes.kindAdded")} <strong className="num">{stats.added}</strong>
        </span>
        <span>
          {t("changes.kindModified")} <strong className="num">{stats.modified}</strong>
        </span>
        <span>
          {t("changes.kindRemoved")} <strong className="num">{stats.removed}</strong>
        </span>
        <span className="text-muted-foreground">{t("changes.totalFiles", { num: total })}</span>
      </div>

      {preview.truncated && preview.truncatedNote ? (
        <div className="notice" data-tone="warning" data-testid="update-changes-truncated">
          <FileWarning className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
          <p>{preview.truncatedNote}</p>
        </div>
      ) : null}

      {total === 0 ? (
        <div className="notice" data-testid="update-changes-empty">
          <p>{t("changes.noChanges")}</p>
        </div>
      ) : (
        <div className="update-changes-body">
          <nav className="update-change-files" aria-label={t("changes.filesAria")}>
            {preview.files.map((entry) => (
              <ChangeFileRow
                key={entry.path}
                entry={entry}
                selected={entry.path === selected}
                onSelect={setSelected}
              />
            ))}
          </nav>
          <div
            className="update-change-detail"
            role="region"
            aria-label={t("changes.diffAria")}
            tabIndex={0}
          >
            {file ? <FileDiff file={file} /> : null}
          </div>
        </div>
      )}

      <p className="text-[12px] leading-relaxed text-muted-foreground">
        {t("changes.publishNote")}
      </p>
    </div>
  );
}

function FileDiff({ file }: { file: UpdateChangeFile }) {
  const { t } = useTranslation("update");
  const addedLines = file.lines?.filter((line) => line.kind === "add").length ?? 0;
  const removedLines = file.lines?.filter((line) => line.kind === "remove").length ?? 0;
  return (
    <div className="space-y-1.5">
      <div className="flex flex-wrap items-center gap-2">
        <Badge variant={CHANGE_VARIANTS[file.change]}>{t(CHANGE_KEYS[file.change])}</Badge>
        <strong className="font-mono text-[12px]">{file.path}</strong>
        {file.binary ? (
          <Badge variant="muted">{t("changes.binaryBadge")}</Badge>
        ) : null}
        {file.lines && file.lines.some((line) => line.kind !== "context" && line.kind !== "skip") ? (
          <span className="text-[12px] text-muted-foreground">
            {t("changes.lineStats", { added: addedLines, removed: removedLines })}
          </span>
        ) : null}
      </div>
      {file.metadata.map((note) => (
        <p key={note} className="text-[12px] text-warning">
          {note}
        </p>
      ))}
      {file.note ? (
        <p className="text-[12px] text-muted-foreground">{file.note}</p>
      ) : null}
      {file.lines && file.lines.length > 0 ? (
        <div className="update-diff" data-testid="update-diff">
          {file.lines.map((line, index) =>
            line.kind === "skip" ? (
              <div key={index} className="update-diff-skip" aria-hidden="true">
                {line.text}
              </div>
            ) : (
              <div key={index} className="update-diff-row" data-kind={line.kind}>
                <span className="update-diff-line-num">
                  {line.oldLine ?? ""}
                </span>
                <span className="update-diff-line-num">
                  {line.newLine ?? ""}
                </span>
                <span className="update-diff-marker" aria-hidden="true">
                  {line.kind === "add" ? "+" : line.kind === "remove" ? "-" : " "}
                </span>
                <code className="update-diff-text">{line.text || " "}</code>
              </div>
            ),
          )}
        </div>
      ) : null}
      {file.lines === null && !file.note && file.metadata.length === 0 ? (
        <p className="text-[12px] text-muted-foreground">
          {t("changes.sameContent")}
        </p>
      ) : null}
    </div>
  );
}
