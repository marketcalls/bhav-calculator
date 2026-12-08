import { describe, expect, it } from "vitest";

import {
  expiryLabel,
  fallbackSymbol,
  fileNameOf,
  isDuplicate,
  isSpanPath,
  legKey,
  MESSAGES,
  numberFormat,
  parseQuantity,
  parseStrike,
  qtyLabel,
  roundToLot,
  rupees,
  searchSymbols,
  strikeLabel,
  strikeSuggestions,
  symbolsFor,
  tally,
  validateEntry,
  type EntryInput,
  type SpanLeg,
  type SpanMargin,
  type SpanSymbol,
} from "./span";

const future = (scrip: string, qty = 65, trade: SpanLeg["trade"] = "buy"): SpanLeg => ({
  exchange: "NFO",
  product: "FUT",
  scrip,
  optionType: null,
  strike: null,
  qty,
  trade,
});

const option = (
  scrip: string,
  optionType: "CE" | "PE",
  strike: number,
  qty = 65,
  trade: SpanLeg["trade"] = "sell",
): SpanLeg => ({ exchange: "NFO", product: "OPT", scrip, optionType, strike, qty, trade });

const entry = (patch: Partial<EntryInput>): EntryInput => ({
  product: "FUT",
  scrip: "NIFTY26DEC",
  optionType: "CE",
  strike: "",
  qty: "65",
  trade: "buy",
  ...patch,
});

const margin = (patch: Partial<SpanMargin>): SpanMargin => ({
  span: 0,
  exposure: 0,
  netoptionvalue: 0,
  spread: 0,
  total: 0,
  ...patch,
});

describe("numberFormat", () => {
  it("rounds to whole rupees like Math.round", () => {
    expect(numberFormat(0)).toBe("0");
    expect(numberFormat(0.4)).toBe("0");
    expect(numberFormat(0.5)).toBe("1");
    expect(numberFormat(1234.5)).toBe("1,235");
    expect(numberFormat(191820.39)).toBe("1,91,820");
    expect(numberFormat(33787.5)).toBe("33,788");
  });

  it("keeps up to three digits ungrouped", () => {
    expect(numberFormat(7)).toBe("7");
    expect(numberFormat(65)).toBe("65");
    expect(numberFormat(999)).toBe("999");
  });

  it("groups thousands, lakhs and crores the Indian way", () => {
    expect(numberFormat(1000)).toBe("1,000");
    expect(numberFormat(99999)).toBe("99,999");
    expect(numberFormat(100000)).toBe("1,00,000");
    expect(numberFormat(158033)).toBe("1,58,033");
    expect(numberFormat(1234567)).toBe("12,34,567");
    expect(numberFormat(10000000)).toBe("1,00,00,000");
    expect(numberFormat(123456789)).toBe("12,34,56,789");
    expect(numberFormat(1000000000)).toBe("1,00,00,00,000");
  });

  it("puts the sign of a negative number in front of the groups", () => {
    expect(numberFormat(-5)).toBe("-5");
    expect(numberFormat(-123)).toBe("-123");
    expect(numberFormat(-1234)).toBe("-1,234");
    expect(numberFormat(-12345)).toBe("-12,345");
    expect(numberFormat(-1234567)).toBe("-12,34,567");
    expect(numberFormat(-10000000)).toBe("-1,00,00,000");
  });

  it("rounds negatives the way Math.round does and never shows minus zero", () => {
    expect(numberFormat(-0)).toBe("0");
    expect(numberFormat(-0.4)).toBe("0");
    expect(numberFormat(-0.5)).toBe("0");
    expect(numberFormat(-2.5)).toBe("-2");
    expect(numberFormat(-1234.6)).toBe("-1,235");
  });

  it("shows N/A for a value that is not a number", () => {
    expect(numberFormat(Number.NaN)).toBe("N/A");
    expect(numberFormat(Number.POSITIVE_INFINITY)).toBe("N/A");
  });

  it("prefixes rupee amounts with Rs.", () => {
    expect(rupees(0)).toBe("Rs. 0");
    expect(rupees(191820.39)).toBe("Rs. 1,91,820");
    expect(rupees(-1500)).toBe("Rs. -1,500");
  });
});

describe("lot rounding", () => {
  it("rounds up to a whole number of lots", () => {
    expect(roundToLot(65, 65)).toBe(65);
    expect(roundToLot(1, 65)).toBe(65);
    expect(roundToLot(66, 65)).toBe(130);
    expect(roundToLot(130, 65)).toBe(130);
    expect(roundToLot(131, 65)).toBe(195);
    expect(roundToLot(250, 500)).toBe(500);
  });

  it("leaves the quantity alone without a lot size", () => {
    expect(roundToLot(37, 0)).toBe(37);
    expect(roundToLot(37, Number.NaN)).toBe(37);
  });
});

