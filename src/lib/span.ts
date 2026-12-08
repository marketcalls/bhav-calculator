/*
 * SPAN calculator: the types of the Tauri command contract and the pure rules of Zerodha's
 * margin calculator page (margincalc.js), kept free of React and Tauri so they can be tested.
 */

/* Command contract (Rust <-> React). Every field is camelCase on the wire. */

export type SourceKind = "nse" | "cache" | "bundled" | "default" | "bhavcopy" | "span";

/** Where one piece of reference data came from, with a sentence of detail from the backend. */
export interface Source {
  kind: SourceKind;
  detail: string;
}

export interface SpanStatus {
  /** Name of the uploaded file, such as nsccl.20261207.s.zip. */
  fileName: string;
  /** Business date of the SPAN file, YYYY-MM-DD. */
  businessDate: string;
  /** The day the margins apply to, YYYY-MM-DD. */
  tradeDate: string;
  /** When NSE created the file, such as 2026-12-07 18:17. */
  createdAt: string | null;
  /** End of day settlement file (true) or an intraday file (false). */
  isSettlement: boolean;
  exchange: "NFO";
  /** Underlyings in the contract catalogue. */
  underlyings: number;
  /** Catalogue entries (monthly and weekly contracts). */
  contracts: number;
  lotSizes: Source;
  elm: Source;
  prices: Source;
  warnings: string[];
}

/** One entry of the symbol list, like Zerodha's FUTURES array. */
export interface SpanSymbol {
  /** NIFTY26DEC (monthly) or NIFTY26D08 (weekly). */
  key: string;
  /** NIFTY 29-DEC-2026. */
  label: string;
  underlying: string;
  expiry: string;
  lot: number;
  weekly: boolean;
  hasFutures: boolean;
}

export type Product = "FUT" | "OPT";
export type OptionType = "CE" | "PE";
export type Trade = "buy" | "sell";

export interface SpanLeg {
  exchange: "NFO";
  product: Product;
  scrip: string;
  optionType: OptionType | null;
  strike: number | null;
  /** Units, already a whole number of lots, always positive. */
  qty: number;
  trade: Trade;
}

export interface SpanMargin {
  span: number;
  exposure: number;
  netoptionvalue: number;
  spread: number;
  total: number;
}

export interface SpanResult {
  /** The newest leg on its own. */
  last: SpanMargin;
  /** The whole portfolio. */
  total: SpanMargin;
}

/* Wording taken from Zerodha's page. */

export const MESSAGES = {
  quantity: "Please enter a valid quantity",
  strike: "Please enter a valid strike price",
  duplicate: "You have already added this contract",
  symbol: "Please choose a symbol",
} as const;

export const PRODUCT_NAME: Record<Product, string> = { FUT: "Futures", OPT: "Options" };
export const OPTION_TYPE_NAME: Record<OptionType, string> = { CE: "Calls", PE: "Puts" };

export const FOOTNOTE =
  "*Buying options require full premium and not margins. Hence premium values to buy options don't show up in the above F&O margin calculator. Adding buying option positions might have margin benefits on futures and short option positions which will show up above.";

export const TIPS = {
  initialMargin:
    "Buying options require full premium and not margins. Hence premium values to buy options don't show up here.",
  spread: "Reduction in margin because of hedged positions",
  premium:
    "Premium that will get credited for short selling the option. The tool calculates the receivable based on previous day closing price of the option.",
  totalFormula: "Total margin = (SPAN + Exposure) - Spread Benefit",
  total:
    "This is the margin required for taking positions that can also be held overnight using NRML product type.",
} as const;

export const NSE_REPORTS_URL = "https://www.nseindia.com/all-reports-derivatives";

/* Numbers */

/**
 * Zerodha's numberFormat: round to whole rupees (Math.round) and group digits the Indian way
 * (12,34,567). Unlike the original, a negative number keeps its sign in front of the groups.
 */
export function numberFormat(value: number): string {
  if (!Number.isFinite(value)) return "N/A";
  const rounded = Math.round(value);
  const sign = rounded < 0 ? "-" : "";
  const digits = String(Math.abs(rounded));
  if (digits.length <= 3) return sign + digits;
  const lastThree = digits.slice(-3);
  const rest = digits.slice(0, -3).replace(/\B(?=(\d{2})+(?!\d))/g, ",");
  return `${sign}${rest},${lastThree}`;
}

/** A value in the combined margin box: "Rs. 1,23,456". */
export const rupees = (value: number) => `Rs. ${numberFormat(value)}`;

