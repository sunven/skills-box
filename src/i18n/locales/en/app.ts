import type { Catalog } from "../../catalog";
import type { zhCN } from "../zh-CN";

export const app = {
  quitFailed: "Could not quit the app.",
  saveScopeFailed: "Could not save the current Scope.",
  installingUpdate: "Installing the App update and preparing to restart; the app cannot be closed and no new writes can start for now.",
  globalScope: "Global",
  projectScope: "Project · {{name}}",
  currentProject: "current Project",
  closeProjectNotice: "Close the project change notice",
  close: "Close",
  backToSkills: "Back to skills",
  windowTitlebar: "Window title bar",
  settings: "Settings",
} as const satisfies Catalog<typeof zhCN.app>;
