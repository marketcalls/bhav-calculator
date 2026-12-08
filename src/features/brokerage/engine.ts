/**
 * Brokerage and statutory charges, ported line for line from Zerodha's
 * published brokerage calculator (zerodha.com/static/js/brokerage.js,
 * December 2026).
 *
 * Every expression keeps the original operation order and rounding steps
 * (toFixed, Math.round, values kept as strings) so each figure matches the
 * published calculator exactly. Floating point results depend on that order:
 * do not simplify or reorder these expressions.
 *
 * Inputs are the raw strings of number inputs, as the original reads
 * `input.value`. Outputs are what the original writes into the page: a number
 * (shown with String()) or a string produced by toFixed().
 */

export type Value = number | string;
export type EquityExchange = "NSE" | "BSE";
export type CommodityExchange = "mcx" | "nco";

/** The browser's parseFloat, which also accepts numbers (it converts them to text first). */
const pf = (value: unknown): number => parseFloat(value as string);

export interface ChargeSheet {
  /** Inputs incomplete: the published calculator then shows 0 everywhere. */
  empty: boolean;
  turnover: Value;
  brokerage: Value;
  /** STT for equity and F&O, CTT for commodities. Currency has none. */
  stt: Value;
  exchange: Value;
  gst: Value;
  sebi: Value;
  stamp: Value;
  total: Value;
  breakeven: Value;
  /** Currency only. */
  pips: Value;
  pnl: Value;
  /** Options only: the tooltip next to Turnover. */
  notional?: string;
}

/**
 * brokerage.js clears an incomplete options card by zeroing the first <span> of
 * every row. On the Turnover row that span is the notional badge, so the
 * turnover figure and the notional keep the last complete calculation.
 */
export function keepTurnover(sheet: ChargeSheet, last: ChargeSheet | null): ChargeSheet {
  if (!sheet.empty || last == null) return sheet;
  return { ...sheet, turnover: last.turnover, notional: last.notional };
}

function emptySheet(): ChargeSheet {
  return {
    empty: true,
    turnover: 0,
    brokerage: 0,
    stt: 0,
    exchange: 0,
    gst: 0,
    sebi: 0,
    stamp: 0,
    total: 0,
    breakeven: 0,
    pips: 0,
    pnl: 0,
  };
}

export interface TradeInput {
  buy: string;
  sell: string;
  qty: string;
  exchange: EquityExchange;
}

export interface OptionTradeInput extends TradeInput {
  strike: string;
}

/* Equity and F&O */

export function intraday({ buy, sell, qty: qtyText, exchange }: TradeInput): ChargeSheet {
  let bp = pf(pf(buy).toFixed(2));
  let sp = pf(pf(sell).toFixed(2));
  const qty = pf(pf(qtyText).toFixed(2));
  if (isNaN(qty) || (isNaN(bp) && isNaN(sp))) return emptySheet();
  if (isNaN(bp) || bp == 0) bp = 0;
  if (isNaN(sp) || sp == 0) sp = 0;
  const nse = exchange === "NSE";

  const brokerage_buy = bp * qty * 0.0003 > 20 ? 20 : pf(pf(bp * qty * 0.0003).toFixed(2));
  const brokerage_sell = sp * qty * 0.0003 > 20 ? 20 : pf(pf(sp * qty * 0.0003).toFixed(2));
  const brokerage = pf(pf(brokerage_buy + brokerage_sell).toFixed(2));

  const turnover = pf(pf((bp + sp) * qty).toFixed(2));

  let stt_total = Math.round(pf(pf(sp * qty * 0.00025).toFixed(2)));
  if (bp == 0 && sp == 0) stt_total = 0;
  const sebi_charges = pf(pf(turnover * 0.000001).toFixed(2));

  let exc_trans_charge = nse ? pf(pf(0.0000297 * turnover).toFixed(2)) : pf(pf(0.0000375 * turnover).toFixed(2));
  const nse_ipft = nse ? pf(pf(0.000001 * turnover).toFixed(2)) : 0;
  const cc = 0;
  exc_trans_charge = pf(pf(exc_trans_charge + nse_ipft).toFixed(2));

  const stax = pf(pf(0.18 * (brokerage + exc_trans_charge + sebi_charges)).toFixed(2));
  const stamp_charges = Math.round(pf(pf(bp * qty * 0.00003).toFixed(2)));
  const total_tax = pf(
    pf(brokerage + stt_total + exc_trans_charge + cc + stax + sebi_charges + stamp_charges).toFixed(2),
  );

  let breakeven = pf(pf(total_tax / qty).toFixed(2));
  breakeven = isNaN(breakeven) ? 0 : breakeven;
  const net_profit = pf(pf((sp - bp) * qty - total_tax).toFixed(2));

  return {
    empty: false,
    turnover,
    brokerage,
    stt: stt_total,
    exchange: exc_trans_charge,
    gst: stax,
    sebi: sebi_charges,
    stamp: stamp_charges,
    total: total_tax,
    breakeven,
    pips: 0,
    pnl: net_profit,
  };
}

