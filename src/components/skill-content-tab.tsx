import { useTranslation } from "react-i18next";
import {
  memo,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  useQueryClient,
  type UseQueryResult,
} from "@tanstack/react-query";
import {
  AlertTriangle,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  File,
  FileText,
  Folder,
  FolderOpen,
  Image as ImageIcon,
  Link2,
  Loader2,
  RefreshCw,
} from "lucide-react";
import { Button } from "./ui/button";
import { SkillMarkdown } from "./skill-markdown";
import {
  asAppError,
  fallbackError,
  openSkillFile,
  openSkillFolder,
} from "../lib/api";
import {
  fileName,
  formatBytes,
  isImagePath,
  parentDir,
} from "../lib/skill-content";
import {
  useSkillDirQuery,
  useSkillFileQuery,
  skillDirQueryPrefix,
  skillFileQueryPrefix,
} from "../hooks/use-skill-content";
import { skillQueryKey } from "../hooks/use-skill-detail";
import type {
  AppError,
  ScopeId,
  SkillDirEntry,
  SkillDirListing,
  SkillFileContent,
} from "../lib/types";
import { cn } from "../lib/utils";

interface SkillContentTabProps {
  scope: ScopeId;
  skillId: string;
  frontmatterWarning: boolean;
}

type DetailView = "rendered" | "raw";
type ContentAction = "folder" | "file";

export const SkillContentTab = memo(function SkillContentTab({
  scope,
  skillId,
  frontmatterWarning,
}: SkillContentTabProps) {
  const { t } = useTranslation("detail");
  const queryClient = useQueryClient();
  const [selectedPath, setSelectedPath] = useState<string | null>(null);
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  const [view, setView] = useState<DetailView>("rendered");
  const [pendingAction, setPendingAction] = useState<ContentAction | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [actionError, setActionError] = useState<AppError | null>(
    null,
  );
  const actionErrorRef = useRef<HTMLDivElement>(null);
  const rootQuery = useSkillDirQuery(scope, skillId, "");

  useEffect(() => {
    if (selectedPath !== null) return;
    const entries = rootQuery.data?.entries;
    if (!entries) return;
    const defaultEntry = entries.find(
      (entry) => entry.path === "SKILL.md" && entry.kind === "file",
    );
    if (defaultEntry) setSelectedPath("SKILL.md");
  }, [rootQuery.data, selectedPath]);

  useEffect(() => {
    if (actionError) actionErrorRef.current?.focus();
  }, [actionError]);

  const navigateTo = useCallback((path: string) => {
    setSelectedPath(path);
    setExpanded((previous) => {
      const next = new Set(previous);
      const parts = path.split("/");
      for (let index = 1; index < parts.length; index += 1) {
        next.add(parts.slice(0, index).join("/"));
      }
      return next;
    });
  }, []);

  const toggleDir = useCallback((path: string) => {
    setExpanded((previous) => {
      const next = new Set(previous);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  }, []);

  const refresh = async () => {
    setRefreshing(true);
    setActionError(null);
    try {
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: skillQueryKey(scope, skillId) }),
        queryClient.invalidateQueries({
          queryKey: skillDirQueryPrefix(scope, skillId),
        }),
        queryClient.invalidateQueries({
          queryKey: skillFileQueryPrefix(scope, skillId),
        }),
      ]);
    } finally {
      setRefreshing(false);
    }
  };

  const runOpen = async (kind: ContentAction) => {
    if (kind === "file" && selectedPath === null) return;
    setActionError(null);
    setPendingAction(kind);
    try {
      if (kind === "folder") await openSkillFolder(skillId, scope);
      else await openSkillFile(skillId, selectedPath as string, scope);
    } catch (error) {
      setActionError(asAppError(error) ?? fallbackError(t("content.unknownError")));
    } finally {
      setPendingAction(null);
    }
  };

  return (
    <div className="content-tab">
      <div className="content-toolbar" data-testid="content-toolbar">
        <Button
          variant="ghost"
          size="sm"
          className="h-7 px-2 text-[12px]"
          onClick={() => void refresh()}
          disabled={refreshing}
          aria-busy={refreshing}
        >
          <RefreshCw
            className={cn("size-4", refreshing && "animate-spin")}
            aria-hidden="true"
          />
          {t("content.refresh")}
        </Button>
        <span className="flex-1" />
        <Button
          variant="outline"
          size="sm"
          disabled={pendingAction !== null}
          onClick={() => void runOpen("folder")}
        >
          {pendingAction === "folder" ? (
            <Loader2 className="animate-spin" aria-hidden="true" />
          ) : (
            <FolderOpen aria-hidden="true" />
          )}
          {t("content.revealFinder")}
        </Button>
        <Button
          variant="outline"
          size="sm"
          disabled={selectedPath === null || pendingAction !== null}
          onClick={() => void runOpen("file")}
        >
          {pendingAction === "file" ? (
            <Loader2 className="animate-spin" aria-hidden="true" />
          ) : (
            <FileText aria-hidden="true" />
          )}
          {t("content.openDefault")}
        </Button>
      </div>

      {actionError ? (
        <div
          ref={actionErrorRef}
          role="alert"
          tabIndex={-1}
          className="content-alert notice"
          data-tone="negative"
        >
          <div>
            {actionError.message}
            {actionError.detail ? ` · ${actionError.detail}` : ""}
            {actionError.hint ? ` ${actionError.hint}` : ""}
          </div>
        </div>
      ) : null}

      <div className="content-body">
        <nav className="content-tree" aria-label={t("content.treeAria")}>
          {rootQuery.data ? (
            <p
              className="content-tree-root mono"
              title={rootQuery.data.displayPath}
            >
              {rootQuery.data.displayPath}
            </p>
          ) : null}
          <SkillTree
            scope={scope}
            skillId={skillId}
            rootQuery={rootQuery}
            selectedPath={selectedPath}
            expanded={expanded}
            onToggleDir={toggleDir}
            onSelectFile={setSelectedPath}
          />
        </nav>
        <div className="content-preview">
          <SkillFilePreview
            scope={scope}
            skillId={skillId}
            path={selectedPath}
            view={view}
            onViewChange={setView}
            frontmatterWarning={frontmatterWarning}
            onNavigate={navigateTo}
            onOpenFile={() => void runOpen("file")}
            openingFile={pendingAction === "file"}
          />
        </div>
      </div>
    </div>
  );
});

