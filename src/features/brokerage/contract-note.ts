/**
 * The sample contract note, ported from the published calculator. Each
 * "+ Contract note" click records the trade and the charges shown at that
 * moment; opening the note adds them up and recomputes stamp duty on the
 * combined buy value of each segment (rounded to paise, not to rupees).
 */

import { display, type ChargeSheet, type Commodity, type Value } from "./engine";

const pf = (value: unknown): number => parseFloat(value as string);

/** What the original reads back from a displayed value: parseFloat(parseFloat(text).toFixed(2)). */
const shown = (value: Value): number => pf(pf(display(value)).toFixed(2));

export type EquitySegment = "intraday" | "delivery" | "futures" | "options" | "currencyFutures" | "currencyOptions";

export const SEGMENT_LABEL: Record<EquitySegment, string> = {
  intraday: "Intraday equity",
  delivery: "Delivery equity",
  futures: "F&O - Futures",
  options: "F&O - Options",
  currencyFutures: "Currency - Futures",
  currencyOptions: "Currency - Options",
};

/** Stamp duty rate on the buy value, per segment. */
const STAMP_RATE: Record<EquitySegment, number> = {
  intraday: 0.00003,
  delivery: 0.00015,
  futures: 0.00002,
  options: 0.00003,
  currencyFutures: 0.000001,
  currencyOptions: 0.000001,
};

export interface EquityNoteEntry {
  id: number;
  segment: EquitySegment;
  exchange: "NSE" | "BSE";
  bp: number;
  sp: number;
  qty: number;
  gross: string;
  buyTurnover: string;
  brokerage: number;
  etc: number;
  stt: number;
  stax: number;
  sebi: number;
}

export interface CommodityNoteEntry {
  id: number;
  label: string;
  kind: "futures" | "options";
  bp: number;
  sp: number;
  qty: number;
  gross: string;
  buyTurnover: string;
  brokerage: number;
  etc: number;
  ctt: number;
  stax: number;
  sebi: number;
}

function readInput(text: string, digits: number): number {
  const value = pf(pf(text).toFixed(digits));
  return isNaN(value) ? 0 : value;
}

export interface NoteTradeInput {
  buy: string;
  sell: string;
  qty: string;
  exchange: "NSE" | "BSE";
}

export function equityNoteEntry(
  id: number,
  segment: EquitySegment,
  input: NoteTradeInput,
  sheet: ChargeSheet,
): EquityNoteEntry {
  const currency = segment === "currencyFutures" || segment === "currencyOptions";
  const bp = readInput(input.buy, currency ? 4 : 2);
  const sp = readInput(input.sell, currency ? 4 : 2);
  const qty = readInput(input.qty, 2);

  let gross: string;
  let buyTurnover: string;
  if (segment === "currencyFutures") {
    gross = pf((sp - bp) * qty * 1000).toFixed(2);
    buyTurnover = pf(bp * qty * 1000).toFixed(2);
  } else if (segment === "currencyOptions") {
    gross = pf((sp - bp) * 1000 * qty).toFixed(2);
    buyTurnover = pf(bp * qty * 1000).toFixed(2);
  } else {
    gross = pf((sp - bp) * qty).toFixed(2);
    buyTurnover = pf(bp * qty).toFixed(2);
  }

  return {
    id,
    segment,
    exchange: input.exchange,
    bp,
    sp,
    qty,
    gross,
    buyTurnover,
    brokerage: shown(sheet.brokerage),
    etc: shown(sheet.exchange),
    stt: currency ? 0 : shown(sheet.stt),
    stax: shown(sheet.gst),
    sebi: shown(sheet.sebi),
  };
}

export function commodityNoteEntry(
  id: number,
  kind: "futures" | "options",
  commodity: Commodity,
  input: { buy: string; sell: string; qty: string },
  sheet: ChargeSheet,
): CommodityNoteEntry {
  const commVal = pf(commodity.value);
  const bp = readInput(input.buy, 2);
  const sp = readInput(input.sell, 2);
  const qty = readInput(input.qty, 2);
  return {
    id,
    label: `${commodity.name.toUpperCase()} - ${kind === "futures" ? "Futures" : "Option"}`,
    kind,
    bp,
    sp,
    qty,
    gross: pf((sp - bp) * commVal * qty).toFixed(2),
    buyTurnover: pf(bp * qty * commVal).toFixed(2),
    brokerage: shown(sheet.brokerage),
    etc: shown(sheet.exchange),
    ctt: shown(sheet.stt),
    stax: shown(sheet.gst),
    sebi: shown(sheet.sebi),
  };
}

