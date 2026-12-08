import { useId, type ReactNode } from "react";

import { cn } from "cn";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { display, type ChargeSheet } from "./engine";

type SheetKey = Exclude<keyof ChargeSheet, "empty" | "notional">;

export type SlipLine = { kind: "value"; key: SheetKey; label: string } | { kind: "section"; label: string };

const value = (key: SheetKey, label: string): SlipLine => ({ kind: "value", key, label });
const section = (label: string): SlipLine => ({ kind: "section", label });

/** Row order and labels of each calculator, as on the published page. */
export const EQUITY_LINES: SlipLine[] = [
  value("turnover", "Turnover"),
  section("Zerodha charges"),
  value("brokerage", "Brokerage"),
  section("Statutory charges *"),
  value("stt", "STT total"),
  value("exchange", "Exchange txn charge"),
  value("gst", "GST"),
  value("sebi", "SEBI charges"),
  value("stamp", "Stamp duty"),
  value("total", "Total tax and charges"),
  value("breakeven", "Points to breakeven"),
];

export const CURRENCY_LINES: SlipLine[] = [
  value("turnover", "Turnover"),
  section("Zerodha charges"),
  value("brokerage", "Brokerage"),
  section("Statutory charges *"),
  value("exchange", "Exchange txn charge"),
  value("gst", "GST"),
  value("sebi", "SEBI charges"),
  value("stamp", "Stamp duty"),
  value("total", "Total tax and charges"),
  value("breakeven", "Points to breakeven"),
  value("pips", "Pips to breakeven"),
];

export const COMMODITY_LINES: SlipLine[] = [
  value("turnover", "Turnover"),
  section("Zerodha charges"),
  value("brokerage", "Brokerage"),
  section("Statutory charges *"),
  value("exchange", "Exchange charge"),
  value("gst", "GST"),
  value("stt", "CTT"),
  value("sebi", "SEBI charges"),
  value("stamp", "Stamp duty"),
  value("total", "Total tax and charges"),
  value("breakeven", "Points to breakeven"),
];

interface ChargeSlipProps {
  title: string;
  /** Inputs and exchange choice. */
  children: ReactNode;
  sheet: ChargeSheet;
  lines: SlipLine[];
  onAddToNote: () => void;
  className?: string;
}

/** One calculator: the trade on top, the charges it attracts below. */
export function ChargeSlip({ title, children, sheet, lines, onAddToNote, className }: ChargeSlipProps) {
  const titleId = useId();
  // The published calculator colours P&L green above zero and red otherwise.
  const pnlTone = sheet.empty
    ? "text-muted-foreground"
    : parseFloat(display(sheet.pnl)) > 0
      ? "text-gain"
      : "text-loss";

  return (
    <section
      aria-labelledby={titleId}
      className={cn("flex flex-col rounded-xl border bg-card shadow-[0_1px_0_var(--border)]", className)}
    >
      <div className="space-y-4 p-5 pb-4">
        <h3 id={titleId} className="text-base font-semibold">
          {title}
        </h3>
        {children}
      </div>

      <dl className="flex-1 border-t px-5 pt-3 pb-2 text-sm">
        {lines.map((line) =>
          line.kind === "section" ? (
            <div key={line.label} className="pt-3 pb-1 text-xs font-medium text-muted-foreground">
              {line.label}
            </div>
          ) : (
            <div
              key={line.key}
              className={cn(
                "flex items-baseline justify-between gap-3 py-1",
                line.key === "total" && "mt-2 border-t pt-2.5 font-semibold",
              )}
            >
              <dt className={cn(line.key !== "total" && "text-foreground/80")}>
                {line.label}
                {line.key === "turnover" && sheet.notional != null ? (
                  <span className="block text-xs text-muted-foreground">Notional turnover: {sheet.notional}</span>
                ) : null}
              </dt>
              <dd className="text-right tabular-nums" data-value={line.key}>
                {display(sheet[line.key])}
              </dd>
            </div>
          ),
        )}
      </dl>

      <div className="mx-5 flex items-baseline justify-between gap-3 border-t-2 border-double border-border py-3">
        <span className="text-sm font-medium">Net P&amp;L</span>
        <span className={cn("text-2xl font-semibold tabular-nums", pnlTone)} data-value="pnl">
          {display(sheet.pnl)}
        </span>
      </div>

      <div className="px-5 pb-5">
        <Button variant="outline" className="w-full" onClick={onAddToNote}>
          + Contract note
        </Button>
      </div>
    </section>
  );
}

interface NumberFieldProps {
  label: string;
  value: string;
  onChange: (value: string) => void;
  /** The original sets no step, so arrow keys snap to whole numbers. */
  step?: string;
  /** The original's hover title, such as "Buy Price". */
  title?: string;
}

/** A number input; the calculator reads its text exactly as a browser number field reports it. */
export function NumberField({ label, value, onChange, step, title }: NumberFieldProps) {
  const id = useId();
  return (
    <div className="min-w-0 space-y-1.5">
      <Label htmlFor={id} className="text-xs font-normal text-muted-foreground">
        {label}
      </Label>
      <Input
        id={id}
        type="number"
        inputMode="decimal"
        min="0"
        step={step}
        title={title}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        className="px-2 tabular-nums [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
      />
    </div>
  );
}

interface ExchangeChoiceProps<T extends string> {
  label: string;
  value: T;
  options: readonly { value: T; label: string }[];
  onChange: (value: T) => void;
}

export function ExchangeChoice<T extends string>({ label, value, options, onChange }: ExchangeChoiceProps<T>) {
  const id = useId();
  return (
    <RadioGroup
      aria-label={label}
      value={value}
      onValueChange={(next) => onChange(next as T)}
      orientation="horizontal"
      className="flex gap-5"
    >
      {options.map((option) => (
        <div key={option.value} className="flex items-center gap-2">
          <RadioGroupItem value={option.value} id={`${id}-${option.value}`} />
          <Label htmlFor={`${id}-${option.value}`} className="font-normal">
            {option.label}
          </Label>
        </div>
      ))}
    </RadioGroup>
  );
}

export const EQUITY_EXCHANGES = [
  { value: "NSE", label: "NSE" },
  { value: "BSE", label: "BSE" },
] as const;

export const COMMODITY_EXCHANGES = [
  { value: "mcx", label: "MCX" },
  { value: "nco", label: "NCO" },
] as const;