function SkillTree({
  scope,
  skillId,
  rootQuery,
  selectedPath,
  expanded,
  onToggleDir,
  onSelectFile,
}: {
  scope: ScopeId;
  skillId: string;
  rootQuery: UseQueryResult<SkillDirListing, Error>;
  selectedPath: string | null;
  expanded: Set<string>;
  onToggleDir: (path: string) => void;
  onSelectFile: (path: string) => void;
}) {
  const { t } = useTranslation("detail");
  if (rootQuery.isPending) {
    return <TreeState loading text={t("content.loadingDir")} />;
  }
  if (rootQuery.error) {
    return (
      <TreeState
        error={asAppError(rootQuery.error) ?? fallbackError(t("content.dirReadFailed"))}
        onRetry={() => void rootQuery.refetch()}
      />
    );
  }
  const listing = rootQuery.data;
  if (!listing) return null;
  if (listing.entries.length === 0) {
    return <p className="content-tree-note">{t("content.emptyDirNote")}</p>;
  }
  return (
    <>
      <ul className="tree-list">
        {listing.entries.map((entry) => (
          <SkillTreeEntry
            key={entry.path}
            entry={entry}
            depth={0}
            scope={scope}
            skillId={skillId}
            selectedPath={selectedPath}
            expanded={expanded}
            onToggleDir={onToggleDir}
            onSelectFile={onSelectFile}
          />
        ))}
      </ul>
      {listing.truncated ? (
        <p className="content-tree-note">
          {t("content.maxEntries", { num: listing.maxEntries })}
        </p>
      ) : null}
    </>
  );
}