/* Quantity and strike */

/** Zerodha rounds the quantity up to a whole number of lots: Math.ceil(qty / lot) * lot. */
export function roundToLot(qty: number, lot: number): number {
  if (!Number.isFinite(lot) || lot <= 0) return qty;
  return Math.ceil(qty / lot) * lot;
}

/** The quantity field as a whole number of units, or null when it is not a usable number. */
export function parseQuantity(text: string): number | null {
  const trimmed = text.trim();
  if (trimmed === "") return null;
  const value = Number(trimmed);
  if (!Number.isFinite(value)) return null;
  const whole = Math.trunc(value);
  return whole === 0 ? null : whole;
}

/** The strike field as a price, or null when it is not a usable number. */
export function parseStrike(text: string): number | null {
  const trimmed = text.trim();
  if (trimmed === "") return null;
  const value = Number(trimmed);
  return Number.isFinite(value) && value > 0 ? value : null;
}

/** 26000, 1767.5: the strike as Zerodha shows it, without trailing zeros. */
export const formatStrike = (strike: number) => String(strike);

/* Duplicate check */

/**
 * Zerodha's duplicate key: exchange, product and contract, plus option type and strike for options.
 * Buy or sell is not part of it, so the same contract cannot be added twice in either direction.
 */
export function legKey(leg: Pick<SpanLeg, "exchange" | "product" | "scrip" | "optionType" | "strike">): string {
  const base = `${leg.exchange}|${leg.product}|${leg.scrip}`;
  return leg.product === "OPT" ? `${base}|${leg.optionType ?? ""}|${leg.strike ?? ""}` : base;
}

export function isDuplicate(leg: SpanLeg, legs: readonly SpanLeg[]): boolean {
  const key = legKey(leg);
  return legs.some((other) => legKey(other) === key);
}

/* Form validation, in the order margincalc.js applies it */

export interface EntryInput {
  product: Product;
  /** The chosen catalogue key, or an empty string. */
  scrip: string;
  optionType: OptionType;
  strike: string;
  qty: string;
  trade: Trade;
}

export type EntryField = "symbol" | "qty" | "strike";

export type EntryResult =
  | { ok: true; leg: SpanLeg; qty: number; trade: Trade }
  | {
      ok: false;
      /** The field to focus, or null when the problem is the whole entry (a duplicate). */
      field: EntryField | null;
      message: string;
      /** The quantity and side the form should show from now on, once the quantity was read. */
      qty?: number;
      trade?: Trade;
    };

/**
 * Checks one entry of the form like Zerodha's addSPAN: a valid quantity, a negative quantity turns
 * into a sell of the same size, the quantity rounds up to whole lots, options need a strike, and a
 * contract cannot be added twice.
 */
export function validateEntry(input: EntryInput, lot: number, existing: readonly SpanLeg[]): EntryResult {
  if (!input.scrip) return { ok: false, field: "symbol", message: MESSAGES.symbol };

  const parsed = parseQuantity(input.qty);
  if (parsed == null) return { ok: false, field: "qty", message: MESSAGES.quantity };

  let trade = input.trade;
  let qty = parsed;
  if (qty < 0) {
    qty = Math.abs(qty);
    trade = "sell";
  }
  qty = roundToLot(qty, lot);

  let strike: number | null = null;
  if (input.product === "OPT") {
    strike = parseStrike(input.strike);
    if (strike == null) return { ok: false, field: "strike", message: MESSAGES.strike, qty, trade };
  }

  const leg: SpanLeg = {
    exchange: "NFO",
    product: input.product,
    scrip: input.scrip,
    optionType: input.product === "OPT" ? input.optionType : null,
    strike,
    qty,
    trade,
  };

  if (isDuplicate(leg, existing)) return { ok: false, field: null, message: MESSAGES.duplicate, qty, trade };
  return { ok: true, leg, qty, trade };
}

/* Table cells */

/** "N/A" for futures, "26000 CE" for options. */
export function strikeLabel(leg: Pick<SpanLeg, "strike" | "optionType">): string {
  if (leg.strike == null) return "N/A";
  return `${formatStrike(leg.strike)} ${leg.optionType ?? ""}`.trim();
}

/** "65 B" or "65 S". */
export const qtyLabel = (leg: Pick<SpanLeg, "qty" | "trade">) => `${leg.qty} ${leg.trade[0].toUpperCase()}`;

