import { memo } from "react";
import { useTranslation } from "react-i18next";
import {
  ArrowUpCircle,
  FolderOpen,
  Loader2,
  MoreHorizontal,
} from "lucide-react";
import { joinNames } from "../i18n/format";
import { formatUpdatedAt } from "../lib/inventory-view";
import type { UpdateViewSkill } from "../lib/types";
import { AgentAvatars } from "./skill-row";
import { UpdateStatus } from "./update-status";

interface AgentSkillRowProps {
  skill: UpdateViewSkill;
  selected: boolean;
  shared: boolean;
  attachmentIds: string[];
  actionsDisabled: boolean;
  openingFolder: boolean;
  checking: boolean;
  menuOpen: boolean;
  menuId: string;
  updateLabel: string;
  onOpenDetail: (skill: UpdateViewSkill) => void;
  onOpenFolder: (skill: UpdateViewSkill) => void;
  onOpenMenu: (skill: UpdateViewSkill, anchor: HTMLButtonElement) => void;
  onUpdate: (name: string) => void;
}

export const AgentSkillRow = memo(function AgentSkillRow({
  skill,
  selected,
  shared,
  attachmentIds,
  actionsDisabled,
  openingFolder,
  checking,
  menuOpen,
  menuId,
  updateLabel,
  onOpenDetail,
  onOpenFolder,
  onOpenMenu,
  onUpdate,
}: AgentSkillRowProps) {
  const { t } = useTranslation("app");
  const { t: tUpdate } = useTranslation("update");
  const names = joinNames(skill.attachments.map((a) => a.agentName));
  const multi = skill.management === "managed" && skill.attachments.length > 1;
  const paths = skill.attachments
    .filter((attachment) => attachmentIds.includes(attachment.agentId))
    .map((attachment) => attachment.path);

  return (
    <div className="skill-row skill-grid" data-selected={selected || undefined}>
      <button
        type="button"
        className="skill-row-select"
        data-testid="agent-skill-row"
        data-skill-name={skill.name}
        aria-pressed={selected}
        onClick={() => onOpenDetail(skill)}
      >
        <div className="min-w-0">
          <div className="skill-name-line">
            <span className="skill-name">{skill.name}</span>
            {shared ? (
              <span
                className="skill-note"
                title={t("agentSkills.sharedNote", { names })}
              >
                {t("agentSkills.sharedBadge")}
              </span>
            ) : null}
            {multi ? (
              <span
                className="skill-note"
                title={t("agentSkills.multiNote", { names })}
              >
                {t("agentSkills.multiBadge")}
              </span>
            ) : null}
          </div>
          <p className="skill-desc">{skill.description ?? "—"}</p>
        </div>
        <div className="skill-col-source min-w-0">
          <div className="skill-source" title={skill.source ?? undefined}>
            {skill.source ?? tUpdate("dialog.sourceUnknown")}
          </div>
          <div className="skill-updated">{formatUpdatedAt(skill.updatedAt)}</div>
        </div>
        <div
          className="skill-col-mounts"
          title={paths.length > 0 ? paths.join("\n") : undefined}
        >
          <AgentAvatars skill={skill} />
        </div>
        <div className="skill-status">
          <UpdateStatus skill={skill} testId="agent-update-badge" />
        </div>
      </button>
      <div
        className="skill-row-actions"
        aria-label={tUpdate("skillRow.actionsAria", { name: skill.name })}
      >
        <button
          type="button"
          className="skill-row-action"
          aria-label={tUpdate("skillRow.openFolderAria", { name: skill.name })}
          title={
            openingFolder
              ? tUpdate("skillRow.openFolderBusy")
              : !skill.canonicalPath && skill.attachments.length === 0
                ? tUpdate("skillRow.openFolderUnavailable")
                : tUpdate("skillRow.openFolderTitle")
          }
          disabled={
            openingFolder ||
            (!skill.canonicalPath && skill.attachments.length === 0)
          }
          aria-busy={openingFolder}
          onClick={() => onOpenFolder(skill)}
        >
          {openingFolder ? (
            <Loader2 className="animate-spin" aria-hidden="true" />
          ) : (
            <FolderOpen aria-hidden="true" />
          )}
        </button>
        {skill.management === "managed" && skill.update === "update" ? (
          <button
            type="button"
            className="skill-row-action"
            data-tone="accent"
            aria-label={updateLabel}
            title={
              actionsDisabled
                ? tUpdate("skillRow.updateDisabledTitle")
                : updateLabel
            }
            disabled={actionsDisabled}
            onClick={() => onUpdate(skill.name)}
          >
            <ArrowUpCircle aria-hidden="true" />
          </button>
        ) : null}
        <button
          type="button"
          className="skill-row-action"
          aria-label={tUpdate("skillRow.moreAria", { name: skill.name })}
          title={
            checking
              ? tUpdate("skillRow.moreChecking")
              : tUpdate("skillRow.moreTitle")
          }
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          aria-busy={checking}
          aria-controls={menuOpen ? menuId : undefined}
          onClick={(event) => onOpenMenu(skill, event.currentTarget)}
          onKeyDown={(event) => {
            if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
            event.preventDefault();
            onOpenMenu(skill, event.currentTarget);
          }}
        >
          {checking ? (
            <Loader2 className="animate-spin" aria-hidden="true" />
          ) : (
            <MoreHorizontal aria-hidden="true" />
          )}
        </button>
      </div>
    </div>
  );
});
