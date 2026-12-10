import { useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { ShieldCheck, X } from "lucide-react";
import { Button } from "./ui/button";
import { useModalFocus } from "../hooks/use-modal-focus";
import { skillAutoUpdateStateQueryKey } from "../hooks/use-skill-auto-update";
import {
  asAppError,
  fallbackError,
  getSkillAutoUpdateEligibility,
  setSkillAutoUpdate,
} from "../lib/api";
import { joinNames } from "../i18n/format";
import { GLOBAL_SCOPE, type AppError, type ScopeId, type UpdateViewSkill } from "../lib/types";

interface SkillAutoUpdateControlProps {
  scope: ScopeId;
  skill: UpdateViewSkill;
  disabled: boolean;
}

const BLOCKER_KEYS = {
  localDiff: "skillAutoUpdate.control.blockerLocalDiff",
  localUnknown: "skillAutoUpdate.control.blockerLocalUnknown",
  copyAttach: "skillAutoUpdate.control.blockerCopyAttach",
  brokenAttach: "skillAutoUpdate.control.blockerBrokenAttach",
  pathMissing: "skillAutoUpdate.control.blockerPathMissing",
  checkFailed: "skillAutoUpdate.control.blockerCheckFailed",
  updateUnknown: "skillAutoUpdate.control.blockerUpdateUnknown",
} as const;

type BlockerKey = (typeof BLOCKER_KEYS)[keyof typeof BLOCKER_KEYS];

function blockersFor(skill: UpdateViewSkill): BlockerKey[] {
  const blockers: BlockerKey[] = [];
  if (skill.localModification === "modified") {
    blockers.push(BLOCKER_KEYS.localDiff);
  } else if (skill.localModification === "unknown") {
    blockers.push(BLOCKER_KEYS.localUnknown);
  }
  if (skill.attachments.some((attachment) => attachment.mode === "copy")) {
    blockers.push(BLOCKER_KEYS.copyAttach);
  }
  if (skill.attachments.some((attachment) => attachment.mode === "broken")) {
    blockers.push(BLOCKER_KEYS.brokenAttach);
  }
  if (skill.update === "path_missing") {
    blockers.push(BLOCKER_KEYS.pathMissing);
  } else if (skill.update === "error") {
    blockers.push(BLOCKER_KEYS.checkFailed);
  } else if (skill.update === "unknown") {
    blockers.push(BLOCKER_KEYS.updateUnknown);
  }
  return blockers;
}

export function SkillAutoUpdateControl({
  scope,
  skill,
  disabled,
}: SkillAutoUpdateControlProps) {
  const { t } = useTranslation("settings");
  const queryClient = useQueryClient();
  const eligibilityKey = [
    "skillAutoUpdateEligibility",
    scope,
    skill.id,
  ] as const;
  const eligibility = useQuery({
    queryKey: eligibilityKey,
    queryFn: () => getSkillAutoUpdateEligibility(scope, skill.id),
    enabled: scope === GLOBAL_SCOPE,
  });
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);

  useModalFocus({
    open: confirmOpen,
    panelRef,
    initialFocusRef: closeRef,
    onClose: () => {
      if (!pending) setConfirmOpen(false);
    },
    canClose: () => !pending,
  });

  if (scope !== GLOBAL_SCOPE) return null;

  const enabled = eligibility.data?.policyEnabled ?? false;
  const permanentEligible = eligibility.data?.permanentEligible ?? false;
  const blockers = blockersFor(skill);
  const readError =
    eligibility.isError
      ? asAppError(eligibility.error) ??
        fallbackError(t("skillAutoUpdate.control.readError"))
      : null;

  async function apply(next: boolean) {
    if (disabled || pending) return;
    setPending(true);
    setError(null);
    try {
      await setSkillAutoUpdate(scope, skill.id, next);
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: eligibilityKey }),
        queryClient.invalidateQueries({
          queryKey: skillAutoUpdateStateQueryKey(GLOBAL_SCOPE),
        }),
      ]);
      setConfirmOpen(false);
    } catch (failure) {
      setError(
        asAppError(failure) ?? fallbackError(t("skillAutoUpdate.control.updateError")),
      );
    } finally {
      setPending(false);
    }
  }

  return (
    <section className="detail-section" aria-label={t("skillAutoUpdate.control.sectionAria")}>
      <div className="flex items-center justify-between gap-2">
        <h4 className="detail-section-title">{t("skillAutoUpdate.control.heading")}</h4>
        {eligibility.isPending ? (
          <span className="text-[12px] text-muted-foreground">{t("skillAutoUpdate.control.reading")}</span>
        ) : permanentEligible ? (
          <Button
            variant={enabled ? "default" : "outline"}
            size="sm"
            role="switch"
            aria-checked={enabled}
            aria-label={t("skillAutoUpdate.control.sectionAria")}
            data-testid="skill-auto-update-toggle"
            disabled={disabled || pending}
            onClick={() => {
              if (enabled) {
                void apply(false);
              } else {
                setError(null);
                setConfirmOpen(true);
              }
            }}
          >
            {enabled ? t("skillAutoUpdate.control.on") : t("skillAutoUpdate.control.off")}
          </Button>
        ) : null}
      </div>

      {permanentEligible ? (
        <p className="mt-2 text-[12px] text-muted-foreground">
          {enabled
            ? t("skillAutoUpdate.control.onNote")
            : t("skillAutoUpdate.control.offNote")}
        </p>
      ) : eligibility.data?.permanentReason ? (
        <p className="mt-2 text-[12px] text-muted-foreground">
          {t("skillAutoUpdate.control.unsupported", { reason: eligibility.data.permanentReason })}
        </p>
      ) : null}

      {permanentEligible && blockers.length > 0 ? (
        <div className="notice mt-2.5" data-tone="warning">
          <p>
            {enabled ? t("skillAutoUpdate.control.enabledSkip") : t("skillAutoUpdate.control.wouldSkip")}
            {joinNames(blockers.map((key) => t(key)))}
          </p>
        </div>
      ) : null}

      {readError ? (
        <div className="notice mt-2.5" data-tone="negative" role="alert">
          <p>{readError.message}</p>
          {readError.hint ? <p className="mt-1">{readError.hint}</p> : null}
        </div>
      ) : null}

      {error ? (
        <div className="notice mt-2.5" data-tone="negative" role="alert">
          <p>{error.message}</p>
          {error.detail ? <p className="mt-1">{error.detail}</p> : null}
        </div>
      ) : null}

      {confirmOpen ? (
        <div
          className="modal-overlay"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget && !pending) {
              setConfirmOpen(false);
            }
          }}
        >
          <div
            ref={panelRef}
            role="dialog"
            aria-modal="true"
            aria-labelledby="skill-auto-update-title"
            data-testid="skill-auto-update-confirm"
            className="modal-panel max-w-lg"
          >
            <div className="modal-head">
              <div>
                <h2 id="skill-auto-update-title" className="modal-title">
                  <ShieldCheck
                    className="size-4 text-muted-foreground"
                    aria-hidden="true"
                  />
                  {t("skillAutoUpdate.control.confirmTitle", { name: skill.name })}
                </h2>
                <p className="modal-sub">
                  {t("skillAutoUpdate.control.confirmSub")}
                </p>
              </div>
              <Button
                ref={closeRef}
                variant="ghost"
                size="icon"
                aria-label={t("skillAutoUpdate.control.closeAria")}
                disabled={pending}
                onClick={() => setConfirmOpen(false)}
                className="size-7 shrink-0"
              >
                <X className="size-4" aria-hidden="true" />
              </Button>
            </div>
            <div className="modal-body">
              <ul className="space-y-1.5 text-[13px]">
                <li>{t("skillAutoUpdate.control.bullet1")}</li>
                <li>{t("skillAutoUpdate.control.bullet2")}</li>
                <li>
                  {t("skillAutoUpdate.control.bullet3")}
                </li>
                <li>{t("skillAutoUpdate.control.bullet4")}</li>
              </ul>
            </div>
            <div className="modal-foot">
              <div className="modal-foot-note">{t("skillAutoUpdate.control.footNote")}</div>
              <div className="flex items-center gap-2">
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={pending}
                  onClick={() => setConfirmOpen(false)}
                >
                  {t("skillAutoUpdate.control.cancel")}
                </Button>
                <Button
                  size="sm"
                  aria-busy={pending}
                  disabled={pending || disabled}
                  onClick={() => void apply(true)}
                >
                  {pending ? t("skillAutoUpdate.control.pending") : t("skillAutoUpdate.control.confirm")}
                </Button>
              </div>
            </div>
          </div>
        </div>
      ) : null}
    </section>
  );
}
