import { useEffect, useState } from "react";
import { SearchIcon } from "lucide-react";

import { cn } from "@/lib/utils";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { api, errorMessage, type DayCoverage, type PricePage } from "@/lib/api";
import { longDate, shortDate } from "@/lib/dates";
import { changePercent, formatCount, formatCrores, formatPercent, formatPrice } from "@/lib/format";

const ALL_DAYS = "all";
const PAGE_SIZE = 300;

function useDebounced<T>(value: T, delay: number): T {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const timer = window.setTimeout(() => setDebounced(value), delay);
    return () => window.clearTimeout(timer);
  }, [value, delay]);
  return debounced;
}

interface PriceBrowserProps {
  /** Changes whenever new prices were stored, so the view reloads. */
  dataVersion: number;
  /** Security series kept from the bhavcopy, as reported by the backend. */
  series: string[];
  className?: string;
}

export function PriceBrowser({ dataVersion, series, className }: PriceBrowserProps) {
  const [days, setDays] = useState<DayCoverage[]>([]);
  const [day, setDay] = useState<string>("");
  const [search, setSearch] = useState("");
  const symbol = useDebounced(search.trim(), 250);
  const [page, setPage] = useState<PricePage | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let stale = false;
    api
      .recentDays(250)
      .then((list) => {
        if (stale) return;
        setDays(list);
        // Follow the newest day after each download unless the user is browsing all days.
        setDay((current) => (current === ALL_DAYS ? current : (list[0]?.date ?? "")));
      })
      .catch((e) => !stale && setError(errorMessage(e)));
    return () => {
      stale = true;
    };
  }, [dataVersion]);

  useEffect(() => {
    if (!day) {
      setPage(null);
      return;
    }
    let stale = false;
    api
      .prices({ tradeDate: day === ALL_DAYS ? null : day, symbol: symbol || null, limit: PAGE_SIZE })
      .then((result) => {
        if (stale) return;
        setPage(result);
        setError(null);
      })
      .catch((e) => !stale && setError(errorMessage(e)));
    return () => {
      stale = true;
    };
  }, [day, symbol, dataVersion]);

  const showDate = day === ALL_DAYS;
  const empty = days.length === 0;

  return (
    <section aria-labelledby="prices-title" className={cn("rounded-xl border bg-card", className)}>
      <div className="flex flex-wrap items-end justify-between gap-4 border-b p-5">
        <div>
          <h2 id="prices-title" className="text-base font-semibold">
            Stored prices
          </h2>
          <p className="mt-0.5 text-sm text-muted-foreground">
            The stock_prices table in nse.db, one row per stock and day
            {series.length ? ` for the equity series ${series.join(", ")}` : ""}.
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Select value={day} onValueChange={setDay} disabled={empty}>
            <SelectTrigger className="w-56 bg-card" aria-label="Trading day">
              <SelectValue placeholder="No days stored" />
            </SelectTrigger>
            <SelectContent position="popper" className="max-h-80">
              <SelectItem value={ALL_DAYS}>All stored days</SelectItem>
              {days.map((d) => (
                <SelectItem key={d.date} value={d.date}>
                  {longDate(d.date)}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          <div className="relative">
            <SearchIcon className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
            <Input
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Symbol, e.g. RELIANCE"
              aria-label="Filter by symbol"
              disabled={empty}
              className="w-60 bg-card pl-8 uppercase placeholder:normal-case"
            />
          </div>
        </div>
      </div>

      {error ? <p className="px-5 py-4 text-sm text-loss">{error}</p> : null}

      {empty ? (
        <p className="px-5 py-10 text-center text-sm text-muted-foreground">
          No prices stored yet. Download a day above and its stocks appear here.
        </p>
      ) : (
        <>
          <Table containerClassName="max-h-[28rem] overflow-y-auto">
            <TableHeader className="sticky top-0 z-10 bg-card shadow-[0_1px_0_var(--border)]">
              <TableRow className="hover:bg-transparent">
                {showDate ? <TableHead className="pl-5">Date</TableHead> : null}
                <TableHead className={cn(!showDate && "pl-5")}>Symbol</TableHead>
                <TableHead>Series</TableHead>
                <TableHead className="text-right">Open</TableHead>
                <TableHead className="text-right">High</TableHead>
                <TableHead className="text-right">Low</TableHead>
                <TableHead className="text-right">Close</TableHead>
                <TableHead className="text-right">Change</TableHead>
                <TableHead className="text-right">Volume</TableHead>
                <TableHead className="pr-5 text-right">Value (₹ cr)</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody className="tabular-nums">
              {page?.rows.map((row) => {
                const change = changePercent(row.close, row.prevClose);
                return (
                  <TableRow key={`${row.tradeDate}-${row.symbol}-${row.series}`}>
                    {showDate ? <TableCell className="pl-5 text-muted-foreground">{shortDate(row.tradeDate)}</TableCell> : null}
                    <TableCell className={cn("font-medium", !showDate && "pl-5")} title={row.isin}>
                      {row.symbol}
                    </TableCell>
                    <TableCell className="text-muted-foreground">{row.series}</TableCell>
                    <TableCell className="text-right">{formatPrice(row.open)}</TableCell>
                    <TableCell className="text-right">{formatPrice(row.high)}</TableCell>
                    <TableCell className="text-right">{formatPrice(row.low)}</TableCell>
                    <TableCell className="text-right font-medium">{formatPrice(row.close)}</TableCell>
                    <TableCell
                      className={cn(
                        "text-right",
                        change == null || change === 0 ? "text-muted-foreground" : change > 0 ? "text-gain" : "text-loss",
                      )}
                    >
                      {change == null ? "" : formatPercent(change)}
                    </TableCell>
                    <TableCell className="text-right">{formatCount(row.volume)}</TableCell>
                    <TableCell className="pr-5 text-right">{formatCrores(row.turnover)}</TableCell>
                  </TableRow>
                );
              })}
            </TableBody>
          </Table>
          <p className="border-t px-5 py-3 text-xs text-muted-foreground tabular-nums">
            {page == null
              ? "Loading"
              : page.total === 0
                ? symbol
                  ? `No stock starting with ${symbol.toUpperCase()} on this day.`
                  : "No prices for this day."
                : page.total > page.rows.length
                  ? `Showing the first ${formatCount(page.rows.length)} of ${formatCount(page.total)} rows. Type a symbol to narrow it down.`
                  : `${formatCount(page.total)} rows.`}
          </p>
        </>
      )}
    </section>
  );
}
