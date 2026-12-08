import { useMemo } from "react";
import { addMonths, eachDayOfInterval, endOfMonth, format, getISODay, parseISO, startOfMonth } from "date-fns";

import { cn } from "@/lib/utils";
import type { DayCoverage, DayResult } from "@/lib/api";
import { longDate, shortDate, toIso } from "@/lib/dates";
import { formatCount, plural } from "@/lib/format";
import type { DownloadRun } from "@/hooks/use-downloader";

type CellKind =
  | "stored"
  | "fresh"
  | "holiday"
  | "holidayAhead"
  | "failed"
  | "awaiting"
  | "working"
  | "queued"
  | "missing"
  | "future"
  | "outside";

const KIND_CLASS: Record<CellKind, string> = {
  stored: "bg-primary text-primary-foreground",
  fresh:
    "bg-primary text-primary-foreground motion-safe:animate-in motion-safe:zoom-in-50 motion-safe:fade-in motion-safe:duration-300",
  holiday: "hatch border border-border text-muted-foreground",
  holidayAhead: "hatch border border-awaiting/50 text-awaiting",
  failed: "bg-loss text-white",
  awaiting: "border border-dashed border-awaiting text-awaiting",
  working: "border border-primary bg-accent text-primary ring-2 ring-primary/40 motion-safe:animate-pulse",
  queued: "border border-primary/35 bg-card text-muted-foreground",
  missing: "border border-border bg-card text-muted-foreground",
  future: "text-muted-foreground/40",
  outside: "text-muted-foreground/30",
};

const KIND_LABEL: Record<CellKind, string> = {
  stored: "Stored",
  fresh: "Stored just now",
  holiday: "No bhavcopy, market holiday",
  holidayAhead: "Market holiday",
  failed: "Download failed",
  awaiting: "Not published yet",
  working: "Downloading",
  queued: "Waiting in this download",
  missing: "Not downloaded",
  future: "Not traded yet",
  outside: "Outside the selected range",
};

const WEEKDAY_INITIALS = ["M", "T", "W", "T", "F"];

interface Month {
  key: string;
  label: string;
  /** Weeks of five slots, Monday to Friday; null where the month has no such day. */
  weeks: (string | null)[][];
}

function buildMonths(from: string, to: string): Month[] {
  const months: Month[] = [];
  const end = parseISO(to);
  for (let month = startOfMonth(parseISO(from)); month <= end; month = addMonths(month, 1)) {
    const weeks: (string | null)[][] = [];
    let week: (string | null)[] = [null, null, null, null, null];
    let started = false;
    for (const day of eachDayOfInterval({ start: month, end: endOfMonth(month) })) {
      const weekday = getISODay(day); // 1 is Monday, 7 is Sunday
      if (weekday > 5) continue;
      if (weekday === 1 && started) {
        weeks.push(week);
        week = [null, null, null, null, null];
      }
      week[weekday - 1] = toIso(day);
      started = true;
    }
    if (started) weeks.push(week);
    months.push({ key: format(month, "yyyy-MM"), label: format(month, "MMMM yyyy"), weeks });
  }
  return months;
}

const compact = new Intl.NumberFormat("en-IN", { notation: "compact", maximumFractionDigits: 1 });

interface TradingDayGridProps {
  from: string;
  to: string;
  today: string;
  title: string;
  coverage: DayCoverage[];
  results: DayResult[];
  current: string | null;
  run: DownloadRun | null;
  running: boolean;
  /** Day picked in one-day mode, outlined in the calendar. */
  selected?: string;
  /** When given, past weekdays can be clicked to pick them. */
  onSelect?: (date: string) => void;
  /** The next equity market holiday, ringed in the calendar. */
  nextHoliday?: string | null;
}

