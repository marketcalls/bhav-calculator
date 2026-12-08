import { useMemo, useState } from "react";

import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import {
  ChargeSlip,
  COMMODITY_EXCHANGES,
  COMMODITY_LINES,
  CURRENCY_LINES,
  EQUITY_EXCHANGES,
  EQUITY_LINES,
  ExchangeChoice,
  NumberField,
} from "./charge-slip";
import { COMMODITY_GLOSSARY, futuresCommodities, optionCommodities } from "./commodities";
import type { EquitySegment } from "./contract-note";
import {
  commodityFutures,
  commodityOptions,
  currencyFutures,
  currencyOptions,
  delivery,
  futures,
  intraday,
  keepTurnover,
  options,
  type ChargeSheet,
  type Commodity,
  type CommodityExchange,
  type EquityExchange,
  type OptionTradeInput,
  type TradeInput,
} from "./engine";

export type AddEquityTrade = (segment: EquitySegment, input: TradeInput, sheet: ChargeSheet) => void;
export type AddCommodityTrade = (
  kind: "futures" | "options",
  commodity: Commodity,
  input: { buy: string; sell: string; qty: string },
  sheet: ChargeSheet,
) => void;

/** Buy and sell get the room; quantity is usually short. */
const TRADE_GRID = "grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)_minmax(0,0.8fr)] gap-2";

/** Form state with a merge-style setter. */
function useForm<T extends object>(initial: T) {
  const [form, setForm] = useState(initial);
  const update = (patch: Partial<T>) => setForm((previous) => ({ ...previous, ...patch }));
  return [form, update] as const;
}

/* Equities and F&O */

function EquitySlip({
  title,
  segment,
  calculate,
  initial,
  onAdd,
}: {
  title: string;
  segment: EquitySegment;
  calculate: (input: TradeInput) => ChargeSheet;
  initial: TradeInput;
  onAdd: AddEquityTrade;
}) {
  const [trade, update] = useForm(initial);
  const sheet = useMemo(() => calculate(trade), [calculate, trade]);

  return (
    <ChargeSlip title={title} sheet={sheet} lines={EQUITY_LINES} onAddToNote={() => onAdd(segment, trade, sheet)}>
      <div className={TRADE_GRID}>
        <NumberField label="Buy" title="Buy Price" value={trade.buy} onChange={(buy) => update({ buy })} />
        <NumberField label="Sell" title="Sell Price" value={trade.sell} onChange={(sell) => update({ sell })} />
        <NumberField label="Quantity" title="Quantity" value={trade.qty} onChange={(qty) => update({ qty })} />
      </div>
      <ExchangeChoice<EquityExchange>
        label={`${title} exchange`}
        value={trade.exchange}
        options={EQUITY_EXCHANGES}
        onChange={(exchange) => update({ exchange })}
      />
    </ChargeSlip>
  );
}

export function EquityPane({ onAdd }: { onAdd: AddEquityTrade }) {
  return (
    <div className="grid gap-5 md:grid-cols-2 xl:grid-cols-4">
      <EquitySlip
        title="Intraday equity"
        segment="intraday"
        calculate={intraday}
        initial={{ buy: "1000", sell: "1100", qty: "400", exchange: "NSE" }}
        onAdd={onAdd}
      />
      <EquitySlip
        title="Delivery equity"
        segment="delivery"
        calculate={delivery}
        initial={{ buy: "1000", sell: "1100", qty: "400", exchange: "NSE" }}
        onAdd={onAdd}
      />
      <EquitySlip
        title="F&O - Futures"
        segment="futures"
        calculate={futures}
        initial={{ buy: "1000", sell: "1100", qty: "400", exchange: "NSE" }}
        onAdd={onAdd}
      />
      <EquitySlip
        title="F&O - Options"
        segment="options"
        calculate={options}
        initial={{ buy: "100", sell: "110", qty: "400", exchange: "NSE" }}
        onAdd={onAdd}
      />
    </div>
  );
}

/* Currency */

