import { Download, Star } from "lucide-react";
import { useTranslation } from "react-i18next";
import { formatNumber } from "../i18n/format";

export function MarketplaceStats({ stars, downloads }: {
  stars: number | null;
  downloads: number | null;
}) {
  const { t } = useTranslation("marketplace");
  return (
    <div className="marketplace-stats">
      {([
        { labelKey: "stats.stars", count: stars, Icon: Star },
        { labelKey: "stats.downloads", count: downloads, Icon: Download },
      ] as const).map(({ labelKey, count, Icon }) => {
        const description = t("stats.description", {
          label: t(labelKey),
          value: count === null ? t("stats.unavailable") : formatNumber(count),
        });
        return (
          <span key={labelKey} role="group" aria-label={description} title={description}>
            <Icon aria-hidden="true" />
            {count === null ? "—" : formatNumber(count)}
          </span>
        );
      })}
    </div>
  );
}
