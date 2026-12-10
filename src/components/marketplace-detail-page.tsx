import { useEffect, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { ExternalLink } from "lucide-react";
import { TitlebarBack } from "./app-titlebar";
import { asAppError, fallbackError, getMarketplaceSkill, openExternalUrl } from "../lib/api";
import { findInstalledSkill, marketplaceAddress, marketplaceKey, type MarketplaceSkill } from "../lib/marketplace";
import type { InventorySnapshot, ScopeId } from "../lib/types";
import { Button } from "./ui/button";
import { MarketplaceContentBrowser } from "./marketplace-content-browser";
import { MarketplaceStats } from "./marketplace-stats";
import { MarketplaceInstallDialog } from "./marketplace-install-dialog";
import { MutationError } from "./mutation/mutation-error";

interface Props {
  active?: boolean;
  summary: MarketplaceSkill;
  scope: ScopeId;
  scopeLabel: string;
  snapshot?: InventorySnapshot;
  disabled: boolean;
  onBack: () => void;
  onView: (name: string) => void;
  onInstallOpenChange: (open: boolean) => void;
}

export function MarketplaceDetailPage({
  active = true, summary, scope, scopeLabel, snapshot, disabled, onBack, onView, onInstallOpenChange,
}: Props) {
  const { t } = useTranslation("marketplace");
  const headingRef = useRef<HTMLHeadingElement>(null);
  const actionRef = useRef<HTMLButtonElement>(null);
  const wasInstallOpen = useRef(false);
  const [installTarget, setInstallTarget] = useState<{ scope: ScopeId; label: string } | null>(null);
  const coordinate = summary.coordinate;
  const detail = useQuery({
    queryKey: ["marketplace", "detail", marketplaceKey(coordinate)],
    queryFn: () => getMarketplaceSkill(coordinate),
    retry: false,
    staleTime: 60_000,
  });
  const data = detail.data;
  const skill = data ?? summary;
  const installed = findInstalledSkill(
    snapshot?.skills,
    "skillhub",
    marketplaceAddress(coordinate),
  );
  const collision = data?.originalName
    ? snapshot?.skills.find((entry) => entry.name === data.originalName && entry !== installed)
    : undefined;

  useEffect(() => {
    headingRef.current?.focus({ preventScroll: true });
  }, []);
  useEffect(() => () => onInstallOpenChange(false), [onInstallOpenChange]);
  useEffect(() => {
    if (installTarget) {
      wasInstallOpen.current = true;
    } else if (wasInstallOpen.current) {
      wasInstallOpen.current = false;
      actionRef.current?.focus({ preventScroll: true });
    }
  }, [installTarget]);

  function closeInstall() {
    setInstallTarget(null);
    onInstallOpenChange(false);
  }

  return (
    <>
      <TitlebarBack active={active} label={t("detailPage.backToList")} onBack={onBack} />
      <main className="marketplace-detail-page" aria-labelledby="marketplace-detail-title" inert={installTarget !== null}>
        <div className="marketplace-detail-bar">
          <div className="marketplace-detail-bar-inner">
            <span className="marketplace-detail-bar-name" title={skill.name}>{skill.name}</span>
            <div className="marketplace-detail-action">
              <span className="marketplace-detail-target" aria-live="polite">{t("detailPage.installTo", { scope: scopeLabel })}</span>
              <Button
                ref={actionRef}
                size="sm"
                title={t("detailPage.scopeTitle", { scope: scopeLabel })}
                disabled={!snapshot || (!installed && (disabled || !data || !!collision || !!data.installError))}
                onClick={() => {
                  if (installed) {
                    onView(installed.name);
                  } else {
                    setInstallTarget({ scope, label: scopeLabel });
                    onInstallOpenChange(true);
                  }
                }}
              >
                {installed ? t("detailPage.viewInstalled") : t("detailPage.install")}
              </Button>
            </div>
          </div>
        </div>
        <div className="marketplace-detail-content">
          <header className="marketplace-detail-header">
            <div className="marketplace-detail-identity">
              <span className="marketplace-detail-icon" aria-hidden="true">{Array.from(skill.name.trim())[0] ?? "S"}</span>
              <div>
                <h1 id="marketplace-detail-title" ref={headingRef} tabIndex={-1}>{skill.name}</h1>
                <p className="marketplace-detail-coordinate">{marketplaceAddress(coordinate)}</p>
              </div>
            </div>
            <div className="marketplace-detail-metadata">
              <span>{t("detailPage.fromSkillHub")}</span>
              {skill.publisher ? <span>{t("detailPage.publisher", { name: skill.publisher })}</span> : null}
              {skill.version ? <span className="badge">{t("detailPage.platformVersion", { version: skill.version })}</span> : null}
            </div>
            {skill.description ? <p className="marketplace-detail-description">{skill.description}</p> : null}
            <div className="marketplace-detail-links">
              <MarketplaceStats stars={skill.stars} downloads={skill.downloads} />
              <Button variant="ghost" size="sm" onClick={() => void openExternalUrl(skill.officialUrl)}>
                <ExternalLink aria-hidden="true" />
                {t("detailPage.officialPage")}
              </Button>
            </div>
            {data?.requirements.length ? (
              <div className="marketplace-detail-requirements">
                {data.requirements.map((requirement) => <p key={requirement}>{requirement}</p>)}
              </div>
            ) : null}
          </header>
          {detail.isPending ? <p className="marketplace-detail-status" role="status">{t("detailPage.loading")}</p> : null}
          {detail.isError ? (
            <div className="marketplace-detail-status" role="alert">
              {data ? <p>{t("detailPage.refreshFailed")}</p> : null}
              <MutationError error={asAppError(detail.error) ?? fallbackError(t("detailPage.readFailed"))} />
              <Button variant="outline" size="sm" disabled={detail.isFetching} onClick={() => void detail.refetch()}>{t("detailPage.retryDetail")}</Button>
            </div>
          ) : null}
          {data ? (
            <>
              <MutationError error={data.installError} />
              {collision ? (
                <p className="notice" role="alert">
                  {t("detailPage.collision", {
                    name: collision.name,
                    source: collision.source ?? t("detailPage.localSkill"),
                  })}
                </p>
              ) : null}
              <MarketplaceContentBrowser source={{ kind: "skillhub", detail: data }} active={active} />
            </>
          ) : null}
        </div>
      </main>
      {installTarget && data ? (
        <MarketplaceInstallDialog
          coordinate={coordinate}
          initialDetail={data}
          scope={installTarget.scope}
          scopeLabel={installTarget.label}
          snapshot={scope === installTarget.scope ? snapshot : undefined}
          disabled={disabled || scope !== installTarget.scope}
          onClose={closeInstall}
          onView={onView}
        />
      ) : null}
    </>
  );
}
