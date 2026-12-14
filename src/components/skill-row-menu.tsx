import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
} from "react";
import { useTranslation } from "react-i18next";
import { createPortal } from "react-dom";
import {
  FileText,
  Link2,
  RefreshCw,
  Trash2,
  type LucideIcon,
} from "lucide-react";
import { attachableAgents } from "../lib/detail-view";
import type { InventoryAgent, UpdateViewSkill } from "../lib/types";

export type SkillMenuAction = "content" | "check" | "attachments" | "uninstall";

export interface SkillMenuTarget {
  skillId: string;
  anchor: HTMLButtonElement;
}

export function useRowMenu(skills: readonly UpdateViewSkill[]) {
  const [menuTarget, setMenuTarget] = useState<SkillMenuTarget | null>(null);
  const menuSkill = menuTarget
    ? skills.find((skill) => skill.id === menuTarget.skillId)
    : undefined;
  useEffect(() => {
    if (menuTarget && (!menuSkill || !menuTarget.anchor.isConnected)) {
      setMenuTarget(null);
    }
  }, [menuTarget, menuSkill]);
  const openMenu = useCallback(
    (skill: UpdateViewSkill, anchor: HTMLButtonElement) => {
      setMenuTarget((current) =>
        current?.skillId === skill.id ? null : { skillId: skill.id, anchor },
      );
    },
    [],
  );
  const closeMenu = useCallback(
    (restoreFocus = false) => {
      if (restoreFocus && menuTarget?.anchor.isConnected) {
        menuTarget.anchor.focus({ preventScroll: true });
      }
      setMenuTarget(null);
    },
    [menuTarget],
  );
  return { menuTarget, menuSkill, openMenu, closeMenu };
}

export interface RowMenuItem {
  id: string;
  label: string;
  icon: LucideIcon;
  reason?: string | null;
  danger?: boolean;
}

export function RowMenu({
  id = "skill-row-menu",
  items,
  ariaLabel,
  target,
  onSelect,
  onClose,
}: {
  id?: string;
  items: RowMenuItem[];
  ariaLabel: string;
  target: SkillMenuTarget;
  onSelect: (id: string) => void;
  onClose: (restoreFocus?: boolean) => void;
}) {
  const menuRef = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState<{
    top: number;
    left: number;
  } | null>(null);
  // Reasons change an item's height, so the menu re-measures when they do.
  const itemsKey = items
    .map((item) => `${item.id}:${item.label}:${item.reason ?? ""}`)
    .join("|");

  const updatePosition = useCallback(() => {
    const menu = menuRef.current;
    if (!menu) return;
    const anchor = target.anchor.getBoundingClientRect();
    const list = target.anchor.closest(".list-scroll")?.getBoundingClientRect();
    if (
      !target.anchor.isConnected ||
      (list && (anchor.bottom < list.top || anchor.top > list.bottom))
    ) {
      onClose(false);
      return;
    }
    const rect = menu.getBoundingClientRect();
    const below = anchor.bottom + 6;
    setPosition({
      left: Math.max(
        8,
        Math.min(anchor.right - rect.width, window.innerWidth - rect.width - 8),
      ),
      top: Math.max(
        8,
        below + rect.height <= window.innerHeight - 8
          ? below
          : anchor.top - rect.height - 6,
      ),
    });
  }, [target, onClose]);

  useLayoutEffect(() => {
    updatePosition();
  }, [updatePosition, itemsKey]);

  const positioned = position !== null;
  useLayoutEffect(() => {
    if (!positioned) return;
    menuRef.current
      ?.querySelector<HTMLElement>('[role="menuitem"]')
      ?.focus({ preventScroll: true });
  }, [target, positioned]);

  useEffect(() => {
    const outside = (event: PointerEvent) => {
      if (
        event.target instanceof Node &&
        !menuRef.current?.contains(event.target) &&
        !target.anchor.contains(event.target)
      )
        onClose(false);
    };
    const dismiss = () => onClose(false);
    const scroll = (event: Event) => {
      if (
        event.target instanceof Node &&
        menuRef.current?.contains(event.target)
      )
        return;
      updatePosition();
    };
    document.addEventListener("pointerdown", outside);
    document.addEventListener("scroll", scroll, true);
    window.addEventListener("resize", dismiss);
    return () => {
      document.removeEventListener("pointerdown", outside);
      document.removeEventListener("scroll", scroll, true);
      window.removeEventListener("resize", dismiss);
    };
  }, [target, onClose, updatePosition]);

  const handleKeys = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      onClose(true);
      return;
    }
    if (event.key === "Tab") {
      onClose(true);
      return;
    }
    if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) return;
    event.preventDefault();
    const buttons = [
      ...(menuRef.current?.querySelectorAll<HTMLButtonElement>(
        '[role="menuitem"]',
      ) ?? []),
    ];
    const current = buttons.indexOf(
      document.activeElement as HTMLButtonElement,
    );
    const next =
      event.key === "Home"
        ? 0
        : event.key === "End"
          ? buttons.length - 1
          : (current + (event.key === "ArrowDown" ? 1 : -1) + buttons.length) %
            buttons.length;
    buttons[next]?.focus();
  };

  return createPortal(
    <div
      ref={menuRef}
      id={id}
      role="menu"
      aria-label={ariaLabel}
      className="skill-row-menu"
      style={{
        top: position?.top ?? 0,
        left: position?.left ?? 0,
        visibility: position ? "visible" : "hidden",
      }}
      onKeyDown={handleKeys}
    >
      {items.map((item) => {
        const Icon = item.icon;
        return (
          <button
            key={item.id}
            type="button"
            role="menuitem"
            tabIndex={-1}
            aria-disabled={Boolean(item.reason)}
            title={item.reason ?? item.label}
            className="skill-menu-item"
            data-danger={item.danger || undefined}
            onClick={() => {
              if (item.reason) return;
              onClose(true);
              onSelect(item.id);
            }}
          >
            <Icon aria-hidden="true" />
            <span>
              <span>{item.label}</span>
              {item.reason ? <small>{item.reason}</small> : null}
            </span>
          </button>
        );
      })}
    </div>,
    document.body,
  );
}

