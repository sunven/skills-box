import { PackLinks } from "./expert-pack-context";
import { SelectionCheckbox } from "./selection-checkbox";
import { memo } from "react";
import { useTranslation } from "react-i18next";
import {
  ArrowUpCircle,
  FolderOpen,
  Loader2,
  MoreHorizontal,
} from "lucide-react";
import { Badge } from "./ui/badge";
import { agentInitials } from "../lib/agent-style";
import { agentLogoUrl } from "../lib/agent-logos";
import type { InventorySkill } from "../lib/types";
import {
  ATTACHMENT_KEYS,
  LOCAL_MODIFICATION_KEYS,
  formatUpdatedAt,
  hasBrokenAttachment,
  hasLocalModificationWarning,
  uniqueAttachments,
} from "../lib/inventory-view";
import type { UpdateViewSkill } from "../lib/types";
import { UpdateStatus } from "./update-status";

interface AgentAvatarsProps {
  skill: InventorySkill;
}

export function AgentAvatars({ skill }: AgentAvatarsProps) {
  const { t } = useTranslation("attachment");
  const attachments = uniqueAttachments(skill);
  if (attachments.length === 0) return null;
  const shown = attachments.slice(0, 5);
  const remaining = attachments.length - shown.length;

  return (
    <div className="mount-row" data-testid="agent-stack">
      {shown.map((attachment) => {
        const broken = attachment.mode === "broken";
        const label = t(ATTACHMENT_KEYS[attachment.mode]);
        const logo = agentLogoUrl(attachment.agentId);
        return (
          <span
            key={attachment.agentId}
            data-testid="agent-avatar"
            data-mode={attachment.mode}
            title={
              broken
                ? t("avatar.titleBroken", {
                    name: attachment.agentName,
                    label,
                  })
                : t("avatar.title", { name: attachment.agentName, label })
            }
            aria-label={
              broken
                ? t("avatar.ariaBroken", {
                    name: attachment.agentName,
                    label,
                  })
                : t("avatar.aria", { name: attachment.agentName, label })
            }
            className="agent-token"
          >
            {logo ? (
              <img
                src={logo}
                alt=""
                aria-hidden="true"
                draggable={false}
                className="agent-token-logo"
              />
            ) : (
              agentInitials(attachment.agentName)
            )}
          </span>
        );
      })}
      {remaining > 0 ? (
        <span
          data-testid="agent-more"
          aria-label={t("avatar.moreAria", { num: remaining })}
          className="mount-more"
        >
          +{remaining}
        </span>
      ) : null}
    </div>
  );
}

interface SkillRowProps {
  skill: UpdateViewSkill;
  selected: boolean;
  checked: boolean;
  selectionDisabled: boolean;
  onToggle: (id: string) => void;
  onSelect: (name: string) => void;
  actionsDisabled: boolean;
  openingFolder: boolean;
  checking: boolean;
  menuOpen: boolean;
  onOpenFolder: (skill: UpdateViewSkill) => void;
  onOpenMenu: (skill: UpdateViewSkill, anchor: HTMLButtonElement) => void;
  onUpdate: (name: string) => void;
}

