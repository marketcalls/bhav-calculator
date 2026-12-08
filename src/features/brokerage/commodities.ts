/**
 * Commodity contract data from the published brokerage calculator
 * (December 2026). Key order matters: it is the order of the dropdown, and the
 * first entry is the one selected by default.
 *
 * Multiplier codes end in a letter: the number is the lot multiplier, the
 * letter is the exchange charge category ("a" or "b"). Group codes end in "a"
 * for agricultural commodities and "n" for the rest.
 */

import type { Commodity, CommodityExchange } from "./engine";

type Table = Record<string, string>;

const COMMODITY_UNIT: Table = {
  ALUMINI: "per Kg,1 MT",
  ALUMINIUM: "per Kg,5 MT",
  CARDAMOM: "per Kg,100 Kg",
  CASTORSEED: "per Quintal,10 MT",
  COPPER: "per Kg,2.5 MT",
  COTTONCNDY: "per candy,48 candy",
  COTTONOIL: "per 10 Kg,5 MT",
  CPO: "per Kg,10 MT",
  CRUDEOIL: "per Barrel,100 BBL(Barrel)",
  CRUDEOILM: "per Barrel,10 BBL(Barrel)",
  ELECDMBL: "per MWh,50 MWh",
  GOLD: "per 10 Grams,1 Kg",
  GOLDGUINEA: "per 8 Grams,8 Grams",
  GOLDM: "per 10 Grams,100 Grams",
  GOLDPETAL: "per Gram,1 Gram",
  GOLDTEN: "per 10 Grams,10 Grams",
  KAPAS: "per 20 Kg,4 MT",
  LEAD: "per Kg,5 MT",
  LEADMINI: "per Kg,1 MT",
  MCXBULLDEX: "MCX iCOMDEX Bullion Index,50",
  MCXENRGDEX: "MCX iCOMDEX ENERGY,125",
  MCXMETLDEX: "MCX iCOMDEX Base Metal Index,50",
  MENTHAOIL: "per Kg,360 Kg",
  NATGASMINI: "per MMBtu,250 MMBtu",
  NATURALGAS: "per MMBTU,1250 MMBTU",
  NICKEL: "per Kg,250 Kg",
  PEPPER: "per Quintal,1 MT",
  RBDPMOLEIN: "per 10Kg,10MT",
  RUBBER: "per 100Kg,1MT",
  SILVER: "per Kg,30 Kg",
  SILVER100: "per 10 Grams,100 Grams",
  SILVERM: "per Kg,5 Kg",
  SILVERMIC: "per Kg,1 Kg",
  SUNOIL: "per 10 Kg,5 MT",
  ZINC: "per Kg,5 MT",
  ZINCMINI: "per Kg,1 MT",
};

const COMMODITY_MULTIPLIER_MAP: Table = {
  ALUMINI: "1000a",
  ALUMINIUM: "5000a",
  CARDAMOM: "100a",
  CASTORSEED: "100b",
  COPPER: "2500a",
  COTTONCNDY: "48a",
  COTTONOIL: "500a",
  CPO: "1000a",
  CRUDEOIL: "100a",
  CRUDEOILM: "10a",
  ELECDMBL: "50a",
  GOLD: "100a",
  GOLDGUINEA: "1a",
  GOLDM: "10a",
  GOLDPETAL: "1a",
  GOLDTEN: "1a",
  KAPAS: "200b",
  LEAD: "5000a",
  LEADMINI: "1000a",
  MCXBULLDEX: "50a",
  MCXENRGDEX: "125a",
  MCXMETLDEX: "50a",
  MENTHAOIL: "360a",
  NATGASMINI: "250a",
  NATURALGAS: "1250a",
  NICKEL: "250a",
  PEPPER: "10b",
  RBDPMOLEIN: "1000b",
  RUBBER: "10a",
  SILVER: "30a",
  SILVER100: "10a",
  SILVERM: "5a",
  SILVERMIC: "1a",
  STEELREBAR: "5a",
  SUNOIL: "500a",
  ZINC: "5000a",
  ZINCMINI: "1000a",
};

