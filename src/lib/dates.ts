import {
  eachDayOfInterval,
  endOfMonth,
  format,
  isWeekend,
  parseISO,
  startOfMonth,
  startOfWeek,
  startOfYear,
  subDays,
} from "date-fns";

/** Dates travel between the UI and Rust as YYYY-MM-DD strings. */
export const toIso = (date: Date) => format(date, "yyyy-MM-dd");
export const fromIso = (iso: string) => parseISO(iso);

/** Today on the exchange's clock (IST), whatever the computer's time zone. */
export function exchangeToday(): string {
  const istOffsetMs = (5 * 60 + 30) * 60 * 1000;
  return new Date(Date.now() + istOffsetMs).toISOString().slice(0, 10);
}

export const longDate = (iso: string) => format(parseISO(iso), "EEE, d MMM yyyy");
export const isWeekendIso = (iso: string) => isWeekend(parseISO(iso));
export const shortDate = (iso: string) => format(parseISO(iso), "d MMM yyyy");
export const monthLabel = (iso: string) => format(parseISO(iso), "MMM yyyy");

export function weekdaysBetween(from: string, to: string): number {
  if (from > to) return 0;
  return eachDayOfInterval({ start: parseISO(from), end: parseISO(to) }).filter((d) => !isWeekend(d)).length;
}

export function monthBounds(iso: string): { from: string; to: string } {
  const date = parseISO(iso);
  return { from: toIso(startOfMonth(date)), to: toIso(endOfMonth(date)) };
}

export interface RangePreset {
  label: string;
  from: string;
}

export function rangePresets(today: string): RangePreset[] {
  const date = parseISO(today);
  return [
    { label: "This week", from: toIso(startOfWeek(date, { weekStartsOn: 1 })) },
    { label: "This month", from: toIso(startOfMonth(date)) },
    { label: "Last 30 days", from: toIso(subDays(date, 29)) },
    { label: "This year", from: toIso(startOfYear(date)) },
  ];
}
