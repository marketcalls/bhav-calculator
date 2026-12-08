import { useState } from "react";
import { Loader2Icon } from "lucide-react";

import { DatePicker } from "@/components/date-picker";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Progress } from "@/components/ui/progress";
import { Switch } from "@/components/ui/switch";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import type { useDownloader } from "@/hooks/use-downloader";
import { isWeekendIso, rangePresets, shortDate, weekdaysBetween } from "@/lib/dates";
import { plural } from "@/lib/format";
import { STATUS_LABEL } from "@/lib/status";

export type Mode = "day" | "range";

export interface DateRange {
  from: string;
  to: string;
}

interface DownloadPanelProps {
  today: string;
  mode: Mode;
  onModeChange: (mode: Mode) => void;
  day: string;
  onDayChange: (day: string) => void;
  range: DateRange;
  onRangeChange: (range: DateRange) => void;
  downloader: ReturnType<typeof useDownloader>;
}

const STAGE_LABEL = { downloading: "Downloading", processing: "Storing" } as const;

export function DownloadPanel({
  today,
  mode,
  onModeChange,
  day,
  onDayChange,
  range,
  onRangeChange,
  downloader,
}: DownloadPanelProps) {
  const [replace, setReplace] = useState(false);
  const { running, stopping, current, results, run } = downloader;
  const weekdays = weekdaysBetween(range.from, range.to);

  // Progress is counted in weekdays, the unit the button promised.
  const runWeekdays = run ? weekdaysBetween(run.from, run.to < today ? run.to : today) : 0;
  const finished = results.filter((r) => r.status !== "weekend");
  // A special session on a weekend (Muhurat trading) is processed but is not one of the weekdays.
  const finishedWeekdays = finished.filter((r) => !isWeekendIso(r.date)).length;
  const latest = finished[finished.length - 1];
  const progressLabel = stopping
    ? "Stopping after the current day"
    : current
      ? `${STAGE_LABEL[current.stage]} ${shortDate(current.date)}`
      : latest
        ? `${STATUS_LABEL[latest.status]}: ${shortDate(latest.date)}`
        : "Starting";

  const start = () => {
    if (mode === "day") void downloader.start(day, day, replace);
    else void downloader.start(range.from, range.to, replace);
  };

  const actionLabel =
    mode === "day" ? `Download ${shortDate(day)}` : `Download ${plural(weekdays, "weekday")}`;

  return (
    <section aria-labelledby="download-title" className="rounded-xl border bg-card p-5 shadow-[0_1px_0_var(--border)]">
      <h2 id="download-title" className="text-base font-semibold">
        Download bhavcopy
      </h2>
      <p className="mt-0.5 text-sm text-muted-foreground">
        Fetches the equity file from the NSE archive and stores its stock prices.
      </p>

      <Tabs value={mode} onValueChange={(v) => onModeChange(v as Mode)} className="mt-4 gap-4">
        <TabsList className="w-full">
          <TabsTrigger value="day" disabled={running}>
            One day
          </TabsTrigger>
          <TabsTrigger value="range" disabled={running}>
            Date range
          </TabsTrigger>
        </TabsList>

        <TabsContent value="day" className="space-y-2">
          <Label htmlFor="trading-day">Trading day</Label>
          <DatePicker
            id="trading-day"
            value={day}
            onChange={onDayChange}
            max={today}
            disableWeekends
            disabled={running}
            hint={day === today ? "Today" : undefined}
          />
          <p className="text-xs text-muted-foreground">NSE publishes each day's file after the market closes.</p>
        </TabsContent>

        <TabsContent value="range" className="space-y-3">
          <div className="grid grid-cols-2 gap-3">
            <div className="space-y-2">
              <Label htmlFor="range-from">From</Label>
              <DatePicker
                id="range-from"
                value={range.from}
                max={range.to}
                disabled={running}
                onChange={(from) => onRangeChange({ from, to: range.to })}
              />
            </div>
            <div className="space-y-2">
              <Label htmlFor="range-to">To</Label>
              <DatePicker
                id="range-to"
                value={range.to}
                min={range.from}
                max={today}
                disabled={running}
                onChange={(to) => onRangeChange({ from: range.from, to })}
              />
            </div>
          </div>
          <div className="flex flex-wrap gap-1.5">
            {rangePresets(today).map((preset) => (
              <Button
                key={preset.label}
                variant="secondary"
                size="xs"
                disabled={running}
                aria-pressed={range.from === preset.from && range.to === today}
                className="aria-pressed:bg-primary aria-pressed:text-primary-foreground"
                onClick={() => onRangeChange({ from: preset.from, to: today })}
              >
                {preset.label}
              </Button>
            ))}
          </div>
          <p className="text-xs text-muted-foreground">
            {plural(weekdays, "weekday")} in this range. Weekends are skipped and market holidays are
            recognised on the way.
          </p>
        </TabsContent>
      </Tabs>

      <div className="mt-4 flex items-start justify-between gap-4 rounded-lg border border-dashed p-3">
        <div className="space-y-0.5">
          <Label htmlFor="replace-days">Replace stored days</Label>
          <p className="text-xs text-muted-foreground">
            Downloads days already in the database again and overwrites their prices.
          </p>
        </div>
        <Switch id="replace-days" checked={replace} onCheckedChange={setReplace} disabled={running} />
      </div>

      {running ? (
        <div className="mt-4 space-y-1.5" aria-live="polite">
          <div className="flex justify-between gap-3 text-xs">
            <span className="text-foreground">{progressLabel}</span>
            <span className="text-muted-foreground tabular-nums">
              {finished.length} of {plural(runWeekdays, "weekday")}
            </span>
          </div>
          <Progress value={runWeekdays ? Math.min(100, (finishedWeekdays / runWeekdays) * 100) : 0} className="h-1.5" />
        </div>
      ) : null}

      <div className="mt-4 flex gap-2">
        <Button size="lg" className="h-10 flex-1" onClick={start} disabled={running}>
          {running ? <Loader2Icon className="animate-spin" /> : null}
          {running ? "Downloading" : actionLabel}
        </Button>
        {running ? (
          <Button size="lg" variant="outline" className="h-10" onClick={downloader.stop} disabled={stopping}>
            Stop
          </Button>
        ) : null}
      </div>
    </section>
  );
}
