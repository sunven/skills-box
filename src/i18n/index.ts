import i18n from "i18next";
import { initReactI18next } from "react-i18next";

import type { SupportedLocale } from "../lib/types";
import { en } from "./locales/en";
import { zhCN } from "./locales/zh-CN";

export const SUPPORTED_LOCALES: readonly SupportedLocale[] = ["zh-CN", "en"];

declare global {
  interface Window {
    /** Injected by the Rust startup script; absent in tests and the preview harness. */
    __SKILLS_BOX_LOCALE__?: string;
    /** Injected by the Rust startup script ("macos" | "windows" | "linux"). */
    __SKILLS_BOX_PLATFORM__?: string;
  }
}

export function currentPlatform(): "macos" | "windows" | "linux" {
  const injected = typeof window === "undefined" ? undefined : window.__SKILLS_BOX_PLATFORM__;
  if (injected === "windows" || injected === "macos" || injected === "linux") {
    return injected;
  }
  if (typeof navigator !== "undefined" && /Windows/i.test(navigator.userAgent)) {
    return "windows";
  }
  return "macos";
}

const resources = { "zh-CN": zhCN, en } as const;

function isSupported(value: unknown): value is SupportedLocale {
  return typeof value === "string" && SUPPORTED_LOCALES.includes(value as SupportedLocale);
}

/**
 * The locale the backend resolved at startup. The fallback keeps tests and the
 * preview harness pinned to the language their fixtures are written in.
 */
export function initialLocale(): SupportedLocale {
  const injected = typeof window === "undefined" ? undefined : window.__SKILLS_BOX_LOCALE__;
  return isSupported(injected) ? injected : "zh-CN";
}

const lng = initialLocale();

// Inline resources plus initAsync:false make initialization synchronous, so the
// first render already has translations and never flashes another language.
void i18n.use(initReactI18next).init({
  resources,
  lng,
  fallbackLng: "zh-CN",
  defaultNS: "settings",
  initAsync: false,
  interpolation: { escapeValue: false },
  react: { useSuspense: false },
});

document.documentElement.lang = lng;
document.documentElement.dataset.platform = currentPlatform();

export default i18n;
