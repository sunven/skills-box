import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { QueryClientProvider } from "@tanstack/react-query";
import { describe, expect, it } from "vitest";
import App from "./App";
import { createQueryClient } from "./lib/query-client";
import {
  createFakeBackend,
  type FakeBackendOptions,
} from "./test/fake-backend";
import { nodeMissingReport } from "./test/fixtures";
import { marketplaceCli, marketplaceSkill } from "./test/marketplace-fixtures";
import { makeSkill, makeSnapshot } from "./test/inventory-fixtures";
import type { InventorySnapshot } from "./lib/types";

function setup(options: FakeBackendOptions = {}) {
  const backend = createFakeBackend(options).install();
  render(
    <QueryClientProvider client={createQueryClient()}>
      <App />
    </QueryClientProvider>,
  );
  return backend;
}
async function openMarket() {
  fireEvent.click(await screen.findByRole("button", { name: "技能市场" }));
  await screen.findByRole("button", { name: marketplaceSkill.name });
}
async function openDetail() {
  await openMarket();
  fireEvent.click(screen.getByRole("button", { name: marketplaceSkill.name }));
  const page = await screen.findByRole("main", { name: marketplaceSkill.name });
  await within(page).findByText(/平台版本：1.2.0/);
  return page;
}
async function openInstallation() {
  const page = await openDetail();
  fireEvent.click(within(page).getByRole("button", { name: "安装" }));
  return screen.findByRole("dialog", { name: `安装 · ${marketplaceSkill.name}` });
}