const CURRENCY_SPEC = {
  symbols: ["USD-INR", "EUR-INR", "GBP-INR", "JPY-INR"],
  perSymbol: [
    ["Market type", ["Normal", "Normal", "Normal", "Normal"]],
    ["Instrument type", ["FUTCUR", "FUTCUR", "FUTCUR", "FUTCUR"]],
    [
      "Unit of trading",
      [
        "1 - 1 unit denotes 1000 USD",
        "1 - 1 unit denotes 1000 EURO",
        "1 - 1 unit denotes 1000 POUND STERLING",
        "1 - 1 unit denotes 100000 JAPANESE YEN",
      ],
    ],
    [
      "Underlying / Order quotation",
      [
        "The exchange rate in Indian Rupees for US Dollars",
        "The exchange rate in Indian Rupees for Euro",
        "The exchange rate in Indian Rupees for Pound Sterling",
        "The exchange rate in Indian Rupees for 100 Japanese Yen",
      ],
    ],
  ] as const,
  shared: [
    ["Tick size", "0.25 paise or INR 0.0025"],
    ["Trading hours", "9:00 am to 5:00 pm (Monday to Friday on working days)"],
    ["Contract trading cycle", "12 month trading cycle"],
    ["Last trading day", "Two working days prior to the last business day of the expiry month at 12:30 PM."],
    [
      "Final settlement day",
      "Last working day (excluding Saturdays) of the expiry month. The last working day will be the same as that for interbank Settlements in Mumbai.",
    ],
    ["Quantity freeze", "10,001 or greater"],
  ] as const,
};

