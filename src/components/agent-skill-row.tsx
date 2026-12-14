import { memo } from "react";
import { useTranslation } from "react-i18next";
import { joinNames } from "../i18n/format";
import { formatUpdatedAt } from "../lib/inventory-view";
import type { UpdateViewSkill } from "../lib/types";
import { AgentAvatars, SkillRowActions } from "./skill-row";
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
      <SkillRowActions
        skill={skill}
        actionsDisabled={actionsDisabled}
        openingFolder={openingFolder}
        checking={checking}
        menuOpen={menuOpen}
        menuId={menuId}
        updateLabel={updateLabel}
        onOpenFolder={onOpenFolder}
        onOpenMenu={onOpenMenu}
        onUpdate={onUpdate}
      />
    </div>
  );
});