export interface NoteSummary {
  gross: Value;
  brokerage: string;
  stt: string;
  etc: string;
  stax: string;
  sebi: string;
  stamp: string;
  charges: string;
  net: string;
}

export function summarizeEquityNote(entries: EquityNoteEntry[]): NoteSummary {
  let brokerage = 0;
  let etc = 0;
  let stt = 0;
  let stax = 0;
  let sebi = 0;
  for (const e of entries) brokerage += pf(display(e.brokerage));
  for (const e of entries) etc += pf(display(e.etc));
  for (const e of entries) stt += pf(display(e.stt));
  for (const e of entries) stax += pf(display(e.stax));
  for (const e of entries) sebi += pf(display(e.sebi));

  const brokerageText = pf(brokerage).toFixed(2);
  const etcText = pf(etc).toFixed(2);
  const sttText = pf(stt).toFixed(2);
  const staxText = pf(stax).toFixed(2);
  const sebiText = pf(sebi).toFixed(2);

  let profit = 0;
  for (const e of entries) profit += pf(pf(e.gross).toFixed(2));

  const buyValue: Record<EquitySegment, number> = {
    intraday: 0,
    delivery: 0,
    futures: 0,
    options: 0,
    currencyFutures: 0,
    currencyOptions: 0,
  };
  for (const e of entries) buyValue[e.segment] += pf(pf(e.buyTurnover).toFixed(2));

  const stampOf = (segment: EquitySegment) => pf(pf(buyValue[segment] * STAMP_RATE[segment]).toFixed(2));
  const totalStamp =
    stampOf("intraday") +
    stampOf("delivery") +
    stampOf("futures") +
    stampOf("options") +
    stampOf("currencyFutures") +
    stampOf("currencyOptions");

  let charges: number | string =
    pf(brokerageText) + pf(sttText) + pf(etcText) + pf(staxText) + pf(sebiText) + pf(totalStamp);
  charges = pf(charges).toFixed(2);
  const net = pf(profit - pf(charges)).toFixed(2);

  return {
    gross: profit,
    brokerage: brokerageText,
    stt: sttText,
    etc: etcText,
    stax: staxText,
    sebi: sebiText,
    stamp: pf(totalStamp).toFixed(2),
    charges,
    net,
  };
}

export function summarizeCommodityNote(entries: CommodityNoteEntry[]): NoteSummary {
  let profit = 0;
  for (const e of entries) profit += pf(pf(e.gross).toFixed(2));

  let brokerage = 0;
  let etc = 0;
  let ctt = 0;
  let stax = 0;
  let sebi = 0;
  for (const e of entries) brokerage += pf(pf(display(e.brokerage)).toFixed(2));
  for (const e of entries) etc += pf(pf(display(e.etc)).toFixed(2));
  for (const e of entries) ctt += pf(pf(display(e.ctt)).toFixed(2));
  for (const e of entries) stax += pf(pf(display(e.stax)).toFixed(2));
  for (const e of entries) sebi += pf(pf(display(e.sebi)).toFixed(2));

  const brokerageText = pf(brokerage).toFixed(2);
  const etcText = pf(etc).toFixed(2);
  const cttText = pf(ctt).toFixed(2);
  const staxText = pf(stax).toFixed(2);
  const sebiText = pf(sebi).toFixed(2);

  let futBuy = 0;
  let optBuy = 0;
  for (const e of entries) {
    if (e.kind === "futures") futBuy += pf(pf(e.buyTurnover).toFixed(2));
  }
  for (const e of entries) {
    if (e.kind === "options") optBuy += pf(pf(e.buyTurnover).toFixed(2));
  }
  const stampFut = pf(pf(futBuy * 0.00002).toFixed(2));
  const stampOpt = pf(pf(optBuy * 0.00003).toFixed(2));
  const totalStamp = pf(pf(stampFut) + pf(stampOpt)).toFixed(2);

  let charges: number | string =
    pf(brokerageText) + pf(cttText) + pf(etcText) + pf(staxText) + pf(sebiText) + pf(totalStamp);
  charges = pf(charges).toFixed(2);
  const net = pf(profit - pf(charges)).toFixed(2);

  return {
    gross: profit,
    brokerage: brokerageText,
    stt: cttText,
    etc: etcText,
    stax: staxText,
    sebi: sebiText,
    stamp: totalStamp,
    charges,
    net,
  };
}