function CurrencySpec() {
  return (
    <section aria-labelledby="currency-spec" className="rounded-xl border bg-card p-5 md:col-span-2">
      <h3 id="currency-spec" className="sr-only">
        Contract specifications
      </h3>
      <div className="overflow-x-auto">
        <table className="w-full border-collapse text-left text-sm">
          <thead>
            <tr className="border-b">
              <th scope="col" className="py-2 pr-3 font-medium text-muted-foreground">
                Symbol
              </th>
              {CURRENCY_SPEC.symbols.map((symbol) => (
                <th key={symbol} scope="col" className="px-3 py-2 font-semibold">
                  {symbol}
                </th>
              ))}
            </tr>
          </thead>
          <tbody className="align-top">
            {CURRENCY_SPEC.perSymbol.map(([label, cells]) => (
              <tr key={label} className="border-b border-border/70">
                <th scope="row" className="py-2 pr-3 font-normal text-muted-foreground">
                  {label}
                </th>
                {cells.map((cell, i) => (
                  <td key={i} className="px-3 py-2">
                    {cell}
                  </td>
                ))}
              </tr>
            ))}
            {CURRENCY_SPEC.shared.map(([label, text]) => (
              <tr key={label} className="border-b border-border/70 last:border-b-0">
                <th scope="row" className="py-2 pr-3 font-normal text-muted-foreground">
                  {label}
                </th>
                <td colSpan={4} className="px-3 py-2">
                  {text}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}

export function CurrencyPane({ onAdd }: { onAdd: AddEquityTrade }) {
  const [fut, updateFut] = useForm<TradeInput>({ buy: "88.3300", sell: "88.3525", qty: "1", exchange: "NSE" });
  const [opt, updateOpt] = useForm<OptionTradeInput>({
    strike: "88.50",
    buy: "88.3300",
    sell: "88.3525",
    qty: "1",
    exchange: "NSE",
  });
  const futSheet = useMemo(() => currencyFutures(fut), [fut]);
  const optSheet = useKeptTurnover(useMemo(() => currencyOptions(opt), [opt]));

  return (
    <div className="grid gap-5 md:grid-cols-2 xl:grid-cols-4">
      <ChargeSlip
        title="Futures"
        sheet={futSheet}
        lines={CURRENCY_LINES}
        onAddToNote={() => onAdd("currencyFutures", fut, futSheet)}
      >
        <div className={TRADE_GRID}>
          <NumberField label="Buy" title="Buy Price" value={fut.buy} onChange={(buy) => updateFut({ buy })} />
          <NumberField label="Sell" title="Sell Price" value={fut.sell} onChange={(sell) => updateFut({ sell })} />
          <NumberField label="Quantity" title="Quantity" value={fut.qty} onChange={(qty) => updateFut({ qty })} />
        </div>
        <ExchangeChoice<EquityExchange>
          label="Currency futures exchange"
          value={fut.exchange}
          options={EQUITY_EXCHANGES}
          onChange={(exchange) => updateFut({ exchange })}
        />
      </ChargeSlip>

      <ChargeSlip
        title="Options"
        sheet={optSheet}
        lines={CURRENCY_LINES}
        onAddToNote={() => onAdd("currencyOptions", opt, optSheet)}
      >
        <div className="grid grid-cols-2 gap-2">
          <NumberField
            label="Strike price"
            title="Strike Price"
            value={opt.strike}
            onChange={(strike) => updateOpt({ strike })}
          />
          <NumberField label="Buy" title="Buy Premium" value={opt.buy} onChange={(buy) => updateOpt({ buy })} />
          <NumberField label="Sell" title="Sell Premium" value={opt.sell} onChange={(sell) => updateOpt({ sell })} />
          <NumberField label="Quantity" title="Quantity" value={opt.qty} onChange={(qty) => updateOpt({ qty })} />
        </div>
        <ExchangeChoice<EquityExchange>
          label="Currency options exchange"
          value={opt.exchange}
          options={EQUITY_EXCHANGES}
          onChange={(exchange) => updateOpt({ exchange })}
        />
      </ChargeSlip>

      <CurrencySpec />
    </div>
  );
}

/* Commodities */

interface CommodityInfo {
  name: string;
  value: string;
  base: string | null;
  unit: string | null;
}

const infoOf = (commodity: Commodity): CommodityInfo => ({
  name: commodity.name,
  value: commodity.value,
  base: commodity.base,
  unit: commodity.unit,
});

function CommodityPicker({
  list,
  value,
  onChange,
}: {
  list: Commodity[];
  value: string;
  onChange: (name: string) => void;
}) {
  return (
    <Select value={value} onValueChange={onChange}>
      <SelectTrigger className="w-full" aria-label="Commodity">
        <SelectValue />
      </SelectTrigger>
      <SelectContent position="popper" className="max-h-72">
        {list.map((commodity) => (
          <SelectItem key={commodity.name} value={commodity.name}>
            {commodity.name}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}

export function CommodityPane({ onAdd }: { onAdd: AddCommodityTrade }) {
  const [fut, updateFut] = useForm({
    exchange: "mcx" as CommodityExchange,
    name: "ALUMINI",
    buy: "250",
    sell: "252",
    qty: "1",
  });
  const [opt, updateOpt] = useForm({
    exchange: "mcx" as CommodityExchange,
    name: "COPPER",
    strike: "900",
    buy: "100",
    sell: "110",
    qty: "1",
  });

  const futList = useMemo(() => futuresCommodities(fut.exchange), [fut.exchange]);
  const optList = useMemo(() => optionCommodities(opt.exchange), [opt.exchange]);
  const futCommodity = futList.find((c) => c.name === fut.name) ?? futList[0];
  const optCommodity = optList.find((c) => c.name === opt.name) ?? optList[0];

  // One box describes whichever commodity was picked last, futures or options.
  const [info, setInfo] = useState<CommodityInfo>(() => infoOf(futuresCommodities("mcx")[0]));

  const futSheet = useMemo(
    () =>
      commodityFutures({ commodity: futCommodity, buy: fut.buy, sell: fut.sell, qty: fut.qty, exchange: fut.exchange }),
    [futCommodity, fut],
  );
  // brokerage.js gives the strike field its step only once a commodity or exchange is picked.
  const [strikeStepped, setStrikeStepped] = useState(false);

  const optSheet = useKeptTurnover(
    useMemo(
      () =>
        commodityOptions({
          commodity: optCommodity,
          strike: opt.strike,
          buy: opt.buy,
          sell: opt.sell,
          qty: opt.qty,
          exchange: opt.exchange,
        }),
      [optCommodity, opt],
    ),
  );

  // Picking a commodity loads its sample prices, as the published calculator does.
  const pickFutures = (commodity: Commodity, exchange = fut.exchange) => {
    updateFut({ exchange, name: commodity.name, buy: commodity.bp ?? "", sell: commodity.sp ?? "" });
    setInfo(infoOf(commodity));
  };
  const pickOptions = (commodity: Commodity, exchange = opt.exchange) => {
    updateOpt({
      exchange,
      name: commodity.name,
      buy: commodity.bp ?? "",
      sell: commodity.sp ?? "",
      strike: commodity.srp ?? "",
    });
    setStrikeStepped(true);
    setInfo(infoOf(commodity));
  };

  return (
    <div className="grid gap-5 md:grid-cols-2 xl:grid-cols-4">
      <ChargeSlip
        title="Futures"
        sheet={futSheet}
        lines={COMMODITY_LINES}
        onAddToNote={() => onAdd("futures", futCommodity, fut, futSheet)}
      >
        <div className="space-y-1.5">
          <Label className="text-xs font-normal text-muted-foreground">Commodity</Label>
          <CommodityPicker
            list={futList}
            value={futCommodity.name}
            onChange={(name) => pickFutures(futList.find((c) => c.name === name)!)}
          />
        </div>
        <div className={TRADE_GRID}>
          <NumberField label="Buy" title="Buy" value={fut.buy} onChange={(buy) => updateFut({ buy })} />
          <NumberField label="Sell" title="Sell" value={fut.sell} onChange={(sell) => updateFut({ sell })} />
          <NumberField label="Quantity" title="Quantity" value={fut.qty} onChange={(qty) => updateFut({ qty })} />
        </div>
        <ExchangeChoice<CommodityExchange>
          label="Commodity futures exchange"
          value={fut.exchange}
          options={COMMODITY_EXCHANGES}
          onChange={(exchange) => pickFutures(futuresCommodities(exchange)[0], exchange)}
        />
      </ChargeSlip>

      <ChargeSlip
        title="Options"
        sheet={optSheet}
        lines={COMMODITY_LINES}
        onAddToNote={() => onAdd("options", optCommodity, opt, optSheet)}
      >
        <div className="grid grid-cols-2 gap-2">
          <div className="min-w-0 space-y-1.5">
            <Label className="text-xs font-normal text-muted-foreground">Commodity</Label>
            <CommodityPicker
              list={optList}
              value={optCommodity.name}
              onChange={(name) => pickOptions(optList.find((c) => c.name === name)!)}
            />
          </div>
          <NumberField
            label="Strike price"
            title="Strike Price"
            value={opt.strike}
            step={strikeStepped ? optCommodity.step : undefined}
            onChange={(strike) => updateOpt({ strike })}
          />
        </div>
        <div className={TRADE_GRID}>
          <NumberField label="Buy" title="Buy Premium" value={opt.buy} onChange={(buy) => updateOpt({ buy })} />
          <NumberField label="Sell" title="Sell Premium" value={opt.sell} onChange={(sell) => updateOpt({ sell })} />
          <NumberField label="Quantity" title="Quantity" value={opt.qty} onChange={(qty) => updateOpt({ qty })} />
        </div>
        <ExchangeChoice<CommodityExchange>
          label="Commodity options exchange"
          value={opt.exchange}
          options={COMMODITY_EXCHANGES}
          onChange={(exchange) => pickOptions(optionCommodities(exchange)[0], exchange)}
        />
      </ChargeSlip>

      <section
        aria-labelledby="commodity-info"
        className="flex flex-col justify-between gap-6 rounded-xl border bg-card p-5 md:col-span-2 xl:self-start"
      >
        <div>
          <h3 id="commodity-info" className="text-sm text-muted-foreground">
            Profit/Loss made for every ₹ 1 change in{" "}
            <span className="block text-base font-semibold text-foreground">{info.name}</span>
          </h3>
          <p className="mt-3 text-4xl font-semibold tabular-nums">₹ {info.value}</p>
          <dl className="mt-5 grid grid-cols-2 gap-4 border-t pt-4 text-sm">
            <div>
              <dt className="text-xs text-muted-foreground">Base value</dt>
              <dd className="mt-0.5 font-medium">{info.base ?? ""}</dd>
            </div>
            <div>
              <dt className="text-xs text-muted-foreground">Trading unit</dt>
              <dd className="mt-0.5 font-medium">{info.unit ?? ""}</dd>
            </div>
          </dl>
        </div>
        <ul className="space-y-1 text-xs text-muted-foreground">
          {COMMODITY_GLOSSARY.map((line) => (
            <li key={line}>{line}</li>
          ))}
        </ul>
      </section>
    </div>
  );
}

/** An options card shows the last complete turnover while its inputs are incomplete, as brokerage.js does. */
function useKeptTurnover(sheet: ChargeSheet): ChargeSheet {
  const [last, setLast] = useState<ChargeSheet | null>(null);
  if (!sheet.empty && sheet !== last) setLast(sheet);
  return keepTurnover(sheet, sheet.empty ? last : null);
}
