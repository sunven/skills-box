import { appDataFixture } from "../test/app-data-fixtures";
import { detailForSkill } from "../test/detail-fixtures";
import { discoveryFixture, discoveryProject } from "../test/discovery-fixtures";
import React from "react";
import ReactDOM from "react-dom/client";
import { QueryClientProvider } from "@tanstack/react-query";
import App from "../App";
import { createQueryClient } from "../lib/query-client";
import { createFakeBackend } from "../test/fake-backend";
import { initialAppUpdate } from "../lib/app-update";
import { isNativeSkillSource } from "../lib/marketplace";
import { marketplaceSkill } from "../test/marketplace-fixtures";
import { skillsShPreview } from "../test/skills-sh-fixtures";
import {
  environment,
  listSkillDir,
  previewSummary,
  readSkillFile,
  skillDetail,
  snapshot,
  updateReport,
} from "./fixtures";
import "../index.css";

const params = new URLSearchParams(location.search);
const marketplaceMarkdown = params.has("marketplaceLong")
  ? `${marketplaceSkill.markdown}\n\n${[
      ["记录项目决策", "在项目目录中保存决策背景、采用的方案与后续检查事项。每条记录包含日期和关联文件，便于在任务交接时追溯依据。"],
      ["检索已有知识", "先查阅已有笔记与相关代码，再补充新的结论。引用文件时保留相对路径，并说明结论适用的项目范围。"],
      ["整理任务交接", "交接记录说明已完成工作、当前验证结果和剩余事项。将需要人工处理的步骤列出，并关联相关决策。"],
      ["维护笔记目录", "按主题整理笔记，定期合并重复内容。保留仍然有效的历史依据，避免将临时观察写成长期约定。"],
    ].map(([title, text]) => `## ${title}\n\n${text}\n\n1. 查阅当前项目的约定与相关记录。\n2. 保存与本次任务有关的事实和验证结果。\n3. 为后续任务提供明确的文件位置。`).join("\n\n")}\n\n## 命令示例\n\n\`\`\`bash\nnotes search --project workspace --include-decisions --include-handoffs --format markdown --output ./docs/project-notes/search-results.md\n\`\`\`\n\n| 项目记录 | 用途 | 关联信息 |\n| --- | --- | --- |\n| 项目约定 | 当前约束 | 记录来源与生效时间 |\n| 决策记录 | 方案依据 | 关联讨论与验证结果 |\n| 任务交接 | 后续工作 | 提供文件位置和检查步骤 |`
  : marketplaceSkill.markdown;

