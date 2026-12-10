import { MarketplaceCliHelp } from "./marketplace-cli-help";
import { useTranslation } from "react-i18next";
import { formatDateTime } from "../i18n/format";
import type { LeafKeys } from "../i18n/catalog";
import type { app } from "../i18n/locales/zh-CN/app";
import { useCliCommandRecords, useCliCommandPreview } from "../hooks/use-cli-commands";
import type { CliCommandEntry, CliCommandRecord, CliCommandRequest } from "../lib/cli-commands";
import type { ScopeId } from "../lib/types";
import { asAppError } from "../lib/api";
import { Button } from "./ui/button";
import { CommandHelp } from "./ui/command-help";

export function CliCommandDisplay({ command, label }: { command: string; label?: string }) {
  const { t } = useTranslation("app");
  return (
    <div className="cli-command-display">
      <p className="text-xs text-muted-foreground">{label ?? t("cli.executeCommand")}</p>
      <pre className="batch-command"><code>{command}</code></pre>
    </div>
  );
}
export function CliCommandPreviewList({ entries }: { entries: CliCommandEntry[] }) {
  const { t } = useTranslation("app");
  if (entries.length === 0) return <p className="text-xs text-muted-foreground">{t("cli.noCommands")}</p>;
  return <div className="cli-command-list">{entries.map((entry, index) => entry.command ?
    <CliCommandDisplay key={`${entry.name}:${index}`} command={entry.command} label={entries.length > 1 ? t("cli.executeCommandNamed", { name: entry.name }) : undefined} /> :
      <p key={`${entry.name}:${index}`} className="text-xs text-muted-foreground">{t("cli.namedReason", { name: entry.name, reason: entry.reason ?? t("cli.noCliReason") })}</p>)}</div>;
}
export function CliPreviewHelp({ preview, emptyMessage, label }: {
  preview: ReturnType<typeof useCliCommandPreview>;
  emptyMessage?: string;
  label?: string;
}) {
  const { t } = useTranslation("app");
  return <CommandHelp label={label ?? t("cli.commandHelp")}>
    {preview.isFetching ? <p className="text-xs text-muted-foreground">{t("cli.preparing")}</p> :
      preview.error ? <p className="text-xs text-muted-foreground">{asAppError(preview.error)?.message ?? t("cli.readFailed")}</p> :
      preview.data ? <CliCommandPreviewList entries={preview.data.entries} /> :
      <p className="text-xs text-muted-foreground">{emptyMessage ?? t("cli.emptyMessage")}</p>}
  </CommandHelp>;
}
const CLI_STATUS_KEYS = {
  running: "cli.status.running",
  succeeded: "cli.status.succeeded",
  failed: "cli.status.failed",
  cancelled: "cli.status.cancelled",
} as const satisfies Record<CliCommandRecord["status"], LeafKeys<typeof app>>;
export function ActualCliCommands({ taskId, origin, source }: { taskId?: string | null; origin?: "environment" | "discovery" | "update-preview"; source?: string }) {
  const { t } = useTranslation("app");
  const records = useCliCommandRecords().data ?? [];
  const matching = records.filter((record) => taskId ? record.context.taskId === taskId :
    origin && record.context.origin === origin && (source === undefined || record.context.source === source));
  if (!taskId && !origin) return null;
  return (
    <div className="cli-command-records">
      <span>
        {origin === "environment"
          ? t("cli.recordsCli")
          : origin === "discovery"
            ? t("cli.recordsSource")
            : origin === "update-preview"
              ? t("cli.recordsPreview")
              : t("cli.recordsGeneric")}
      </span>
      <CommandHelp
        label={
          source
            ? t("cli.helpWithSource", { source })
            : origin === "environment"
              ? t("cli.helpEnvironment")
              : t("cli.helpGeneric")
        }
      >
        {matching.length === 0 ? <p className="text-xs text-muted-foreground">{t("cli.noCalls")}</p> : null}
        {matching.map((record) => (
          <CliCommandDisplay
            key={record.id}
            command={record.command}
            label={
              origin
                ? t("cli.recentCall", {
                    time: formatDateTime(record.startedAt),
                    status: t(CLI_STATUS_KEYS[record.status]),
                  })
                : t("cli.call", {
                    time: formatDateTime(record.startedAt),
                    status: t(CLI_STATUS_KEYS[record.status]),
                  })
            }
          />
        ))}
      </CommandHelp>
    </div>
  );
}

export function CliPreviewStatus({ preview }: { preview: ReturnType<typeof useCliCommandPreview> }) {
  const { t } = useTranslation("app");
  if (preview.isFetching) return <p role="status" className="mt-2 text-xs text-muted-foreground">{t("cli.preparing")}</p>;
  if (asAppError(preview.error)?.code === "marketplace.cli_unavailable" || preview.data?.marketplaceCliRequired) return <MarketplaceCliHelp onReady={() => void preview.refetch()} />;
  if (preview.error) return <div className="mt-2 text-xs"><p role="alert">{asAppError(preview.error)?.message ?? t("cli.readFailed")}</p><Button variant="ghost" size="sm" onClick={() => void preview.refetch()}>{t("cli.refresh")}</Button></div>;
  return null;
}
export function CliRetryControl({ scope, request, label, disabled, onExecute }: {
  scope: ScopeId;
  request: CliCommandRequest;
  label: string;
  disabled: boolean;
  onExecute: (previewId: string) => void;
}) {
  const preview = useCliCommandPreview(scope, disabled ? null : request);
  return (
    <div className="cli-command-list">
      <CliPreviewStatus preview={preview} />
      <div className="flex items-center gap-2">
        <Button
          variant="ghost"
          size="sm"
          disabled={disabled || !preview.data || preview.isFetching || preview.isError}
          onClick={() => { if (preview.data) onExecute(preview.data.id); }}
        >
          {label}
        </Button>
        <CliPreviewHelp preview={preview} />
      </div>
    </div>
  );
}