export function TradingDayGrid({
  from,
  to,
  today,
  title,
  coverage,
  results,
  current,
  run,
  running,
  selected,
  onSelect,
  nextHoliday,
}: TradingDayGridProps) {
  const months = useMemo(() => buildMonths(from, to), [from, to]);
  const known = useMemo(() => new Map(coverage.map((c) => [c.date, c])), [coverage]);
  const live = useMemo(() => new Map(results.map((r) => [r.date, r])), [results]);

  /** NSE lists the day as a holiday with no trading session. */
  const listedHoliday = (date: string) => {
    const day = known.get(date);
    return day?.holiday != null && !day.specialSession;
  };

  const kindOf = (date: string): CellKind => {
    if (date < from || date > to) return "outside";
    if (date > today) return listedHoliday(date) ? "holidayAhead" : "future";
    const result = live.get(date);
    if (result) {
      switch (result.status) {
        case "saved":
          return "fresh";
        case "exists":
          return "stored";
        case "holiday":
          return "holiday";
        case "failed":
          return "failed";
        case "not_published":
          return "awaiting";
        default:
          return "missing";
      }
    }
    if (current === date) return "working";
    const day = known.get(date);
    if (day?.rows != null) return "stored";
    if (day?.unavailable || listedHoliday(date)) return "holiday";
    if (running && run && date >= run.from && date <= run.to) return "queued";
    return "missing";
  };

  const rowsOf = (date: string): number | null => live.get(date)?.rows ?? known.get(date)?.rows ?? null;

  const counts = { weekdays: 0, stored: 0, holiday: 0, failed: 0, missing: 0 };
  for (const month of months) {
    for (const week of month.weeks) {
      for (const date of week) {
        if (!date) continue;
        const kind = kindOf(date);
        if (kind === "outside" || kind === "future" || kind === "holidayAhead") continue;
        counts.weekdays += 1;
        if (kind === "stored" || kind === "fresh") counts.stored += 1;
        else if (kind === "holiday") counts.holiday += 1;
        else if (kind === "failed") counts.failed += 1;
        else counts.missing += 1;
      }
    }
  }

  // A month or two gets a large calendar with price counts; longer spans become a compact grid.
  const roomy = months.length <= 2;

  return (
    <section aria-labelledby="days-title" className="min-w-0">
      <div className="flex flex-wrap items-baseline justify-between gap-x-6 gap-y-1">
        <h2 id="days-title" className="text-base font-semibold">
          Trading days, {title}
        </h2>
        <p className="text-sm text-muted-foreground tabular-nums">
          {counts.stored} of {plural(counts.weekdays, "weekday")} stored
          {counts.holiday ? `, ${plural(counts.holiday, "holiday")}` : ""}
          {counts.failed ? `, ${formatCount(counts.failed)} failed` : ""}
        </p>
      </div>

      <div
        className={cn(
          "mt-4 flex flex-wrap gap-x-8 gap-y-6",
          // Only long spans scroll; a scroll box would clip the selected day's outline.
          !roomy && "max-h-[30rem] overflow-y-auto pr-2",
        )}
      >
        {months.map((month) => (
          <div key={month.key} className={cn(roomy ? "min-w-[18rem] flex-1" : "w-fit")}>
            <h3 className={cn("mb-2 font-medium", roomy ? "text-sm" : "text-xs text-muted-foreground")}>
              {month.label}
            </h3>
            <div className={cn("grid grid-cols-5", roomy ? "gap-1.5" : "gap-[3px]")}>
              {WEEKDAY_INITIALS.map((initial, i) => (
                <span
                  key={i}
                  aria-hidden
                  className={cn("text-center text-muted-foreground", roomy ? "pb-1 text-xs" : "text-[10px] leading-4")}
                >
                  {initial}
                </span>
              ))}
              {month.weeks.flatMap((week, w) =>
                week.map((date, i) => {
                  if (!date) return <span key={`${w}-${i}`} aria-hidden />;
                  const kind = kindOf(date);
                  const rows = rowsOf(date);
                  const holiday = known.get(date)?.holiday?.replace(/\s*\*+$/, "") ?? null;
                  const isNext = nextHoliday === date && kind !== "outside";
                  const label =
                    `${longDate(date)}: ` +
                    (holiday && (kind === "holiday" || kind === "holidayAhead")
                      ? `Market holiday, ${holiday}${isNext ? ", the next one" : ""}`
                      : `${KIND_LABEL[kind]}${holiday ? `, ${holiday} (special session)` : ""}`) +
                    (rows ? `, ${formatCount(rows)} prices` : "");
                  const pickable =
                    onSelect != null && kind !== "future" && kind !== "holidayAhead" && kind !== "outside";
                  const Cell = pickable ? "button" : "span";
                  return (
                    <Cell
                      key={date}
                      title={label}
                      aria-label={label}
                      aria-pressed={pickable ? selected === date : undefined}
                      role={pickable ? undefined : "img"}
                      type={pickable ? "button" : undefined}
                      onClick={pickable ? () => onSelect(date) : undefined}
                      className={cn(
                        "relative rounded-[3px] text-left tabular-nums select-none",
                        roomy
                          ? "flex h-14 flex-col justify-between p-1.5 text-xs"
                          : "grid size-6 place-items-center text-[10px]",
                        KIND_CLASS[kind],
                        pickable &&
                          "outline-ring hover:brightness-110 focus-visible:outline-2 focus-visible:outline-offset-2",
                        selected === date && "outline-2 outline-offset-2 outline-foreground",
                        isNext && "ring-2 ring-awaiting ring-offset-2 ring-offset-background",
                      )}
                    >
                      <span>{Number(date.slice(8))}</span>
                      {roomy && rows && (kind === "stored" || kind === "fresh") ? (
                        <span className="self-end text-[11px] opacity-80">{compact.format(rows)}</span>
                      ) : null}
                      {roomy && holiday && (kind === "holiday" || kind === "holidayAhead") ? (
                        <span className="w-full truncate rounded-[2px] bg-background/85 px-0.5 text-[10px] leading-4 font-medium">
                          {holiday}
                        </span>
                      ) : null}
                    </Cell>
                  );
                }),
              )}
            </div>
          </div>
        ))}
      </div>

      <Legend showNext={nextHoliday != null && nextHoliday >= from && nextHoliday <= to} />
      {counts.missing && !running ? (
        <p className="mt-2 text-xs text-muted-foreground">
          {plural(counts.missing, "weekday")} between {shortDate(from)} and {shortDate(to < today ? to : today)} not
          downloaded yet.
        </p>
      ) : null}
    </section>
  );
}

function Legend({ showNext }: { showNext: boolean }) {
  const items: { kind: CellKind; label: string }[] = [
    { kind: "stored", label: "Stored" },
    { kind: "holiday", label: "Holiday" },
    { kind: "awaiting", label: "Not published yet" },
    { kind: "failed", label: "Failed" },
    { kind: "missing", label: "Not downloaded" },
  ];
  return (
    <ul className="mt-5 flex flex-wrap gap-x-5 gap-y-2 text-xs text-muted-foreground">
      {items.map((item) => (
        <li key={item.kind} className="flex items-center gap-1.5">
          <span aria-hidden className={cn("size-3 rounded-[2px]", KIND_CLASS[item.kind])} />
          {item.label}
        </li>
      ))}
      {showNext ? (
        <li className="flex items-center gap-1.5">
          <span
            aria-hidden
            className={cn(
              "size-3 rounded-[2px] ring-2 ring-awaiting ring-offset-1 ring-offset-background",
              KIND_CLASS.holidayAhead,
            )}
          />
          Next holiday
        </li>
      ) : null}
    </ul>
  );
}
