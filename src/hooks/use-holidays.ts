import { useCallback, useEffect, useRef, useState } from "react";
import { toast } from "sonner";

import { api, errorMessage, type HolidayCalendar } from "@/lib/api";
import { plural } from "@/lib/format";

/** NSE amends its list during the year (an election day, a moved festival), so a week-old copy is refreshed. */
const STALE_AFTER_MS = 7 * 24 * 60 * 60 * 1000;

export const EQUITY_SEGMENT = "CM";

/**
 * NSE's trading holidays from the database. `equity` is this year's equity
 * list, which decides the next market holiday; `calendar` is the list being
 * browsed, for any stored segment and year.
 */
export function useHolidays(today: string, onUpdated: () => void) {
  const thisYear = Number(today.slice(0, 4));
  const [segment, setSegment] = useState(EQUITY_SEGMENT);
  const [year, setYear] = useState(thisYear);
  const [equity, setEquity] = useState<HolidayCalendar | null>(null);
  const [calendar, setCalendar] = useState<HolidayCalendar | null>(null);
  const [version, setVersion] = useState(0);
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const autoRefreshed = useRef(false);
  const onUpdatedRef = useRef(onUpdated);

  useEffect(() => {
    onUpdatedRef.current = onUpdated;
  }, [onUpdated]);

  const refresh = useCallback(async (announce: boolean) => {
    setRefreshing(true);
    try {
      const result = await api.refreshHolidays();
      setError(null);
      setVersion((v) => v + 1);
      onUpdatedRef.current();
      if (announce) {
        toast.success("Updated the holiday list from NSE.", {
          description: `${plural(result.holidays, "holiday")} across ${plural(result.segments, "segment")}.`,
        });
      }
    } catch (e) {
      const message = errorMessage(e);
      setError(message);
      if (announce) toast.error(message);
    } finally {
      setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    let stale = false;
    api
      .holidays(EQUITY_SEGMENT, thisYear)
      .then((next) => {
        if (stale) return;
        setEquity(next);
        // Fetch from NSE once per launch when nothing is stored for this year or the copy is old.
        const old = next.fetchedAt == null || Date.now() - Date.parse(next.fetchedAt) > STALE_AFTER_MS;
        if (!autoRefreshed.current && (next.holidays.length === 0 || old)) {
          autoRefreshed.current = true;
          void refresh(false);
        }
      })
      .catch((e) => !stale && setError(errorMessage(e)));
    return () => {
      stale = true;
    };
  }, [thisYear, version, refresh]);

  useEffect(() => {
    let stale = false;
    api
      .holidays(segment, year)
      .then((next) => !stale && setCalendar(next))
      .catch((e) => !stale && setError(errorMessage(e)));
    return () => {
      stale = true;
    };
  }, [segment, year, version]);

  return {
    equity,
    calendar,
    segment,
    setSegment,
    year,
    setYear,
    refreshing,
    error,
    refresh: () => refresh(true),
  };
}

export type HolidaysState = ReturnType<typeof useHolidays>;