/** The expiry part of a catalogue label: "29-DEC-2026" from "NIFTY 29-DEC-2026". */
export function expiryLabel(symbol: Pick<SpanSymbol, "label" | "underlying">): string {
  const prefix = `${symbol.underlying} `;
  return symbol.label.startsWith(prefix) ? symbol.label.slice(prefix.length) : symbol.label;
}

/* Combined margin requirements */

export interface Tally {
  span: number;
  exposure: number;
  /** Shown only when above zero. */
  spread: number | null;
  /** Premium receivable (netoptionvalue), shown only when above zero. */
  premium: number | null;
  total: number;
  /** Sum of the row totals minus the combined total, shown only when above zero. */
  benefit: number | null;
  /** Sum of the row totals, the table's footer. */
  rowsTotal: number;
}

/** The figures of Zerodha's tally box and table footer (populateSPAN). */
export function tally(rowTotals: readonly number[], combined: SpanMargin | null): Tally {
  const rowsTotal = rowTotals.reduce((sum, value) => sum + value, 0);
  if (combined == null) {
    return { span: 0, exposure: 0, spread: null, premium: null, total: 0, benefit: null, rowsTotal };
  }
  const benefit = rowsTotal - combined.total;
  return {
    span: combined.span,
    exposure: combined.exposure,
    spread: combined.spread > 0 ? combined.spread : null,
    premium: combined.netoptionvalue > 0 ? combined.netoptionvalue : null,
    total: combined.total,
    // Compared in paise so floating point noise in equal sums never shows as a benefit.
    benefit: Math.round(benefit * 100) > 0 ? benefit : null,
    rowsTotal,
  };
}

/* Search */

/** Futures need a futures contract; weekly expiries only have options. */
export function symbolsFor(symbols: readonly SpanSymbol[], product: Product): SpanSymbol[] {
  return product === "FUT" ? symbols.filter((symbol) => symbol.hasFutures) : [...symbols];
}

/**
 * The contract to choose when the chosen one is not in the list any more (a product switch, or a new
 * file after its expiry): the nearest contract of the same underlying, else the first of the list.
 * `underlying` is the one chosen before, remembered by the caller, since the new list cannot say.
 */
export function fallbackSymbol(available: readonly SpanSymbol[], underlying: string | null): SpanSymbol | undefined {
  const same = underlying == null ? undefined : available.find((symbol) => symbol.underlying === underlying);
  return same ?? available[0];
}

/**
 * Symbols matching every word of the query in the label or key, the underlying named by the first
 * word first (NIFTY before BANKNIFTY), then the catalogue order (underlying, then expiry).
 */
export function searchSymbols(symbols: readonly SpanSymbol[], query: string): SpanSymbol[] {
  const words = query.trim().toUpperCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return [...symbols];
  const first = words[0];
  const ranked: { symbol: SpanSymbol; rank: number; index: number }[] = [];
  symbols.forEach((symbol, index) => {
    const haystack = `${symbol.label} ${symbol.key}`.toUpperCase();
    if (!words.every((word) => haystack.includes(word))) return;
    const underlying = symbol.underlying.toUpperCase();
    const rank = underlying === first ? 0 : underlying.startsWith(first) ? 1 : 2;
    ranked.push({ symbol, rank, index });
  });
  ranked.sort((a, b) => a.rank - b.rank || a.index - b.index);
  return ranked.map((entry) => entry.symbol);
}

/** Strikes offered for the text typed so far: those starting with it, then those containing it. */
export function strikeSuggestions(strikes: readonly number[], text: string): number[] {
  const typed = text.trim();
  if (typed === "") return [...strikes];
  const starts: number[] = [];
  const contains: number[] = [];
  for (const strike of strikes) {
    const shown = formatStrike(strike);
    if (shown.startsWith(typed)) starts.push(strike);
    else if (shown.includes(typed)) contains.push(strike);
  }
  return [...starts, ...contains];
}

/* Files */

/** The last part of a Windows or Unix path. */
export function fileNameOf(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

/** Only a .zip or .spn file can be a SPAN file. */
export function isSpanPath(path: string): boolean {
  return /\.(zip|spn)$/i.test(fileNameOf(path).trim());
}

export const SOURCE_LABEL: Record<SourceKind, string> = {
  nse: "NSE",
  cache: "Cached NSE copy",
  bundled: "Bundled copy",
  default: "Default rates",
  bhavcopy: "Bhavcopy",
  span: "SPAN file",
};

/** Reference data that did not come from NSE for this file deserves a second look. */
export const isFallbackSource = (source: Source) => source.kind === "bundled" || source.kind === "default";
