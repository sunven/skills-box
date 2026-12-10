import { useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  Copy,
  Link2,
  Minus,
  Plus,
  Share2,
  Unlink,
  X,
} from "lucide-react";
import { AgentLogo } from "./agent-logo";
import { DetachDialog } from "./detach-dialog";
import { MutationError } from "./mutation/mutation-error";
import { MutationProgress } from "./mutation/mutation-progress";
import { UpdateStatus } from "./update-status";
import { Button } from "./ui/button";
import { useModalFocus } from "../hooks/use-modal-focus";
import {
  attachAgent,
  detachAgent,
} from "../lib/api";
import {
  ATTACHMENT_KEYS,
  LOCAL_MODIFICATION_KEYS,
} from "../lib/inventory-view";
import {
  buildMatrix,
  filterGapRows,
  matrixCellKey,
  sortMatrixRows,
  type MatrixCell,
  type MatrixColumn,
  type MatrixRow,
  type MatrixSort,
} from "../lib/mount-matrix";
import { promiseDriver, useMutation } from "../lib/mutation";
import type {
  AppError,
  InventoryAgent,
  ScopeId,
  UpdateViewSkill,
} from "../lib/types";

interface MountMatrixProps {
  scope: ScopeId;
  skills: UpdateViewSkill[];
  agents: InventoryAgent[];
  selectedName: string | null;
  actionsDisabled: boolean;
  onSelect: (name: string) => void;
}

interface MatrixTarget {
  row: MatrixRow;
  column: MatrixColumn;
  cell: MatrixCell;
}

function CellIcon({ cell }: { cell: MatrixCell }) {
  const className = "size-4";
  switch (cell.mode) {
    case "link":
      return <Link2 className={className} aria-hidden="true" />;
    case "copy":
      return <Copy className={className} aria-hidden="true" />;
    case "native":
      return <Share2 className={className} aria-hidden="true" />;
    case "broken":
      return <Unlink className={className} aria-hidden="true" />;
    case "missing":
      return cell.action === "attach" ? (
        <Plus className={className} aria-hidden="true" />
      ) : (
        <Minus className={className} aria-hidden="true" />
      );
  }
}

function MatrixAttachDialog({
  open,
  skillName,
  agentName,
  targetDir,
  pending,
  error,
  disabled,
  onClose,
  onConfirm,
}: {
  open: boolean;
  skillName: string;
  agentName: string;
  targetDir: string | null;
  pending: boolean;
  error: AppError | null;
  disabled: boolean;
  onClose: () => void;
  onConfirm: () => void;
}) {
  const { t } = useTranslation("attachment");
  const panelRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;
  const pendingRef = useRef(pending);
  pendingRef.current = pending;

  useModalFocus({
    open,
    panelRef,
    initialFocusRef: closeRef,
    onClose: () => onCloseRef.current(),
    canClose: () => !pendingRef.current,
  });

  if (!open) return null;

  return (
    <div
      className="modal-overlay"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !pending) onClose();
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="matrix-attach-title"
        data-testid="matrix-attach-dialog"
        className="modal-panel max-w-lg"
      >
        <div className="modal-head">
          <div>
            <h2 id="matrix-attach-title" className="modal-title">
              <Link2 className="size-4 text-muted-foreground" aria-hidden="true" />
              {t("attach.title", { name: skillName })}
            </h2>
            <p className="modal-sub">
              {t("attach.sub")}
            </p>
          </div>
          <Button
            ref={closeRef}
            variant="ghost"
            size="icon"
            aria-label={t("attach.closeAria")}
            disabled={pending}
            onClick={onClose}
            className="size-7 shrink-0"
          >
            <X className="size-4" aria-hidden="true" />
          </Button>
        </div>

        <div className="modal-body">
          <dl className="panel-well">
            <div className="kv-row">
              <dt>agent</dt>
              <dd>{agentName}</dd>
            </div>
            <div className="kv-row">
              <dt>skill</dt>
              <dd>{skillName}</dd>
            </div>
            <div className="kv-row">
              <dt>{t("attach.agentDir")}</dt>
              <dd className="mono">{targetDir ?? "—"}</dd>
            </div>
            <div className="kv-row">
              <dt>{t("attach.attachMode")}</dt>
              <dd>{t("attach.symlink")}</dd>
            </div>
          </dl>

          <div className="notice mt-3">
            <Link2 className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
            {t("attach.nativeNote")}
          </div>

          {pending ? (
            <MutationProgress
              phase={null}
              label={t("attach.runningLabel")}
              message={t("attach.runningMessage")}
              completed={0}
              total={1}
              indeterminate
              cancelling={false}
            />
          ) : null}

          <MutationError error={error} testId="matrix-attach-error" monoDetail />
        </div>

        <div className="modal-foot">
          <div className="modal-foot-note">{t("attach.footNote")}</div>
          <div className="flex items-center gap-2">
            <Button variant="ghost" size="sm" disabled={pending} onClick={onClose}>
              {t("attach.cancel")}
            </Button>
            <Button
              size="sm"
              aria-busy={pending}
              disabled={pending || disabled}
              onClick={onConfirm}
            >
              {pending ? t("attach.pending") : t("attach.confirm")}
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}