const COMMODITY_GROUP_MAP: Table = {
  ALUMINI: "50n",
  ALUMINIUM: "5000n",
  CARDAMOM: "100a",
  CASTORSEED: "100a",
  COPPER: "2500n",
  COTTONCNDY: "48a",
  COTTONOIL: "500a",
  CPO: "1000a",
  CRUDEOIL: "100n",
  CRUDEOILM: "10n",
  ELECDMBL: "50n",
  GOLD: "100n",
  GOLDGUINEA: "1n",
  GOLDM: "10n",
  GOLDPETAL: "1n",
  GOLDTEN: "1n",
  KAPAS: "4000a",
  LEAD: "5000n",
  LEADMINI: "50n",
  MCXBULLDEX: "50n",
  MCXENRGDEX: "125n",
  MCXMETLDEX: "50n",
  MENTHAOIL: "360a",
  NATGASMINI: "25n",
  NATURALGAS: "1250n",
  NICKEL: "250n",
  PEPPER: "10a",
  RBDPMOLEIN: "1000a",
  RUBBER: "10a",
  SILVER: "30n",
  SILVER100: "10n",
  SILVERM: "5n",
  SILVERMIC: "1n",
  STEELREBAR: "50n",
  SUNOIL: "500a",
  ZINC: "5000n",
  ZINCMINI: "50n",
};

const COMMODITY_BUY_SELL_MAP: Table = {
  ALUMINI: "250,252",
  ALUMINIUM: "250,252",
  CARDAMOM: "2500,2520",
  CASTORSEED: "3880,3884",
  COPPER: "900,905",
  COTTONCNDY: "56500,56550",
  COTTONOIL: "1000,1005",
  CPO: "560,562",
  CRUDEOIL: "5500,5520",
  CRUDEOILM: "5500,5520",
  ELECDMBL: "4000,4100",
  GOLD: "100000,100100",
  GOLDGUINEA: "82000,82050",
  GOLDM: "100000,100100",
  GOLDPETAL: "10000,10030",
  GOLDTEN: "100000,100100",
  KAPAS: "1500,1550",
  LEAD: "150,153",
  LEADMINI: "150,153",
  MCXBULLDEX: "23500,23505",
  MCXENRGDEX: "125,130",
  MCXMETLDEX: "17000,17005",
  MENTHAOIL: "900,905",
  NATGASMINI: "250,253",
  NATURALGAS: "250,253",
  NICKEL: "1400,1405",
  PEPPER: "40000,40100",
  RBDPMOLEIN: "520,525",
  RUBBER: "15000,15100",
  SILVER: "100000,100050",
  SILVER100: "1000,1001",
  SILVERM: "100000,100050",
  SILVERMIC: "100000,100050",
  STEELREBAR: "41000,41050",
  SUNOIL: "1400,1405",
  ZINC: "250,253",
  ZINCMINI: "250,253",
};

const COMMODITY_OPT_MULTIPLIER_MAP: Table = {
  COPPER: "2500n",
  CRUDEOIL: "100n",
  CRUDEOILM: "10n",
  GOLD: "100n",
  GOLDM: "10n",
  NATGASMINI: "250n",
  NATURALGAS: "1250n",
  NICKEL: "250n",
  SILVER: "30n",
  SILVERM: "5n",
  ZINC: "5000n",
};

const COMMODITY_STRIKE_MAP: Table = {
  COPPER: "900,5",
  CRUDEOIL: "5500,50",
  CRUDEOILM: "5500,10",
  GOLD: "100000,100",
  GOLDM: "100000,10",
  NATGASMINI: "250,250",
  NATURALGAS: "250,5",
  NICKEL: "1300,20",
  SILVER: "100000,250",
  SILVERM: "100000,250",
  ZINC: "250,2.5",
};

const COMMODITY_OPT_BUY_SELL_MAP: Table = {
  COPPER: "100,110",
  CRUDEOIL: "100,110",
  CRUDEOILM: "100,110",
  GOLD: "100,110",
  GOLDM: "100,110",
  NATGASMINI: "100,110",
  NATURALGAS: "100,110",
  NICKEL: "100,110",
  SILVER: "100,110",
  SILVERM: "100,110",
  ZINC: "100,110",
};

