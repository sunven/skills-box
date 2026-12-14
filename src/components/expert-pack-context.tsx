import { createContext, useCallback, useContext, useMemo, useRef, type ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { listLocalPacks } from "../lib/api";
import { localPacksQueryKey, type LocalPack } from "../lib/expert-packs";
import { joinNames } from "../i18n/format";
import type { ScopeId } from "../lib/types";

const EMPTY_PACKS: LocalPack[] = [];
const EMPTY_PACK_MAP = new Map<string, LocalPack[]>();

const PackContext = createContext<{
  packs: LocalPack[];
  bySkillName: ReadonlyMap<string, LocalPack[]>;
  open: (slug: string, scope?: ScopeId) => void;
}>({ packs: EMPTY_PACKS, bySkillName: EMPTY_PACK_MAP, open: () => {} });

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
  const packs = local.data ?? EMPTY_PACKS;
  const openHandlerRef = useRef(onOpen ?? parent.open);
  openHandlerRef.current = onOpen ?? parent.open;
  const open = useCallback(
    (slug: string, source: ScopeId = scope) => openHandlerRef.current(slug, source),
    [scope],
  );
  const bySkillName = useMemo(() => {
    if (packs.length === 0) return EMPTY_PACK_MAP;
    const map = new Map<string, LocalPack[]>();
    const add = (skillName: string, pack: LocalPack) => {
      const list = map.get(skillName);
      if (list) {
        if (!list.includes(pack)) list.push(pack);
      } else {
        map.set(skillName, [pack]);
      }
    };
    for (const pack of packs) {
      add(pack.snapshot.workflowName, pack);
      for (const member of pack.snapshot.members) {
        add(member.name, pack);
      }
    }
    return map;
  }, [packs]);
  const value = useMemo(
    () => ({ packs, bySkillName, open }),
    [packs, bySkillName, open],
  );
  return <PackContext value={value}>{children}</PackContext>;
}
export function PackLinks({
  name,
  textOnly = false,
}: {
  name: string;
  textOnly?: boolean;
}) {
  const { t } = useTranslation("expert");
  const { bySkillName, open } = useContext(PackContext);
  const related = bySkillName.get(name);
  if (!related?.length) return null;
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
