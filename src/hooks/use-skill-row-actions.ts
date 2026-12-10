import { useCallback, useEffect, useRef, useState } from "react";
import { asAppError, fallbackError, openSkillFolder } from "../lib/api";
import i18n from "../i18n";
import { useSkillCheckCompletion } from "./use-updates";
import type {
  AppError,
  ScopeId,
  UpdateViewSkill,
} from "../lib/types";

interface RowActionNotice {
  name: string;
  error: AppError;
}

/** The list is keyed by Scope/revision, so old completions cannot affect it. */
export function useSkillRowActions({
  scope,
  checkRevision,
  onCheckUpdates,
}: {
  scope: ScopeId;
  checkRevision?: string;
  onCheckUpdates: (skillIds: string[]) => boolean;
}) {
  const mounted = useRef(false);
  const pendingFolders = useRef(new Set<string>());
  const [openingFolders, setOpeningFolders] = useState<ReadonlySet<string>>(
    new Set(),
  );
  const [checkingName, setCheckingName] = useState<string | null>(null);
  const [notice, setNotice] = useState<RowActionNotice | null>(null);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const openFolder = useCallback(
    async (skill: UpdateViewSkill) => {
      if (pendingFolders.current.has(skill.id)) return;
      pendingFolders.current.add(skill.id);
      setOpeningFolders(new Set(pendingFolders.current));
      setNotice(null);
      try {
        await openSkillFolder(skill.id, scope);
      } catch (cause) {
        if (mounted.current) {
          setNotice({
            name: skill.name,
            error: asAppError(cause) ?? fallbackError(i18n.t("skillRow.openFolderFailed", { ns: "update" })),
          });
        }
      } finally {
        pendingFolders.current.delete(skill.id);
        if (mounted.current) setOpeningFolders(new Set(pendingFolders.current));
      }
    },
    [scope],
  );

  const checkSkill = useCallback(
    (skill: UpdateViewSkill) => {
      if (!onCheckUpdates([skill.id])) return;
      setNotice(null);
      setCheckingName(skill.name);
    },
    [onCheckUpdates],
  );

  const completeCheck = useCallback((name: string, error: AppError | null) => {
    if (error) setNotice({ name, error });
    setCheckingName(null);
  }, []);
  useSkillCheckCompletion({
    scope,
    checkRevision,
    name: checkingName,
    onComplete: completeCheck,
  });

  const dismissNotice = useCallback(() => setNotice(null), []);
  return {
    openingFolders,
    checkingName,
    notice,
    openFolder,
    checkSkill,
    dismissNotice,
  };
}
