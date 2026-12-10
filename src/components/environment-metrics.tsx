import {
  agentsLabel,
  cliLabel,
  gitLabel,
  lockLabel,
  lockTone,
  nodeLabel,
  npxLabel,
  pathSourceKey,
  toolTone,
} from "../lib/environment-display";
import { useTranslation } from "react-i18next";
import { joinNames } from "../i18n/format";
import type { EnvReport } from "../lib/types";
import { ActualCliCommands } from "./cli-command-display";

interface EnvironmentMetricsProps {
  report?: EnvReport;
}

type Tone = "success" | "warning" | "destructive" | "muted" | "outline";

function dotTone(tone: Tone): string {
  if (tone === "success") return "success";
  if (tone === "warning") return "warning";
  if (tone === "destructive") return "destructive";
  return "muted";
}

export function EnvironmentMetrics({ report }: EnvironmentMetricsProps) {
  const { t } = useTranslation("environment");
  const node = report?.node;
  const npx = report?.npx;
  const git = report?.git;
  const lock = report?.lock;
  const agents = report?.agents ?? [];
  const pathKey = pathSourceKey(report);

  const rows = [
    {
      key: "path",
      tone: "muted" as Tone,
      label: pathKey ? `PATH · ${t(pathKey)}` : "—",
      title: report?.pathSourceDetail ?? undefined,
    },
    {
      key: "node",
      tone: toolTone(node),
      label: nodeLabel(node, t),
      title: [node?.path, node?.detail].filter(Boolean).join("\n") || undefined,
    },
    {
      key: "npx",
      tone: toolTone(npx),
      label: npxLabel(npx, t),
      title: [npx?.path, npx?.detail].filter(Boolean).join("\n") || undefined,
    },
    {
      key: "git",
      tone: toolTone(git),
      label: gitLabel(git, t),
      title: [git?.path, git?.detail].filter(Boolean).join("\n") || undefined,
    },
    {
      key: "cli",
      tone: toolTone(report?.cli),
      label: cliLabel(report, t),
      title: report?.cli.detail ?? undefined,
    },
    {
      key: "agents",
      tone: "outline" as Tone,
      label: agentsLabel(report, t),
      title: joinNames(agents.map((agent) => agent.displayName)) || undefined,
    },
    {
      key: "lock",
      tone: lockTone(lock),
      label: lockLabel(lock, t),
      title: lock?.path,
    },
  ];

  return (
    <div aria-label={t("statusAria")} className="env-rows">
      {rows.map((row) => (
        <div key={row.key} className="env-row" title={row.title}>
          <span className="env-dot" data-tone={dotTone(row.tone)} />
          <span>{row.label}</span>
        </div>
      ))}
      <div className="env-cli-command">
        <ActualCliCommands origin="environment" />
      </div>
    </div>
  );
}
