import { describe, expect, it } from "vitest";

import { futuresCommodities, optionCommodities } from "./commodities";
import {
  commodityFutures,
  commodityOptions,
  currencyFutures,
  currencyOptions,
  delivery,
  display,
  futures,
  intraday,
  keepTurnover,
  options,
  type ChargeSheet,
} from "./engine";
import { commodityNoteEntry, equityNoteEntry, summarizeCommodityNote, summarizeEquityNote } from "./contract-note";

/** The sheet as the page shows it: every value as text. */
function shown(sheet: ChargeSheet) {
  return {
    turnover: display(sheet.turnover),
    brokerage: display(sheet.brokerage),
    stt: display(sheet.stt),
    exchange: display(sheet.exchange),
    gst: display(sheet.gst),
    sebi: display(sheet.sebi),
    stamp: display(sheet.stamp),
    total: display(sheet.total),
    breakeven: display(sheet.breakeven),
    pips: display(sheet.pips),
    pnl: display(sheet.pnl),
  };
}

describe("equities and F&O, values from the published calculator", () => {
  it("intraday equity 1000 / 1100 x 400 on NSE", () => {
    expect(shown(intraday({ buy: "1000", sell: "1100", qty: "400", exchange: "NSE" }))).toMatchObject({
      turnover: "840000",
      brokerage: "40",
      stt: "110",
      exchange: "25.79",
      gst: "11.99",
      sebi: "0.84",
      stamp: "12",
      total: "200.62",
      breakeven: "0.5",
      pnl: "39799.38",
    });
  });

  it("delivery equity 1000 / 1100 x 400 on NSE", () => {
    expect(shown(delivery({ buy: "1000", sell: "1100", qty: "400", exchange: "NSE" }))).toMatchObject({
      turnover: "840000",
      brokerage: "0",
      stt: "840",
      exchange: "25.79",
      gst: "4.79",
      sebi: "0.84",
      stamp: "60",
      total: "931.42",
      breakeven: "2.33",
      pnl: "39068.58",
    });
  });

  it("F&O futures 1000 / 1100 x 400 on NSE", () => {
    expect(shown(futures({ buy: "1000", sell: "1100", qty: "400", exchange: "NSE" }))).toMatchObject({
      turnover: "840000",
      brokerage: "40",
      stt: "220",
      exchange: "15.37",
      gst: "10.12",
      sebi: "0.84",
      stamp: "8",
      total: "294.33",
      breakeven: "0.74",
      pnl: "39705.67",
    });
  });

  it("F&O options 100 / 110 x 400 on NSE", () => {
    expect(shown(options({ buy: "100", sell: "110", qty: "400", exchange: "NSE" }))).toMatchObject({
      turnover: "84000",
      brokerage: "40",
      stt: "66",
      exchange: "29.85",
      gst: "12.59",
      sebi: "0.08",
      stamp: "1",
      total: "149.52",
      breakeven: "0.37",
      pnl: "3850.48",
    });
  });
});

describe("currency, values from the published calculator", () => {
  it("futures 88.3300 / 88.3525 x 1 on NSE (IPFT shown but not in GST or total)", () => {
    expect(shown(currencyFutures({ buy: "88.3300", sell: "88.3525", qty: "1", exchange: "NSE" }))).toMatchObject({
      turnover: "176682.5",
      brokerage: "40",
      exchange: "0.71",
      gst: "7.34",
      sebi: "0.18",
      stamp: "0",
      total: "48.14",
      breakeven: "0.05",
      pips: "20",
      pnl: "-25.64",
    });
  });

  it("options strike 88.50, 88.3300 / 88.3525 x 1 on NSE", () => {
    const sheet = currencyOptions({ strike: "88.50", buy: "88.3300", sell: "88.3525", qty: "1", exchange: "NSE" });
    expect(shown(sheet)).toMatchObject({
      turnover: "176682.5",
      brokerage: "40",
      exchange: "58.48",
      gst: "17.76",
      sebi: "0.18",
      stamp: "0",
      total: "116.42",
      breakeven: "0.1164",
      pips: "47",
      pnl: "-93.92",
    });
    expect(sheet.notional).toBe("353682.50");
  });
});

