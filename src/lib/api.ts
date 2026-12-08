import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type DayStatus = "saved" | "exists" | "weekend" | "holiday" | "not_published" | "failed";
export type Stage = "downloading" | "processing";

export interface DayResult {
  date: string;
  status: DayStatus;
  message: string;
  rows: number | null;
  format: "udiff" | "legacy" | null;
}

export interface Progress {
  index: number;
  total: number;
  date: string;
  stage: Stage | null;
  result: DayResult | null;
}

export interface RunSummary {
  total: number;
  processed: number;
  saved: number;
  exists: number;
  weekend: number;
  holiday: number;
  notPublished: number;
  failed: number;
  rowsStored: number;
  cancelled: boolean;
}

export interface Overview {
  tradingDays: number;
  priceRows: number;
  symbols: number;
  firstDate: string | null;
  lastDate: string | null;
}

export interface AppInfo {
  dataDir: string;
  dbPath: string;
  today: string;
  stockSeries: string[];
  overview: Overview;
}

/** What is known about one day: stored prices, a missing bhavcopy, or an NSE holiday. */
export interface DayCoverage {
  date: string;
  /** Stored price rows, when the day's bhavcopy is in the database. */
  rows: number | null;
  /** NSE had no bhavcopy for this day when it was downloaded. */
  unavailable: boolean;
  /** The equity market holiday on this day, from NSE's holiday list. */
  holiday: string | null;
  /** The holiday still has a trading session (Muhurat trading), so a bhavcopy exists. */
  specialSession: boolean;
}

/** One holiday from NSE's list. */
export interface Holiday {
  segment: string;
  date: string;
  weekday: string;
  description: string;
  morningSession: string | null;
  eveningSession: string | null;
  onWeekend: boolean;
  specialSession: boolean;
}

export interface HolidayCalendar {
  segment: string;
  year: number;
  holidays: Holiday[];
  /** The first holiday on or after today that falls on a weekday. */
  next: Holiday | null;
  segments: string[];
  years: number[];
  /** When the list was last fetched from NSE, if ever. */
  fetchedAt: string | null;
}

export interface HolidayRefresh {
  holidays: number;
  segments: number;
  years: number[];
}

export interface PriceRecord {
  tradeDate: string;
  symbol: string;
  series: string;
  isin: string;
  open: number;
  high: number;
  low: number;
  close: number;
  last: number;
  prevClose: number;
  volume: number;
  turnover: number;
  trades: number;
}

export interface PricePage {
  rows: PriceRecord[];
  total: number;
}

export interface PriceQuery {
  tradeDate?: string | null;
  symbol?: string | null;
  limit?: number;
}

const PROGRESS_EVENT = "bhavcopy-progress";

export const api = {
  appInfo: () => invoke<AppInfo>("get_app_info"),
  download: (from: string, to: string, replace: boolean) =>
    invoke<RunSummary>("download_bhavcopy", { from, to, replace }),
  cancel: () => invoke<boolean>("cancel_download"),
  coverage: (from: string, to: string) => invoke<DayCoverage[]>("get_coverage", { from, to }),
  recentDays: (limit?: number) => invoke<DayCoverage[]>("get_recent_days", { limit }),
  prices: (query: PriceQuery) => invoke<PricePage>("query_prices", { query }),
  holidays: (segment?: string, year?: number) => invoke<HolidayCalendar>("get_holidays", { segment, year }),
  refreshHolidays: () => invoke<HolidayRefresh>("refresh_holidays"),
  openDataFolder: () => invoke<void>("open_data_folder"),
  onProgress: (handler: (progress: Progress) => void): Promise<UnlistenFn> =>
    listen<Progress>(PROGRESS_EVENT, (event) => handler(event.payload)),
};

/** Tauri rejects with the Rust error string; anything else is unexpected. */
export function errorMessage(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return String(error);
}
