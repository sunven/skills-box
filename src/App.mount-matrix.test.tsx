import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { QueryClientProvider } from "@tanstack/react-query";
import { describe, expect, it } from "vitest";
import App from "./App";
import { createQueryClient } from "./lib/query-client";
import type { InventoryAgent, InventorySnapshot } from "./lib/types";
import { createFakeBackend } from "./test/fake-backend";
import { healthyReport } from "./test/fixtures";
import {
  attachment,
  claudeAgent,
  codexAgent,
  makeSkill,
  makeSnapshot,
} from "./test/inventory-fixtures";

const qoderAgent: InventoryAgent = {
  id: "qoder",
  displayName: "Qoder",
  universal: false,
  shared: false,
  globalSkillsDir: "~/.qoder/skills",
  origin: "catalog",
  detected: true,
};

function snapshot(): InventorySnapshot {
  const agents = [claudeAgent, qoderAgent, codexAgent];
  const skills = [
    makeSkill({
      name: "alpha",
      attachments: [attachment("claude-code", "link")],
    }),
    makeSkill({ name: "beta" }),
    makeSkill({
      name: "gamma",
      attachments: [
        attachment("claude-code", "link"),
        attachment("qoder", "link"),
      ],
    }),
  ];
  return makeSnapshot({ skills, agents, installTargets: agents });
}

function renderApp() {
  const queryClient = createQueryClient();
  return render(
    <QueryClientProvider client={queryClient}>
      <App />
    </QueryClientProvider>,
  );
}

function mockCommands(inventory: InventorySnapshot) {
  return createFakeBackend({
    data: { snapshot: inventory, environment: healthyReport() },
  }).install();
}

describe("mount matrix view", () => {
  it("shows attachable agents and folds universal agents out", async () => {
    mockCommands(snapshot());
    renderApp();
    await screen.findByText("beta");

    fireEvent.click(screen.getByTestId("skill-view-matrix"));

    const matrix = await screen.findByTestId("mount-matrix");
    expect(
      within(matrix).getByRole("columnheader", { name: /Claude Code/ }),
    ).toBeInTheDocument();
    expect(
      within(matrix).getByRole("columnheader", { name: /Qoder/ }),
    ).toBeInTheDocument();
    expect(
      within(matrix).queryByRole("columnheader", { name: /Codex/ }),
    ).toBeNull();
  });

  it("filters to rows with an actionable gap", async () => {
    mockCommands(snapshot());
    renderApp();
    await screen.findByText("beta");

    fireEvent.click(screen.getByTestId("skill-view-matrix"));
    const matrix = await screen.findByTestId("mount-matrix");
    expect(within(matrix).getByText("gamma")).toBeInTheDocument();

    fireEvent.click(screen.getByTestId("matrix-gap-filter"));

    expect(within(matrix).queryByText("gamma")).toBeNull();
    expect(within(matrix).getByText("alpha")).toBeInTheDocument();
    expect(within(matrix).getByText("beta")).toBeInTheDocument();
  });

  it("attaches a missing cell and refreshes the matrix", async () => {
    mockCommands(snapshot());
    renderApp();
    await screen.findByText("beta");

    fireEvent.click(screen.getByTestId("skill-view-matrix"));
    await screen.findByTestId("mount-matrix");

    const cell = screen.getByTestId("matrix-cell-beta-claude-code");
    expect(cell).toHaveAttribute("data-action", "attach");
    fireEvent.click(cell);

    const dialog = await screen.findByTestId("matrix-attach-dialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "确认挂载" }));

    await waitFor(() =>
      expect(
        screen.getByTestId("matrix-cell-beta-claude-code"),
      ).toHaveAttribute("data-mode", "link"),
    );
    expect(screen.queryByTestId("matrix-attach-dialog")).toBeNull();
  });

  it("detaches an attached cell through the existing confirmation", async () => {
    mockCommands(snapshot());
    renderApp();
    await screen.findByText("beta");

    fireEvent.click(screen.getByTestId("skill-view-matrix"));
    await screen.findByTestId("mount-matrix");

    fireEvent.click(screen.getByTestId("matrix-cell-alpha-claude-code"));

    const dialog = await screen.findByTestId("detach-dialog");
    expect(within(dialog).getByTestId("detach-agent")).toHaveTextContent(
      "Claude Code",
    );
    fireEvent.click(within(dialog).getByRole("button", { name: "确认断开" }));

    await waitFor(() =>
      expect(
        screen.getByTestId("matrix-cell-alpha-claude-code"),
      ).toHaveAttribute("data-action", "attach"),
    );
    expect(screen.queryByTestId("detach-dialog")).toBeNull();
  });
});