describe("commodities, values from the published calculator", () => {
  it("lists commodities in the published order", () => {
    const fut = futuresCommodities("mcx");
    expect(fut).toHaveLength(37);
    expect(fut[0]).toMatchObject({ name: "ALUMINI", value: "1000", cat: "a", grp: "n", bp: "250", sp: "252" });
    expect(fut.find((c) => c.name === "KAPAS")).toMatchObject({ value: "200", cat: "b", grp: "a" });
    expect(optionCommodities("mcx")[0]).toMatchObject({ name: "COPPER", value: "2500", srp: "900", step: "5" });
    expect(futuresCommodities("nco").map((c) => c.name)).toEqual(["CRUDEOIL", "ELECMBL"]);
  });

  it("futures ALUMINI 250 / 252 x 1 on MCX", () => {
    const commodity = futuresCommodities("mcx")[0];
    expect(shown(commodityFutures({ commodity, buy: "250", sell: "252", qty: "1", exchange: "mcx" }))).toMatchObject({
      turnover: "502000",
      brokerage: "40.00",
      exchange: "10.54",
      gst: "9.19",
      stt: "25.2",
      sebi: "0.5",
      stamp: "5",
      total: "90.43",
      breakeven: "0.09",
      pnl: "1909.57",
    });
  });

  it("options COPPER strike 900, 100 / 110 x 1 on MCX", () => {
    const commodity = optionCommodities("mcx")[0];
    const sheet = commodityOptions({ commodity, strike: "900", buy: "100", sell: "110", qty: "1", exchange: "mcx" });
    expect(shown(sheet)).toMatchObject({
      turnover: "525000",
      brokerage: "40.00",
      exchange: "219.45",
      gst: "46.8",
      stt: "137.5",
      sebi: "0.53",
      stamp: "8",
      total: "452.28",
      breakeven: "0.18",
      pnl: "24547.72",
    });
  });
});

describe("incomplete input", () => {
  it("shows zeros like the published calculator", () => {
    const sheet = intraday({ buy: "", sell: "", qty: "400", exchange: "NSE" });
    expect(sheet.empty).toBe(true);
    expect(shown(sheet).total).toBe("0");
  });

  it("options with one leg charge one order", () => {
    expect(options({ buy: "100", sell: "", qty: "400", exchange: "NSE" }).brokerage).toBe(20);
  });
});

describe("incomplete options cards", () => {
  it("keep the last turnover and notional while every other figure shows 0", () => {
    const trade = { strike: "88.50", buy: "88.3300", sell: "88.3525", qty: "1", exchange: "NSE" as const };
    const last = currencyOptions(trade);
    const cleared = currencyOptions({ ...trade, strike: "" });
    expect(cleared.empty).toBe(true);

    const shown = keepTurnover(cleared, last);
    expect(shown.turnover).toBe(last.turnover);
    expect(shown.notional).toBe(last.notional);
    expect(shown.notional).not.toBe("0");
    expect(display(shown.total)).toBe("0");
    expect(display(shown.pnl)).toBe("0");
  });

  it("show 0 when nothing complete came before, and pass complete sheets through", () => {
    const trade = { strike: "88.50", buy: "88.3300", sell: "88.3525", qty: "", exchange: "NSE" as const };
    expect(display(keepTurnover(currencyOptions(trade), null).turnover)).toBe("0");
    const complete = currencyOptions({ ...trade, qty: "1" });
    expect(keepTurnover(complete, null)).toBe(complete);
  });
});

describe("contract note", () => {
  it("adds up an intraday and a futures trade", () => {
    const intraInput = { buy: "1000", sell: "1100", qty: "400", exchange: "NSE" as const };
    const futInput = { buy: "1000", sell: "1100", qty: "400", exchange: "NSE" as const };
    const entries = [
      equityNoteEntry(1, "intraday", intraInput, intraday(intraInput)),
      equityNoteEntry(2, "futures", futInput, futures(futInput)),
    ];
    const note = summarizeEquityNote(entries);
    expect(note).toMatchObject({
      gross: 80000,
      brokerage: "80.00",
      stt: "330.00",
      etc: "41.16",
      stax: "22.11",
      sebi: "1.68",
      stamp: "20.00",
    });
    // 80 + 330 + 41.16 + 22.11 + 1.68 + 20
    expect(note.charges).toBe("494.95");
    expect(note.net).toBe("79505.05");
  });

  it("adds up a commodity trade", () => {
    const commodity = futuresCommodities("mcx")[0];
    const input = { buy: "250", sell: "252", qty: "1" };
    const sheet = commodityFutures({ commodity, ...input, exchange: "mcx" });
    const note = summarizeCommodityNote([commodityNoteEntry(1, "futures", commodity, input, sheet)]);
    expect(note).toMatchObject({ gross: 2000, brokerage: "40.00", stt: "25.20", stamp: "5.00", charges: "90.43" });
    expect(note.net).toBe("1909.57");
  });
});
