import { ExternalLink } from "lucide-react";
import { useTranslation } from "react-i18next";
import { openExternalUrl } from "../lib/api";
import { Button } from "./ui/button";

/** Opens a marketplace's public page; one shared affordance for every source. */
export function OfficialLink({
  url,
  label,
}: {
  url: string;
  label?: string;
}) {
  const { t } = useTranslation("marketplace");
  return (
    <Button variant="ghost" size="sm" onClick={() => void openExternalUrl(url)}>
      <ExternalLink aria-hidden="true" />
      {label ?? t("officialPage")}
    </Button>
  );
}
