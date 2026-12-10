import { Fragment, useRef, type ReactNode } from "react";
import { AlertTriangle, X } from "lucide-react";
import { Button } from "./ui/button";
import { useModalFocus } from "../hooks/use-modal-focus";
import type { AnomalyGroup, AnomalyView } from "../lib/types";

interface AnomalyBannerProps {
  anomalies: AnomalyView;
  onOpen: () => void;
}

export function AnomalyBanner({ anomalies, onOpen }: AnomalyBannerProps) {
  if (anomalies.total === 0) return null;
  return (
    <button
      type="button"
      onClick={onOpen}
      className="anomaly-strip"
      aria-label={`异常提示：异常 ${anomalies.total}`}
    >
      <AlertTriangle
        className="size-4 shrink-0 self-start"
        aria-hidden="true"
      />
      <span className="min-w-0 flex-1">
        <strong className="font-medium">异常 {anomalies.total}</strong>
        <span className="text-warning/90">
          {" "}
          · {anomalies.stale.count} 条 stale lock · {anomalies.unmanaged.count}{" "}
          个未受管 · {anomalies.broken.count} 个断链 ·{" "}
          {anomalies.modified.count} 个本地改动 · {anomalies.escape.count}{" "}
          个路径逃逸 · {anomalies.pathMissing.count} 个源路径缺失 ·{" "}
          {anomalies.checkFailed.count} 个检查失败
        </span>
      </span>
      <span className="link">查看异常提示</span>
    </button>
  );
}

interface AnomalyDialogProps {
  anomalies: AnomalyView;
  open: boolean;
  onClose: () => void;
  onProcessStale?: () => void;
  onProcessPathMissing?: () => void;
  disabled?: boolean;
}

const CATEGORIES: Array<{
  key: keyof Pick<
    AnomalyView,
    | "stale"
    | "unmanaged"
    | "broken"
    | "modified"
    | "escape"
    | "pathMissing"
    | "checkFailed"
  >;
  label: string;
  description: string;
}> = [
  {
    key: "stale",
    label: "失效 lock 条目",
    description: "目录已不存在；不进入主列表，也不会出现在更新候选中。",
  },
  {
    key: "unmanaged",
    label: "未受管",
    description: "磁盘上有目录但没有安装记录；可以挂载或卸载，不能检查更新。",
  },
  {
    key: "broken",
    label: "断链",
    description: "agent 挂载的符号链接目标缺失；只读提示，不自动修复。",
  },
  {
    key: "modified",
    label: "本地改动",
    description:
      "当前文件与基线或 lock hash 不一致；「本地改动?」表示首次扫描无法确认，更新前需确认并备份。",
  },
  {
    key: "escape",
    label: "路径逃逸",
    description:
      "项目 canonical 或 agent 项目目录解析后位于项目根之外；只读提示，禁止读取内容。",
  },
  {
    key: "pathMissing",
    label: "源路径缺失",
    description:
      "上游仓库仍存在，但 lock 记录的 skillPath 已找不到；不计为可更新，可一键清理。",
  },
  {
    key: "checkFailed",
    label: "检查失败",
    description:
      "网络、限流或仓库不可达；保留上次成功结果，绝不显示为已是最新。",
  },
];

function CategoryCard({
  label,
  description,
  group,
  exampleSuffix,
  action,
}: {
  label: string;
  description: string;
  group: AnomalyGroup;
  /** Rendered after each example (`name · suffix`); update-derived groups use it. */
  exampleSuffix?: string;
  action?: ReactNode;
}) {
  return (
    <section className="flex flex-col rounded-lg border border-border bg-raised p-4">
      <div className="flex items-baseline gap-2">
        <strong className="num text-[24px] font-medium leading-none">
          {group.count}
        </strong>
        <span className="text-[13px] font-medium">{label}</span>
      </div>
      <p className="mt-1 text-[12px] leading-relaxed text-muted-foreground">
        {description}
      </p>
      {group.examples.length > 0 ? (
        <ul className="mt-2 space-y-0.5 text-[12px] text-muted-foreground">
          {group.examples.map((example) => (
            <li key={example} className="mono truncate">
              {exampleSuffix ? `${example} · ${exampleSuffix}` : example}
            </li>
          ))}
        </ul>
      ) : null}
      {action ? <div className="mt-auto pt-3">{action}</div> : null}
    </section>
  );
}

export function AnomalyDialog({ anomalies, open, onClose, onProcessStale, onProcessPathMissing, disabled }: AnomalyDialogProps) {
  const closeRef = useRef<HTMLButtonElement>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useModalFocus({
    open,
    panelRef,
    initialFocusRef: closeRef,
    onClose,
  });

  if (!open) return null;

  const active = CATEGORIES.filter(
    (category) => anomalies[category.key].count > 0,
  );
  const clean = CATEGORIES.filter(
    (category) => anomalies[category.key].count === 0,
  );

  return (
    <div
      className="modal-overlay"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onCloseRef.current();
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="anomaly-title"
        className="modal-panel max-w-xl"
      >
        <div className="modal-head">
          <div>
            <h2 id="anomaly-title" className="modal-title">
              <AlertTriangle
                className="size-4 text-warning"
                aria-hidden="true"
              />
              异常提示
            </h2>
            <p className="modal-sub">
              异常按原因分类；失效 lock 条目与源路径缺失可以直接处理
            </p>
          </div>
          <Button
            ref={closeRef}
            variant="ghost"
            size="icon"
            aria-label="关闭异常提示"
            onClick={onClose}
            className="size-7 shrink-0"
          >
            <X className="size-4" aria-hidden="true" />
          </Button>
        </div>

        <div className="modal-body">
          <div
            className={
              active.length > 1 ? "grid gap-3 sm:grid-cols-2" : "grid gap-3"
            }
          >
            {active.map((category) => (
              <CategoryCard
                key={category.key}
                label={category.label}
                description={category.description}
                group={anomalies[category.key]}
                exampleSuffix={
                  category.key === "pathMissing" || category.key === "checkFailed"
                    ? category.label
                    : undefined
                }
                action={
                  category.key === "stale" && onProcessStale ? (
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={disabled}
                      onClick={onProcessStale}
                    >
                      处理失效记录
                    </Button>
                  ) : category.key === "pathMissing" &&
                    onProcessPathMissing ? (
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={disabled}
                      onClick={onProcessPathMissing}
                      aria-label="清理源路径缺失 skill"
                    >
                      清理源路径缺失
                    </Button>
                  ) : null
                }
              />
            ))}
          </div>

          {clean.length > 0 ? (
            <p className="mt-3 text-[12px] leading-relaxed text-muted-foreground">
              <span className="text-faint-foreground">无异常：</span>
              {clean.map((category, index) => (
                <Fragment key={category.key}>
                  {index > 0 ? <span aria-hidden="true">、</span> : null}
                  <span>{category.label}</span>
                </Fragment>
              ))}
            </p>
          ) : null}

          <p className="mt-3 border-t border-border pt-3 text-[12px] text-muted-foreground">
            处理操作先预览再确认，执行前自动备份；已完成的操作保留。
          </p>
        </div>
      </div>
    </div>
  );
}
