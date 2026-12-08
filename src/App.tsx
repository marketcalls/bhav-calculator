import { useCallback, useEffect, useMemo, useState } from "react";
import { FolderOpenIcon } from "lucide-react";
import { toast } from "sonner";

import { ActivityList } from "@/components/activity-list";
import { DownloadPanel, type DateRange, type Mode } from "@/components/download-panel";
import { HolidayList, untilHoliday } from "@/components/holiday-list";
import { PriceBrowser } from "@/components/price-browser";
import { ThemeSwitch } from "@/components/theme-switch";
import { TradingDayGrid } from "@/components/trading-day-grid";
import { Button } from "@/components/ui/button";
import { Toaster } from "@/components/ui/sonner";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { BrokerageCalculator } from "@/features/brokerage/brokerage-calculator";
import { SpanCalculator } from "@/features/span/span-calculator";
import { useDownloader } from "@/hooks/use-downloader";
import { useHolidays } from "@/hooks/use-holidays";
import { api, errorMessage, type AppInfo, type DayCoverage } from "@/lib/api";
import { exchangeToday, fromIso, longDate, monthBounds, monthLabel, shortDate, toIso } from "@/lib/dates";
import { formatCount, plural } from "@/lib/format";
import { isWeekend, startOfMonth, subDays } from "date-fns";

/** The latest weekday on or before `iso`, so a weekend opens on Friday's file. */
function lastWeekday(iso: string): string {
  let date = fromIso(iso);
  while (isWeekend(date)) date = subDays(date, 1);
  return toIso(date);
}

type Page = "bhavcopy" | "brokerage" | "span";