export function delivery({ buy, sell, qty: qtyText, exchange }: TradeInput): ChargeSheet {
  let bp = pf(pf(buy).toFixed(2));
  let sp = pf(pf(sell).toFixed(2));
  const qty = pf(pf(qtyText).toFixed(2));
  if (isNaN(qty) || (isNaN(bp) && isNaN(sp))) return emptySheet();
  if (isNaN(bp) || bp == 0) bp = 0;
  if (isNaN(sp) || sp == 0) sp = 0;
  const nse = exchange === "NSE";

  const turnover = pf(pf((bp + sp) * qty).toFixed(2));
  const brokerage = 0;

  const stt_total = Math.round(pf(pf(turnover * 0.001).toFixed(2)));
  const sebi_charges = pf(pf(turnover * 0.000001).toFixed(2));

  let exc_trans_charge = nse ? pf(pf(0.0000297 * turnover).toFixed(2)) : pf(pf(0.0000375 * turnover).toFixed(2));
  const cc = 0;
  const nse_ipft = nse ? pf(pf(0.000001 * turnover).toFixed(2)) : 0;
  exc_trans_charge = pf(pf(exc_trans_charge + nse_ipft).toFixed(2));

  const stax = pf(pf(0.18 * (brokerage + exc_trans_charge + sebi_charges)).toFixed(2));
  const stamp_charges = Math.round(pf(pf(bp * qty * 0.00015).toFixed(2)));
  const total_tax = pf(
    pf(brokerage + stt_total + exc_trans_charge + cc + stax + sebi_charges + stamp_charges).toFixed(2),
  );

  let breakeven = pf(pf(total_tax / qty).toFixed(2));
  breakeven = isNaN(breakeven) ? 0 : breakeven;
  const net_profit = pf(pf((sp - bp) * qty - total_tax).toFixed(2));

  return {
    empty: false,
    turnover,
    brokerage,
    stt: stt_total,
    exchange: exc_trans_charge,
    gst: stax,
    sebi: sebi_charges,
    stamp: stamp_charges,
    total: total_tax,
    breakeven,
    pips: 0,
    pnl: net_profit,
  };
}

export function futures({ buy, sell, qty: qtyText, exchange }: TradeInput): ChargeSheet {
  let bp = pf(pf(buy).toFixed(2));
  let sp = pf(pf(sell).toFixed(2));
  const qty = pf(pf(qtyText).toFixed(2));
  if (isNaN(qty) || (isNaN(bp) && isNaN(sp))) return emptySheet();
  if (isNaN(bp) || bp == 0) bp = 0;
  if (isNaN(sp) || sp == 0) sp = 0;
  const nse = exchange === "NSE";

  const turnover = pf(pf((bp + sp) * qty).toFixed(2));

  const brokerage_buy = bp * qty * 0.0003 > 20 ? 20 : pf(pf(bp * qty * 0.0003).toFixed(2));
  const brokerage_sell = sp * qty * 0.0003 > 20 ? 20 : pf(pf(sp * qty * 0.0003).toFixed(2));
  const brokerage = pf(pf(brokerage_buy + brokerage_sell).toFixed(2));

  const stt_total = Math.round(pf(pf(sp * qty * 0.0005).toFixed(2)));
  const sebi_charges = pf(pf(turnover * 0.000001).toFixed(2));

  let etc = nse ? pf(pf(0.0000173 * turnover).toFixed(2)) : 0;
  const nse_ipft = nse ? pf(pf(0.000001 * turnover).toFixed(2)) : 0;
  etc = pf(pf(etc + nse_ipft).toFixed(2));

  const stax = pf(pf(0.18 * (brokerage + etc + sebi_charges)).toFixed(2));
  const stamp_charges = Math.round(pf(pf(bp * qty * 0.00002).toFixed(2)));
  const total_tax = pf(pf(brokerage + stt_total + etc + stax + sebi_charges + stamp_charges).toFixed(2));

  let breakeven = pf(pf(total_tax / qty).toFixed(2));
  breakeven = isNaN(breakeven) ? 0 : breakeven;
  const net_profit = pf(pf((sp - bp) * qty - total_tax).toFixed(2));

  return {
    empty: false,
    turnover,
    brokerage,
    stt: stt_total,
    exchange: etc,
    gst: stax,
    sebi: sebi_charges,
    stamp: stamp_charges,
    total: total_tax,
    breakeven,
    pips: 0,
    pnl: net_profit,
  };
}