export function MountMatrix({
  scope,
  skills,
  agents,
  selectedName,
  actionsDisabled,
  onSelect,
}: MountMatrixProps) {
  const { t } = useTranslation("attachment");
  const { t: tUpdate } = useTranslation("update");
  const [gapsOnly, setGapsOnly] = useState(false);
  const [sort, setSort] = useState<MatrixSort>("name");
  const [target, setTarget] = useState<MatrixTarget | null>(null);

  const model = useMemo(() => buildMatrix(skills, agents), [skills, agents]);
  const rows = useMemo(
    () => filterGapRows(sortMatrixRows(model.rows, sort), gapsOnly),
    [model.rows, sort, gapsOnly],
  );

  const skillId = target?.row.skill.id ?? "";
  const attachMutation = useMutation({
    action: "attach",
    scope,
    skillId,
    fallbackFailure: t("matrix.attachFallbackFailure"),
    fallbackStart: t("matrix.attachFallbackStart"),
  });
  const detachMutation = useMutation({
    action: "detach",
    scope,
    skillId,
    fallbackFailure: t("matrix.detachFallbackFailure"),
    fallbackStart: t("matrix.detachFallbackStart"),
  });

  const openCell = (row: MatrixRow, column: MatrixColumn, cell: MatrixCell) => {
    if (cell.action === "none" || actionsDisabled) return;
    attachMutation.reset();
    detachMutation.reset();
    setTarget({ row, column, cell });
  };

  const closeTarget = () => {
    if (attachMutation.state.running || detachMutation.state.running) return;
    setTarget(null);
  };

  const confirmAttach = async () => {
    if (!target || target.cell.action !== "attach" || actionsDisabled) return;
    const outcome = await attachMutation.start(
      promiseDriver({
        total: 1,
        message: t("matrix.attachingTo", { name: target.column.displayName }),
        indeterminate: false,
        run: async () => {
          await attachAgent(
            target.row.skill.id,
            target.column.agentId,
            scope,
          );
          return {
            rows: [
              {
                name: target.column.displayName,
                status: "success" as const,
                statusKey: "row.attached",
              },
            ],
          };
        },
      }),
    );
    if (outcome?.outcome === "success") setTarget(null);
  };

  const confirmDetach = async () => {
    if (!target || target.cell.action !== "detach" || actionsDisabled) return;
    const attachment = target.cell.attachment;
    if (!attachment) return;
    const outcome = await detachMutation.start(
      promiseDriver({
        total: 1,
        message: t("matrix.detachingFrom", { name: target.column.displayName }),
        indeterminate: false,
        run: async () => {
          const result = await detachAgent(
            target.row.skill.id,
            attachment.agentId,
            scope,
          );
          return {
            rows: [
              {
                name: target.column.displayName,
                status: "success" as const,
                statusKey: "row.detached",
                backupPath: result.backupPath,
              },
            ],
            backupPath: result.backupPath,
          };
        },
      }),
    );
    if (outcome?.outcome === "success") setTarget(null);
  };

  const attachTarget =
    target?.cell.action === "attach" ? target : null;
  const detachTarget =
    target?.cell.action === "detach" ? target : null;

  return (
    <section aria-label={t("matrix.paneAria")} className="mount-matrix-pane">
      <div className="matrix-toolbar">
        <Button
          variant={gapsOnly ? "default" : "outline"}
          size="sm"
          data-testid="matrix-gap-filter"
          aria-pressed={gapsOnly}
          onClick={() => setGapsOnly((current) => !current)}
        >
          {t("matrix.gapFilter", { num: model.gapCount })}
        </Button>
        <select
          aria-label={t("matrix.sortAria")}
          value={sort}
          onChange={(event) => setSort(event.target.value as MatrixSort)}
          className="toolbar-select h-9 rounded-md border border-border-strong bg-card px-2 text-[13px] text-foreground"
        >
          <option value="name">{t("matrix.sortName")}</option>
          <option value="recent">{t("matrix.sortRecent")}</option>
        </select>
        <details className="matrix-legend">
          <summary>{t("matrix.legend")}</summary>
          <div className="matrix-legend-panel">
            {(["link", "copy", "native", "broken"] as const).map((mode) => (
              <span key={mode}>
                <CellIcon
                  cell={{
                    mode,
                    attachment: null,
                    action: "none",
                    reasonKey: null,
                  }}
                />
                {t(ATTACHMENT_KEYS[mode])}
              </span>
            ))}
            <span>
              <Plus className="size-4" aria-hidden="true" />
              {t("matrix.legendAttachable")}
            </span>
            <span>
              <Minus className="size-4" aria-hidden="true" />
              {t("matrix.legendNone")}
            </span>
          </div>
        </details>
        <span className="matrix-summary">
          {t("matrix.summary", {
            shown: rows.length,
            total: model.rows.length,
            agents: model.columns.length,
            gaps: model.gapCount,
          })}
        </span>
      </div>

      {model.columns.length === 0 ? (
        <div className="matrix-empty" role="status">
          <p>{t("matrix.emptyNoAgents")}</p>
          <p>{t("matrix.emptyNoAgentsDesc")}</p>
        </div>
      ) : rows.length === 0 ? (
        <div className="matrix-empty" role="status">
          <p>{gapsOnly ? t("matrix.emptyNoGaps") : t("matrix.emptyNoMatch")}</p>
          {gapsOnly ? (
            <Button
              variant="outline"
              size="sm"
              onClick={() => setGapsOnly(false)}
            >
              {t("matrix.showAll")}
            </Button>
          ) : null}
        </div>
      ) : (
        <div className="mount-matrix-scroll">
          <table className="mount-matrix" data-testid="mount-matrix">
            <thead>
              <tr>
                <th scope="col" className="matrix-name-col">
                  Skill
                </th>
                {model.columns.map((column) => (
                  <th
                    key={column.agentId}
                    scope="col"
                    title={column.globalSkillsDir ?? undefined}
                  >
                    <span className="matrix-agent">
                      <AgentLogo
                        agentId={column.agentId}
                        agentName={column.displayName}
                        className="matrix-agent-logo"
                      />
                      <span className="matrix-agent-name">
                        {column.displayName}
                      </span>
                    </span>
                  </th>
                ))}
                <th scope="col" aria-hidden="true" className="matrix-filler" />
              </tr>
            </thead>
            <tbody>
              {rows.map((row) => (
                <tr
                  key={row.skill.id}
                  data-selected={row.skill.name === selectedName}
                  data-skill-name={row.skill.name}
                  onClick={() => onSelect(row.skill.name)}
                >
                  <th scope="row" className="matrix-name-col">
                    <button
                      type="button"
                      className="matrix-skill-button"
                      aria-label={t("matrix.selectAria", { name: row.skill.name })}
                      onClick={(event) => {
                        event.stopPropagation();
                        onSelect(row.skill.name);
                      }}
                    >
                      <span className="matrix-skill-name">
                        {row.skill.name}
                      </span>
                      <span className="matrix-skill-desc">
                        {row.skill.description ?? "—"}
                      </span>
                      <span className="matrix-skill-meta">
                        <UpdateStatus
                          skill={row.skill}
                          testId={`matrix-update-${row.skill.name}`}
                        />
                        {row.skill.management === "unmanaged" ? (
                          <span className="skill-note">{t("matrix.noteUnmanaged")}</span>
                        ) : null}
                        {row.skill.management === "copy_only" ? (
                          <span className="skill-note">{t("matrix.noteCopyOnly")}</span>
                        ) : null}
                        {row.skill.management !== "unmanaged" &&
                        row.skill.localModification !== "clean" ? (
                          <span className="skill-note" data-tone="warning">
                            {tUpdate(LOCAL_MODIFICATION_KEYS[row.skill.localModification])}
                          </span>
                        ) : null}
                      </span>
                    </button>
                  </th>
                  {row.cells.map((cell, index) => {
                    const column = model.columns[index]!;
                    const label = t(matrixCellKey(cell));
                    const reason = cell.reasonKey ? t(cell.reasonKey) : null;
                    const title =
                      reason ??
                      (actionsDisabled ? t("matrix.cellDisabledTitle") : label);
                    return (
                      <td key={column.agentId}>
                        <button
                          type="button"
                          className="matrix-cell"
                          data-mode={cell.mode}
                          data-action={cell.action}
                          data-testid={`matrix-cell-${row.skill.name}-${column.agentId}`}
                          disabled={cell.action === "none" || actionsDisabled}
                          title={title}
                          aria-label={
                            reason
                              ? t("matrix.cellAriaReason", {
                                  skill: row.skill.name,
                                  agent: column.displayName,
                                  label,
                                  reason,
                                })
                              : t("matrix.cellAria", {
                                  skill: row.skill.name,
                                  agent: column.displayName,
                                  label,
                                })
                          }
                          onClick={(event) => {
                            event.stopPropagation();
                            openCell(row, column, cell);
                          }}
                        >
                          <CellIcon cell={cell} />
                        </button>
                      </td>
                    );
                  })}
                  <td aria-hidden="true" className="matrix-filler" />
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      <MatrixAttachDialog
        open={attachTarget !== null}
        skillName={attachTarget?.row.skill.name ?? ""}
        agentName={attachTarget?.column.displayName ?? ""}
        targetDir={attachTarget?.column.globalSkillsDir ?? null}
        pending={attachMutation.state.running}
        error={attachMutation.state.startError ?? attachMutation.state.error}
        disabled={actionsDisabled}
        onClose={closeTarget}
        onConfirm={() => void confirmAttach()}
      />

      <DetachDialog
        open={detachTarget !== null}
        skillName={detachTarget?.row.skill.name ?? ""}
        canonicalPath={detachTarget?.row.skill.canonicalPath ?? null}
        target={detachTarget?.cell.attachment ?? null}
        otherAttachments={
          detachTarget
            ? detachTarget.row.skill.attachments.filter(
                (attachment) =>
                  attachment.agentId !== detachTarget.cell.attachment?.agentId,
              )
            : []
        }
        pending={detachMutation.state.running}
        progressMessage={detachMutation.state.message}
        error={detachMutation.state.startError ?? detachMutation.state.error}
        disabled={actionsDisabled}
        onClose={closeTarget}
        onConfirm={() => void confirmDetach()}
      />
    </section>
  );
}