describe("parseQuantity and parseStrike", () => {
  it("reads whole units and rejects what is not a quantity", () => {
    expect(parseQuantity("65")).toBe(65);
    expect(parseQuantity(" 130 ")).toBe(130);
    expect(parseQuantity("-65")).toBe(-65);
    expect(parseQuantity("1.9")).toBe(1);
    expect(parseQuantity("")).toBeNull();
    expect(parseQuantity("   ")).toBeNull();
    expect(parseQuantity("abc")).toBeNull();
    expect(parseQuantity("12a")).toBeNull();
    expect(parseQuantity("0")).toBeNull();
    expect(parseQuantity("0.5")).toBeNull();
  });

  it("reads a positive strike price", () => {
    expect(parseStrike("26000")).toBe(26000);
    expect(parseStrike("1767.5")).toBe(1767.5);
    expect(parseStrike(" 26000.0 ")).toBe(26000);
    expect(parseStrike("")).toBeNull();
    expect(parseStrike("abc")).toBeNull();
    expect(parseStrike("0")).toBeNull();
    expect(parseStrike("-100")).toBeNull();
  });
});

describe("validateEntry", () => {
  it("accepts a futures entry and leaves out option fields", () => {
    const result = validateEntry(entry({ strike: "26000", optionType: "PE" }), 65, []);
    expect(result).toEqual({ ok: true, leg: future("NIFTY26DEC"), qty: 65, trade: "buy" });
  });

  it("asks for a valid quantity", () => {
    for (const qty of ["", "  ", "abc", "0"]) {
      const result = validateEntry(entry({ qty }), 65, []);
      expect(result).toEqual({ ok: false, field: "qty", message: MESSAGES.quantity });
    }
    expect(MESSAGES.quantity).toBe("Please enter a valid quantity");
  });

  it("turns a negative quantity into a sell of its absolute value", () => {
    const result = validateEntry(entry({ qty: "-65" }), 65, []);
    expect(result).toEqual({ ok: true, leg: future("NIFTY26DEC", 65, "sell"), qty: 65, trade: "sell" });
  });

  it("rounds a negative quantity up to whole lots after taking its absolute value", () => {
    const result = validateEntry(entry({ qty: "-70", trade: "buy" }), 65, []);
    expect(result.ok && result.leg).toEqual(future("NIFTY26DEC", 130, "sell"));
  });

  it("rounds the quantity up to whole lots", () => {
    const result = validateEntry(entry({ qty: "100" }), 65, []);
    expect(result.ok && result.leg.qty).toBe(130);
    expect(result.qty).toBe(130);
  });

  it("asks for a valid strike price for options, after reading the quantity", () => {
    for (const strike of ["", "abc", "0"]) {
      const result = validateEntry(entry({ product: "OPT", strike, qty: "-10" }), 65, []);
      expect(result).toEqual({ ok: false, field: "strike", message: MESSAGES.strike, qty: 65, trade: "sell" });
    }
    expect(MESSAGES.strike).toBe("Please enter a valid strike price");
  });

  it("builds an option leg", () => {
    const result = validateEntry(entry({ product: "OPT", optionType: "PE", strike: "25500", trade: "sell" }), 65, []);
    expect(result.ok && result.leg).toEqual(option("NIFTY26DEC", "PE", 25500, 65, "sell"));
  });

  it("asks for a symbol first", () => {
    expect(validateEntry(entry({ scrip: "", qty: "abc" }), 65, [])).toEqual({
      ok: false,
      field: "symbol",
      message: MESSAGES.symbol,
    });
  });

  it("refuses the same contract twice, whatever the side", () => {
    const existing = [future("NIFTY26DEC", 65, "buy")];
    const result = validateEntry(entry({ trade: "sell", qty: "130" }), 65, existing);
    expect(result).toEqual({ ok: false, field: null, message: MESSAGES.duplicate, qty: 130, trade: "sell" });
    expect(MESSAGES.duplicate).toBe("You have already added this contract");
  });

  it("allows another strike, option type or expiry of the same underlying", () => {
    const existing = [option("NIFTY26DEC", "CE", 26000), future("NIFTY26DEC")];
    expect(validateEntry(entry({ product: "OPT", strike: "26100" }), 65, existing).ok).toBe(true);
    expect(validateEntry(entry({ product: "OPT", optionType: "PE", strike: "26000" }), 65, existing).ok).toBe(true);
    expect(validateEntry(entry({ scrip: "NIFTY27JAN" }), 65, existing).ok).toBe(true);
    expect(validateEntry(entry({ product: "OPT", strike: "26000.0" }), 65, existing).ok).toBe(false);
  });
});