export function options({ buy, sell, qty: qtyText, exchange }: TradeInput): ChargeSheet {
  let bp = pf(pf(buy).toFixed(2));
  let sp = pf(pf(sell).toFixed(2));
  const qty = pf(pf(qtyText).toFixed(2));
  if (isNaN(qty) || (isNaN(bp) && isNaN(sp))) return emptySheet();
  const nse = exchange === "NSE";

  // Flat Rs 20 per executed order; a missing leg drops one order.
  let brokerage = 40;
  if (isNaN(bp) || bp == 0) {
    bp = 0;
    brokerage = 20;
  }
  if (isNaN(sp) || sp == 0) {
    sp = 0;
    brokerage = 20;
  }

  const turnover = pf(pf((bp + sp) * qty).toFixed(2));

  const stt_total = Math.round(pf(pf(sp * qty * 0.0015).toFixed(2)));
  const sebi_charges = pf(pf(turnover * 0.000001).toFixed(2));

  let etc = nse ? pf(pf(0.0003503 * turnover).toFixed(2)) : pf(pf(0.000325 * turnover).toFixed(2));
  const nse_ipft = nse ? pf(pf(0.000005 * turnover).toFixed(2)) : 0;
  etc = pf(pf(etc + nse_ipft).toFixed(2));

  const stax = pf(pf(0.18 * (brokerage + etc + sebi_charges)).toFixed(2));
  const stamp_charges = Math.round(pf(pf(bp * qty * 0.00003).toFixed(2)));
  const total_tax = pf(pf(brokerage + stt_total + etc + stax + sebi_charges + stamp_charges).toFixed(2));

  let breakeven = pf(pf(total_tax / qty).toFixed(2));
  breakeven = isNaN(breakeven) ? 0 : breakeven;
  const net_profit = pf(pf((sp - bp) * qty - total_tax).toFixed(2));

  return {
    empty: false,
    turnover,
    brokerage,
    stt: stt_total,
    exchange: etc,
    gst: stax,
    sebi: sebi_charges,
    stamp: stamp_charges,
    total: total_tax,
    breakeven,
    pips: 0,
    pnl: net_profit,
  };
}

/* Currency: one lot is 1000 units */