export const SkillRow = memo(function SkillRow({
  skill,
  selected,
  checked,
  selectionDisabled,
  onToggle,
  onSelect,
  actionsDisabled,
  openingFolder,
  checking,
  menuOpen,
  onOpenFolder,
  onOpenMenu,
  onUpdate,
}: SkillRowProps) {
  const { t: tUpdate } = useTranslation("update");
  const broken = hasBrokenAttachment(skill);
  const unattached =
    skill.attachments.length === 0 && skill.management !== "unmanaged";

  return (
    <div
      className="skill-row skill-grid"
      data-selected={selected || undefined}
      data-checked={checked || undefined}
    >
      <SelectionCheckbox
        checked={checked}
        disabled={selectionDisabled}
        label={tUpdate("skillRow.selectLabel", { name: skill.name })}
        onChange={() => onToggle(skill.id)}
      />
      <button
        type="button"
        data-testid="skill-row"
        data-skill-name={skill.name}
        aria-pressed={selected}
        onClick={() => onSelect(skill.name)}
        className="skill-row-select"
      >
        <div className="min-w-0">
          <div className="skill-name-line">
            <span className="skill-name">{skill.name}</span><PackLinks name={skill.name} textOnly />
            {skill.management === "copy_only" ? (
              <span className="skill-note">{tUpdate("skip.copy_only")}</span>
            ) : null}
            {skill.management === "unmanaged" ? (
              <span className="skill-note" data-tone="warning">
                {tUpdate("skillRow.noteUnmanaged")}
              </span>
            ) : null}
            {unattached ? (
              <span className="skill-note">{tUpdate("skillRow.noteUnattached")}</span>
            ) : null}
            {broken ? (
              <span className="skill-note" data-tone="negative">
                {tUpdate("skillRow.noteBroken")}
              </span>
            ) : null}
            {hasLocalModificationWarning(skill) ? (
              <span
                data-testid="local-modification-badge"
                className="skill-note"
                data-tone={
                  skill.localModification === "modified" ? "warning" : undefined
                }
                title={
                  skill.localModification === "modified"
                    ? tUpdate("skillRow.localModifiedTitle")
                    : tUpdate("skillRow.localUnknownTitle")
                }
              >
                {tUpdate(LOCAL_MODIFICATION_KEYS[skill.localModification])}
              </span>
            ) : null}
            {skill.warnings.length > 0 &&
            !hasLocalModificationWarning(skill) &&
            !broken ? (
              <Badge variant="warning" title={skill.warnings.join("\n")}>
                {tUpdate("skillRow.warningBadge")}
              </Badge>
            ) : null}
          </div>
          <p className="skill-desc">{skill.description ?? "—"}</p>
        </div>
        <div className="skill-col-source min-w-0">
          <div className="skill-source" title={skill.source ?? undefined}>
            {skill.source ?? tUpdate("dialog.sourceUnknown")}
          </div>
          <div className="skill-updated">
            {formatUpdatedAt(skill.updatedAt)}
          </div>
        </div>
        <div className="skill-col-mounts">
          <AgentAvatars skill={skill} />
        </div>
        <div className="skill-status">
          <UpdateStatus skill={skill} testId="update-badge" />
        </div>
      </button>
      <SkillRowActions
        skill={skill}
        actionsDisabled={actionsDisabled}
        openingFolder={openingFolder}
        checking={checking}
        menuOpen={menuOpen}
        onOpenFolder={onOpenFolder}
        onOpenMenu={onOpenMenu}
        onUpdate={onUpdate}
      />
    </div>
  );
});

export interface SkillRowActionsProps {
  skill: UpdateViewSkill;
  actionsDisabled: boolean;
  openingFolder: boolean;
  checking: boolean;
  menuOpen: boolean;
  menuId?: string;
  updateLabel?: string;
  onOpenFolder: (skill: UpdateViewSkill) => void;
  onOpenMenu: (skill: UpdateViewSkill, anchor: HTMLButtonElement) => void;
  onUpdate: (name: string) => void;
}

export function SkillRowActions({
  skill,
  actionsDisabled,
  openingFolder,
  checking,
  menuOpen,
  menuId = "skill-row-menu",
  updateLabel,
  onOpenFolder,
  onOpenMenu,
  onUpdate,
}: SkillRowActionsProps) {
  const { t: tUpdate } = useTranslation("update");
  return (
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
          aria-label={updateLabel ?? tUpdate("skillRow.updateAria", { name: skill.name })}
          title={
            actionsDisabled
              ? tUpdate("skillRow.updateDisabledTitle")
              : (updateLabel ?? tUpdate("skillRow.updateTitle"))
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
        title={checking ? tUpdate("skillRow.moreChecking") : tUpdate("skillRow.moreTitle")}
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
  );
}