const COMMODITY_OPT_UNIT: Table = {
  COPPER: "per Kg,2.5 MT",
  CRUDEOIL: "per Barrel,100 BBL(Barrel)",
  CRUDEOILM: "per Barrel,One MCX Crude Oil Mini futures contract (10 bbl)",
  GOLD: "per 10 Grams,1 Kg",
  GOLDM: "per 10 Grams,One MCX Gold Mini futures contract",
  NATGASMINI: "per MMBtu,One MCX Natural Gas Mini Futures Contract (250 MMBtu)",
  NATURALGAS: "per MMBTU,1 MCX Natural Gas futures contract",
  NICKEL: "per Kg,1 MCX Nickel futures contract",
  SILVER: "per Kg,30 Kg",
  SILVERM: "per Kg,1 MCX Silver Mini futures contract",
  ZINC: "per Kg,5 MT",
};

// NCO (NSE commodity) contracts.
const NCO_COMMODITY_MULTIPLIER_MAP: Table = { CRUDEOIL: "100a", ELECMBL: "50b" };
const NCO_COMMODITY_GROUP_MAP: Table = { CRUDEOIL: "100n", ELECMBL: "50n" };
const NCO_COMMODITY_BUY_SELL_MAP: Table = { CRUDEOIL: "5000,5020", ELECMBL: "4000,4100" };
const NCO_COMMODITY_UNIT: Table = { CRUDEOIL: "per Barrel,100 BBL(Barrel)", ELECMBL: "per MWh,50 MWh" };
const NCO_COMMODITY_OPT_MULTIPLIER_MAP: Table = { CRUDEOIL: "100n" };
const NCO_COMMODITY_STRIKE_MAP: Table = { CRUDEOIL: "5000,50" };
const NCO_COMMODITY_OPT_BUY_SELL_MAP: Table = { CRUDEOIL: "100,110" };
const NCO_COMMODITY_OPT_UNIT: Table = { CRUDEOIL: "per Barrel,100 BBL(Barrel)" };

function pair(text: string | undefined): [string | null, string | null] {
  if (text == null) return [null, null];
  const parts = text.split(",");
  return [parts[0] ?? null, parts[1] ?? null];
}

/** The commodity futures dropdown for an exchange, in display order. */
export function futuresCommodities(exchange: CommodityExchange): Commodity[] {
  const nco = exchange === "nco";
  const multipliers = nco ? NCO_COMMODITY_MULTIPLIER_MAP : COMMODITY_MULTIPLIER_MAP;
  const groups = nco ? NCO_COMMODITY_GROUP_MAP : COMMODITY_GROUP_MAP;
  const prices = nco ? NCO_COMMODITY_BUY_SELL_MAP : COMMODITY_BUY_SELL_MAP;
  const units = nco ? NCO_COMMODITY_UNIT : COMMODITY_UNIT;

  return Object.keys(multipliers).map((name) => {
    const code = multipliers[name];
    const group = groups[name];
    const [bp, sp] = pair(prices[name]);
    const [base, unit] = pair(units[name]);
    return {
      name,
      value: code.slice(0, -1),
      cat: code.charAt(code.length - 1),
      grp: group == null ? null : group.substring(group.length - 1),
      bp,
      sp,
      base,
      unit,
    };
  });
}

/** The commodity options dropdown for an exchange, in display order. */
export function optionCommodities(exchange: CommodityExchange): Commodity[] {
  const nco = exchange === "nco";
  const multipliers = nco ? NCO_COMMODITY_OPT_MULTIPLIER_MAP : COMMODITY_OPT_MULTIPLIER_MAP;
  const strikes = nco ? NCO_COMMODITY_STRIKE_MAP : COMMODITY_STRIKE_MAP;
  const prices = nco ? NCO_COMMODITY_OPT_BUY_SELL_MAP : COMMODITY_OPT_BUY_SELL_MAP;
  const units = nco ? NCO_COMMODITY_OPT_UNIT : COMMODITY_OPT_UNIT;

  return Object.keys(multipliers).map((name) => {
    const code = multipliers[name];
    const [srp, step] = pair(strikes[name]);
    const [bp, sp] = pair(prices[name]);
    const [base, unit] = pair(units[name]);
    return {
      name,
      value: code.slice(0, -1),
      cat: code.charAt(code.length - 1),
      grp: null,
      bp,
      sp,
      base,
      unit,
      srp: srp ?? undefined,
      step: step ?? undefined,
    };
  });
}

export const COMMODITY_GLOSSARY = [
  "MMBTU = Metric Million British Thermal Unit.",
  "MT (Metric Ton) = 1000 Kilos/10 Quintals",
  "Quintal = 100 Kilos",
];
