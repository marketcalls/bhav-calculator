import { useCallback, useEffect, useRef, useState } from "react";
import { toast } from "sonner";

import { api, errorMessage, type DayResult, type RunSummary, type Stage } from "@/lib/api";
import { longDate, weekdaysBetween } from "@/lib/dates";
import { formatCount, plural } from "@/lib/format";

export interface DownloadRun {
  from: string;
  to: string;
}

export interface DownloaderState {
  running: boolean;
  stopping: boolean;
  run: DownloadRun | null;
  total: number;
  done: number;
  current: { date: string; stage: Stage } | null;
  /** Results of the latest run, in the order the days were processed. */
  results: DayResult[];
  summary: RunSummary | null;
}

const idle: DownloaderState = {
  running: false,
  stopping: false,
  run: null,
  total: 0,
  done: 0,
  current: null,
  results: [],
  summary: null,
};

export function useDownloader(onFinished: () => void) {
  const [state, setState] = useState<DownloaderState>(idle);
  const onFinishedRef = useRef(onFinished);
  // The latest day's result, for the message shown when a one-day download ends.
  const lastResultRef = useRef<DayResult | null>(null);

  useEffect(() => {
    onFinishedRef.current = onFinished;
  }, [onFinished]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    api
      .onProgress((progress) => {
        if (progress.result) lastResultRef.current = progress.result;
        setState((s) => {
          if (!s.running) return s;
          if (progress.result) {
            return {
              ...s,
              total: progress.total,
              done: progress.index + 1,
              current: null,
              results: [...s.results, progress.result],
            };
          }
          if (progress.stage) {
            return { ...s, total: progress.total, current: { date: progress.date, stage: progress.stage } };
          }
          return s;
        });
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const start = useCallback(async (from: string, to: string, replace: boolean) => {
    const days = Math.max(1, Math.round((Date.parse(to) - Date.parse(from)) / 86_400_000) + 1);
    lastResultRef.current = null;
    setState({ ...idle, running: true, run: { from, to }, total: days });
    try {
      const summary = await api.download(from, to, replace);
      setState((s) => ({ ...s, running: false, stopping: false, current: null, summary }));
      announce(summary, from, to, lastResultRef.current);
    } catch (error) {
      setState((s) => ({ ...s, running: false, stopping: false, current: null }));
      toast.error(errorMessage(error));
    } finally {
      onFinishedRef.current();
    }
  }, []);

  const stop = useCallback(async () => {
    setState((s) => (s.running ? { ...s, stopping: true } : s));
    try {
      await api.cancel();
    } catch (error) {
      toast.error(errorMessage(error));
    }
  }, []);

  return { ...state, start, stop };
}

function announce(summary: RunSummary, from: string, to: string, last: DayResult | null) {
  if (summary.cancelled) {
    const weekdays = summary.processed - summary.weekend;
    toast.info(`Stopped after ${plural(weekdays, "weekday")}.`, { description: tally(summary) });
    return;
  }
  if (from === to) {
    announceDay(summary, from, last);
    return;
  }
  const description = tally(summary);
  const span = `${weekdaysBetween(from, to)} weekdays`;
  if (summary.failed > 0) {
    toast.warning(`Finished ${span} with ${plural(summary.failed, "failure")}.`, { description });
  } else {
    toast.success(`Finished ${span}.`, { description });
  }
}

function announceDay(summary: RunSummary, date: string, last: DayResult | null) {
  const day = longDate(date);
  if (summary.saved) {
    toast.success(`Stored ${formatCount(summary.rowsStored)} stock prices for ${day}.`);
  } else if (summary.exists) {
    toast.info(`${day} is already stored.`, {
      description: "Turn on Replace stored days to download it again.",
    });
  } else if (summary.weekend) {
    toast.info(`${day} is a weekend. NSE publishes no bhavcopy for it.`);
  } else if (summary.holiday) {
    toast.info(`NSE has no bhavcopy for ${day}.`, {
      description: last?.status === "holiday" ? last.message : "It is most likely a market holiday.",
    });
  } else if (summary.notPublished) {
    toast.warning(`NSE has not published the bhavcopy for ${day} yet.`, {
      description: "It appears after the market closes. Try again later this evening.",
    });
  } else if (summary.failed) {
    toast.error(`Could not download ${day}.`, { description: "The activity list shows the reason." });
  }
}

function tally(summary: RunSummary): string {
  const parts: string[] = [];
  if (summary.saved) parts.push(`${plural(summary.saved, "day")} stored (${formatCount(summary.rowsStored)} prices)`);
  if (summary.exists) parts.push(`${formatCount(summary.exists)} already stored`);
  if (summary.holiday) parts.push(plural(summary.holiday, "holiday"));
  if (summary.notPublished) parts.push(`${formatCount(summary.notPublished)} not published yet`);
  if (summary.failed) parts.push(`${formatCount(summary.failed)} failed`);
  return parts.length ? `${parts.join(", ")}.` : "Nothing to download in this range.";
}