function SkillTreeEntry({
  entry,
  depth,
  scope,
  skillId,
  selectedPath,
  expanded,
  onToggleDir,
  onSelectFile,
}: {
  entry: SkillDirEntry;
  depth: number;
  scope: ScopeId;
  skillId: string;
  selectedPath: string | null;
  expanded: Set<string>;
  onToggleDir: (path: string) => void;
  onSelectFile: (path: string) => void;
}) {
  const { t } = useTranslation("detail");
  if (entry.kind === "dir") {
    return (
      <SkillTreeDir
        entry={entry}
        depth={depth}
        scope={scope}
        skillId={skillId}
        selectedPath={selectedPath}
        expanded={expanded}
        onToggleDir={onToggleDir}
        onSelectFile={onSelectFile}
      />
    );
  }
  const disabled = entry.kind === "broken" || entry.kind === "outside";
  const selected = entry.path === selectedPath;
  const Icon = entry.markdown
    ? FileText
    : isImagePath(entry.name)
      ? ImageIcon
      : File;
  const title = disabled
    ? entry.kind === "broken"
      ? t("content.symlinkMissing")
      : t("content.symlinkOutside")
    : entry.path;
  return (
    <li>
      <button
        type="button"
        data-testid="tree-row"
        data-path={entry.path}
        className="tree-row"
        data-selected={selected ? "true" : "false"}
        data-disabled={disabled ? "true" : "false"}
        style={{ paddingLeft: 8 + depth * 12 }}
        disabled={disabled}
        title={title}
        aria-current={selected ? "true" : undefined}
        onClick={() => onSelectFile(entry.path)}
      >
        <span className="tree-chevron" aria-hidden="true" />
        <Icon className="tree-icon" aria-hidden="true" />
        <span className="tree-name">{entry.name}</span>
        {entry.symlink ? (
          <>
            <Link2 className="tree-link" aria-hidden="true" />
            <span className="sr-only">{t("content.symlinkSr")}</span>
          </>
        ) : null}
        {entry.sizeBytes !== null ? (
          <span className="tree-size">{formatBytes(entry.sizeBytes)}</span>
        ) : null}
      </button>
    </li>
  );
}

function SkillTreeDir({
  entry,
  depth,
  scope,
  skillId,
  selectedPath,
  expanded,
  onToggleDir,
  onSelectFile,
}: {
  entry: SkillDirEntry;
  depth: number;
  scope: ScopeId;
  skillId: string;
  selectedPath: string | null;
  expanded: Set<string>;
  onToggleDir: (path: string) => void;
  onSelectFile: (path: string) => void;
}) {
  const isOpen = expanded.has(entry.path);
  const listing = useSkillDirQuery(scope, skillId, entry.path, isOpen);
  const expandable = entry.expandable || isOpen;
  const { t } = useTranslation("detail");
  return (
    <li>
      <button
        type="button"
        data-testid="tree-row"
        data-path={entry.path}
        className="tree-row"
        data-selected="false"
        style={{ paddingLeft: 8 + depth * 12 }}
        aria-expanded={expandable ? isOpen : undefined}
        aria-disabled={expandable ? undefined : true}
        disabled={!expandable}
        title={expandable ? entry.path : t("content.maxDepthTitle")}
        onClick={() => {
          if (expandable) onToggleDir(entry.path);
        }}
      >
        {expandable ? (
          isOpen ? (
            <ChevronDown className="tree-chevron" aria-hidden="true" />
          ) : (
            <ChevronRight className="tree-chevron" aria-hidden="true" />
          )
        ) : (
          <span className="tree-chevron" aria-hidden="true" />
        )}
        {isOpen ? (
          <FolderOpen className="tree-icon" aria-hidden="true" />
        ) : (
          <Folder className="tree-icon" aria-hidden="true" />
        )}
        <span className="tree-name">{entry.name}</span>
        {entry.symlink ? (
          <>
            <Link2 className="tree-link" aria-hidden="true" />
            <span className="sr-only">{t("content.symlinkSr")}</span>
          </>
        ) : null}
      </button>
      {isOpen ? (
        listing.isPending ? (
          <TreeState loading indent={depth + 1} text={t("content.reading")} />
        ) : listing.error ? (
          <TreeState
            indent={depth + 1}
            error={
              asAppError(listing.error) ?? fallbackError(t("content.subdirReadFailed"))
            }
            onRetry={() => void listing.refetch()}
          />
        ) : listing.data ? (
          listing.data.entries.length === 0 ? (
            <p
              className="content-tree-note"
              style={{ paddingLeft: 8 + (depth + 1) * 12 + 24 }}
            >
              {t("content.emptyDir")}
            </p>
          ) : (
            <>
              <ul className="tree-list">
                {listing.data.entries.map((child) => (
                  <SkillTreeEntry
                    key={child.path}
                    entry={child}
                    depth={depth + 1}
                    scope={scope}
                    skillId={skillId}
                    selectedPath={selectedPath}
                    expanded={expanded}
                    onToggleDir={onToggleDir}
                    onSelectFile={onSelectFile}
                  />
                ))}
              </ul>
              {listing.data.truncated ? (
                <p
                  className="content-tree-note"
                  style={{ paddingLeft: 8 + (depth + 1) * 12 + 24 }}
                >
                  {t("content.maxEntries", { num: listing.data.maxEntries })}
                </p>
              ) : null}
            </>
          )
        ) : null
      ) : null}
    </li>
  );
}

