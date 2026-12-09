import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import { afterEach } from "vitest";
// Components call useTranslation without going through main.tsx, so i18next has
// to be initialized here or `t` returns raw keys. No startup locale is injected
// in jsdom, which pins every test to zh-CN.
import "../i18n";
import { resetFakeBackends } from "./fake-backend";

afterEach(() => {
  cleanup();
  resetFakeBackends();
  clearMocks();
  localStorage.clear();
});
