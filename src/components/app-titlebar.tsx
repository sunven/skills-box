import { createContext, useContext, useLayoutEffect, useState, type Dispatch, type ReactNode, type SetStateAction } from "react";
import { useTranslation } from "react-i18next";
import { ArrowLeft, Settings } from "lucide-react";
import { currentPlatform } from "../i18n";
import { Button } from "./ui/button";

interface BackAction {
  label: string;
  onBack: () => void;
}

const BackActionContext = createContext<BackAction | null>(null);
const SetBackActionContext = createContext<Dispatch<SetStateAction<BackAction | null>>>(() => {});

export function TitlebarNavigationProvider({ children }: { children: ReactNode }) {
  const [backAction, setBackAction] = useState<BackAction | null>(null);
  return (
    <SetBackActionContext value={setBackAction}>
      <BackActionContext value={backAction}>{children}</BackActionContext>
    </SetBackActionContext>
  );
}

export function TitlebarBack({ label, onBack, active = true }: BackAction & { active?: boolean }) {
  const setBackAction = useContext(SetBackActionContext);
  useLayoutEffect(() => {
    if (!active) return;
    const action = { label, onBack };
    setBackAction(action);
    return () => setBackAction((current) => current === action ? null : current);
  }, [active, label, onBack, setBackAction]);
  return null;
}

interface AppTitlebarProps {
  settingsOpen: boolean;
  disabled: boolean;
  onOpenSettings: () => void;
  onBack?: () => void;
}

export function AppTitlebar({ settingsOpen, disabled, onOpenSettings, onBack }: AppTitlebarProps) {
  const { t } = useTranslation("app");
  const pageBack = useContext(BackActionContext);
  const backAction = pageBack ?? (onBack ? { label: t("backToSkills"), onBack } : null);
  const isMac = currentPlatform() === "macos";
  return (
    <div className="app-titlebar" role="toolbar" aria-label={t("windowTitlebar")}>
      {isMac ? (
        <span className="app-titlebar-name" data-tauri-drag-region>Skills Box</span>
      ) : null}
      {backAction ? (
        <Button variant="ghost" size="sm" className="titlebar-back" disabled={disabled} onClick={backAction.onBack}>
          <ArrowLeft aria-hidden="true" />
          {backAction.label}
        </Button>
      ) : null}
      <div className="app-titlebar-drag" {...(isMac ? { "data-tauri-drag-region": "" } : {})} />
      <Button
        variant="ghost"
        size="icon"
        className="titlebar-settings"
        aria-label={t("settings")}
        aria-pressed={settingsOpen}
        title={t("settings")}
        disabled={disabled}
        onClick={onOpenSettings}
      >
        <Settings aria-hidden="true" />
      </Button>
    </div>
  );
}
