import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { QueryClientProvider } from "@tanstack/react-query";
import { describe, expect, it } from "vitest";
import App from "./App";
import { API_COMMANDS } from "./lib/api";
import { createQueryClient } from "./lib/query-client";
import type { SkillAutoUpdateState } from "./lib/types";
import { createFakeBackend } from "./test/fake-backend";
import { healthyReport } from "./test/fixtures";
import { makeSkill, makeSnapshot } from "./test/inventory-fixtures";

function snapshot() {
  return makeSnapshot({
    skills: [
      makeSkill({
        name: "alpha",
        description: "Alpha skill",
        canonicalPath: "~/.agents/skills/alpha",
      }),
    ],
  });
}

function renderApp() {
  const queryClient = createQueryClient();
  return render(
    <QueryClientProvider client={queryClient}>
      <App />
    </QueryClientProvider>,
  );
}

async function openSettings() {
  fireEvent.click(await screen.findByRole("button", { name: "设置" }));
  await screen.findByRole("heading", { name: "设置" });
}

describe("skill auto-update UI", () => {
  it("enables and disables a policy from the Skill detail", async () => {
    const backend = createFakeBackend({
      data: { snapshot: snapshot(), environment: healthyReport() },
    }).install();
    renderApp();

    fireEvent.click(await screen.findByTestId("skill-row"));
    const toggle = await screen.findByTestId("skill-auto-update-toggle");
    expect(toggle).toHaveAttribute("aria-checked", "false");
    fireEvent.click(toggle);

    const confirm = await screen.findByTestId("skill-auto-update-confirm");
    fireEvent.click(
      within(confirm).getByRole("button", { name: "确认开启" }),
    );

    await waitFor(() =>
      expect(
        backend.callsOf(API_COMMANDS.setSkillAutoUpdate)[0]?.payload,
      ).toMatchObject({ scope: "global", skillId: "alpha", enabled: true }),
    );
    await waitFor(() =>
      expect(screen.getByTestId("skill-auto-update-toggle")).toHaveTextContent(
        "已开启",
      ),
    );

    fireEvent.click(screen.getByTestId("skill-auto-update-toggle"));
    await waitFor(() =>
      expect(
        backend.callsOf(API_COMMANDS.setSkillAutoUpdate)[1]?.payload,
      ).toMatchObject({ scope: "global", skillId: "alpha", enabled: false }),
    );
    await waitFor(() =>
      expect(screen.getByTestId("skill-auto-update-toggle")).toHaveTextContent(
        "未开启",
      ),
    );
  });

  it("lists policies and the last run summary in settings", async () => {
    const lastRun = {
      startedAtEpochMs: 1_795_000_000_000,
      finishedAtEpochMs: 1_795_000_001_000,
      outcome: "ok" as const,
      entries: [
        {
          skillId: "alpha",
          skillName: "alpha",
          state: "updated" as const,
          target: { kind: "git_commit", value: "0123456789ab" },
          command: "npx -y skills@latest add acme/skills#0123 -y",
          backupPath: "/tmp/backups/alpha",
          logPath: "/tmp/logs/alpha.jsonl",
        },
      ],
    };
    let store: SkillAutoUpdateState = {
      policies: [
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
      ],
      lastRun,
      lastDeferred: null,
      suspended: null,
      warnings: [],
    };
    const backend = createFakeBackend({
      data: { snapshot: snapshot(), environment: healthyReport() },
      commands: {
        get_skill_auto_update_state: () => store,
        set_skill_auto_update: ({ enabled }) => {
          store = {
            ...store,
            policies: enabled ? store.policies : [],
          };
          return store;
        },
      },
    }).install();
    renderApp();
    await openSettings();
    const menu = within(
      screen.getByRole("navigation", { name: "设置菜单" }),
    );
    fireEvent.click(menu.getByRole("button", { name: "Skill 自动更新" }));

    const section = within(
      screen.getByRole("region", { name: "Skill 自动更新" }),
    );
    expect((await section.findAllByText("alpha")).length).toBeGreaterThan(0);
    expect(section.getByText("已更新")).toBeInTheDocument();
    expect(
      section.getByText("npx -y skills@latest add acme/skills#0123 -y"),
    ).toBeInTheDocument();
    expect(section.getByText(/备份：\/tmp\/backups\/alpha/)).toBeInTheDocument();

    fireEvent.click(section.getByRole("button", { name: "关闭" }));
    await waitFor(() =>
      expect(
        backend.callsOf(API_COMMANDS.setSkillAutoUpdate)[0]?.payload,
      ).toMatchObject({ scope: "global", skillId: "alpha", enabled: false }),
    );
    expect(
      await section.findByText(/还没有开启任何策略/),
    ).toBeInTheDocument();
  });
});