describe("duplicate keys", () => {
  it("uses exchange, product and contract for futures", () => {
    expect(legKey(future("NIFTY26DEC"))).toBe("NFO|FUT|NIFTY26DEC");
    expect(legKey(future("NIFTY26DEC", 130, "sell"))).toBe(legKey(future("NIFTY26DEC")));
  });

  it("adds option type and strike for options", () => {
    expect(legKey(option("NIFTY26DEC", "CE", 26000))).toBe("NFO|OPT|NIFTY26DEC|CE|26000");
    expect(legKey(option("NIFTY26DEC", "CE", 26000))).not.toBe(legKey(option("NIFTY26DEC", "PE", 26000)));
    expect(legKey(option("NIFTY26DEC", "CE", 26000))).not.toBe(legKey(future("NIFTY26DEC")));
  });

  it("finds a duplicate in a list", () => {
    const legs = [future("NIFTY26DEC"), option("BANKNIFTY26DEC", "PE", 55000)];
    expect(isDuplicate(option("BANKNIFTY26DEC", "PE", 55000, 30, "buy"), legs)).toBe(true);
    expect(isDuplicate(option("BANKNIFTY26DEC", "PE", 55100), legs)).toBe(false);
    expect(isDuplicate(future("NIFTY27JAN"), legs)).toBe(false);
  });
});

describe("table cells", () => {
  it("shows the strike as N/A or strike and type", () => {
    expect(strikeLabel(future("NIFTY26DEC"))).toBe("N/A");
    expect(strikeLabel(option("NIFTY26DEC", "CE", 26000))).toBe("26000 CE");
    expect(strikeLabel(option("RELIANCE26DEC", "PE", 1267.5))).toBe("1267.5 PE");
  });

  it("shows the quantity with B or S", () => {
    expect(qtyLabel(future("NIFTY26DEC", 65, "buy"))).toBe("65 B");
    expect(qtyLabel(future("NIFTY26DEC", 130, "sell"))).toBe("130 S");
  });

  it("takes the expiry out of a catalogue label", () => {
    expect(expiryLabel({ label: "NIFTY 29-DEC-2026", underlying: "NIFTY" })).toBe("29-DEC-2026");
    expect(expiryLabel({ label: "M&M 29-DEC-2026", underlying: "M&M" })).toBe("29-DEC-2026");
    expect(expiryLabel({ label: "ODD", underlying: "NIFTY" })).toBe("ODD");
  });
});

describe("tally", () => {
  it("is all zero without a calculation", () => {
    expect(tally([], null)).toEqual({
      span: 0,
      exposure: 0,
      spread: null,
      premium: null,
      total: 0,
      benefit: null,
      rowsTotal: 0,
    });
  });

  it("shows spread benefit and premium receivable only above zero", () => {
    const shown = tally([100], margin({ span: 80, exposure: 20, total: 100, spread: 5, netoptionvalue: 12 }));
    expect(shown.spread).toBe(5);
    expect(shown.premium).toBe(12);
    const hidden = tally([100], margin({ span: 80, exposure: 20, total: 100, spread: 0, netoptionvalue: -3 }));
    expect(hidden.spread).toBeNull();
    expect(hidden.premium).toBeNull();
  });

  it("shows the margin benefit as the row totals minus the combined total, only when positive", () => {
    const hedged = tally([191820.39, 150000], margin({ total: 60000 }));
    expect(hedged.rowsTotal).toBeCloseTo(341820.39, 6);
    expect(hedged.benefit).toBeCloseTo(281820.39, 6);
    expect(tally([100, 50], margin({ total: 150 })).benefit).toBeNull();
    expect(tally([100], margin({ total: 120 })).benefit).toBeNull();
    // Equal sums with floating point noise are not a benefit.
    expect(tally([0.1, 0.2], margin({ total: 0.3 })).benefit).toBeNull();
  });
});

const symbol = (key: string, label: string, underlying: string, patch: Partial<SpanSymbol> = {}): SpanSymbol => ({
  key,
  label,
  underlying,
  expiry: "",
  lot: 65,
  weekly: false,
  hasFutures: true,
  ...patch,
});

