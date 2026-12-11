import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { QueryClientProvider } from "@tanstack/react-query";
import { expect, it } from "vitest";
import App from "./App";
import { createQueryClient } from "./lib/query-client";
import type { InventorySkill, ProjectEntry, ScopeId } from "./lib/types";
import { createFakeBackend } from "./test/fake-backend";
import { codexAgent, makeSkill, makeSnapshot } from "./test/inventory-fixtures";

const project: ProjectEntry = {
  id: "11111111-1111-4111-8111-111111111111", root: "/tmp/project", displayName: "project",
  addedAt: 1, lastOpenedAt: 1, available: true, checkRevision: "initial",
};
const scope: ScopeId = `project:${project.id}`;

const review = makeSkill({
  id: `${scope}/review`, name: "review", management: "unmanaged", canonicalPath: null,
});

function setup(skills: InventorySkill[]) {
  const backend = createFakeBackend({
    autoTasks: { delayMs: 10 },
    data: {
      snapshot: makeSnapshot({ skills: [] }),
      snapshots: { [scope]: makeSnapshot({ skills, agents: [codexAgent] }) },
      projects: { projects: [project], lastActiveScope: scope, warnings: [] },
    },
  }).install();
  render(<QueryClientProvider client={createQueryClient()}><App /></QueryClientProvider>);
  return backend;
}

it("copies an unmanaged skill from project details and opens global on request", async () => {
  const backend = setup([review]);
  fireEvent.click(await screen.findByTestId("skill-row"));
  const detail = within(await screen.findByTestId("detail-drawer"));
  fireEvent.click(detail.getByRole("button", { name: "复制到全局" }));
  const dialog = within(await screen.findByTestId("batch-dialog"));
  const confirm = dialog.getByRole("button", { name: /确认复制到全局/ });
  await waitFor(() => expect(confirm).toBeEnabled());
  expect(dialog.getByRole("checkbox", { name: "选择 Agent Claude Code" })).not.toBeChecked();
  expect(backend.count("start_batch")).toBe(0);
  fireEvent.click(confirm);
  expect(await dialog.findByText("已复制到全局")).toBeInTheDocument();
  expect(screen.getByTestId("project-header")).toBeInTheDocument();
  fireEvent.click(dialog.getByRole("button", { name: "查看全局" }));
  await waitFor(() => expect(screen.queryByTestId("project-header")).not.toBeInTheDocument());
  expect(await screen.findByTestId("skill-row")).toHaveTextContent("review");
});

it("previews global attachments separately from copies in a project selection", async () => {
  setup([review, makeSkill({ id: `${scope}/git-skill`, name: "git-skill", sourceType: "github" })]);
  fireEvent.click(await screen.findByRole("checkbox", { name: "选择 skill review" }));
  fireEvent.click(screen.getByRole("checkbox", { name: "选择 skill git-skill" }));
  fireEvent.click(screen.getByRole("button", { name: "批量复制到全局" }));
  const dialog = within(await screen.findByTestId("batch-dialog"));
  fireEvent.click(await dialog.findByRole("checkbox", { name: "选择 Agent Claude Code" }));
  const confirm = await dialog.findByRole("button", { name: "确认复制到全局 (3)" });
  await waitFor(() => expect(confirm).toBeEnabled());
  expect(dialog.getByText("2 个复制 · 1 个挂载")).toBeInTheDocument();
  fireEvent.click(confirm);
  const result = within(await dialog.findByTestId("batch-result"));
  expect(result.getAllByText("已复制到全局")).toHaveLength(2);
  expect(result.getByText("已挂载")).toBeInTheDocument();
});