export function currencyFutures({ buy, sell, qty: qtyText, exchange }: TradeInput): ChargeSheet {
  let bp = pf(pf(buy).toFixed(4));
  let sp = pf(pf(sell).toFixed(4));
  const qty = pf(pf(qtyText).toFixed(2));
  if (isNaN(qty) || (isNaN(bp) && isNaN(sp))) return emptySheet();
  if (isNaN(bp)) bp = 0;
  if (isNaN(sp)) sp = 0;
  const nse = exchange === "NSE";

  const turnover = pf(pf((bp + sp) * qty * 1000).toFixed(2));

  const brokerage_buy = bp * qty * 1000 * 0.0003 > 20 ? 20 : pf(pf(bp * qty * 1000 * 0.0003).toFixed(2));
  const brokerage_sell = sp * qty * 1000 * 0.0003 > 20 ? 20 : pf(pf(sp * qty * 1000 * 0.0003).toFixed(2));
  const brokerage = pf(pf(brokerage_buy + brokerage_sell).toFixed(2));

  const sebi_charges = pf(pf(turnover * 0.000001).toFixed(2));
  let etc = nse ? pf(pf(0.0000035 * turnover).toFixed(2)) : pf(pf(0.0000045 * turnover).toFixed(2));
  const cc = 0;

  // Taken before the IPFT charge is added: the published calculator shows the
  // exchange charge with IPFT but leaves IPFT out of GST and the total.
  const total_trans_charge = etc + cc;

  const nse_ipft = nse ? pf(pf(0.0000005 * turnover).toFixed(2)) : 0;
  etc = pf(pf(etc + nse_ipft).toFixed(2));

  const stax = pf(pf(0.18 * (brokerage + total_trans_charge + sebi_charges)).toFixed(2));
  const stamp_charges = Math.round(pf(pf(bp * qty * 1000 * 0.000001).toFixed(2)));
  const total_tax = pf(pf(brokerage + total_trans_charge + stax + sebi_charges + stamp_charges).toFixed(2));

  let breakeven = pf(pf(total_tax / (qty * 1000)).toFixed(2));
  breakeven = isNaN(breakeven) ? 0 : breakeven;
  const pips = Math.ceil(pf(breakeven / 0.0025));
  const net_profit = pf(pf((sp - bp) * qty * 1000 - total_tax).toFixed(2));

  return {
    empty: false,
    turnover,
    brokerage,
    stt: 0,
    exchange: etc,
    gst: stax,
    sebi: sebi_charges,
    stamp: stamp_charges,
    total: total_tax,
    breakeven,
    pips,
    pnl: net_profit,
  };
}

export function currencyOptions({ strike, buy, sell, qty: qtyText, exchange }: OptionTradeInput): ChargeSheet {
  let srp = pf(pf(strike).toFixed(4));
  let bp = pf(pf(buy).toFixed(4));
  let sp = pf(pf(sell).toFixed(4));
  const qty = pf(pf(qtyText).toFixed(4));
  if (isNaN(qty) || (isNaN(bp) && isNaN(sp)) || isNaN(srp)) return { ...emptySheet(), notional: "0" };
  if (isNaN(bp)) bp = 0;
  if (isNaN(sp)) sp = 0;
  if (isNaN(srp)) srp = 0;
  const nse = exchange === "NSE";

  const turnover = pf(pf((bp + sp) * qty * 1000).toFixed(2));
  const total_turnover = pf(pf((bp + srp) * qty * 1000) + pf((sp + srp) * qty * 1000)).toFixed(2);
  let brokerage_buy = 0;
  let brokerage_sell = 0;
  if (bp > 0) {
    brokerage_buy = (bp + srp) * qty * 1000 * 0.0003 > 20 ? 20 : pf(pf((bp + srp) * qty * 1000 * 0.0003).toFixed(2));
  }
  if (sp > 0) {
    brokerage_sell = (sp + srp) * qty * 1000 * 0.0003 > 20 ? 20 : pf(pf((sp + srp) * qty * 1000 * 0.0003).toFixed(2));
  }
  const brokerage = pf(pf(brokerage_buy + brokerage_sell).toFixed(2));

  const sebi_charges = pf(pf(turnover * 0.000001).toFixed(2));
  let etc = nse ? pf(pf(0.000311 * turnover).toFixed(2)) : pf(pf(0.00001 * turnover).toFixed(2));
  const cc = 0;
  const nse_ipft = nse ? pf(pf(0.00002 * turnover).toFixed(2)) : 0;
  etc = pf(pf(etc + nse_ipft).toFixed(2));
  const total_trans_charge = etc + cc;

  const stax = pf(pf(0.18 * (brokerage + total_trans_charge + sebi_charges)).toFixed(2));
  const stamp_charges = Math.round(pf(pf(bp * qty * 1000 * 0.000001).toFixed(2)));
  const total_tax = pf(pf(brokerage + total_trans_charge + stax + sebi_charges + stamp_charges).toFixed(2));

  let breakeven = pf(pf(total_tax / (qty * 1000)).toFixed(4));
  breakeven = isNaN(breakeven) ? 0 : breakeven;
  const pips = Math.ceil(pf(breakeven / 0.0025));
  const net_profit = pf(pf((sp - bp) * qty * 1000 - total_tax).toFixed(2));

  return {
    empty: false,
    turnover,
    brokerage,
    stt: 0,
    exchange: etc,
    gst: stax,
    sebi: sebi_charges,
    stamp: stamp_charges,
    total: total_tax,
    breakeven,
    pips,
    pnl: net_profit,
    notional: total_turnover,
  };
}