export function SkillRowMenu({
  skill,
  target,
  agents,
  actionsDisabled,
  checkingUpdates,
  onAction,
  onClose,
}: {
  skill: UpdateViewSkill;
  target: SkillMenuTarget;
  agents: InventoryAgent[];
  actionsDisabled: boolean;
  checkingUpdates: boolean;
  onAction: (skill: UpdateViewSkill, action: SkillMenuAction) => void;
  onClose: (restoreFocus?: boolean) => void;
}) {
  const { t } = useTranslation("update");
  const managed = skill.management === "managed";
  const canAttach = attachableAgents(agents, skill.attachments).length > 0;
  const canDetach = skill.attachments.some(
    (attachment) => attachment.detachable,
  );
  const scopeReason = actionsDisabled ? t("menu.scopeReason") : null;
  const managementReason = managed
    ? null
    : skill.management === "copy_only"
      ? t("menu.copyOnlyReason")
      : t("menu.unmanagedReason");
  const items: RowMenuItem[] = [
    {
      id: "content",
      label: t("menu.content"),
      icon: FileText,
      reason: null,
    },
    {
      id: "check",
      label: t("menu.check"),
      icon: RefreshCw,
      reason:
        scopeReason ??
        managementReason ??
        (skill.sourceType === "skillhub-pack" ? t("menu.packReason") : null) ??
        (checkingUpdates ? t("menu.checkingReason") : null),
    },
    {
      id: "attachments",
      label: t("menu.attachments"),
      icon: Link2,
      reason:
        scopeReason ??
        managementReason ??
        (!skill.canonicalPath
          ? t("skillRow.openFolderUnavailable")
          : !canAttach && !canDetach
            ? t("menu.noAgentsReason")
            : null),
    },
    {
      id: "uninstall",
      label: t("menu.uninstall"),
      icon: Trash2,
      danger: true,
      reason: scopeReason,
    },
  ];

  return (
    <RowMenu
      items={items}
      ariaLabel={t("menu.aria", { name: skill.name })}
      target={target}
      onSelect={(id) => onAction(skill, id as SkillMenuAction)}
      onClose={onClose}
    />
  );
}