const CATALOGUE: SpanSymbol[] = [
  symbol("BANKNIFTY26DEC", "BANKNIFTY 29-DEC-2026", "BANKNIFTY", { lot: 30 }),
  symbol("FINNIFTY26DEC", "FINNIFTY 29-DEC-2026", "FINNIFTY"),
  symbol("NIFTY26D08", "NIFTY 08-DEC-2026", "NIFTY", { weekly: true, hasFutures: false }),
  symbol("NIFTY26DEC", "NIFTY 29-DEC-2026", "NIFTY"),
  symbol("NIFTY27JAN", "NIFTY 25-JAN-2027", "NIFTY"),
  symbol("NIFTYNXT5026DEC", "NIFTYNXT50 29-DEC-2026", "NIFTYNXT50"),
  symbol("RELIANCE26DEC", "RELIANCE 29-DEC-2026", "RELIANCE", { lot: 500 }),
];

describe("symbol search", () => {
  it("lists everything for an empty query", () => {
    expect(searchSymbols(CATALOGUE, "  ")).toEqual(CATALOGUE);
  });

  it("puts the underlying named first ahead of others containing it", () => {
    const keys = searchSymbols(CATALOGUE, "nifty").map((s) => s.key);
    expect(keys).toEqual([
      "NIFTY26D08",
      "NIFTY26DEC",
      "NIFTY27JAN",
      "NIFTYNXT5026DEC",
      "BANKNIFTY26DEC",
      "FINNIFTY26DEC",
    ]);
  });

  it("needs every word, in the label or the key", () => {
    expect(searchSymbols(CATALOGUE, "nifty jan").map((s) => s.key)).toEqual(["NIFTY27JAN"]);
    expect(searchSymbols(CATALOGUE, "26D08").map((s) => s.key)).toEqual(["NIFTY26D08"]);
    expect(searchSymbols(CATALOGUE, "29-DEC rel").map((s) => s.key)).toEqual(["RELIANCE26DEC"]);
    expect(searchSymbols(CATALOGUE, "TCS")).toEqual([]);
  });

  it("offers only contracts with futures for the futures product", () => {
    expect(symbolsFor(CATALOGUE, "FUT").map((s) => s.key)).not.toContain("NIFTY26D08");
    expect(symbolsFor(CATALOGUE, "OPT")).toHaveLength(CATALOGUE.length);
  });

  it("falls back to the same underlying when the chosen contract is gone", () => {
    // The next day's file no longer has the NIFTY weekly of 08-DEC: stay on NIFTY.
    const nextDay = CATALOGUE.filter((s) => s.key !== "NIFTY26D08");
    expect(fallbackSymbol(nextDay, "NIFTY")?.key).toBe("NIFTY26DEC");
    // From a weekly option to futures: the first NIFTY future.
    expect(fallbackSymbol(symbolsFor(CATALOGUE, "FUT"), "NIFTY")?.key).toBe("NIFTY26DEC");
    // Nothing chosen yet, or an underlying the file does not have: the first contract.
    expect(fallbackSymbol(nextDay, null)?.key).toBe("BANKNIFTY26DEC");
    expect(fallbackSymbol(nextDay, "TCS")?.key).toBe("BANKNIFTY26DEC");
    expect(fallbackSymbol([], "NIFTY")).toBeUndefined();
  });
});

describe("strike suggestions", () => {
  const strikes = [2500, 25000, 25050, 26000, 26050, 126000];

  it("offers every strike before anything is typed", () => {
    expect(strikeSuggestions(strikes, "")).toEqual(strikes);
  });

  it("puts strikes starting with the text first, then those containing it", () => {
    expect(strikeSuggestions(strikes, "26")).toEqual([26000, 26050, 126000]);
    expect(strikeSuggestions(strikes, "250")).toEqual([2500, 25000, 25050]);
    expect(strikeSuggestions(strikes, "050")).toEqual([25050, 26050]);
    expect(strikeSuggestions(strikes, "9")).toEqual([]);
  });
});

describe("files", () => {
  it("takes the file name from Windows and Unix paths", () => {
    expect(fileNameOf("C:\\Users\\me\\Downloads\\nsccl.20261207.s.zip")).toBe("nsccl.20261207.s.zip");
    expect(fileNameOf("/home/me/nsccl.20261207.s.spn")).toBe("nsccl.20261207.s.spn");
    expect(fileNameOf("plain.zip")).toBe("plain.zip");
  });

  it("accepts only .zip and .spn files", () => {
    expect(isSpanPath("D:\\span files\\nsccl.20261207.s.zip")).toBe(true);
    expect(isSpanPath("D:\\span files\\NSCCL.20261207.S.SPN")).toBe(true);
    expect(isSpanPath("D:\\span files\\fo_mktlots.csv")).toBe(false);
    expect(isSpanPath("D:\\span files\\archive.zip.txt")).toBe(false);
    expect(isSpanPath("D:\\folder.zip\\notes")).toBe(false);
  });
});
