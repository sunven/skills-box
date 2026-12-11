import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClientProvider } from "@tanstack/react-query";
import { describe, expect, it } from "vitest";
import App from "./App";
import { skillDirQueryKey, skillFileQueryKey } from "./hooks/use-skill-content";
import { skillQueryKey } from "./hooks/use-skill-detail";
import { API_COMMANDS } from "./lib/api";
import { createQueryClient } from "./lib/query-client";
import type {
  ProjectEntry,
  ProjectList,
  ScopeId,
  SkillAutoUpdateRunResult,
  SkillAutoUpdateState,
  UpdateSkillResult,
} from "./lib/types";
import { GLOBAL_SCOPE } from "./lib/types";
import { createFakeBackend, emptyUpdateReport } from "./test/fake-backend";
import { healthyReport } from "./test/fixtures";
import { makeSkill, makeSnapshot } from "./test/inventory-fixtures";

const candidate: UpdateSkillResult = {
  name: "alpha",
  source: "acme/skills",
  ref: "main",
  lockHash: "a".repeat(40),
  remoteHash: "b".repeat(40),
  state: "update",
  cached: false,
  lastSuccessAtEpochMs: 1,
  previousState: null,
  error: null,
  note: null,
};

function autoUpdateState(enabled: boolean): SkillAutoUpdateState {
  return {
    policies: enabled
      ? [
          {
            skillName: "alpha",
            source: "acme/skills",
            sourceType: "github",
            sourceCoordinate: "acme/skills",
            itemCoordinate: "skills/alpha/SKILL.md",
            status: "active",
            blockers: [],
            consecutiveFailures: 0,
            createdAtEpochMs: 1,
            updatedAtEpochMs: 1,
          },
        ]
      : [],
    lastRun: null,
    lastDeferred: null,
    suspended: null,
    warnings: [],
  };
}

function backendWith(
  policiesEnabled: boolean,
  result: SkillAutoUpdateRunResult | null = null,
) {
  return createFakeBackend({
    data: {
      environment: healthyReport(),
      snapshot: makeSnapshot({
        skills: [
          makeSkill({
            name: "alpha",
            canonicalPath: "~/.agents/skills/alpha",
          }),
        ],
      }),
      updateReport: emptyUpdateReport({
        skills: [candidate],
        checkedAtEpochMs: 1,
        lastSuccessAtEpochMs: 1,
      }),
    },
    commands: {
      get_skill_auto_update_state: () => autoUpdateState(policiesEnabled),
      start_skill_auto_update: () => result,
    },
  }).install();
}

function renderApp(queryClient = createQueryClient()) {
  return render(
    <QueryClientProvider client={queryClient}>
      <App />
    </QueryClientProvider>,
  );
}

describe("skill auto-update scheduling", () => {
  it("runs the unattended pass after the automatic Global check", async () => {
    const backend = backendWith(true);
    renderApp();

    await waitFor(() =>
      expect(backend.count(API_COMMANDS.startSkillAutoUpdate)).toBe(1),
    );
    expect(
      backend.callsOf(API_COMMANDS.startSkillAutoUpdate)[0].payload.skillIds,
    ).toEqual(["alpha"]);
  });

  it("refreshes cached details, directories and files for updated Skills", async () => {
    backendWith(true, {
      summary: {
        startedAtEpochMs: 1,
        finishedAtEpochMs: 2,
        outcome: "ok",
        entries: [{ skillId: "alpha", skillName: "alpha", state: "updated" }],
      },
      warnings: [],
    });
    const client = createQueryClient();
    const keys = (name: string) => [
      skillQueryKey(GLOBAL_SCOPE, name),
      skillDirQueryKey(GLOBAL_SCOPE, name, ""),
      skillFileQueryKey(GLOBAL_SCOPE, name, "SKILL.md"),
    ];
    for (const name of ["alpha", "beta"]) {
      for (const key of keys(name)) client.setQueryData(key, {});
    }
    renderApp(client);

    await waitFor(() => {
      for (const key of keys("alpha")) {
        expect(client.getQueryState(key)?.isInvalidated).toBe(true);
      }
    });
    for (const key of keys("beta")) {
      expect(client.getQueryState(key)?.isInvalidated).toBe(false);
    }
  });

  it("does not trigger the pass from a manual check", async () => {
    const backend = backendWith(true);
    renderApp();

    await waitFor(() =>
      expect(backend.count(API_COMMANDS.startSkillAutoUpdate)).toBe(1),
    );
    const button = await screen.findByRole("button", { name: "检查更新" });
    await waitFor(() => expect(button).not.toBeDisabled());
    fireEvent.click(button);
    await waitFor(() =>
      expect(backend.count(API_COMMANDS.checkUpdates)).toBeGreaterThan(1),
    );
    await waitFor(() =>
      expect(screen.getByTestId("last-update-check")).not.toHaveTextContent(
        "正在检查",
      ),
    );
    expect(backend.count(API_COMMANDS.startSkillAutoUpdate)).toBe(1);
  });

  it("does nothing when no policy is enabled", async () => {
    const backend = backendWith(false);
    renderApp();

    await waitFor(() =>
      expect(backend.count(API_COMMANDS.checkUpdates)).toBeGreaterThan(0),
    );
    await waitFor(() =>
      expect(screen.getByTestId("last-update-check")).not.toHaveTextContent(
        "正在检查",
      ),
    );
    expect(backend.count(API_COMMANDS.startSkillAutoUpdate)).toBe(0);
  });

  it("checks Global even while a Project scope is active", async () => {
    const id = "11111111-1111-4111-8111-111111111111";
    const projectScope: ScopeId = `project:${id}`;
    const project: ProjectEntry = {
      id,
      root: "/tmp/project",
      displayName: "project",
      addedAt: 1,
      lastOpenedAt: 1,
      checkRevision: "initial",
      available: true,
    };
    const projects: ProjectList = {
      projects: [project],
      lastActiveScope: projectScope,
      warnings: [],
    };
    const backend = createFakeBackend({
      data: {
        environment: healthyReport(),
        projects,
        snapshots: {
          [projectScope]: makeSnapshot({ skills: [] }),
        },
        updateReports: {
          [GLOBAL_SCOPE]: emptyUpdateReport({
            skills: [candidate],
            checkedAtEpochMs: 1,
            lastSuccessAtEpochMs: 1,
          }),
        },
      },
      commands: {
        get_skill_auto_update_state: () => autoUpdateState(true),
        start_skill_auto_update: () => null,
      },
    }).install();
    renderApp();

    await waitFor(() =>
      expect(backend.count(API_COMMANDS.startSkillAutoUpdate)).toBe(1),
    );
    expect(
      backend.callsOf(API_COMMANDS.startSkillAutoUpdate)[0].payload.skillIds,
    ).toEqual(["alpha"]);
  });
});