export default function App() {
  const [page, setPage] = useState<Page>("bhavcopy");
  const today = useMemo(exchangeToday, []);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [mode, setMode] = useState<Mode>("day");
  const [day, setDay] = useState(() => lastWeekday(today));
  const [range, setRange] = useState<DateRange>(() => ({ from: toIso(startOfMonth(fromIso(today))), to: today }));
  const [coverage, setCoverage] = useState<DayCoverage[]>([]);
  const [dataVersion, setDataVersion] = useState(0);

  const refreshInfo = useCallback(() => {
    api
      .appInfo()
      .then((next) => {
        setInfo(next);
        setLoadError(null);
      })
      .catch((e) => setLoadError(errorMessage(e)));
  }, []);

  useEffect(refreshInfo, [refreshInfo]);

  const onFinished = useCallback(() => {
    refreshInfo();
    setDataVersion((v) => v + 1);
  }, [refreshInfo]);
  const downloader = useDownloader(onFinished);
  // A fresh holiday list changes what the calendar shows.
  const onHolidaysUpdated = useCallback(() => setDataVersion((v) => v + 1), []);
  const holidays = useHolidays(today, onHolidaysUpdated);
  const nextHoliday = holidays.equity?.next ?? null;

  // The calendar shows the month of the chosen day, or the whole chosen range.
  const view = mode === "day" ? monthBounds(day) : range;
  const windowTitle = mode === "day" ? monthLabel(day) : `${shortDate(range.from)} to ${shortDate(range.to)}`;

  useEffect(() => {
    let stale = false;
    api
      .coverage(view.from, view.to)
      .then((days) => !stale && setCoverage(days))
      .catch(() => !stale && setCoverage([]));
    return () => {
      stale = true;
    };
  }, [view.from, view.to, dataVersion]);

  const openFolder = () => {
    api.openDataFolder().catch((e) => toast.error(errorMessage(e)));
  };

  return (
    <Tabs
      value={page}
      onValueChange={(value) => setPage(value as Page)}
      className="min-h-screen gap-0 bg-background text-foreground"
    >
      <nav aria-label="Sections" className="border-b bg-card">
        <div className="mx-auto flex h-12 max-w-[1400px] items-center justify-between gap-6 px-8">
          <TabsList variant="line" className="h-full gap-4">
            <TabsTrigger value="bhavcopy" className="px-0.5">
              Bhavcopy
            </TabsTrigger>
            <TabsTrigger value="brokerage" className="px-0.5">
              Brokerage calculator
            </TabsTrigger>
            <TabsTrigger value="span" className="px-0.5">
              SPAN calculator
            </TabsTrigger>
          </TabsList>
          <ThemeSwitch />
        </div>
      </nav>

      {/* Every page stays mounted so a running download and calculator inputs survive a switch. */}
      <TabsContent value="bhavcopy" forceMount className="text-base data-[state=inactive]:hidden">
        <header className="border-b bg-card/70">
          <div className="mx-auto flex max-w-[1400px] flex-wrap items-end justify-between gap-x-10 gap-y-4 px-8 pt-6 pb-5">
            <div className="min-w-0">
              <h1 className="text-2xl font-semibold tracking-tight">NSE equity bhavcopy</h1>
              <p className="mt-1 max-w-[75ch] text-sm text-muted-foreground">
                {loadError ? (
                  <span className="text-loss">{loadError}</span>
                ) : info == null ? (
                  "Opening the database"
                ) : info.overview.tradingDays === 0 ? (
                  "Nothing stored yet. Download today's bhavcopy to start the price history."
                ) : (
                  <>
                    {plural(info.overview.tradingDays, "trading day")} stored,{" "}
                    {info.overview.firstDate === info.overview.lastDate
                      ? shortDate(info.overview.firstDate!)
                      : `${shortDate(info.overview.firstDate!)} to ${shortDate(info.overview.lastDate!)}`}
                    . {formatCount(info.overview.symbols)} symbols and {formatCount(info.overview.priceRows)} stock
                    prices.
                  </>
                )}
              </p>
              {nextHoliday ? (
                <p className="mt-1.5 text-sm">
                  <span aria-hidden className="mr-2 inline-block size-2 rounded-full bg-awaiting align-middle" />
                  Next market holiday:{" "}
                  <span className="font-medium">{nextHoliday.description.replace(/\s*\*+$/, "")}</span>,{" "}
                  {longDate(nextHoliday.date)} ({untilHoliday(nextHoliday.date, today).toLowerCase()})
                </p>
              ) : null}
            </div>
            {info ? (
              <div className="flex min-w-0 items-center gap-3">
                <div className="min-w-0 text-right">
                  <p className="text-xs text-muted-foreground">Data folder</p>
                  <p className="max-w-[26rem] truncate text-sm" title={info.dataDir}>
                    {info.dataDir}
                  </p>
                </div>
                <Button variant="outline" size="sm" onClick={openFolder}>
                  <FolderOpenIcon />
                  Open folder
                </Button>
              </div>
            ) : null}
          </div>
        </header>

        <main className="mx-auto grid max-w-[1400px] gap-x-10 gap-y-8 px-8 py-7 lg:grid-cols-[380px_minmax(0,1fr)]">
          <div className="space-y-7">
            <DownloadPanel
              today={today}
              mode={mode}
              onModeChange={setMode}
              day={day}
              onDayChange={setDay}
              range={range}
              onRangeChange={setRange}
              downloader={downloader}
            />
            <ActivityList results={downloader.results} />
          </div>

          <div className="min-w-0 space-y-10">
            <TradingDayGrid
              from={view.from}
              to={view.to}
              today={today}
              title={windowTitle}
              coverage={coverage}
              results={downloader.results}
              current={downloader.current?.date ?? null}
              run={downloader.run}
              running={downloader.running}
              selected={mode === "day" ? day : undefined}
              onSelect={mode === "day" && !downloader.running ? setDay : undefined}
              nextHoliday={nextHoliday?.date ?? null}
            />
            <HolidayList today={today} holidays={holidays} />
          </div>

          <PriceBrowser dataVersion={dataVersion} series={info?.stockSeries ?? []} className="lg:col-span-2" />
        </main>
      </TabsContent>

      <TabsContent value="brokerage" forceMount className="text-base data-[state=inactive]:hidden">
        <BrokerageCalculator />
      </TabsContent>

      <TabsContent value="span" forceMount className="text-base data-[state=inactive]:hidden">
        <SpanCalculator active={page === "span"} />
      </TabsContent>

      <Toaster position="bottom-right" />
    </Tabs>
  );
}