function TreeState({
  loading,
  text,
  error,
  onRetry,
  indent = 0,
}: {
  loading?: boolean;
  text?: string;
  error?: AppError | null;
  onRetry?: () => void;
  indent?: number;
}) {
  const { t } = useTranslation("detail");
  if (loading) {
    return (
      <p
        className="content-tree-note inline-flex items-center gap-1.5"
        style={{ paddingLeft: 8 + indent * 12 + 24 }}
      >
        <Loader2 className="size-4 animate-spin" aria-hidden="true" />
        {text}
      </p>
    );
  }
  return (
    <div
      className="content-tree-note"
      style={{ paddingLeft: 8 + indent * 12 + 24 }}
    >
      <p className="text-destructive">{error?.message ?? t("content.readFailed")}</p>
      {error?.hint ? <p>{error.hint}</p> : null}
      {onRetry ? (
        <button
          type="button"
          className="text-primary underline underline-offset-2 hover:text-primary/80"
          onClick={onRetry}
        >
          {t("content.retry")}
        </button>
      ) : null}
    </div>
  );
}

function SkillFilePreview({
  scope,
  skillId,
  path,
  view,
  onViewChange,
  frontmatterWarning,
  onNavigate,
  onOpenFile,
  openingFile,
}: {
  scope: ScopeId;
  skillId: string;
  path: string | null;
  view: DetailView;
  onViewChange: (view: DetailView) => void;
  frontmatterWarning: boolean;
  onNavigate: (path: string) => void;
  onOpenFile: () => void;
  openingFile: boolean;
}) {
  const { t } = useTranslation("detail");
  const query = useSkillFileQuery(scope, skillId, path);
  const [copiedPath, setCopiedPath] = useState<string | null>(null);

  if (path === null) {
    return (
      <div className="content-empty">
        <FileText className="size-5" aria-hidden="true" />
        <p>{t("content.pickFile")}</p>
        <p className="text-[12px]">
          {t("content.readOnlyNote")}
        </p>
      </div>
    );
  }

  const data = query.data;
  const copied = copiedPath === path;
  const copyPath = async () => {
    try {
      await navigator.clipboard.writeText(path);
      setCopiedPath(path);
      window.setTimeout(() => {
        setCopiedPath((current) => (current === path ? null : current));
      }, 1500);
    } catch {
      // Clipboard access is best-effort; the path is visible above.
    }
  };

  return (
    <>
      <div className="content-preview-head">
        <div className="content-preview-path">
          <span
            className="mono"
            title={path}
            data-testid="content-preview-path"
          >
            {path}
          </span>
          <Button
            variant="ghost"
            size="icon"
            className="size-6"
            aria-label={copied ? t("content.copyPathDone") : t("content.copyPath")}
            title={copied ? t("content.copied") : t("content.copyPath")}
            onClick={() => void copyPath()}
          >
            {copied ? (
              <Check className="size-4" aria-hidden="true" />
            ) : (
              <Copy className="size-4" aria-hidden="true" />
            )}
          </Button>
        </div>
        <div className="content-preview-meta">
          {data ? <span>{formatBytes(data.sizeBytes)}</span> : null}
          {data?.kind === "markdown" && data.status === "ok" ? (
            <div
              role="group"
              aria-label={t("content.mdViewAria")}
              className="flex items-center gap-1"
            >
              <Button
                size="sm"
                variant={view === "rendered" ? "default" : "ghost"}
                aria-pressed={view === "rendered"}
                className="h-7 px-2 text-[12px]"
                onClick={() => onViewChange("rendered")}
              >
                {t("content.rendered")}
              </Button>
              <Button
                size="sm"
                variant={view === "raw" ? "default" : "ghost"}
                aria-pressed={view === "raw"}
                className="h-7 px-2 text-[12px]"
                onClick={() => onViewChange("raw")}
              >
                {t("content.raw")}
              </Button>
            </div>
          ) : null}
        </div>
      </div>

      <div className="content-preview-body">
        {query.isPending ? (
          <p
            role="status"
            className="inline-flex items-center gap-1.5 text-[12px] text-muted-foreground"
          >
            <Loader2 className="size-4 animate-spin" aria-hidden="true" />
            {t("content.readingFile")}
          </p>
        ) : query.error ? (
          <div role="alert" className="notice" data-tone="negative">
            <div>
              <p className="font-medium">{t("content.fileReadFailed")}</p>
              <p className="mt-0.5">
                {asAppError(query.error)?.message ?? t("content.unknownError")}
              </p>
              <Button
                variant="outline"
                size="sm"
                className="mt-2"
                onClick={() => void query.refetch()}
                disabled={query.isFetching}
              >
                {t("content.retryRead")}
              </Button>
            </div>
          </div>
        ) : data ? (
          <FileBody
            data={data}
            scope={scope}
            skillId={skillId}
            path={path}
            view={view}
            frontmatterWarning={frontmatterWarning}
            baseDir={parentDir(path)}
            onNavigate={onNavigate}
            onRetry={() => void query.refetch()}
            onOpenFile={onOpenFile}
            openingFile={openingFile}
          />
        ) : null}
      </div>
    </>
  );
}