describe("SkillHub marketplace", () => {
  it("reads the complete overview in a page and switches to the exact source without opening installation", async () => {
    const backend = setup({
      commands: {
        get_marketplace_skill: () => ({
          ...marketplaceSkill,
          requirements: ["运行此技能需要 API Key；请按技能说明配置。"],
        }),
      },
    });
    const page = await openDetail();
    expect(screen.queryByRole("dialog", { name: `安装 · ${marketplaceSkill.name}` })).not.toBeInTheDocument();
    expect(within(page).getByRole("region", { name: "skill 概述" })).toHaveTextContent("使用技能前，请选择笔记目录。");
    expect(within(page).getByLabelText("收藏：109")).toHaveTextContent("109");
    expect(within(page).getByLabelText("下载量：11,384,000")).toHaveTextContent("11,384,000");
    expect(within(page).getByText(/运行此技能需要 API Key/)).toBeInTheDocument();
    expect(within(page).getByRole("tab", { name: "概述" })).toHaveAttribute("aria-selected", "true");
    expect(within(page).getByRole("tab", { name: "文件" })).toHaveAttribute("aria-selected", "false");
    expect(within(page).queryByText(/name: workspace-notes/)).not.toBeInTheDocument();
    fireEvent.click(within(page).getByRole("button", { name: "查看原文" }));
    expect(within(page).getByLabelText("SKILL.md 原文").textContent).toBe(marketplaceSkill.markdown);
    fireEvent.click(within(page).getByRole("button", { name: "返回渲染" }));
    expect(within(page).getByTestId("skill-markdown-rendered")).toBeInTheDocument();
    fireEvent.click(within(page).getByRole("button", { name: "官方页面" }));
    await waitFor(() => expect(backend.callsOf("open_external_url")[0]?.payload.url).toBe(marketplaceSkill.officialUrl));
    expect(backend.count("prepare_marketplace_install")).toBe(0);
    expect(backend.count("get_marketplace_cli")).toBe(0);
    expect(backend.count("list_marketplace_files")).toBe(0);
  });

  it("returns to the same list position, query, filters, page and unsubmitted input", async () => {
    const backend = setup({
      commands: {
        list_marketplace_skills: ({ page }) => ({ skills: [marketplaceSkill], total: 49, page, pageSize: 24 }),
      },
    });
    await openMarket();
    const input = screen.getByRole("textbox", { name: "搜索 SkillHub" });
    fireEvent.change(input, { target: { value: "notes" } });
    fireEvent.click(screen.getByRole("button", { name: "搜索" }));
    fireEvent.click(screen.getByRole("button", { name: "下载量" }));
    const category = screen.getByRole("combobox", { name: "场景分类" });
    await within(category).findByRole("option", { name: "开发编程" });
    fireEvent.change(category, { target: { value: "dev-programming" } });
    fireEvent.change(screen.getByRole("combobox", { name: "API Key 筛选" }), { target: { value: "required" } });
    await waitFor(() => expect(screen.getByRole("button", { name: "下一页" })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: "下一页" }));
    await screen.findByText(/共 49 项 · 第 2 页/);
    fireEvent.change(input, { target: { value: "draft not submitted" } });
    const list = screen.getByRole("main", { name: "技能市场" });
    list.scrollTop = 420;
    const opener = screen.getByRole("button", { name: marketplaceSkill.name });
    fireEvent.click(opener);
    const page = await screen.findByRole("main", { name: marketplaceSkill.name });
    expect(within(page).queryByRole("button", { name: "返回列表" })).not.toBeInTheDocument();
    const titlebar = within(screen.getByRole("toolbar", { name: "窗口标题栏" }));
    expect(titlebar.queryByRole("button", { name: "返回 skills" })).not.toBeInTheDocument();
    fireEvent.click(titlebar.getByRole("button", { name: "返回列表" }));
    expect(titlebar.getByRole("button", { name: "返回 skills" })).toBeEnabled();
    expect(list.scrollTop).toBe(420);
    expect(opener).toHaveFocus();
    expect(input).toHaveValue("draft not submitted");
    expect(category).toHaveValue("dev-programming");
    expect(screen.getByRole("combobox", { name: "API Key 筛选" })).toHaveValue("required");
    expect(screen.getByRole("button", { name: "下载量" })).toHaveAttribute("aria-pressed", "true");
    expect(backend.callsOf("list_marketplace_skills").slice(-1)[0].payload).toEqual({
      keyword: "notes", page: 2, sort: "downloads", category: "dev-programming", apiKey: "required",
    });
  });

  it("preserves the reading state across scopes and waits for the new inventory before offering installation", async () => {
    const scope = "project:11111111-1111-4111-8111-111111111111" as const;
    let release: ((value: InventorySnapshot) => void) | undefined;
    const backend = setup({
      data: {
        snapshot: makeSnapshot({ skills: [makeSkill({ name: "local-name", source: "@example/workspace-notes", sourceType: "skillhub", sourceVersion: "1.0.0" })] }),
        projects: { projects: [{ id: scope.slice(8), root: "/tmp/project", displayName: "Example", addedAt: 1, lastOpenedAt: 1, available: true }], lastActiveScope: "global", warnings: [] },
      },
      commands: {
        get_inventory: (args, fake) => args.scope === scope
          ? new Promise((resolve) => { release = resolve; })
          : fake.dispatch("get_inventory", args),
      },
    });
    const page = await openDetail();
    expect(within(page).getByRole("button", { name: "查看已安装 skill" })).toBeEnabled();
    expect(within(page).getByText("平台版本：1.2.0")).toBeInTheDocument();
    fireEvent.click(within(page).getByRole("button", { name: "查看原文" }));
    page.scrollTop = 360;
    fireEvent.click(screen.getByRole("button", { name: "切换到项目 Example", hidden: true }));
    await waitFor(() => expect(release).toBeDefined());
    expect(within(page).getByRole("button", { name: "安装" })).toBeDisabled();
    expect(within(page).queryByRole("button", { name: "查看已安装 skill" })).not.toBeInTheDocument();
    release!(makeSnapshot());
    await waitFor(() => expect(within(page).getByRole("button", { name: "安装" })).toBeEnabled());
    expect(page.scrollTop).toBe(360);
    expect(within(page).getByLabelText("SKILL.md 原文").textContent).toBe(marketplaceSkill.markdown);
    expect(within(page).getByText("安装到：项目 · Example")).toBeInTheDocument();
    expect(backend.count("get_marketplace_skill")).toBe(1);
    within(page).getByRole("button", { name: "安装" }).focus();
    fireEvent.click(within(page).getByRole("button", { name: "安装" }));
    const dialog = await screen.findByRole("dialog", { name: `安装 · ${marketplaceSkill.name}` });
    expect(within(screen.getByRole("toolbar", { name: "窗口标题栏" })).getByRole("button", { name: "返回列表" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "切换到全局" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "切换到全局" }));
    expect(backend.callsOf("set_active_scope").slice(-1)[0].payload.scope).toBe(scope);
    fireEvent.click(within(dialog).getByRole("button", { name: "关闭安装" }));
    expect(page.scrollTop).toBe(360);
    expect(within(page).getByRole("button", { name: "安装" })).toHaveFocus();
    fireEvent.click(screen.getByRole("button", { name: "切换到全局" }));
    await within(page).findByRole("button", { name: "查看已安装 skill" });
  });

  it("retains the result until dismissal, then refreshes the detail action without navigating away", async () => {
    setup({ autoTasks: { delayMs: 5 } });
    const dialog = await openInstallation();
    const page = screen.getByRole("main", { name: marketplaceSkill.name });
    page.scrollTop = 280;
    fireEvent.click(within(dialog).getByLabelText("Claude Code"));
    fireEvent.click(within(dialog).getByRole("button", { name: "预览安装" }));
    fireEvent.click(await within(dialog).findByRole("button", { name: "确认安装" }));
    await waitFor(() => expect(screen.getByTestId("marketplace-result")).toHaveAttribute("data-overall", "success"));
    expect(dialog).toBeInTheDocument();
    fireEvent.click(within(dialog).getByRole("button", { name: "返回详情" }));
    await within(page).findByRole("button", { name: "查看已安装 skill" });
    expect(dialog).not.toBeInTheDocument();
    expect(page.scrollTop).toBe(280);
    fireEvent.click(within(page).getByRole("button", { name: "查看已安装 skill" }));
    expect(await screen.findByRole("heading", { name: "workspace-notes" })).toBeInTheDocument();
  });

  it("keeps the install dialog and target fixed while preview preparation is pending", async () => {
    let release: (() => void) | undefined;
    const backend = setup({
      commands: {
        prepare_marketplace_install: (args, fake) => new Promise((resolve) => {
          release = () => resolve(fake.dispatch("prepare_marketplace_install", args));
        }),
      },
    });
    const dialog = await openInstallation();
    fireEvent.click(within(dialog).getByLabelText("Claude Code"));
    fireEvent.click(within(dialog).getByRole("button", { name: "预览安装" }));
    await waitFor(() => expect(release).toBeDefined());
    expect(within(dialog).getByRole("button", { name: "关闭安装" })).toBeDisabled();
    fireEvent.keyDown(document, { key: "Escape" });
    expect(dialog).toBeInTheDocument();
    release!();
    expect(await within(dialog).findByRole("button", { name: "确认安装" })).toBeEnabled();
    expect(backend.callsOf("prepare_marketplace_install")[0].payload.scope).toBe("global");
    fireEvent.keyDown(document, { key: "Escape" });
    expect(dialog).not.toBeInTheDocument();
    expect(screen.getByRole("main", { name: marketplaceSkill.name })).toBeInTheDocument();
  });

  it("keeps the selected identity visible after a detail failure and retries before allowing installation", async () => {
    let fail = true;
    const backend = setup({
      commands: {
        get_marketplace_skill: () => {
          if (fail) throw { code: "marketplace.unavailable", message: "详情暂时不可用", retryable: true };
          return { ...marketplaceSkill, stars: null, downloads: 0 };
        },
      },
    });
    await openMarket();
    fireEvent.click(screen.getByRole("button", { name: marketplaceSkill.name }));
    const page = await screen.findByRole("main", { name: marketplaceSkill.name });
    await within(page).findByText("详情暂时不可用");
    expect(within(page).getByText("@example/workspace-notes")).toBeInTheDocument();
    expect(within(page).getByRole("button", { name: "安装" })).toBeDisabled();
    expect(within(page).queryByRole("region", { name: "skill 概述" })).not.toBeInTheDocument();
    fail = false;
    fireEvent.click(within(page).getByRole("button", { name: "重试详情" }));
    await within(page).findByRole("region", { name: "skill 概述" });
    expect(within(page).getByRole("button", { name: "安装" })).toBeEnabled();
    expect(within(page).getByLabelText("收藏：平台未提供")).toHaveTextContent("—");
    expect(within(page).getByLabelText("下载量：0")).toHaveTextContent("0");
    expect(backend.count("prepare_marketplace_install")).toBe(0);
  });

  it("combines API Key filtering with category, search, sorting and pagination", async () => {
    const backend = setup({
      commands: {
        list_marketplace_skills: ({ keyword, page, sort, category, apiKey }) => ({
          skills: [{ ...marketplaceSkill, name: keyword || category || apiKey !== "all"
            ? `${apiKey}-${keyword}-${category}-${sort}-${page}` : marketplaceSkill.name }],
          total: 49, page, pageSize: 24,
        }),
      },
    });
    await openMarket();
    const apiKey = screen.getByRole("combobox", { name: "API Key 筛选" });
    expect(apiKey).toHaveValue("all");
    fireEvent.click(screen.getByRole("button", { name: "下一页" }));
    await waitFor(() => expect(backend.callsOf("list_marketplace_skills").slice(-1)[0].payload.page).toBe(2));
    fireEvent.change(apiKey, { target: { value: "required" } });
    await screen.findByRole("button", { name: "required---score-1" });
    const category = screen.getByRole("combobox", { name: "场景分类" });
    await within(category).findByRole("option", { name: "开发编程" });
    fireEvent.change(category, { target: { value: "dev-programming" } });
    await screen.findByRole("button", { name: "required--dev-programming-score-1" });
    fireEvent.change(screen.getByRole("textbox", { name: "搜索 SkillHub" }), { target: { value: "notes" } });
    fireEvent.click(screen.getByRole("button", { name: "搜索" }));
    await screen.findByRole("button", { name: "required-notes-dev-programming-score-1" });
    fireEvent.click(screen.getByRole("button", { name: "近期飙升" }));
    await screen.findByRole("button", { name: "required-notes-dev-programming-trending-1" });
    fireEvent.click(screen.getByRole("button", { name: "下一页" }));
    await screen.findByRole("button", { name: "required-notes-dev-programming-trending-2" });
    fireEvent.change(apiKey, { target: { value: "none" } });
    await screen.findByRole("button", { name: "none-notes-dev-programming-trending-1" });
    expect(backend.callsOf("list_marketplace_skills").slice(-1)[0].payload).toEqual({
      keyword: "notes", page: 1, sort: "trending", category: "dev-programming", apiKey: "none",
    });
    const calls = backend.count("list_marketplace_skills");
    fireEvent.change(apiKey, { target: { value: "required" } });
    await screen.findByRole("button", { name: "required-notes-dev-programming-trending-1" });
    expect(backend.count("list_marketplace_skills")).toBe(calls);
    fireEvent.change(apiKey, { target: { value: "all" } });
    await screen.findByRole("button", { name: "all-notes-dev-programming-trending-1" });
  });

  it("ignores late API Key results and identifies the retained filter after failure", async () => {
    let release: ((value: { skills: (typeof marketplaceSkill)[]; total: number; page: number; pageSize: number }) => void) | undefined;
    setup({
      commands: {
        list_marketplace_skills: ({ apiKey, sort, page }) => {
          if (sort === "updated_at") throw { code: "marketplace.unavailable", message: "请求失败", retryable: true };
          if (apiKey === "required") return new Promise((resolve) => { release = resolve; });
          return { skills: [{ ...marketplaceSkill, name: apiKey === "all" ? marketplaceSkill.name : "无需密钥结果" }], total: 25, page, pageSize: 24 };
        },
      },
    });
    await openMarket();
    const apiKey = screen.getByRole("combobox", { name: "API Key 筛选" });
    fireEvent.change(apiKey, { target: { value: "required" } });
    await waitFor(() => expect(release).toBeDefined());
    fireEvent.change(apiKey, { target: { value: "none" } });
    await screen.findByRole("button", { name: "无需密钥结果" });
    release!({ skills: [{ ...marketplaceSkill, name: "过期密钥筛选结果" }], total: 1, page: 1, pageSize: 24 });
    fireEvent.click(screen.getByRole("button", { name: "最近上新" }));
    expect(await screen.findByText(/保留上次成功结果：默认目录，第 1 页（全部 · 无需 API Key）/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "无需密钥结果" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "过期密钥筛选结果" })).not.toBeInTheDocument();
  });

  it("combines category, search and sorting, resets pagination and separates category caches", async () => {
    const backend = setup({
      commands: {
        list_marketplace_skills: ({ keyword, page, sort, category }) => ({
          skills: [{
            ...marketplaceSkill,
            name: keyword || category ? `${keyword}-${category}-${sort}-${page}` : marketplaceSkill.name,
          }],
          total: 49,
          page,
          pageSize: 24,
        }),
      },
    });
    await openMarket();
    const category = await screen.findByRole("combobox", { name: "场景分类" });
    await within(category).findByRole("option", { name: "开发编程" });
    fireEvent.change(screen.getByRole("textbox", { name: "搜索 SkillHub" }), {
      target: { value: "notes" },
    });
    fireEvent.click(screen.getByRole("button", { name: "搜索" }));
    await screen.findByRole("button", { name: "notes--score-1" });
    fireEvent.click(screen.getByRole("button", { name: "下载量" }));
    await screen.findByRole("button", { name: "notes--downloads-1" });
    fireEvent.click(screen.getByRole("button", { name: "下一页" }));
    await screen.findByRole("button", { name: "notes--downloads-2" });
    fireEvent.change(category, { target: { value: "dev-programming" } });
    await screen.findByRole("button", { name: "notes-dev-programming-downloads-1" });
    expect(backend.callsOf("list_marketplace_skills").slice(-1)[0].payload).toEqual({
      keyword: "notes", page: 1, sort: "downloads", category: "dev-programming", apiKey: "all",
    });
    fireEvent.click(screen.getByRole("button", { name: "下一页" }));
    await screen.findByRole("button", { name: "notes-dev-programming-downloads-2" });
    fireEvent.click(screen.getByRole("button", { name: "近期飙升" }));
    await screen.findByRole("button", { name: "notes-dev-programming-trending-1" });
    fireEvent.change(screen.getByRole("textbox", { name: "搜索 SkillHub" }), {
      target: { value: "code" },
    });
    fireEvent.click(screen.getByRole("button", { name: "搜索" }));
    await screen.findByRole("button", { name: "code-dev-programming-trending-1" });
    expect(backend.callsOf("list_marketplace_skills").slice(-1)[0].payload).toEqual({
      keyword: "code", page: 1, sort: "trending", category: "dev-programming", apiKey: "all",
    });
    fireEvent.change(category, { target: { value: "knowledge-management" } });
    await screen.findByRole("button", { name: "code-knowledge-management-trending-1" });
    const calls = backend.count("list_marketplace_skills");
    fireEvent.change(category, { target: { value: "dev-programming" } });
    await screen.findByRole("button", { name: "code-dev-programming-trending-1" });
    expect(backend.count("list_marketplace_skills")).toBe(calls);
    fireEvent.change(category, { target: { value: "" } });
    await screen.findByRole("button", { name: "code--trending-1" });
  });

  it("ignores late category responses and labels the retained category after failure", async () => {
    let release: ((value: { skills: (typeof marketplaceSkill)[]; total: number; page: number; pageSize: number }) => void) | undefined;
    setup({
      commands: {
        list_marketplace_skills: ({ category, page }) => {
          if (category === "dev-programming") return new Promise((resolve) => { release = resolve; });
          if (category === "professional") throw { code: "marketplace.unavailable", message: "请求失败", retryable: true };
          return { skills: [{ ...marketplaceSkill, name: category ? "知识库结果" : marketplaceSkill.name }], total: 25, page, pageSize: 24 };
        },
      },
    });
    await openMarket();
    const category = screen.getByRole("combobox", { name: "场景分类" });
    await within(category).findByRole("option", { name: "开发编程" });
    fireEvent.change(category, { target: { value: "dev-programming" } });
    await waitFor(() => expect(release).toBeDefined());
    fireEvent.change(category, { target: { value: "knowledge-management" } });
    await screen.findByRole("button", { name: "知识库结果" });
    release!({ skills: [{ ...marketplaceSkill, name: "过期分类结果" }], total: 1, page: 1, pageSize: 24 });
    fireEvent.change(category, { target: { value: "professional" } });
    expect(await screen.findByText(/保留上次成功结果：默认目录，第 1 页（全部 · 知识管理）/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "知识库结果" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "过期分类结果" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "下一页" })).toBeDisabled();
  });

  it("keeps the catalog available when categories fail and allows retry", async () => {
    let fail = true;
    setup({
      commands: {
        list_marketplace_categories: (args, fake) => {
          if (fail) throw { code: "marketplace.unavailable", message: "分类请求失败", retryable: true };
          return fake.dispatch("list_marketplace_categories", args);
        },
      },
    });
    await openMarket();
    expect(await screen.findByText("场景分类加载失败。")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "场景分类" })).toBeDisabled();
    fail = false;
    fireEvent.click(screen.getByRole("button", { name: "重试分类" }));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "场景分类" })).toBeEnabled());
    expect(screen.getByRole("option", { name: "开发编程" })).toBeInTheDocument();
    expect(screen.queryByText("场景分类加载失败。")).not.toBeInTheDocument();
  });

  it("keeps search and sorting across pages, resets the page on sort changes, and separates caches", async () => {
    const backend = setup({
      commands: {
        list_marketplace_skills: ({ keyword, page, sort }) => ({
          skills: [{ ...marketplaceSkill, name: `${keyword || "catalog"}-${sort}-${page}` }],
          total: 49,
          page,
          pageSize: 24,
        }),
      },
    });
    fireEvent.click(await screen.findByRole("button", { name: "技能市场" }));
    await screen.findByRole("button", { name: "catalog-score-1" });
    const sorts = screen.getByRole("group", { name: "skill 排序" });
    expect(within(sorts).getByRole("button", { name: "全部" })).toHaveAttribute("aria-pressed", "true");
    fireEvent.change(screen.getByRole("textbox", { name: "搜索 SkillHub" }), {
      target: { value: "simplify" },
    });
    fireEvent.click(screen.getByRole("button", { name: "搜索" }));
    await screen.findByRole("button", { name: "simplify-score-1" });
    fireEvent.click(screen.getByRole("button", { name: "下一页" }));
    await screen.findByRole("button", { name: "simplify-score-2" });
    for (const [label, sort] of [["近期飙升", "trending"], ["下载量", "downloads"], ["最近上新", "updated_at"]]) {
      fireEvent.click(within(sorts).getByRole("button", { name: label }));
      await screen.findByRole("button", { name: `simplify-${sort}-1` });
      expect(backend.callsOf("list_marketplace_skills").slice(-1)[0]?.payload).toEqual({ keyword: "simplify", page: 1, sort, category: "", apiKey: "all" });
      expect(within(sorts).getByRole("button", { name: label })).toHaveAttribute("aria-pressed", "true");
    }
    fireEvent.click(screen.getByRole("button", { name: "下一页" }));
    await screen.findByRole("button", { name: "simplify-updated_at-2" });
    const calls = backend.count("list_marketplace_skills");
    fireEvent.click(within(sorts).getByRole("button", { name: "全部" }));
    await screen.findByRole("button", { name: "simplify-score-1" });
    expect(backend.count("list_marketplace_skills")).toBe(calls);
    fireEvent.click(screen.getByRole("button", { name: "刷新目录" }));
    await waitFor(() => expect(backend.count("list_marketplace_skills")).toBe(calls + 1));
    expect(backend.callsOf("list_marketplace_skills").slice(-1)[0]?.payload).toEqual({ keyword: "simplify", page: 1, sort: "score", category: "", apiKey: "all" });
  });

  it("ignores late sort responses and identifies the retained sorting when another sort fails", async () => {
    let release: ((value: { skills: (typeof marketplaceSkill)[]; total: number; page: number; pageSize: number }) => void) | undefined;
    setup({
      commands: {
        list_marketplace_skills: ({ page, sort }) => {
          if (sort === "trending") return new Promise((resolve) => { release = resolve; });
          if (sort === "updated_at") throw { code: "marketplace.unavailable", message: "请求失败", retryable: true };
          return { skills: [{ ...marketplaceSkill, name: sort === "score" ? marketplaceSkill.name : "downloads result" }], total: 25, page, pageSize: 24 };
        },
      },
    });
    await openMarket();
    const sorts = screen.getByRole("group", { name: "skill 排序" });
    fireEvent.click(within(sorts).getByRole("button", { name: "近期飙升" }));
    await waitFor(() => expect(release).toBeDefined());
    fireEvent.click(within(sorts).getByRole("button", { name: "下载量" }));
    await screen.findByRole("button", { name: "downloads result" });
    release!({ skills: [{ ...marketplaceSkill, name: "late trending" }], total: 1, page: 1, pageSize: 24 });
    fireEvent.click(within(sorts).getByRole("button", { name: "最近上新" }));
    expect(await screen.findByText(/保留上次成功结果：默认目录，第 1 页（下载量）/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "downloads result" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "late trending" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "下一页" })).toBeDisabled();
  });

  it("browses without Node or SkillHub CLI and gives CLI-only guidance at installation", async () => {
    const missing = {
      code: "marketplace.cli_unavailable",
      message: "SkillHub CLI 未安装或不可用。",
      detail: "未找到 skillhub 命令",
      retryable: true,
    };
    const backend = setup({
      data: { environment: nodeMissingReport() },
      commands: {
        prepare_marketplace_install: () => {
          throw missing;
        },
        get_marketplace_cli: () => ({
          ...marketplaceCli,
          available: false,
          error: missing,
        }),
      },
    });
    const dialog = await openInstallation();
    expect(backend.count("get_marketplace_cli")).toBe(0);
    fireEvent.click(within(dialog).getByLabelText("Claude Code"));
    fireEvent.click(within(dialog).getByRole("button", { name: "预览安装" }));
    expect(await within(dialog).findByText(/--cli-only/)).toBeInTheDocument();
    await waitFor(() =>
      expect(
        within(dialog).getByRole("button", { name: "重新检测" }),
      ).toBeEnabled(),
    );
    expect(backend.count("start_marketplace_install")).toBe(0);
    fireEvent.click(
      within(dialog).getByRole("button", { name: "关闭安装" }),
    );
    expect(screen.getByRole("main", { name: marketplaceSkill.name })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "返回列表" }));
    expect(screen.getByRole("button", { name: "刷新目录" })).toBeEnabled();
  });

  it("clears the dependency failure after CLI recheck and allows installation preview", async () => {
    let available = false;
    const missing = {
      code: "marketplace.cli_unavailable",
      message: "SkillHub CLI 不可用。",
      retryable: true,
    };
    const backend = setup({
      commands: {
        prepare_marketplace_install: (args, fake) => {
          if (!available) throw missing;
          return fake.dispatch("prepare_marketplace_install", args);
        },
        get_marketplace_cli: () => ({
          ...marketplaceCli,
          available,
          error: available ? null : missing,
        }),
      },
    });
    const dialog = await openInstallation();
    fireEvent.click(within(dialog).getByLabelText("Claude Code"));
    fireEvent.click(within(dialog).getByRole("button", { name: "预览安装" }));
    const recheck = await within(dialog).findByRole("button", {
      name: "重新检测",
    });
    await waitFor(() => expect(recheck).toBeEnabled());
    available = true;
    fireEvent.click(recheck);
    await waitFor(() =>
      expect(
        within(dialog).queryByRole("button", { name: "重新检测" }),
      ).not.toBeInTheDocument(),
    );
    fireEvent.click(within(dialog).getByRole("button", { name: "预览安装" }));
    expect(
      await within(dialog).findByRole("button", { name: "确认安装" }),
    ).toBeEnabled();
    expect(backend.count("start_marketplace_install")).toBe(0);
  });

  it("installs into the selected registered project without changing global inventory", async () => {
    const scope = "project:11111111-1111-4111-8111-111111111111" as const;
    const backend = setup({
      autoTasks: { delayMs: 5 },
      data: {
        projects: {
          projects: [
            {
              id: scope.slice(8),
              root: "/tmp/project",
              displayName: "Example",
              addedAt: 1,
              lastOpenedAt: 1,
              available: true,
            },
          ],
          lastActiveScope: scope,
          warnings: [],
        },
        snapshots: { [scope]: makeSnapshot({ skills: [] }) },
      },
    });
    const dialog = await openInstallation();
    expect(within(dialog).getByRole("group", { name: /安装到 项目 · Example/ })).toBeInTheDocument();
    fireEvent.click(within(dialog).getByLabelText("Claude Code"));
    fireEvent.click(within(dialog).getByRole("button", { name: "预览安装" }));
    fireEvent.click(
      await within(dialog).findByRole("button", { name: "确认安装" }),
    );
    await waitFor(() =>
      expect(screen.getByTestId("marketplace-result")).toHaveAttribute(
        "data-overall",
        "success",
      ),
    );
    expect(
      backend.callsOf("prepare_marketplace_install")[0].payload.scope,
    ).toBe(scope);
    expect(
      (await backend.dispatch("get_inventory", { scope })).skills[0].id,
    ).toBe(`${scope}/workspace-notes`);
    expect(
      (await backend.dispatch("get_inventory", { scope: "global" })).skills,
    ).toHaveLength(0);
  });

  it("uninstalls market skills natively without Node or SkillHub CLI", async () => {
    const backend = setup({
      autoTasks: { delayMs: 5 },
      data: {
        environment: nodeMissingReport(),
        snapshot: makeSnapshot({
          skills: [
            makeSkill({
              name: "workspace-notes",
              source: "@example/workspace-notes",
              sourceType: "skillhub",
              sourceVersion: "1.2.0",
            }),
          ],
        }),
      },
    });
    await openMarket();
    fireEvent.click(screen.getByRole("button", { name: "已安装 · 查看" }));
    fireEvent.click(await screen.findByRole("tab", { name: "内容" }));
    fireEvent.click(await screen.findByRole("button", { name: "彻底卸载" }));
    const dialog = await screen.findByRole("dialog", {
      name: "彻底卸载 · workspace-notes",
    });
    fireEvent.click(within(dialog).getByLabelText("确认彻底卸载"));
    const confirm = within(dialog).getByRole("button", { name: "确认卸载" });
    await waitFor(() => expect(confirm).toBeEnabled());
    fireEvent.click(confirm);
    await waitFor(() => expect(backend.count("start_uninstall")).toBe(1));
    await waitFor(async () =>
      expect(
        (await backend.dispatch("get_inventory", { scope: "global" })).skills,
      ).toHaveLength(0),
    );
    expect(backend.count("get_marketplace_cli")).toBe(0);
  });

  it("keeps native batch uninstall available when Node is missing", async () => {
    const backend = setup({
      data: {
        environment: nodeMissingReport(),
        snapshot: makeSnapshot({
          skills: [
            makeSkill({
              name: "market-skill",
              sourceType: "skillhub",
              source: "@publisher/slug",
            }),
          ],
        }),
      },
    });
    fireEvent.click(
      await screen.findByRole("checkbox", { name: "选择 skill market-skill" }),
    );
    const uninstall = screen.getByRole("button", { name: "批量卸载" });
    expect(uninstall).toBeEnabled();
    fireEvent.click(uninstall);
    fireEvent.click(screen.getByRole("radio", { name: "完全卸载" }));
    await waitFor(() =>
      expect(backend.count("preview_batch")).toBeGreaterThan(0),
    );
    fireEvent.click(screen.getByRole("checkbox", { name: "确认批量卸载" }));
    const confirm = await screen.findByRole("button", {
      name: "确认完全卸载 (1)",
    });
    await waitFor(() => expect(confirm).toBeEnabled());
    expect(backend.count("get_marketplace_cli")).toBe(0);
  });

  it("keeps ClawHub batch uninstall available when Node is missing", async () => {
    const backend = setup({
      data: {
        environment: nodeMissingReport(),
        snapshot: makeSnapshot({
          skills: [
            makeSkill({
              name: "clawhub-skill",
              sourceType: "clawhub",
              source: "@aws/agents-build",
              sourceVersion: "b4416dddac9b6a0cc5412136e6dbf8f07ffdb31c",
            }),
          ],
        }),
      },
    });
    fireEvent.click(
      await screen.findByRole("checkbox", {
        name: "选择 skill clawhub-skill",
      }),
    );
    const uninstall = screen.getByRole("button", { name: "批量卸载" });
    expect(uninstall).toBeEnabled();
    fireEvent.click(uninstall);
    fireEvent.click(screen.getByRole("radio", { name: "完全卸载" }));
    await waitFor(() =>
      expect(backend.count("preview_batch")).toBeGreaterThan(0),
    );
    expect(backend.count("get_marketplace_cli")).toBe(0);
  });

  it("confirms a backend preview with multiple agents and returns a managed installation", async () => {
    const backend = setup({ autoTasks: { delayMs: 5 } });
    const dialog = await openInstallation();
    fireEvent.click(within(dialog).getByLabelText("Claude Code"));
    fireEvent.click(within(dialog).getByLabelText("Codex（共享目录）"));
    fireEvent.click(within(dialog).getByRole("button", { name: "预览安装" }));
    const confirm = await within(dialog).findByRole("button", {
      name: "确认安装",
    });
    expect(
      within(dialog).getByText(/workspace-notes@1.2.0 --namespace example/),
    ).toBeInTheDocument();
    expect(backend.callsOf("prepare_marketplace_install")[0].payload).toEqual({
      scope: "global",
      coordinate: marketplaceSkill.coordinate,
      agents: ["claude-code", "codex"],
    });
    fireEvent.click(confirm);
    await waitFor(() =>
      expect(screen.getByTestId("marketplace-result")).toHaveAttribute(
        "data-overall",
        "success",
      ),
    );
    expect(
      backend.callsOf("start_marketplace_install")[0].payload.previewId,
    ).toContain("marketplace-global");
    const snapshot = await backend.dispatch("get_inventory", {
      scope: "global",
    });
    expect(snapshot.skills[0]).toMatchObject({
      name: "workspace-notes",
      source: "@example/workspace-notes",
      sourceType: "skillhub",
      sourceVersion: "1.2.0",
      management: "managed",
    });
  });

  it("retains the successful catalog with its original query label when a new search fails", async () => {
    setup({
      commands: {
        list_marketplace_skills: ({ keyword, page }) => {
          if (keyword)
            throw {
              code: "marketplace.unavailable",
              message: "请求失败",
              retryable: true,
            };
          return { skills: [marketplaceSkill], total: 25, page, pageSize: 24 };
        },
      },
    });
    await openMarket();
    fireEvent.change(screen.getByRole("textbox", { name: "搜索 SkillHub" }), {
      target: { value: "other query" },
    });
    fireEvent.click(screen.getByRole("button", { name: "搜索" }));
    expect(
      await screen.findByText(/保留上次成功结果：默认目录，第 1 页/),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: marketplaceSkill.name }),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "下一页" })).toBeDisabled();
  });

  it("shows a same-name conflict rather than offering overwrite", async () => {
    const backend = setup({
      data: {
        snapshot: makeSnapshot({
          skills: [makeSkill({ name: "workspace-notes", source: "other/git" })],
        }),
      },
    });
    const dialog = await openDetail();
    expect(
      await within(dialog).findByText(/当前作用域已有同名 skill/),
    ).toBeInTheDocument();
    expect(
      within(dialog).queryByRole("button", { name: "预览安装" }),
    ).not.toBeInTheDocument();
    expect(backend.count("prepare_marketplace_install")).toBe(0);
  });

  it("recognizes the full market coordinate as installed and opens its inventory", async () => {
    setup({
      data: {
        snapshot: makeSnapshot({
          skills: [
            makeSkill({
              name: "original-local-name",
              source: "@example/workspace-notes",
              sourceType: "skillhub",
              sourceVersion: "1.0.0",
            }),
          ],
        }),
      },
    });
    await openMarket();
    fireEvent.click(screen.getByRole("button", { name: "已安装 · 查看" }));
    expect(
      await screen.findByRole("heading", { name: "original-local-name" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("heading", { name: "技能市场" }),
    ).not.toBeInTheDocument();
  });

  it("discards late search responses and requests pages with distinct keys", async () => {
    let release:
      | ((value: {
          skills: (typeof marketplaceSkill)[];
          total: number;
          page: number;
          pageSize: number;
        }) => void)
      | undefined;
    const backend = setup({
      commands: {
        list_marketplace_skills: ({ keyword, page }) => {
          if (keyword === "slow")
            return new Promise((resolve) => {
              release = resolve;
            });
          return {
            skills: [
              { ...marketplaceSkill, name: keyword || marketplaceSkill.name },
            ],
            total: 25,
            page,
            pageSize: 24,
          };
        },
      },
    });
    await openMarket();
    fireEvent.click(screen.getByRole("button", { name: "下一页" }));
    await waitFor(() =>
      expect(
        backend.callsOf("list_marketplace_skills").slice(-1)[0]?.payload.page,
      ).toBe(2),
    );
    const search = screen.getByRole("textbox", { name: "搜索 SkillHub" });
    fireEvent.change(search, { target: { value: "slow" } });
    fireEvent.click(screen.getByRole("button", { name: "搜索" }));
    await waitFor(() => expect(release).toBeDefined());
    fireEvent.change(search, { target: { value: "new result" } });
    fireEvent.click(screen.getByRole("button", { name: "搜索" }));
    await screen.findByRole("button", { name: "new result" });
    release!({
      skills: [{ ...marketplaceSkill, name: "late result" }],
      total: 1,
      page: 1,
      pageSize: 24,
    });
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: "new result" }),
      ).toBeInTheDocument(),
    );
    expect(
      screen.queryByRole("button", { name: "late result" }),
    ).not.toBeInTheDocument();
  });
});