createFakeBackend({
  commands: params.has("updateChanges") ? {
    preview_update_changes: async ({ scope, skillId }, fake) => {
      const base = await fake.dispatch("preview_cli_commands", {
        scope,
        request: { action: "update", skills: [skillId] },
      });
      return {
        id: `changes-${skillId}`,
        commandPreview: {
          id: `pinned-${skillId}`,
          entries: base.entries.map((entry) =>
            entry.command
              ? { ...entry, command: entry.command.replace(/#[A-Za-z0-9._/-]+/, "#0123456789abcdef0123456789abcdef01234567") }
              : entry,
          ),
          marketplaceVersions: base.marketplaceVersions,
        },
        skill: skillId,
        scope,
        source: "vercel-labs/agent-browser",
        reference: "main",
        evidence: { kind: "git" as const, label: "commit 0123456789ab · main" },
        generatedAt: Date.now(),
        localFingerprint: "a".repeat(64),
        targetFingerprint: "b".repeat(64),
        stats: { added: 1, modified: 1, removed: 1 },
        files: [
          {
            path: "SKILL.md",
            change: "modified" as const,
            binary: false,
            metadata: [],
            lines: [
              { kind: "context" as const, oldLine: 1, newLine: 1, text: "---" },
              { kind: "context" as const, oldLine: 2, newLine: 2, text: "name: agent-browser" },
              { kind: "remove" as const, oldLine: 3, newLine: null, text: "description: 浏览器自动化" },
              { kind: "add" as const, oldLine: null, newLine: 3, text: "description: 浏览器自动化与截图" },
              { kind: "skip" as const, oldLine: null, newLine: null, text: "⋯" },
              { kind: "context" as const, oldLine: 40, newLine: 41, text: "## 用法" },
              { kind: "remove" as const, oldLine: 41, newLine: null, text: "旧的命令示例" },
              { kind: "add" as const, oldLine: null, newLine: 42, text: "新的命令示例" },
            ],
            note: null,
          },
          {
            path: "scripts/capture.sh",
            change: "added" as const,
            binary: false,
            metadata: ["执行权限已添加"],
            lines: [
              { kind: "add" as const, oldLine: null, newLine: 1, text: "#!/bin/sh" },
              { kind: "add" as const, oldLine: null, newLine: 2, text: "screenshot --full-page" },
            ],
            note: null,
          },
          {
            path: "references/legacy.md",
            change: "removed" as const,
            binary: false,
            metadata: [],
            lines: [{ kind: "remove" as const, oldLine: 1, newLine: null, text: "# 旧文档" }],
            note: null,
          },
        ],
        truncated: false,
        truncatedNote: null,
        stagingCommand: null,
      };
    },
  } : params.has("marketplaceLong") ? {
    get_marketplace_skill: ({ coordinate }) => ({ ...marketplaceSkill, coordinate, markdown: marketplaceMarkdown }),
    prepare_marketplace_install: async (args, fake) => {
      const preview = await fake.dispatch("prepare_marketplace_install", args);
      return { ...preview, detail: { ...preview.detail, markdown: marketplaceMarkdown } };
    },
  } : undefined,
  data: {
    appData: appDataFixture(),
    appUpdate: new URLSearchParams(location.search).has("appUpdate") ? initialAppUpdate({
      enabled: true, phase: "available", lastAttemptAt: Date.now(),
      candidate: { version: "0.2.0", notes: "## 更新内容\n\n- 新增应用自动检查和安全更新。\n- 改善安装进度与错误恢复。" },
    }) : initialAppUpdate(),
    discovery: discoveryFixture(),
    projects: { projects: [discoveryProject], lastActiveScope: "global", warnings: [] },
    environment,
    snapshot: new URLSearchParams(location.search).has("staleRecords") ? {
      ...snapshot, skills: snapshot.skills.filter((s) => s.name !== "caveman"), anomalies: { ...snapshot.anomalies, total: snapshot.anomalies.total + 20,
        stale: { count: 21, examples: ["caveman", "design-an-interface", "diagnose"] } },
    } : snapshot,
    staleRecords: new URLSearchParams(location.search).has("staleRecords") ? { global: Array.from({ length: 21 }, (_, i) => {
      const name = ["caveman", "design-an-interface", "diagnose"][i] ?? `missing-skill-${i + 1}`;
      return { id: name, name, source: "mattpocock/skills", reference: null, cleanReason: null, restoreReason: null };
    }) } : undefined,
    detail: (skillId, current) => {
      const installed = current.skills.find((skill) => skill.id === skillId || skill.name === skillId);
      return isNativeSkillSource(installed?.sourceType) ? detailForSkill(installed!) : skillDetail(skillId);
    },
    listDir: listSkillDir,
    readFile: readSkillFile,
    updateReport,
    preview: params.has("skillsSh") ? skillsShPreview : new URLSearchParams(location.search).has("discovery") ? {
      source: "acme/skills", parseFailed: false, noSkills: false,
      skills: ["alpha", "beta", "gamma"].map((name) => ({ name, description: `${name} description` })),
    } : previewSummary,
  },
  autoTasks: true,
}).install({ shouldMockEvents: true });

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <QueryClientProvider client={createQueryClient()}>
      <App />
    </QueryClientProvider>
  </React.StrictMode>,
);

// Dev-only driver for inspecting dialog states.
const buttonByText = (text: string) =>
  [...document.querySelectorAll("button")].find((candidate) =>
    candidate.textContent?.trim().startsWith(text),
  );
const clickButton = (text: string) => buttonByText(text)?.click();
const pause = (ms: number) =>
  new Promise<void>((resolve) => window.setTimeout(resolve, ms));

async function driveWizard() {
  clickButton("安装 skill");
  await pause(160);
  const input = document.querySelector<HTMLInputElement>(
    'input[aria-label="仓库来源"]',
  );
  if (!input) return;
  const setter = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    "value",
  )?.set;
  setter?.call(input, "mattpocock/skills");
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await pause(60);
  clickButton("预览仓库");
  const target = Number(params.get("wizardStep") ?? 1);
  if (target <= 1) return;
  await pause(360);
  if (target === 2) return;
  clickButton("下一步");
  await pause(160);
  if (target === 3) return;
  clickButton("下一步");
  await pause(160);
  if (target === 4) return;
  clickButton("开始安装");
  await pause(500);
}

async function driveUpdate() {
  clickButton("更新全部");
  await pause(400);
  clickButton("开始更新");
}

