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

/**
 * Deterministic `YYYY-MM-DD HH:mm` in the local time zone, for copy that tests
 * assert on. Deliberately not locale-aware — display text that should follow
 * the active language uses `formatDateTime` instead.
 */
export function formatEpochDateTime(value: number | null): string {
  if (value == null) return "—";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return "—";
  const pad = (part: number) => String(part).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(
    date.getDate(),
  )} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

/**
 * Deterministic UTC `YYYY-MM-DD` date stamp for test-asserted copy; same
 * contract split as `formatEpochDateTime`.
 */
export function formatEpochMs(value: number | null): string {
  if (value == null) return "—";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return "—";
  return date.toISOString().slice(0, 10);
}

/**
 * Joins a display-name list with a locale-aware separator. The names themselves
 * are upstream data (agents, skills) and stay untranslated; only the separator
 * follows the active language (zh: 、; en: ,). Locale-aware like `formatDateTime`.
 */
export function joinNames(values: readonly string[]): string {
  return values.join(activeLocale().startsWith("zh") ? "、" : ", ");
}
