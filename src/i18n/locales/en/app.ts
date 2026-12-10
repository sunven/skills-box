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
  lock: {
    unsupported: "Unsupported lock version",
    corrupt: "Lock corrupt",
    unreadable: "Lock read failed",
    rootUnavailable: "Root path unavailable",
    readFailed: "Read failed",
    loading: "Reading…",
    ok: "OK",
    none: "—",
  },
  lastCheck: {
    checked: "Last check: {{time}}",
    never: "Not checked yet",
  },
  statusFilter: {
    all: "All",
    update: "Update available",
    current: "Up to date",
    unknown: "Unknown",
    anomaly: "Anomaly",
    unmanaged: "Unmanaged",
  },
  sort: {
    recent: "Recently updated",
    name: "Name",
    source: "Source",
  },
  sourceUnknown: "Source unknown",
  unknownError: "Unknown error",
  httpsOnly: "Only https links can be opened through the opener.",
  pickProjectFolder: "Choose the project directory",
  cli: {
    recentCall: "Recent call · {{time}} · {{status}}",
    call: "{{time}} · {{status}}",
    status: {
      running: "Command running",
      succeeded: "Command executed",
      failed: "Command failed",
      cancelled: "Command cancelled",
    },
  },
} as const satisfies Catalog<typeof zhCN.app>;
