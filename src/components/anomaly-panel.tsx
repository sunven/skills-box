import { Fragment, useRef, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { AlertTriangle, X } from "lucide-react";
import { Button } from "./ui/button";
import { useModalFocus } from "../hooks/use-modal-focus";
import type { LeafKeys } from "../i18n/catalog";
import type { app } from "../i18n/locales/zh-CN/app";
import type { AnomalyGroup, AnomalyView } from "../lib/types";

type AnomalyLeafKey = Extract<LeafKeys<typeof app>, `anomaly.${string}`>;
type CategoryKey = keyof Pick<
  AnomalyView,
  | "stale"
  | "unmanaged"
  | "broken"
  | "modified"
  | "escape"
  | "pathMissing"
  | "checkFailed"
>;

const LABEL_KEYS = {
  stale: "anomaly.stale.label",
  unmanaged: "anomaly.unmanaged.label",
  broken: "anomaly.broken.label",
  modified: "anomaly.modified.label",
  escape: "anomaly.escape.label",
  pathMissing: "anomaly.pathMissing.label",
  checkFailed: "anomaly.checkFailed.label",
} as const satisfies Record<CategoryKey, AnomalyLeafKey>;

const DESC_KEYS = {
  stale: "anomaly.stale.desc",
  unmanaged: "anomaly.unmanaged.desc",
  broken: "anomaly.broken.desc",
  modified: "anomaly.modified.desc",
  escape: "anomaly.escape.desc",
  pathMissing: "anomaly.pathMissing.desc",
  checkFailed: "anomaly.checkFailed.desc",
} as const satisfies Record<CategoryKey, AnomalyLeafKey>;

const CATEGORIES: readonly CategoryKey[] = [
  "stale",
  "unmanaged",
  "broken",
  "modified",
  "escape",
  "pathMissing",
  "checkFailed",
];

interface AnomalyBannerProps {
  anomalies: AnomalyView;
  onOpen: () => void;
}

export function AnomalyBanner({ anomalies, onOpen }: AnomalyBannerProps) {
  const { t } = useTranslation("app");
  if (anomalies.total === 0) return null;
  return (
    <button
      type="button"
      onClick={onOpen}
      className="anomaly-strip"
      aria-label={t("anomaly.bannerAria", { num: anomalies.total })}
    >
      <AlertTriangle
        className="size-4 shrink-0 self-start"
        aria-hidden="true"
      />
      <span className="min-w-0 flex-1">
        <strong className="font-medium">
          {t("anomaly.bannerTitle", { num: anomalies.total })}
        </strong>
        <span className="text-warning/90">
          {t("anomaly.bannerDetail", {
            stale: anomalies.stale.count,
            unmanaged: anomalies.unmanaged.count,
            broken: anomalies.broken.count,
            modified: anomalies.modified.count,
            escape: anomalies.escape.count,
            pathMissing: anomalies.pathMissing.count,
            checkFailed: anomalies.checkFailed.count,
          })}
        </span>
      </span>
      <span className="link">{t("anomaly.viewLink")}</span>
    </button>
  );
}

interface AnomalyDialogProps {
  anomalies: AnomalyView;
  open: boolean;
  onClose: () => void;
  onProcessStale?: () => void;
  onProcessPathMissing?: () => void;
  disabled?: boolean;
}

function CategoryCard({
  label,
  description,
  group,
  exampleSuffix,
  action,
}: {
  label: string;
  description: string;
  group: AnomalyGroup;
  /** Rendered after each example (`name · suffix`); update-derived groups use it. */
  exampleSuffix?: string;
  action?: ReactNode;
}) {
  const { t } = useTranslation("app");
  return (
    <section className="flex flex-col rounded-lg border border-border bg-raised p-4">
      <div className="flex items-baseline gap-2">
        <strong className="num text-[24px] font-medium leading-none">
          {group.count}
        </strong>
        <span className="text-[13px] font-medium">{label}</span>
      </div>
      <p className="mt-1 text-[12px] leading-relaxed text-muted-foreground">
        {description}
      </p>
      {group.examples.length > 0 ? (
        <ul className="mt-2 space-y-0.5 text-[12px] text-muted-foreground">
          {group.examples.map((example) => (
            <li key={example} className="mono truncate">
              {exampleSuffix
                ? t("anomaly.exampleItem", { name: example, suffix: exampleSuffix })
                : example}
            </li>
          ))}
        </ul>
      ) : null}
      {action ? <div className="mt-auto pt-3">{action}</div> : null}
    </section>
  );
}

export function AnomalyDialog({ anomalies, open, onClose, onProcessStale, onProcessPathMissing, disabled }: AnomalyDialogProps) {
  const { t } = useTranslation("app");
  const closeRef = useRef<HTMLButtonElement>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useModalFocus({
    open,
    panelRef,
    initialFocusRef: closeRef,
    onClose,
  });

  if (!open) return null;

  const active = CATEGORIES.filter(
    (category) => anomalies[category].count > 0,
  );
  const clean = CATEGORIES.filter(
    (category) => anomalies[category].count === 0,
  );

  return (
    <div
      className="modal-overlay"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onCloseRef.current();
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="anomaly-title"
        className="modal-panel max-w-xl"
      >
        <div className="modal-head">
          <div>
            <h2 id="anomaly-title" className="modal-title">
              <AlertTriangle
                className="size-4 text-warning"
                aria-hidden="true"
              />
              {t("anomaly.title")}
            </h2>
            <p className="modal-sub">
              {t("anomaly.sub")}
            </p>
          </div>
          <Button
            ref={closeRef}
            variant="ghost"
            size="icon"
            aria-label={t("anomaly.closeAria")}
            onClick={onClose}
            className="size-7 shrink-0"
          >
            <X className="size-4" aria-hidden="true" />
          </Button>
        </div>

        <div className="modal-body">
          <div
            className={
              active.length > 1 ? "grid gap-3 sm:grid-cols-2" : "grid gap-3"
            }
          >
            {active.map((category) => (
              <CategoryCard
                key={category}
                label={t(LABEL_KEYS[category])}
                description={t(DESC_KEYS[category])}
                group={anomalies[category]}
                exampleSuffix={
                  category === "pathMissing" || category === "checkFailed"
                    ? t(LABEL_KEYS[category])
                    : undefined
                }
                action={
                  category === "stale" && onProcessStale ? (
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={disabled}
                      onClick={onProcessStale}
                    >
                      {t("anomaly.processStale")}
                    </Button>
                  ) : category === "pathMissing" &&
                    onProcessPathMissing ? (
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={disabled}
                      onClick={onProcessPathMissing}
                      aria-label={t("anomaly.clearPathMissingAria")}
                    >
                      {t("anomaly.clearPathMissing")}
                    </Button>
                  ) : null
                }
              />
            ))}
          </div>

          {clean.length > 0 ? (
            <p className="mt-3 text-[12px] leading-relaxed text-muted-foreground">
              <span className="text-faint-foreground">{t("anomaly.cleanPrefix")}</span>
              {clean.map((category, index) => (
                <Fragment key={category}>
                  {index > 0 ? <span aria-hidden="true">{t("anomaly.sep")}</span> : null}
                  <span>{t(LABEL_KEYS[category])}</span>
                </Fragment>
              ))}
            </p>
          ) : null}

          <p className="mt-3 border-t border-border pt-3 text-[12px] text-muted-foreground">
            {t("anomaly.footNote")}
          </p>
        </div>
      </div>
    </div>
  );
}
