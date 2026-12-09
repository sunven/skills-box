import { useTranslation } from "react-i18next";
import { UPDATE_STATE_KEYS } from "../lib/inventory-view";
import { updateBadgeTitle } from "../lib/update-view";
import type { UpdateViewSkill } from "../lib/types";

/** The five-state update chip shared by the list row and the detail pane. */
export function UpdateStatus({
  skill,
  testId,
}: {
  skill: UpdateViewSkill;
  testId: string;
}) {
  const { t } = useTranslation("update");
  const tone =
    skill.update === "update"
      ? "accent"
      : skill.update === "error" || skill.update === "path_missing"
        ? "negative"
        : "muted";
  return (
    <span
      data-testid={testId}
      className="status-chip"
      data-tone={tone}
      title={updateBadgeTitle(skill, t)}
    >
      {t(UPDATE_STATE_KEYS[skill.update])}
    </span>
  );
}
