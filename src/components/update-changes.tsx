import { memo, useEffect, useMemo, useState } from "react";
import { formatDateTime } from "../i18n/format";
import { FileWarning, Loader2 } from "lucide-react";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import { shortHash } from "../lib/inventory-view";
import type { AppError } from "../lib/types";
import type {
  ChangeKind,
  UpdateChangeFile,
  UpdateChangePreview,
} from "../lib/types";

const CHANGE_LABELS: Record<ChangeKind, string> = {
  added: "新增",
  modified: "修改",
  removed: "删除",
};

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
  return (
    <button
      type="button"
      className="update-change-file"
      data-selected={selected ? "true" : "false"}
      title={entry.path}
      onClick={() => onSelect(entry.path)}
    >
      <Badge variant={CHANGE_VARIANTS[entry.change]}>
        {CHANGE_LABELS[entry.change]}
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
            <p className="font-medium">正在准备目标内容…</p>
            <p className="mt-0.5">
              会读取目标版本并准备好完整文件；不会写入当前已安装的 skill。
            </p>
          </div>
        </div>
        <div className="flex justify-end gap-2">
          <Button variant="ghost" size="sm" onClick={onCancelPreparation}>
            取消准备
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
            <p className="font-medium">无法准备变更预览</p>
            <p className="mt-0.5">{error.message}</p>
            {error.detail ? (
              <p className="mt-0.5 text-muted-foreground">{error.detail}</p>
            ) : null}
          </div>
        </div>
        <div className="flex justify-end gap-2">
          <Button variant="ghost" size="sm" onClick={onBack}>
            返回确认
          </Button>
          <Button size="sm" onClick={onRetry}>
            重试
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
          <span className="text-muted-foreground">比较方向</span>
          <strong>当前本地内容 → 目标内容</strong>
        </div>
        <div className="kv-row">
          <span className="text-muted-foreground">来源</span>
          <strong className="font-mono">
            {preview.source}
            {preview.reference ? `#${preview.reference}` : ""}
          </strong>
        </div>
        <div className="kv-row">
          <span className="text-muted-foreground">目标版本证据</span>
          <strong data-testid="update-changes-target">{preview.evidence.label}</strong>
        </div>
        <div className="kv-row">
          <span className="text-muted-foreground">目标内容指纹</span>
          <strong className="font-mono" title={preview.targetFingerprint}>
            {shortHash(preview.targetFingerprint, 16)}
          </strong>
        </div>
        <div className="kv-row">
          <span className="text-muted-foreground">生成时间</span>
          <strong>{formatDateTime(preview.generatedAt)}</strong>
        </div>
      </div>

      {preview.stagingCommand ? (
        <div className="notice" data-testid="update-changes-staging">
          <div>
            <p className="font-medium">准备命令（已执行）</p>
            <pre className="batch-command mt-1">
              <code>{preview.stagingCommand}</code>
            </pre>
            <p className="mt-1 text-muted-foreground">
              该命令只下载并暂存目标版本；开始更新时直接从暂存内容发布，不再执行。
            </p>
          </div>
        </div>
      ) : null}

      <div className="update-changes-stats" data-testid="update-changes-stats">
        <span>
          新增 <strong className="num">{stats.added}</strong>
        </span>
        <span>
          修改 <strong className="num">{stats.modified}</strong>
        </span>
        <span>
          删除 <strong className="num">{stats.removed}</strong>
        </span>
        <span className="text-muted-foreground">共 {total} 个文件</span>
      </div>

      {preview.truncated && preview.truncatedNote ? (
        <div className="notice" data-tone="warning" data-testid="update-changes-truncated">
          <FileWarning className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
          <p>{preview.truncatedNote}</p>
        </div>
      ) : null}

      {total === 0 ? (
        <div className="notice" data-testid="update-changes-empty">
          <p>本地内容与目标内容一致，没有文件变化。</p>
        </div>
      ) : (
        <div className="update-changes-body">
          <nav className="update-change-files" aria-label="变更文件">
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
            aria-label="文件差异"
            tabIndex={0}
          >
            {file ? <FileDiff file={file} /> : null}
          </div>
        </div>
      )}

      <p className="text-[12px] leading-relaxed text-muted-foreground">
        成功后写入的受管内容必须与这份目标一致；本地内容或目标变化后会要求重新预览。
      </p>
    </div>
  );
}

function FileDiff({ file }: { file: UpdateChangeFile }) {
  return (
    <div className="space-y-1.5">
      <div className="flex flex-wrap items-center gap-2">
        <Badge variant={CHANGE_VARIANTS[file.change]}>{CHANGE_LABELS[file.change]}</Badge>
        <strong className="font-mono text-[12px]">{file.path}</strong>
        {file.binary ? (
          <Badge variant="muted">二进制 / 无法逐行展示</Badge>
        ) : null}
        {file.lines && file.lines.some((line) => line.kind !== "context" && line.kind !== "skip") ? (
          <span className="text-[12px] text-muted-foreground">
            {file.lines.filter((line) => line.kind === "add").length} 行新增 ·{" "}
            {file.lines.filter((line) => line.kind === "remove").length} 行删除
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
          内容相同或差异无法逐行展示。
        </p>
      ) : null}
    </div>
  );
}

