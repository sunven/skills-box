import { PackLinks } from "./expert-pack-context";
import { useTranslation } from "react-i18next";
import {
  Activity,
  lazy,
  memo,
  Suspense,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import {
  ArrowUpCircle,
  Copy,
  Link2,
  Loader2,
  RefreshCw,
  Trash2,
  Unlink,
  X,
} from "lucide-react";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import { AttachDialog } from "./attach-dialog";
import { SkillAutoUpdateControl } from "./skill-auto-update-control";
import { DetachDialog } from "./detach-dialog";
import { asAppError, detachAgent } from "../lib/api";
import { isMarketplaceRecordSource } from "../lib/marketplace";
import { agentInitials } from "../lib/agent-style";
import { agentLogoUrl } from "../lib/agent-logos";
import { promiseDriver, useMutation } from "../lib/mutation";
import type {
  AgentAttachment,
  DetachResult,
  InventoryAgent,
  InventorySkill,
  ScopeId,
  SkillDetail,
} from "../lib/types";
import {
  ATTACHMENT_KEYS,
  UPDATE_STATE_KEYS,
  formatUpdatedAt,
  shortHash,
} from "../lib/inventory-view";
import { formatEpochDateTime, formatEpochMs } from "../i18n/format";
import type { UpdateViewSkill } from "../lib/types";
import { UpdateStatus } from "./update-status";
import { useSkillDetailQuery } from "../hooks/use-skill-detail";
import { selectDetailView } from "../lib/detail-view";
import { cn } from "../lib/utils";

// Load the Markdown stack when the content tab is first opened.
const SkillContentTab = lazy(() =>
  import("./skill-content-tab").then((module) => ({
    default: module.SkillContentTab,
  })),
);

const NO_AGENTS: InventoryAgent[] = [];

const localModificationKey = (m: InventorySkill["localModification"]) =>
  m === "clean"
    ? ("localModification.clean" as const)
    : m === "modified"
      ? ("localModification.modified" as const)
      : ("localModification.unknown" as const);

interface DetailPaneProps {
  scope: ScopeId;
  skill: UpdateViewSkill;
  entry?: DetailEntry | null;
  agents?: InventoryAgent[];
  /** Unavailable/error scope: every attachment mutation is disabled. */
  actionsDisabled?: boolean;
  checkingUpdates?: boolean;
  onCheckUpdates?: (skillIds: string[]) => void;
  onUpdate?: (skillName: string) => void;
  onUninstall?: (skillName: string) => void;
  onCopyToGlobal?: (skillId: string) => void;
  onClose: () => void;
}

type DetailTab = "content" | "actions";

export interface DetailEntry {
  destination: "actions" | "content" | "attachments";
}

function MetaRow({
  label,
  mono,
  children,
}: {
  label: string;
  mono?: boolean;
  children: ReactNode;
}) {
  return (
    <>
      <dt>{label}</dt>
      <dd className={cn(mono && "mono")}>{children}</dd>
    </>
  );
}

function HashValue({ hash }: { hash: string }) {
  const { t } = useTranslation("detail");
  const [expandedHash, setExpandedHash] = useState<string | null>(null);
  const expanded = expandedHash === hash;
  return (
    <span className="inline-flex flex-wrap items-center gap-1.5">
      <code className="mono break-all">
        {expanded ? hash : shortHash(hash)}
      </code>
      {hash.length > 12 ? (
        <button
          type="button"
          className="text-[12px] text-muted-foreground underline underline-offset-2 hover:text-foreground"
          aria-label={expanded ? t("hash.collapseAria") : t("hash.expandAria")}
          onClick={() => setExpandedHash(expanded ? null : hash)}
        >
          {expanded ? t("collapse") : t("hash.full")}
        </button>
      ) : null}
    </span>
  );
}

const DESCRIPTION_COLLAPSE_LENGTH = 200;

function ClampedDescription({ text }: { text: string }) {
  const { t } = useTranslation("detail");
  const [expandedText, setExpandedText] = useState<string | null>(null);
  const [overflowing, setOverflowing] = useState(false);
  const textRef = useRef<HTMLParagraphElement>(null);
  const measureRef = useRef<HTMLSpanElement>(null);
  const expanded = expandedText === text;

  useEffect(() => {
    const element = textRef.current;
    const measure = measureRef.current;
    if (!element || !measure) return;
    const update = () => {
      const clampedHeight = element.clientHeight;
      const fullHeight = measure.clientHeight;
      const measured =
        clampedHeight > 0 && fullHeight > 0
          ? fullHeight > clampedHeight + 1
          : text.length > DESCRIPTION_COLLAPSE_LENGTH;
      setOverflowing(measured);
    };
    update();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(update);
    observer.observe(element);
    observer.observe(measure);
    return () => observer.disconnect();
  }, [expanded, text]);

  return (
    <div className="detail-desc-wrap">
      <p
        ref={textRef}
        className="detail-desc"
        data-testid="detail-description"
        data-expanded={expanded ? "true" : "false"}
      >
        {text}
      </p>
      <span
        ref={measureRef}
        className="detail-desc-measure"
        aria-hidden="true"
      >
        {text}
      </span>
      {overflowing || expanded ? (
        <button
          type="button"
          className="detail-desc-toggle"
          aria-expanded={expanded}
          onClick={() => setExpandedText(expanded ? null : text)}
        >
          {expanded ? t("collapse") : t("expand")}
        </button>
      ) : null}
    </div>
  );
}

function AgentAttachmentRow({
  attachment,
  onDetach,
  disabled = false,
}: {
  attachment: SkillDetail["attachments"][number];
  onDetach: (attachment: AgentAttachment) => void;
  disabled?: boolean;
}) {
  const { t } = useTranslation("attachment");
  const broken = attachment.mode === "broken";
  const logo = agentLogoUrl(attachment.agentId);
  return (
    <li
      data-testid="detail-agent-row"
      className="attach-row"
      data-broken={broken ? "true" : "false"}
    >
      <span className="agent-token" aria-hidden="true">
        {logo ? (
          <img
            src={logo}
            alt=""
            draggable={false}
            className="agent-token-logo"
          />
        ) : (
          agentInitials(attachment.agentName)
        )}
      </span>
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-baseline gap-x-2 gap-y-1">
          <span className="attach-name">{attachment.agentName}</span>
          <span className="attach-mode">
            {t(ATTACHMENT_KEYS[attachment.mode])}
          </span>
        </div>
        <p className="attach-path" title={attachment.path}>
          {attachment.path}
        </p>
        {broken ? (
          <p className="mt-1 text-[12px] text-destructive">
            {t("row.brokenNote")}
          </p>
        ) : null}
        {attachment.mode === "native" ? (
          <p className="mt-1 text-[12px] text-muted-foreground">
            {t("row.nativeNote")}
          </p>
        ) : null}
      </div>
      {attachment.detachable ? (
        <Button
          variant="ghost"
          size="sm"
          className="ml-auto h-7 shrink-0 px-2 text-[12px]"
          aria-label={t("row.detachAria", { name: attachment.agentName })}
          disabled={disabled}
          onClick={() => onDetach(attachment)}
        >
          <Unlink aria-hidden="true" />
          {t("row.detach")}
        </Button>
      ) : null}
    </li>
  );
}

export const DetailPane = memo(function DetailPane({
  scope,
  skill,
  entry = null,
  agents = NO_AGENTS,
  actionsDisabled = false,
  checkingUpdates = false,
  onCheckUpdates,
  onUpdate,
  onUninstall,
  onCopyToGlobal,
  onClose,
}: DetailPaneProps) {
  const { t } = useTranslation("detail");
  const { t: tUpdate } = useTranslation("update");
  const skillId = skill.id;
  const query = useSkillDetailQuery(scope, skillId);
  const detail = query.data ?? null;
  const [tab, setTab] = useState<DetailTab>(entry?.destination === "content" ? "content" : "actions");
  const [contentVisited, setContentVisited] = useState(entry?.destination === "content");
  const [detachTarget, setDetachTarget] = useState<AgentAttachment | null>(null);
  const [detachNotice, setDetachNotice] = useState<DetachResult | null>(null);
  const [attachOpen, setAttachOpen] = useState(false);
  const closeRef = useRef<HTMLButtonElement>(null);
  const attachmentsRef = useRef<HTMLElement>(null);
  const detailError = asAppError(query.error);
  const detachMutation = useMutation({
    action: "detach",
    scope,
    skillId,
    fallbackFailure: t("error.detachFailed"),
    fallbackStart: t("error.detachFailed"),
  });

  // Selecting another skill restarts the drawer UI. Adjusting state during
  // rendering avoids an extra commit that would flash the previous skill's
  // tab/dialog state.
  const [activeSkillId, setActiveSkillId] = useState(skillId);
  const [activeEntry, setActiveEntry] = useState(entry);
  if (activeSkillId !== skillId) {
    setActiveSkillId(skillId);
    setTab("actions");
    setContentVisited(false);
    setDetachTarget(null);
    setDetachNotice(null);
    setAttachOpen(false);
  }
  if (activeEntry !== entry) {
    setActiveEntry(entry);
    setTab(entry?.destination === "content" ? "content" : "actions");
    if (entry?.destination === "content") setContentVisited(true);
  }

  useEffect(() => {
    detachMutation.reset();
  }, [skillId, detachMutation.reset]);

  useEffect(() => {
    const previousFocus = document.activeElement as HTMLElement | null;
    closeRef.current?.focus({ preventScroll: true });
    return () => previousFocus?.focus({ preventScroll: true });
  }, []);

  useEffect(() => {
    if (entry?.destination === "attachments") {
      attachmentsRef.current?.scrollIntoView?.({ block: "start" });
      attachmentsRef.current?.focus({ preventScroll: true });
    }
  }, [entry]);

  useEffect(() => {
    const handleKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      // A stacked confirmation dialog owns Escape while it is open.
      if (document.querySelector(".modal-overlay")) return;
      event.preventDefault();
      onClose();
    };
    document.addEventListener("keydown", handleKeyDown);
    return () => document.removeEventListener("keydown", handleKeyDown);
  }, [onClose]);

  const detailView = useMemo(
    () => selectDetailView(skill, detail, agents),
    [skill, detail, agents],
  );
  const {
    management,
    update,
    updateResult: updateInfo,
    localModification,
    attachments,
    warnings,
    broken,
    unattached,
    attachableAgents,
    localWarning,
    frontmatterWarning,
  } = detailView;
  const directoryLabel =
    management === "copy_only" ? t("meta.agentPath") : t("meta.canonicalPath");

  const openDetach = (attachment: AgentAttachment) => {
    detachMutation.reset();
    setDetachTarget(attachment);
  };

  const confirmDetach = async () => {
    const target = detachTarget;
    if (!target || actionsDisabled) return;
    await detachMutation.start(
      promiseDriver({
        total: 0,
        message: t("progress.detaching", { name: target.agentName }),
        indeterminate: true,
        run: async () => {
          const detached = await detachAgent(
            skill.id,
            target.agentId,
            scope,
          );
          setDetachNotice(detached);
          setDetachTarget(null);
          return {
            rows: [
              {
                name: detached.agentName,
                status: "success" as const,
                statusKey: "row.detached",
              },
            ],
            backupPath: detached.backupPath,
          };
        },
      }),
    );
  };

  const selectTab = (next: DetailTab) => {
    setTab(next);
    if (next === "content") setContentVisited(true);
  };

  const handleTabKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    event.preventDefault();
    const next: DetailTab = tab === "content" ? "actions" : "content";
    selectTab(next);
    document.getElementById(`detail-tab-${next}`)?.focus();
  };

  const sourceLabel = detail?.source ?? skill.source;
  const sourceTypeLabel =
    detail?.sourceType === "github"
      ? t("sourceType.github")
      : detail?.sourceType
        ? ` · ${detail.sourceType}`
        : "";
  const hasAlerts =
    query.isPending || Boolean(detailError) || detailView.hasAlerts;

  return (
    <>
      <div
        className="detail-scrim"
        data-testid="detail-scrim"
        aria-hidden="true"
        onClick={onClose}
      />
      <aside
        aria-label={t("title")}
        aria-busy={query.isPending}
        data-testid="detail-drawer"
        className="detail-pane"
      >
        <div className="detail-head">
          <h2 className="sr-only">{t("title")}</h2>
          <Button
            ref={closeRef}
            variant="ghost"
            size="icon"
            className="detail-close size-7"
            aria-label={t("close")}
            onClick={onClose}
          >
            <X className="size-4" aria-hidden="true" />
          </Button>
          <div className="detail-heading">
            <div className="detail-title-line">
              <h2 className="detail-title">{detailView.name}</h2><PackLinks name={detailView.name} />
              <UpdateStatus
                skill={{ ...skill, updateResult: updateInfo ?? undefined }}
                testId="detail-update-badge"
              />
              {management === "copy_only" ? (
                <span className="skill-note">{t("management.copyOnly")}</span>
              ) : null}
              {management === "unmanaged" ? (
                <span className="skill-note" data-tone="warning">
                  {t("management.unmanaged")}
                </span>
              ) : null}
              {localWarning ? (
                <span
                  className="skill-note"
                  data-tone={
                    localModification === "modified" ? "warning" : undefined
                  }
                  title={
                    localModification === "modified"
                      ? t("warn.modifiedTitle")
                      : t("warn.unknownTitle")
                  }
                >
                  {tUpdate(localModificationKey(localModification))}
                </span>
              ) : null}
              {unattached ? <span className="skill-note">{t("unattached")}</span> : null}
              {broken ? (
                <span className="skill-note" data-tone="negative">
                  {t("brokenBadge")}
                </span>
              ) : null}
              {warnings.length > 0 ? (
                <Badge variant="warning" title={warnings.join("\n")}>
                  {t("warningBadge")}
                </Badge>
              ) : null}
            </div>
            <div
              className="detail-update-summary"
              data-testid="detail-update-summary"
            >
              {skill.sourceType === "skillhub-pack" ? <p className="text-[12px] text-muted-foreground">{t("packNote")}</p> : management !== "managed" ? (
                <p className="text-[12px] leading-relaxed text-muted-foreground">
                  {management === "copy_only"
                    ? t("copyOnlyNote")
                    : t("unmanagedNote")}
                </p>
              ) : null}
              <dl className="detail-update-meta">
                <MetaRow label={t("meta.lastCheck")}>
                  <span
                    data-testid="detail-last-update-check"
                    title={
                      updateInfo?.error?.message ??
                      updateInfo?.note ??
                      undefined
                    }
                  >
                    {updateInfo?.lastSuccessAtEpochMs
                      ? `${formatEpochDateTime(updateInfo.lastSuccessAtEpochMs)}${
                          updateInfo.cached ? t("cachedSuffix") : ""
                        }`
                      : t("notChecked")}
                  </span>
                </MetaRow>
              </dl>
              <div className="detail-update-actions">
                {management === "managed" && update === "update" && onUpdate ? (
                  <Button
                    variant="outline"
                    size="icon"
                    aria-label={t("action.update")}
                    onClick={() => onUpdate(skill.name)}
                    title={t("action.update")}
                  >
                    <ArrowUpCircle className="size-4" aria-hidden="true" />
                  </Button>
                ) : null}
                {management === "managed" && skill.sourceType !== "skillhub-pack" && onCheckUpdates ? (
                  <Button
                    variant="outline"
                    size="icon"
                    aria-label={t("action.checkUpdates")}
                    disabled={checkingUpdates}
                    aria-busy={checkingUpdates}
                    onClick={() => onCheckUpdates([skill.id])}
                    title={t("action.checkUpdates")}
                  >
                    <RefreshCw
                      className={
                        checkingUpdates
                          ? "size-4 animate-spin"
                          : "size-4"
                      }
                      aria-hidden="true"
                    />
                  </Button>
                ) : null}
                {scope !== "global" && onCopyToGlobal ? (
                  <Button size="sm" variant="outline" disabled={actionsDisabled} onClick={() => onCopyToGlobal(skillId)}>
                    <Copy aria-hidden="true" />
                    {t("copyToGlobal")}
                  </Button>
                ) : null}
                {onUninstall ? (
                  <Button
                    variant="outline"
                    size="icon"
                    aria-label={t("action.uninstall")}
                    className="shrink-0 border-destructive/35 text-destructive hover:bg-destructive-soft hover:text-destructive"
                    onClick={() => onUninstall(skill.name)}
                    title={t("action.uninstallHint")}
                  >
                    <Trash2 className="size-4" aria-hidden="true" />
                  </Button>
                ) : null}
              </div>
            </div>
          </div>
          <ClampedDescription
            text={detail?.description ?? skill.description ?? "—"}
          />
        </div>

        {hasAlerts ? (
          <div className="detail-alerts" data-testid="detail-alerts">
            {query.isPending ? (
              <div
                role="status"
                className="flex items-center gap-1.5 text-[12px] text-muted-foreground"
              >
                <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                {t("loading")}
              </div>
            ) : null}

            {detailError ? (
              <div role="alert" className="notice" data-tone="negative">
                <div>
                  <p className="font-medium">{t("error.readFailed")}</p>
                  <p className="mt-0.5">{detailError.message}</p>
                  {detailError.hint ? (
                    <p className="mt-0.5">{detailError.hint}</p>
                  ) : null}
                  <Button
                    variant="outline"
                    size="sm"
                    className="mt-2"
                    onClick={() => void query.refetch()}
                    disabled={query.isFetching}
                  >
                    {t("error.retry")}
                  </Button>
                </div>
              </div>
            ) : null}

            {management === "unmanaged" ? (
              <div className="notice" data-tone="warning">
                {t("alert.unmanaged")}
              </div>
            ) : null}
            {management === "copy_only" ? (
              <div className="notice">
                {t("alert.copyOnly")}
              </div>
            ) : null}
            {localModification === "modified" ? (
              <div className="notice" data-tone="warning">
                <div>
                  {t("alert.localModified")}
                  {detail?.localModificationDetail
                    ? ` ${detail.localModificationDetail}`
                    : ""}
                </div>
              </div>
            ) : null}
            {localModification === "unknown" && management !== "unmanaged" ? (
              <div className="notice">
                <div>
                  {t("alert.localUnknown")}
                  {detail?.localModificationDetail
                    ? ` ${detail.localModificationDetail}`
                    : ""}
                </div>
              </div>
            ) : null}

            {updateInfo?.error ? (
              <div
                role="alert"
                data-testid="update-check-error"
                className="notice"
                data-tone="negative"
              >
                <div>
                  <p className="font-medium">
                    {t("error.checkFailed", { message: updateInfo.error.message })}
                  </p>
                  {updateInfo.error.detail ? (
                    <p className="mono mt-0.5 break-all">
                      {updateInfo.error.detail}
                    </p>
                  ) : null}
                  {updateInfo.error.hint ? (
                    <p className="mt-0.5">{updateInfo.error.hint}</p>
                  ) : null}
                  <p className="mt-0.5">
                    {updateInfo.lastSuccessAtEpochMs
                      ? t("error.lastSuccess", {
                          time: formatEpochDateTime(
                            updateInfo.lastSuccessAtEpochMs,
                          ),
                          suffix:
                            updateInfo.previousState &&
                            updateInfo.previousState !== "current"
                              ? t("error.prevResult", {
                                  state: tUpdate(
                                    UPDATE_STATE_KEYS[updateInfo.previousState],
                                  ),
                                })
                              : "",
                        })
                      : t("error.neverSucceeded")}
                  </p>
                </div>
              </div>
            ) : null}

            {update === "path_missing" ? (
              <div
                data-testid="update-path-missing"
                className="notice"
                data-tone="negative"
              >
                {updateInfo?.note ?? t("error.pathMissing")}
              </div>
            ) : null}

            {updateInfo &&
            !updateInfo.error &&
            update !== "path_missing" &&
            updateInfo.note ? (
              <div className="notice">{updateInfo.note}</div>
            ) : null}

            {warnings.length > 0 ? (
              <section
                aria-label={t("warningsLabel")}
                data-testid="detail-warnings"
                className="notice"
                data-tone="warning"
              >
                <div>
                  <p className="font-medium">{t("warningBadge")}</p>
                  <ul className="mt-0.5 list-disc pl-4">
                    {warnings.map((warning) => (
                      <li key={warning}>{warning}</li>
                    ))}
                  </ul>
                </div>
              </section>
            ) : null}
          </div>
        ) : null}

        <div
          className="detail-tabs"
          role="tablist"
          aria-label={t("tabsLabel")}
          onKeyDown={handleTabKeyDown}
        >
          <button
            type="button"
            role="tab"
            id="detail-tab-actions"
            aria-controls="detail-panel-actions"
            aria-selected={tab === "actions"}
            tabIndex={tab === "actions" ? 0 : -1}
            className="detail-tab"
            data-selected={tab === "actions" ? "true" : "false"}
            onClick={() => selectTab("actions")}
          >
            {t("tab.actions")}
          </button>
          <button
            type="button"
            role="tab"
            id="detail-tab-content"
            aria-controls="detail-panel-content"
            aria-selected={tab === "content"}
            tabIndex={tab === "content" ? 0 : -1}
            className="detail-tab"
            data-selected={tab === "content" ? "true" : "false"}
            onClick={() => selectTab("content")}
          >
            {t("tab.content")}
          </button>
        </div>

        <div className="detail-panels">
          <section
            role="tabpanel"
            id="detail-panel-content"
            aria-labelledby="detail-tab-content"
            hidden={tab !== "content"}
            className="detail-panel detail-panel-content"
            data-testid="detail-content-panel"
          >
            {contentVisited ? (
              <Activity mode={tab === "content" ? "visible" : "hidden"}>
                <Suspense
                  fallback={
                    <div className="content-empty">
                      <Loader2
                        className="size-4 animate-spin"
                        aria-hidden="true"
                      />
                      <p>{t("loadingContent")}</p>
                    </div>
                  }
                >
                  <SkillContentTab
                    key={skill.id}
                    scope={scope}
                    skillId={skill.id}
                    frontmatterWarning={frontmatterWarning}
                  />
                </Suspense>
              </Activity>
            ) : null}
          </section>

          <section
            role="tabpanel"
            id="detail-panel-actions"
            aria-labelledby="detail-tab-actions"
            hidden={tab !== "actions"}
            className="detail-panel detail-panel-actions detail-scroll"
            data-testid="detail-actions-panel"
          >
            {detachNotice ? (
              <div
                role="status"
                data-testid="detach-result"
                className="notice"
                data-tone="positive"
              >
                <div>
                  <p className="font-medium">
                    {t("detach.done", { name: detachNotice.agentName })}
                  </p>
                  {detachNotice.unattached ? (
                    <p className="mt-0.5">{t("detach.noAttachments")}</p>
                  ) : null}
                  {detachNotice.backupPath ? (
                    <p className="mono mt-0.5 break-all">
                      {t("detach.backup", { path: detachNotice.backupPath })}
                    </p>
                  ) : null}
                </div>
              </div>
            ) : null}

            <section ref={attachmentsRef} tabIndex={-1} aria-label={t("attachments.title")} className="detail-section">
              <div className="flex items-center justify-between gap-2">
                <h4 className="detail-section-title">
                  {t("attachments.title")}{" "}
                  <span className="count">{t("attachments.count", { num: attachments.length })}</span>
                </h4>
                {management === "managed" ? (
                  <Button
                    variant="ghost"
                    size="sm"
                    className="h-7 shrink-0 px-2 text-[12px]"
                    data-testid="detail-attach"
                    disabled={actionsDisabled || attachableAgents.length === 0}
                    title={
                      actionsDisabled
                        ? t("attachments.disabledScope")
                        : attachableAgents.length === 0
                          ? t("attachments.noneAttachable")
                          : t("attachments.addHint")
                    }
                    onClick={() => setAttachOpen(true)}
                  >
                    <Link2 aria-hidden="true" />
                    {t("attachments.button")}
                  </Button>
                ) : null}
              </div>
              {attachments.length === 0 ? (
                <p className="notice mt-2.5">
                  {t("attachments.emptyNote")}
                </p>
              ) : (
                <ul className="mt-3 space-y-2">
                  {attachments.map((attachment) => (
                    <AgentAttachmentRow
                      key={`${attachment.agentId}:${attachment.path}`}
                      attachment={attachment}
                      disabled={actionsDisabled}
                      onDetach={openDetach}
                    />
                  ))}
                </ul>
              )}
            </section>

            <SkillAutoUpdateControl
              scope={scope}
              skill={skill}
              disabled={actionsDisabled}
            />

            {detail ? (
              <section className="detail-section">
                <h4 className="detail-section-title">{t("meta.overview")}</h4>
                <dl className="meta-list">
                  <MetaRow label={t("meta.source")}>
                    <span>{sourceLabel ?? t("meta.sourceUnknown")}</span>
                    {sourceTypeLabel ? (
                      <span className="text-muted-foreground">
                        {sourceTypeLabel}
                      </span>
                    ) : null}
                  </MetaRow>
                  <MetaRow label={isMarketplaceRecordSource(detail.sourceType) ? t("meta.marketplaceVersion") : "ref"}>{detail.ref ?? "—"}</MetaRow>
                  <MetaRow label="skillPath" mono>
                    <span
                      className="path-value"
                      title={detail.skillPath ?? undefined}
                    >
                      {detail.skillPath ?? "—"}
                    </span>
                  </MetaRow>
                  <MetaRow label={t("meta.installedAt")}>
                    <span title={detail.installedAt ?? undefined}>
                      {formatUpdatedAt(detail.installedAt)}
                    </span>
                  </MetaRow>
                  <MetaRow label={t("meta.updatedAt")}>
                    <span title={detail.updatedAt ?? undefined}>
                      {formatUpdatedAt(detail.updatedAt)}
                    </span>
                  </MetaRow>
                  <MetaRow label={directoryLabel} mono>
                    <span
                      className="path-value"
                      title={detail.directoryPath ?? undefined}
                    >
                      {detail.directoryPath ?? "—"}
                    </span>
                  </MetaRow>
                  <MetaRow label={t("meta.directoryMtime")}>
                    {formatEpochMs(detail.directoryMtimeEpochMs)}
                  </MetaRow>
                  <MetaRow label={isMarketplaceRecordSource(detail.sourceType) ? t("meta.installationBaseline") : t("meta.versionFingerprint")} mono>
                    {detail.hash ? <HashValue hash={detail.hash} /> : "—"}
                  </MetaRow>
                  <MetaRow label={t("meta.localModification")}>
                    {management === "unmanaged"
                      ? "—"
                      : localModification === "clean"
                        ? tUpdate("localModification.noneDetected")
                        : tUpdate(localModificationKey(localModification))}
                  </MetaRow>
                  <MetaRow label={t("meta.updateState")}>{tUpdate(UPDATE_STATE_KEYS[update])}</MetaRow>
                  <MetaRow label={t("meta.management")}>
                    {management === "managed"
                      ? t("management.managed")
                      : management === "copy_only"
                        ? t("management.copyOnly")
                        : t("management.unmanaged")}
                  </MetaRow>
                </dl>
              </section>
            ) : null}
          </section>
        </div>

        <DetachDialog
          open={detachTarget !== null}
          skillName={detailView.name}
          canonicalPath={detailView.canonicalPath}
          target={detachTarget}
          otherAttachments={attachments.filter(
            (attachment) => attachment.agentId !== detachTarget?.agentId,
          )}
          pending={detachMutation.state.running}
          progressMessage={detachMutation.state.message}
          error={
            detachMutation.state.startError ?? detachMutation.state.error
          }
          disabled={actionsDisabled}
          onClose={() => {
            if (detachMutation.state.running) return;
            setDetachTarget(null);
            detachMutation.reset();
          }}
          onConfirm={() => void confirmDetach()}
        />
        <AttachDialog
          open={attachOpen}
          scope={scope}
          skillId={skill.id}
          skillName={skill.name}
          agents={attachableAgents}
          disabled={actionsDisabled}
          onClose={() => setAttachOpen(false)}
        />
      </aside>
    </>
  );
});
