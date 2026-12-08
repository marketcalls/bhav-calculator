import { differenceInCalendarDays, format, parseISO } from "date-fns";

import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { Holiday } from "@/lib/api";
import { longDate, shortDate } from "@/lib/dates";
import { plural } from "@/lib/format";
import { EQUITY_SEGMENT, type HolidaysState } from "@/hooks/use-holidays";

/** NSE's segment codes, as named on its holiday page. */
const SEGMENT_NAME: Record<string, string> = {
  CM: "Equities",
  FO: "Equity derivatives",
  CD: "Currency derivatives",
  COM: "Commodity derivatives",
  IRD: "Interest rate derivatives",
  CBM: "Corporate bonds",
  MF: "Mutual funds",
  NDM: "New debt segment",
  NTRP: "Negotiated trade reporting platform",
  SLBS: "Securities lending and borrowing",
  EGR: "Electronic gold receipts",
};

export const segmentName = (code: string) => (SEGMENT_NAME[code] ? `${SEGMENT_NAME[code]} (${code})` : code);

/** "Today", "Tomorrow" or "in 17 days". */
export function untilHoliday(date: string, today: string): string {
  const days = differenceInCalendarDays(parseISO(date), parseISO(today));
  if (days <= 0) return "Today";
  if (days === 1) return "Tomorrow";
  return `in ${days} days`;
}

/** NSE marks a holiday that keeps a trading session with "*". */
const holidayName = (holiday: Holiday) => holiday.description.replace(/\s*\*+$/, "");

interface HolidayListProps {
  today: string;
  holidays: HolidaysState;
  className?: string;
}

export function HolidayList({ today, holidays, className }: HolidayListProps) {
  const { calendar, segment, setSegment, year, setYear, refreshing, error, refresh } = holidays;
  const list = calendar?.holidays ?? [];
  const next = calendar?.next ?? null;
  const segments = calendar?.segments.length ? calendar.segments : [EQUITY_SEGMENT];
  const years = calendar?.years.length ? calendar.years : [year];
  const weekdayClosures = list.filter((h) => !h.onWeekend).length;

  return (
    <section aria-labelledby="holidays-title" className={cn("min-w-0", className)}>
      <div className="flex flex-wrap items-end justify-between gap-x-6 gap-y-3">
        <div className="min-w-0">
          <h2 id="holidays-title" className="text-base font-semibold">
            Market holidays {year}
          </h2>
          <p className="mt-0.5 text-sm text-muted-foreground">
            {calendar?.fetchedAt
              ? `From NSE's trading holiday list, updated ${shortDate(calendar.fetchedAt.slice(0, 10))}. Stored in nse.db.`
              : "From NSE's trading holiday list."}
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Select value={segment} onValueChange={setSegment}>
            <SelectTrigger size="sm" aria-label="Segment" className="min-w-40">
              <SelectValue />
            </SelectTrigger>
            <SelectContent position="popper">
              {segments.map((code) => (
                <SelectItem key={code} value={code}>
                  {segmentName(code)}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          {years.length > 1 ? (
            <Select value={String(year)} onValueChange={(value) => setYear(Number(value))}>
              <SelectTrigger size="sm" aria-label="Year">
                <SelectValue />
              </SelectTrigger>
              <SelectContent position="popper">
                {years.map((y) => (
                  <SelectItem key={y} value={String(y)}>
                    {y}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          ) : null}
          <Button variant="outline" size="sm" onClick={refresh} disabled={refreshing}>
            {refreshing ? "Updating" : "Update from NSE"}
          </Button>
        </div>
      </div>

      {error ? (
        <p role="alert" className="mt-3 text-sm text-loss">
          {list.length ? `Showing the stored list. ${error}` : error}
        </p>
      ) : null}

      {list.length === 0 ? (
        <p className="mt-4 rounded-lg border border-dashed px-4 py-6 text-center text-sm text-muted-foreground">
          {refreshing
            ? "Getting the holiday list from NSE."
            : `No ${segmentName(segment)} holidays stored for ${year}. Update from NSE to fetch the list.`}
        </p>
      ) : (
        <>
          <NextHoliday next={next} today={today} />
          <ol className="mt-4 grid gap-x-8 sm:grid-cols-2">
            {list.map((holiday) => {
              const past = holiday.date < today;
              const isNext = next?.date === holiday.date;
              return (
                <li
                  key={holiday.date}
                  aria-current={isNext ? "date" : undefined}
                  className={cn(
                    "grid grid-cols-[4.25rem_2.5rem_minmax(0,1fr)] items-baseline gap-2 border-b border-border/70 py-2 text-sm",
                    past && "text-muted-foreground",
                    isNext && "-mx-2 rounded-md border-transparent bg-awaiting/15 px-2 font-medium text-foreground",
                  )}
                >
                  <span className="tabular-nums">{format(parseISO(holiday.date), "d MMM")}</span>
                  <span className={cn("text-xs", !isNext && "text-muted-foreground")}>
                    {holiday.weekday.slice(0, 3)}
                  </span>
                  <span className="min-w-0">
                    {holidayName(holiday)}
                    {isNext ? <span className="ml-2 text-xs text-awaiting">Next</span> : null}
                    {holiday.specialSession || holiday.onWeekend ? (
                      <span className="block text-xs font-normal text-muted-foreground">
                        {[
                          holiday.specialSession && "Special trading session",
                          holiday.onWeekend && "Falls on a weekend",
                        ]
                          .filter(Boolean)
                          .join(". ")}
                      </span>
                    ) : null}
                  </span>
                </li>
              );
            })}
          </ol>
          <p className="mt-3 text-xs text-muted-foreground">
            {plural(list.length, "holiday")}, {plural(weekdayClosures, "weekday closure")}.
          </p>
        </>
      )}
    </section>
  );
}

function NextHoliday({ next, today }: { next: Holiday | null; today: string }) {
  if (!next) {
    return (
      <p className="mt-4 rounded-lg border px-4 py-3 text-sm text-muted-foreground">
        No more weekday holidays listed. NSE publishes the next year's list late in the year; update from NSE to check.
      </p>
    );
  }
  const name = holidayName(next);
  return (
    <div className="mt-4 flex flex-wrap items-end justify-between gap-x-6 gap-y-1 rounded-lg border-l-4 border-awaiting bg-awaiting/10 px-4 py-3">
      <div>
        <p className="text-xs text-muted-foreground">Next market holiday</p>
        <p className="mt-0.5 text-xl font-semibold">{name}</p>
      </div>
      <p className="text-sm">
        <span className="font-medium">{longDate(next.date)}</span>
        <span className="text-muted-foreground">, {untilHoliday(next.date, today)}</span>
      </p>
    </div>
  );
}
