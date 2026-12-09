import i18n from "./index";

/** Read at call time so a language switch takes effect without a reload. */
function activeLocale(): string {
  return i18n.language || "zh-CN";
}

const numberFormats = new Map<string, Intl.NumberFormat>();

/** Groups and formats a number in the active locale. */
export function formatNumber(value: number): string {
  const locale = activeLocale();
  let format = numberFormats.get(locale);
  if (!format) {
    format = new Intl.NumberFormat(locale);
    numberFormats.set(locale, format);
  }
  return format.format(value);
}

/** Renders a timestamp in the active locale. */
export function formatDateTime(value: number | string | Date): string {
  return new Date(value).toLocaleString(activeLocale());
}