async function driveUpdateChanges() {
  document.querySelector<HTMLElement>('[data-testid="skill-row"]')?.click();
  await pause(250);
  document.querySelector<HTMLButtonElement>('button[aria-label="更新"]')?.click();
  await pause(350);
  document.querySelector<HTMLButtonElement>('[data-testid="update-view-changes"]')?.click();
  await pause(600);
}

async function selectDetailTab(label: "内容" | "操作") {
  const tab = [
    ...document.querySelectorAll<HTMLButtonElement>('[role="tab"]'),
  ].find((candidate) => candidate.textContent?.trim() === label);
  tab?.click();
  await pause(120);
}

async function driveContent() {
  const file = params.get("file");
  if (!file) return;
  const parts = file.split("/").filter(Boolean);
  for (const part of parts.slice(0, -1)) {
    const dir = [...document.querySelectorAll<HTMLElement>(".tree-row")].find(
      (candidate) => candidate.textContent?.includes(part),
    );
    dir?.click();
    await pause(180);
  }
  const last = parts[parts.length - 1] ?? "";
  const target = [...document.querySelectorAll<HTMLElement>(".tree-row")].find(
    (candidate) => candidate.textContent?.includes(last),
  );
  target?.click();
  await pause(180);
}

window.setTimeout(async () => {
  if (params.has("marketplace") || params.has("marketplaceLong") || params.has("marketplaceFiles")) {
    clickButton("技能市场");
    await pause(160);
    clickButton(marketplaceSkill.name);
    if (params.has("marketplaceFiles")) {
      await pause(160);
      document.querySelector<HTMLButtonElement>("#marketplace-tab-files")?.click();
    }
    return;
  }
  if (params.has("check")) clickButton("检查更新");
  await pause(400);
  if (params.has("batchUninstall")) {
    document.querySelector<HTMLInputElement>('input[aria-label="选择 skill agent-browser"]')?.click();
    await pause(120);
    clickButton("批量卸载");
    await pause(120);
    if (params.get("batchUninstall") !== "all") {
      document.querySelector<HTMLInputElement>('input[name="batch-uninstall-mode"][value="agents"]')?.click();
      await pause(120);
      document.querySelector<HTMLInputElement>('input[aria-label="选择 Agent Claude Code"]')?.click();
      document.querySelector<HTMLInputElement>('input[aria-label="选择 Agent Gemini CLI"]')?.click();
    }
    return;
  }
  const rows = document.querySelectorAll<HTMLElement>(
    '[data-testid="skill-row"]',
  );
  if (rows.length > 0 && (window.innerWidth > 860 || params.has("selectMobile"))) {
    if (params.has("select") || params.has("selectMobile")) rows[0]!.click();
  }
  await pause(300);
  if (params.has("file")) {
    await selectDetailTab("内容");
    await driveContent();
  }
  if (params.get("tab") === "actions") await selectDetailTab("操作");
  if (params.has("scroll")) {
    const pane =
      params.get("tab") === "actions"
        ? document.querySelector<HTMLElement>(
            '[data-testid="detail-actions-panel"]',
          )
        : document.querySelector<HTMLElement>(".content-preview-body");
    pane?.scrollTo(0, pane.scrollHeight);
  }
  if (params.has("install")) {
    if (params.has("wizardStep")) void driveWizard();
    else clickButton("安装 skill");
  }
  if (params.has("update")) {
    void driveUpdate();
  }
  if (params.has("updateChanges")) {
    void driveUpdateChanges();
  }
  if (params.has("filters")) {
    document
      .querySelector<HTMLButtonElement>('button[aria-label="打开筛选"]')
      ?.click();
  }
  if (params.has("anomalies")) {
    document
      .querySelector<HTMLButtonElement>('button[aria-label^="只读提示"]')
      ?.click();
  }
  if (params.has("uninstall") || params.has("detach")) {
    await pause(350);
    await selectDetailTab("操作");
    const target = params.has("uninstall")
      ? document.querySelector<HTMLButtonElement>(
          'button[aria-label="彻底卸载"]',
        )
      : document.querySelector<HTMLButtonElement>(
          'button[aria-label^="断开 "]',
        );
    target?.click();
  }
  if (params.has("agents")) {
    document
      .querySelector<HTMLButtonElement>('button[aria-label="管理 agent"]')
      ?.click();
  }
  if (params.has("attach")) {
    await pause(350);
    await selectDetailTab("操作");
    document
      .querySelector<HTMLButtonElement>('[data-testid="detail-attach"]')
      ?.click();
  }
}, 400);
