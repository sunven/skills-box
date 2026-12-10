import { createContext, useContext, type ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { listLocalPacks } from "../lib/api";
import { localPacksQueryKey, type LocalPack } from "../lib/expert-packs";
import { joinNames } from "../i18n/format";
import type { ScopeId } from "../lib/types";
const PackContext = createContext<{
  packs: LocalPack[];
  open: (slug: string, scope?: ScopeId) => void;
}>({ packs: [], open: () => {} });
export function ExpertPackProvider({
  scope,
  onOpen,
  children,
}: {
  scope: ScopeId;
  onOpen?: (slug: string, scope?: ScopeId) => void;
  children: ReactNode;
}) {
  const parent = useContext(PackContext);
  const local = useQuery({
    queryKey: localPacksQueryKey(scope),
    queryFn: () => listLocalPacks(scope),
    retry: false,
  });
  return (
    <PackContext
      value={{
        packs: local.data ?? [],
        open: (slug, source = scope) => (onOpen ?? parent.open)(slug, source),
      }}
    >
      {children}
    </PackContext>
  );
}
export function PackLinks({
  name,
  textOnly = false,
}: {
  name: string;
  textOnly?: boolean;
}) {
  const { t } = useTranslation("expert");
  const { packs, open } = useContext(PackContext);
  const related = packs.filter(
    (p) =>
      p.snapshot.workflowName === name ||
      p.snapshot.members.some((m) => m.name === name),
  );
  if (!related.length) return null;
  return (
    <span className="pack-links">
      {related.map((p) =>
        textOnly ? (
          <span
            key={p.snapshot.slug}
            className="badge"
            title={t("packContext.packTitle", { name: p.snapshot.displayName })}
          >
            {p.snapshot.displayName}
            {p.snapshot.workflowName === name ? t("packContext.entrySuffix") : ""}
          </span>
        ) : (
          <button
            key={p.snapshot.slug}
            className="badge"
            onClick={() => open(p.snapshot.slug)}
          >
            {t("packContext.badge", { name: p.snapshot.displayName })}
          </button>
        ),
      )}
    </span>
  );
}
export function AffectedPacks({
  names,
  skillIds,
}: {
  names?: string[];
  skillIds?: string[];
}) {
  const { t } = useTranslation("expert");
  const { packs } = useContext(PackContext);
  const related = packs.filter((p) =>
    [p.snapshot.workflowName, ...p.snapshot.members.map((m) => m.name)].some(
      (name) =>
        names?.includes(name) ||
        skillIds?.some((id) => id === name || id.endsWith(`/${name}`)),
    ),
  );
  if (!related.length) return null;
  return (
    <div className="notice" role="note">
      <p>{t("packContext.affectedHeading")}</p>
      <p>{joinNames(related.map((p) => p.snapshot.displayName))}</p>
      <p className="text-sm">{t("packContext.affectedNote")}</p>
    </div>
  );
}