/* Commodities */

/** One entry of the commodity dropdown, as the published calculator builds it. */
export interface Commodity {
  name: string;
  /** Lot multiplier as text, e.g. "1000". */
  value: string;
  /** Exchange charge category: "a" or "b". */
  cat: string;
  /** Futures only: "a" for agricultural (no CTT, lower SEBI fee), "n" otherwise. */
  grp: string | null;
  /** Default buy and sell prices filled in when the commodity is picked. */
  bp: string | null;
  sp: string | null;
  base: string | null;
  unit: string | null;
  /** Options only: default strike and its step. */
  srp?: string;
  step?: string;
}

export interface CommodityTradeInput {
  commodity: Commodity;
  buy: string;
  sell: string;
  qty: string;
  exchange: CommodityExchange;
}

export interface CommodityOptionInput extends CommodityTradeInput {
  strike: string;
}

export function commodityFutures({ commodity, buy, sell, qty: qtyText, exchange }: CommodityTradeInput): ChargeSheet {
  let bp = pf(pf(buy).toFixed(2));
  let sp = pf(pf(sell).toFixed(2));
  const qty = pf(pf(qtyText).toFixed(2));
  if (isNaN(qty) || (isNaN(bp) && isNaN(sp))) return emptySheet();
  if (isNaN(bp)) bp = 0;
  if (isNaN(sp)) sp = 0;

  // The original keeps the multiplier as text ("1000.00"); arithmetic converts it.
  const commodity_value = pf(commodity.value).toFixed(2);
  const cv = Number(commodity_value);
  const commodity_cat = commodity.cat;
  const commodity_group = commodity.grp;

  const turnover = pf(pf((bp + sp) * cv * qty).toFixed(2));

  let brokerage_buy: number;
  if (exchange === "mcx" && bp * cv * qty > 200000) {
    brokerage_buy = 20;
  } else {
    brokerage_buy = bp * cv * qty * 0.0003 > 20 ? 20 : pf(pf(bp * cv * qty * 0.0003).toFixed(2));
  }
  let brokerage_sell: number;
  if (exchange === "mcx" && sp * cv * qty > 200000) {
    brokerage_sell = 20;
  } else {
    brokerage_sell = sp * cv * qty * 0.0003 > 20 ? 20 : pf(pf(sp * cv * qty * 0.0003).toFixed(2));
  }
  const brokerage = brokerage_buy + brokerage_sell;

  let ctt = 0;
  let sebi_charges = pf(pf(turnover * 0.000001).toFixed(2));
  if (exchange === "mcx" && commodity_group == "a") {
    sebi_charges = pf(pf(turnover * 0.0000001).toFixed(2));
  } else {
    ctt = pf(pf(0.0001 * sp * qty * cv).toFixed(2));
  }

  let etc = 0;
  if (exchange === "nco") {
    etc = pf(pf(0.000001 * turnover).toFixed(2));
  } else {
    etc = commodity_cat == "a" ? pf(pf(0.000021 * turnover).toFixed(2)) : pf(pf(0.0000005 * turnover).toFixed(2));
    if (commodity.name == "RBDPMOLEIN") {
      if (turnover >= 100000) {
        const rbd_multiplier = parseInt(String(turnover / 100000));
        etc = pf(pf(rbd_multiplier).toFixed(2));
      }
    }
    if (commodity.name == "CASTORSEED") {
      etc = pf(pf(0.000005 * turnover).toFixed(2));
    } else if (commodity.name == "RBDPMOLEIN") {
      etc = pf(pf(0.00001 * turnover).toFixed(2));
    } else if (commodity.name == "PEPPER") {
      etc = pf(pf(0.0000005 * turnover).toFixed(2));
    } else if (commodity.name == "KAPAS") {
      etc = pf(pf(0.000026 * turnover).toFixed(2));
    }
  }

  const stax = pf(pf(0.18 * (brokerage + etc + sebi_charges)).toFixed(2));
  const stamp_charges = Math.round(pf(pf(bp * qty * cv * 0.00002).toFixed(2)));
  const total_tax = pf(pf(brokerage + ctt + etc + stax + sebi_charges + stamp_charges)).toFixed(2);

  let breakeven = pf(pf(Number(total_tax) / (qty * cv)).toFixed(2));
  breakeven = isNaN(breakeven) ? 0 : breakeven;
  const net_profit = pf(pf((sp - bp) * qty * cv - Number(total_tax)).toFixed(2));

  return {
    empty: false,
    turnover,
    brokerage: pf(brokerage).toFixed(2),
    stt: ctt,
    exchange: etc,
    gst: stax,
    sebi: sebi_charges,
    stamp: stamp_charges,
    total: total_tax,
    breakeven,
    pips: 0,
    pnl: net_profit,
  };
}

