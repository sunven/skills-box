import { useRef, useState, type ReactNode } from "react";
import { X } from "lucide-react";
import { asAppError, fallbackError } from "../lib/api";
import { joinNames } from "../i18n/format";
import { useMutation } from "../lib/mutation";
import { useModalFocus } from "../hooks/use-modal-focus";
import type { AppError, InventoryAgent, ScopeId } from "../lib/types";
import { Button } from "./ui/button";
import { MutationError } from "./mutation/mutation-error";
import { MutationProgress } from "./mutation/mutation-progress";
import { ActualCliCommands } from "./cli-command-display";
import { MarketplaceCliHelp } from "./marketplace-cli-help";

export function formatTargetNames(
  targets: readonly InventoryAgent[] | undefined,
  ids: readonly string[],
): string {
  return joinNames(
    ids.map((id) => targets?.find((agent) => agent.id === id)?.displayName ?? id),
  );
}

export function usePreparedInstall<TPreview>({
  scope,
  initialAgents = [],
  fallbackFailure,
  fallbackStart,
  fallbackPrepare,
  onClose,
}: {
  scope: ScopeId;
  initialAgents?: string[];
  fallbackFailure: string;
  fallbackStart: string;
  fallbackPrepare: string;
  onClose: () => void;
}) {
  const [agents, setAgents] = useState<string[]>(initialAgents);
  const [preview, setPreview] = useState<TPreview | null>(null);
  const [preparing, setPreparing] = useState(false);
  const [prepareError, setPrepareError] = useState<AppError | null>(null);
  const prepareSeq = useRef(0);
  const mutation = useMutation({
    action: "install",
    scope,
    fallbackFailure,
    fallbackStart,
  });

  const canClose = () => !preparing && mutation.canClose();
  const close = () => {
    if (!preparing && mutation.requestClose()) onClose();
  };

  function resetPreview() {
    prepareSeq.current += 1;
    setPreview(null);
    setPrepareError(null);
    mutation.reset();
  }

  async function prepare(
    run: () => Promise<TPreview>,
    onPrepared?: (prepared: TPreview) => void,
  ) {
    const seq = ++prepareSeq.current;
    setPreparing(true);
    setPrepareError(null);
    setPreview(null);
    mutation.reset();
    try {
      const prepared = await run();
      if (seq !== prepareSeq.current) return;
      setPreview(prepared);
      onPrepared?.(prepared);
    } catch (error) {
      if (seq !== prepareSeq.current) return;
      setPrepareError(asAppError(error) ?? fallbackError(fallbackPrepare));
    } finally {
      if (seq === prepareSeq.current) {
        setPreparing(false);
      }
    }
  }

  const failure =
    prepareError ?? mutation.state.startError ?? mutation.state.error;

  return {
    agents,
    setAgents,
    preview,
    preparing,
    failure,
    mutation,
    canClose,
    close,
    prepare,
    resetPreview,
  };
}

export function InstallAgentTargets({
  targets,
  scope,
  selected,
  onChange,
  disabled,
  legend,
  sharedSuffix,
}: {
  targets?: readonly InventoryAgent[];
  scope: ScopeId;
  selected: readonly string[];
  onChange: (updater: (old: string[]) => string[]) => void;
  disabled: boolean;
  legend: string;
  sharedSuffix: string;
}) {
  return (
    <fieldset disabled={disabled}>
      <legend className="font-medium mb-2">{legend}</legend>
      <div className="flex flex-wrap gap-4">
        {targets?.map((agent) => (
          <label key={agent.id} className="flex items-center gap-2">
            <input
              type="checkbox"
              disabled={!agent.detected && scope === "global"}
              checked={selected.includes(agent.id)}
              onChange={(event) =>
                onChange((old) =>
                  event.target.checked
                    ? [...old, agent.id]
                    : old.filter((id) => id !== agent.id),
                )
              }
            />
            {agent.displayName}
            {agent.shared ? sharedSuffix : ""}
          </label>
        ))}
      </div>
    </fieldset>
  );
}

export function PreparedInstallShell({
  titleId,
  title,
  subtitle,
  closeAriaLabel,
  cancelReason,
  showCliHelp = false,
  showActualCommands = false,
  flow,
  children,
  resultFooter,
}: {
  titleId: string;
  title: string;
  subtitle: string;
  closeAriaLabel: string;
  cancelReason: string;
  showCliHelp?: boolean;
  showActualCommands?: boolean;
  flow: Pick<
    ReturnType<typeof usePreparedInstall<unknown>>,
    "preparing" | "failure" | "mutation" | "canClose" | "close" | "resetPreview"
  >;
  children: ReactNode;
  resultFooter?: ReactNode;
}) {
  const panelRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const { running, taskId, message, phase, completed, total, cancelling } =
    flow.mutation.state;

  useModalFocus({
    open: true,
    panelRef,
    initialFocusRef: closeRef,
    onClose: flow.close,
    canClose: flow.canClose,
  });

  return (
    <div
      className="modal-overlay"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) flow.close();
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        className="modal-panel max-w-3xl"
      >
        <div className="modal-head">
          <div>
            <h2 id={titleId} className="modal-title">
              {title}
            </h2>
            <p className="modal-sub">{subtitle}</p>
          </div>
          <Button
            ref={closeRef}
            variant="ghost"
            size="icon"
            aria-label={closeAriaLabel}
            disabled={!flow.canClose()}
            onClick={flow.close}
          >
            <X />
          </Button>
        </div>
        <div className="modal-body space-y-4">
          {children}
          <MutationError error={flow.failure} />
          {showCliHelp && flow.failure?.code === "marketplace.cli_unavailable" ? (
            <MarketplaceCliHelp onReady={flow.resetPreview} />
          ) : null}
          {running ? (
            <MutationProgress
              phase={phase}
              message={message}
              completed={completed}
              total={total}
              cancelling={cancelling}
              canCancel
              onCancel={() => void flow.mutation.cancel(cancelReason)}
            />
          ) : null}
          {showActualCommands ? <ActualCliCommands taskId={taskId} /> : null}
          {resultFooter}
        </div>
      </div>
    </div>
  );
}