function FileBody({
  data,
  scope,
  skillId,
  path,
  view,
  frontmatterWarning,
  baseDir,
  onNavigate,
  onRetry,
  onOpenFile,
  openingFile,
}: {
  data: SkillFileContent;
  scope: ScopeId;
  skillId: string;
  path: string;
  view: DetailView;
  frontmatterWarning: boolean;
  baseDir: string;
  onNavigate: (path: string) => void;
  onRetry: () => void;
  onOpenFile: () => void;
  openingFile: boolean;
}) {
  const { t } = useTranslation("detail");
  const internalLinks = useMemo(
    () => ({ scope, skillId, baseDir, onNavigate }),
    [scope, skillId, baseDir, onNavigate],
  );

  if (data.status === "too_large") {
    return (
      <FileState
        tone="warning"
        title={t("content.tooLargeTitle", { limit: formatBytes(data.limitBytes) })}
        detail={t("content.tooLargeDetail", { size: formatBytes(data.sizeBytes) })}
        onOpenFile={onOpenFile}
        openingFile={openingFile}
      />
    );
  }
  if (data.status === "binary") {
    return (
      <FileState
        tone="warning"
        title={t("content.notUtf8Title")}
        detail={t("content.notUtf8Detail", { size: formatBytes(data.sizeBytes) })}
        onOpenFile={onOpenFile}
        openingFile={openingFile}
      />
    );
  }
  if (data.status === "unreadable") {
    return (
      <div role="alert" className="notice" data-tone="negative">
        <div>
          <p className="font-medium">{t("content.cannotRead")}</p>
          <p className="mt-0.5">{data.error ?? t("content.unknownError")}</p>
          <div className="mt-2 flex flex-wrap gap-2">
            <Button variant="outline" size="sm" onClick={onRetry}>
              {t("content.retryRead")}
            </Button>
            <Button
              variant="outline"
              size="sm"
              disabled={openingFile}
              onClick={onOpenFile}
            >
              {t("content.openDefault")}
            </Button>
          </div>
        </div>
      </div>
    );
  }

  if (data.kind === "image") {
    return data.dataUrl ? (
      <img
        data-testid="skill-file-image"
        src={data.dataUrl}
        alt={fileName(path)}
        className="content-image"
        draggable={false}
      />
    ) : (
      <FileState
        tone="warning"
        title={t("content.imageNotLoaded")}
        detail={t("content.imageDataMissing")}
        onOpenFile={onOpenFile}
        openingFile={openingFile}
      />
    );
  }

  const content = data.content ?? "";
  if (data.kind === "markdown") {
    return (
      <>
        {frontmatterWarning && path === "SKILL.md" ? (
          <div className="notice mb-2" data-tone="warning">
            {t("content.frontmatterNote")}
          </div>
        ) : null}
        {view === "raw" ? (
          <pre data-testid="skill-file-raw" className="content-text">
            {content}
          </pre>
        ) : (
          <SkillMarkdown content={content} internalLinks={internalLinks} />
        )}
      </>
    );
  }

  return (
    <pre data-testid="skill-file-text" className="content-text">
      {content}
    </pre>
  );
}

function FileState({
  tone,
  title,
  detail,
  onOpenFile,
  openingFile,
}: {
  tone: "warning";
  title: string;
  detail: string;
  onOpenFile: () => void;
  openingFile: boolean;
}) {
  const { t } = useTranslation("detail");
  return (
    <div className="notice" data-tone={tone}>
      <div>
        <p className="font-medium">{title}</p>
        <p className="mt-0.5">{detail}</p>
        <Button
          variant="outline"
          size="sm"
          className="mt-2"
          disabled={openingFile}
          onClick={onOpenFile}
        >
          <AlertTriangle className="size-4" aria-hidden="true" />
          {t("content.openDefault")}
        </Button>
      </div>
    </div>
  );
}
