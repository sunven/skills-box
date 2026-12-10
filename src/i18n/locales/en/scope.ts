import type { Catalog } from "../../catalog";
import type { zhCN } from "../zh-CN";

export const scope = {
  label: "Scope",
  global: "Global",
  project: "Project",
  switchToGlobal: "Switch to Global",
  switchToProject: "Switch Project",
  switchToProjectNamed: "Switch to Project {{name}}",
  selectProject: "Select a Project",
  addProject: "Add Project",
  noProjects: "No Projects added yet",
  unavailable: "Unavailable",
  error: "Error",
  updateCount_one: "{{count}} update",
  updateCount_other: "{{count}} updates",
  relocate: "Relocate Project",
  relocateNamed: "Relocate Project {{name}}",
  forget: "Forget Project",
  forgetNamed: "Forget Project {{name}}",
  forgetTitle: "Remove from the list (files are kept)",
  globalPurpose: {
    user: "Global · native user configuration",
    skills: "Global · ~/.agents/skills",
  },
} as const satisfies Catalog<typeof zhCN.scope>;