export function commodityOptions({
  commodity,
  strike,
  buy,
  sell,
  qty: qtyText,
  exchange,
}: CommodityOptionInput): ChargeSheet {
  let srp = pf(pf(strike).toFixed(4));
  let bp = pf(pf(buy).toFixed(2));
  let sp = pf(pf(sell).toFixed(2));
  const qty = pf(pf(qtyText).toFixed(2));
  if (isNaN(qty) || (isNaN(bp) && isNaN(sp)) || isNaN(srp)) return { ...emptySheet(), notional: "0" };
  if (isNaN(bp)) bp = 0;
  if (isNaN(sp)) sp = 0;
  if (isNaN(srp)) srp = 0;

  const commodity_value = pf(commodity.value).toFixed(2);
  const cv = Number(commodity_value);

  const total_turnover = pf(pf((bp + srp) * qty * cv) + pf((sp + srp) * qty * cv)).toFixed(2);
  const turnover = pf(pf((bp + sp) * cv * qty).toFixed(2));
  let brokerage_buy = 0;
  let brokerage_sell = 0;
  if (bp > 0) {
    brokerage_buy = (bp + srp) * qty * cv * 0.0003 > 20 ? 20 : pf(pf((bp + srp) * qty * cv * 0.0003).toFixed(2));
  }
  if (sp > 0) {
    brokerage_sell = (sp + srp) * qty * cv * 0.0003 > 20 ? 20 : pf(pf((sp + srp) * qty * cv * 0.0003).toFixed(2));
  }
  const brokerage = pf(pf(brokerage_buy + brokerage_sell).toFixed(2));

  const sebi_charges = pf(pf(turnover * 0.000001).toFixed(2));
  const ctt = pf(pf(0.0005 * sp * qty * cv).toFixed(2));

  let etc = pf(pf(0.000418 * turnover).toFixed(2));
  if (exchange === "nco") {
    etc = pf(pf(0.00001 * turnover).toFixed(2));
  }
  const stax = pf(pf(0.18 * (brokerage + etc + sebi_charges)).toFixed(2));
  const stamp_charges = Math.round(pf(pf(bp * qty * cv * 0.00003).toFixed(2)));
  const total_tax = pf(pf(brokerage + ctt + etc + stax + sebi_charges + stamp_charges)).toFixed(2);

  let breakeven = pf(pf(Number(total_tax) / (qty * cv)).toFixed(2));
  breakeven = isNaN(breakeven) ? 0 : breakeven;
  const net_profit = pf(pf((sp - bp) * qty * cv - Number(total_tax)).toFixed(2));

  return {
    empty: false,
    turnover,
    brokerage: pf(brokerage).toFixed(2),
    stt: ctt,
    exchange: etc,
    gst: stax,
    sebi: sebi_charges,
    stamp: stamp_charges,
    total: total_tax,
    breakeven,
    pips: 0,
    pnl: net_profit,
    notional: total_turnover,
  };
}

/** How the published calculator writes a value into the page. */
export function display(value: Value): string {
  return String(value);
}
