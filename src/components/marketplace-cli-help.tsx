import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { getMarketplaceCli, openExternalUrl } from "../lib/api";
import { Button } from "./ui/button";
import { MutationError } from "./mutation/mutation-error";

export function MarketplaceCliHelp({ onReady }: { onReady?: () => void }) {
  const { t } = useTranslation("marketplace");
  const cli = useQuery({
    queryKey: ["marketplace", "cli"],
    queryFn: getMarketplaceCli,
    retry: false,
    staleTime: 0,
  });
  return (
    <div className="panel-well space-y-2" aria-label="SkillHub CLI">
      <p className="font-medium">SkillHub CLI</p>
      {cli.isFetching ? <p role="status">{t("cliHelp.checking")}</p> : null}
      {cli.data?.available ? (
        <p>
          {cli.data.version} · {cli.data.path}
        </p>
      ) : (
        <>
          <MutationError error={cli.data?.error ?? null} />
          <p className="text-sm">{t("cliHelp.installNote")}</p>
          <p className="text-xs">{t("cliHelp.installOnly")}</p>
          <pre className="batch-command">
            <code>
              {cli.data?.installCommand ??
                "curl -fsSL https://skillhub-1388575217.cos.ap-guangzhou.myqcloud.com/install/install.sh | bash -s -- --cli-only"}
            </code>
          </pre>
        </>
      )}
      {cli.isError ? <p role="alert">{t("cliHelp.detectFailed")}</p> : null}
      <div className="flex gap-2">
        <Button
          variant="outline"
          size="sm"
          disabled={cli.isFetching}
          onClick={() =>
            void cli.refetch().then((r) => {
              if (r.data?.available) onReady?.();
            })
          }
        >
          {t("cliHelp.recheck")}
        </Button>
        <Button
          variant="ghost"
          size="sm"
          onClick={() =>
            void openExternalUrl(
              cli.data?.instructionsUrl ??
                "https://skillhub.cn/install/skillhub.md",
            )
          }
        >
          {t("cliHelp.instructions")}
        </Button>
      </div>
    </div>
  );
}
