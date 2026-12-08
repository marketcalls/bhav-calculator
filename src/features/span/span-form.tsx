import { useEffect, useId, useMemo, useRef, useState, type FormEvent, type ReactNode } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { formatCount } from "@/lib/format";
import {
  expiryLabel,
  fallbackSymbol,
  OPTION_TYPE_NAME,
  PRODUCT_NAME,
  symbolsFor,
  validateEntry,
  type EntryField,
  type OptionType,
  type Product,
  type SpanLeg,
  type SpanSymbol,
  type Trade,
} from "@/lib/span";
import { cn } from "@/lib/utils";
import { StrikeInput } from "./strike-input";
import { SymbolPicker } from "./symbol-picker";

interface SpanFormProps {
  exchange: string;
  symbols: SpanSymbol[];
  strikes: (key: string, optionType: OptionType) => Promise<number[]>;
  /** Legs already in the table, for the duplicate check. */
  existing: SpanLeg[];
  /** Adds a leg; `expiry` is the expiry as the catalogue label shows it. */
  onAdd: (leg: SpanLeg, expiry: string) => Promise<boolean>;
  onReset: () => void;
}

interface FieldError {
  field: EntryField;
  message: string;
}

type StrikeState = { id: string; strikes: number[]; status: "loading" | "ready" | "failed" };

/** The first contract of the list for a product: Zerodha selects the first entry. */
function firstFor(symbols: SpanSymbol[], product: Product): SpanSymbol | undefined {
  return symbolsFor(symbols, product)[0];
}

/** Zerodha's entry form: exchange, product, symbol, option type and strike for options, quantity, side. */
export function SpanForm({ exchange, symbols, strikes, existing, onAdd, onReset }: SpanFormProps) {
  const [product, setProduct] = useState<Product>("FUT");
  const [key, setKey] = useState("");
  const [optionType, setOptionType] = useState<OptionType>("CE");
  const [strike, setStrike] = useState("");
  const [qty, setQty] = useState("");
  const [trade, setTrade] = useState<Trade>("buy");
  const [error, setError] = useState<FieldError | null>(null);
  const [strikeState, setStrikeState] = useState<StrikeState | null>(null);

  const ids = {
    exchange: useId(),
    product: useId(),
    symbol: useId(),
    optionType: useId(),
    strike: useId(),
    qty: useId(),
    trade: useId(),
    error: useId(),
    strikeHint: useId(),
    lotHint: useId(),
  };
  const symbolRef = useRef<HTMLButtonElement>(null);
  const strikeRef = useRef<HTMLInputElement>(null);
  const qtyRef = useRef<HTMLInputElement>(null);
  // The underlying of the contract chosen last. A new file may no longer have that contract (a weekly
  // that expired), so it is remembered here rather than looked up in the new list.
  const underlyingRef = useRef<string | null>(null);

  const available = useMemo(() => symbolsFor(symbols, product), [symbols, product]);
  const selected = available.find((symbol) => symbol.key === key) ?? null;

  const clearError = (field: EntryField) => setError((current) => (current?.field === field ? null : current));

  useEffect(() => {
    if (selected) underlyingRef.current = selected.underlying;
  }, [selected]);

  // Keep a valid contract chosen: the first one at the start, and after a product switch or a new
  // file the nearest contract of the same underlying. Choosing a contract sets the lot size as quantity.
  useEffect(() => {
    if (available.some((symbol) => symbol.key === key)) return;
    const next = fallbackSymbol(available, underlyingRef.current);
    setKey(next?.key ?? "");
    if (next) {
      setQty(String(next.lot));
      setError((current) => (current?.field === "qty" ? null : current));
    }
  }, [available, key]);

  // Strikes on offer for the chosen option contract. `symbols` changes with every new file.
  useEffect(() => {
    if (product !== "OPT" || !key) return;
    const id = `${key}|${optionType}`;
    let stale = false;
    setStrikeState({ id, strikes: [], status: "loading" });
    strikes(key, optionType)
      .then((list) => !stale && setStrikeState({ id, strikes: list, status: "ready" }))
      .catch(() => !stale && setStrikeState({ id, strikes: [], status: "failed" }));
    return () => {
      stale = true;
    };
  }, [product, key, optionType, strikes, symbols]);

  const chooseSymbol = (next: string) => {
    const symbol = available.find((s) => s.key === next);
    setKey(next);
    clearError("symbol");
    if (symbol) {
      // The lot size replaces whatever was typed, so a message about the old quantity goes too.
      setQty(String(symbol.lot));
      clearError("qty");
    }
  };

  const focusField = (field: EntryField) => {
    if (field === "symbol") symbolRef.current?.focus();
    else {
      const input = field === "qty" ? qtyRef.current : strikeRef.current;
      input?.focus();
      input?.select();
    }
  };

  const submit = (event: FormEvent) => {
    event.preventDefault();
    const result = validateEntry(
      { product, scrip: selected?.key ?? "", optionType, strike, qty, trade },
      selected?.lot ?? 0,
      existing,
    );
    // Like Zerodha, the field shows the quantity as it was read: whole lots, a negative one as a sell.
    if (result.qty != null) setQty(String(result.qty));
    if (result.trade) setTrade(result.trade);

    if (!result.ok) {
      if (result.field) {
        setError({ field: result.field, message: result.message });
        focusField(result.field);
      } else {
        setError(null);
        toast.error(result.message);
      }
      return;
    }
    setError(null);
    void onAdd(result.leg, selected ? expiryLabel(selected) : "");
  };

  const reset = () => {
    const first = firstFor(symbols, "FUT");
    setProduct("FUT");
    setKey(first?.key ?? "");
    setQty(first ? String(first.lot) : "");
    setOptionType("CE");
    setStrike("");
    setTrade("buy");
    setError(null);
    onReset();
  };

  const strikeInfo =
    strikeState && strikeState.id === `${key}|${optionType}` ? strikeState : { strikes: [], status: "loading" as const };
  const strikeHint =
    strikeInfo.status === "loading"
      ? "Loading strikes"
      : strikeInfo.status === "failed"
        ? "Strikes could not be loaded"
        : strikeInfo.strikes.length === 0
          ? "No strikes in the SPAN file"
          : `${formatCount(strikeInfo.strikes.length)} strikes`;

  const errorFor = (field: EntryField) =>
    error?.field === field ? (
      <p id={ids.error} role="alert" className="text-xs text-loss">
        {error.message}
      </p>
    ) : null;
  const describedBy = (field: EntryField, ...extra: string[]) =>
    [error?.field === field ? ids.error : null, ...extra].filter(Boolean).join(" ") || undefined;

  return (
    <section aria-labelledby="span-form-title" className="rounded-xl border bg-card p-5 shadow-[0_1px_0_var(--border)]">
      <h2 id="span-form-title" className="text-base font-semibold">
        Add a contract
      </h2>
      <p className="mt-0.5 text-sm text-muted-foreground">
        Quantity is in units and rounds up to whole lots. A negative quantity is a sell.
      </p>

      <form onSubmit={submit} noValidate className="mt-4 grid gap-x-5 gap-y-4 sm:grid-cols-2">
        <Field label="Exchange" htmlFor={ids.exchange}>
          <Input
            id={ids.exchange}
            value={exchange}
            readOnly
            title="An NSE SPAN file holds NFO contracts only"
            className="h-9 bg-muted/50 text-muted-foreground"
          />
        </Field>

        <Field label="Product" labelId={ids.product}>
          <Choice<Product>
            labelledBy={ids.product}
            value={product}
            onChange={(next) => {
              setProduct(next);
              clearError("strike");
            }}
            options={[
              { value: "FUT", label: PRODUCT_NAME.FUT },
              { value: "OPT", label: PRODUCT_NAME.OPT },
            ]}
          />
        </Field>

        <Field label="Symbol" htmlFor={ids.symbol} className="sm:col-span-2">
          <SymbolPicker
            id={ids.symbol}
            triggerRef={symbolRef}
            symbols={available}
            value={key}
            onChange={chooseSymbol}
            invalid={error?.field === "symbol"}
            describedBy={describedBy("symbol")}
            disabled={available.length === 0}
          />
          {errorFor("symbol")}
        </Field>

        {product === "OPT" ? (
          <>
            <Field label="Option type" labelId={ids.optionType}>
              <Choice<OptionType>
                labelledBy={ids.optionType}
                value={optionType}
                onChange={setOptionType}
                options={[
                  { value: "CE", label: OPTION_TYPE_NAME.CE },
                  { value: "PE", label: OPTION_TYPE_NAME.PE },
                ]}
              />
            </Field>
            <Field
              label="Strike price"
              htmlFor={ids.strike}
              hint={
                <span id={ids.strikeHint} className="tabular-nums" aria-live="polite">
                  {strikeHint}
                </span>
              }
            >
              <StrikeInput
                id={ids.strike}
                inputRef={strikeRef}
                value={strike}
                onChange={(next) => {
                  setStrike(next);
                  clearError("strike");
                }}
                strikes={strikeInfo.strikes}
                invalid={error?.field === "strike"}
                describedBy={describedBy("strike", ids.strikeHint)}
              />
              {errorFor("strike")}
            </Field>
          </>
        ) : null}

        <Field
          label="Net quantity"
          htmlFor={ids.qty}
          hint={
            selected ? (
              <span id={ids.lotHint} className="tabular-nums">
                (Lot size {formatCount(selected.lot)})
              </span>
            ) : null
          }
        >
          <Input
            ref={qtyRef}
            id={ids.qty}
            type="text"
            inputMode="numeric"
            autoComplete="off"
            maxLength={7}
            value={qty}
            onChange={(event) => {
              setQty(event.target.value);
              clearError("qty");
            }}
            aria-invalid={error?.field === "qty" || undefined}
            aria-describedby={describedBy("qty", selected ? ids.lotHint : "")}
            className="h-9 bg-card tabular-nums"
          />
          {errorFor("qty")}
        </Field>

        <Field label="Buy or sell" labelId={ids.trade}>
          <Choice<Trade>
            labelledBy={ids.trade}
            value={trade}
            onChange={setTrade}
            options={[
              { value: "buy", label: "Buy" },
              { value: "sell", label: "Sell" },
            ]}
          />
        </Field>

        <div className="flex flex-wrap gap-2 pt-1 sm:col-span-2">
          <Button type="submit" size="lg" className="h-10 min-w-28 px-4" disabled={available.length === 0}>
            Add
          </Button>
          <Button type="button" variant="outline" size="lg" className="h-10 min-w-28 px-4" onClick={reset}>
            Reset
          </Button>
        </div>
      </form>
    </section>
  );
}

interface FieldProps {
  label: string;
  /** For a single control. */
  htmlFor?: string;
  /** For a group of radio buttons, which points at the label by id. */
  labelId?: string;
  hint?: ReactNode;
  className?: string;
  children: ReactNode;
}

function Field({ label, htmlFor, labelId, hint, className, children }: FieldProps) {
  return (
    <div className={cn("min-w-0 space-y-1.5", className)}>
      <div className="flex items-baseline justify-between gap-3">
        {htmlFor ? (
          <Label htmlFor={htmlFor} className="text-xs font-normal text-muted-foreground">
            {label}
          </Label>
        ) : (
          <span id={labelId} className="text-xs text-muted-foreground">
            {label}
          </span>
        )}
        {hint ? <span className="text-xs text-muted-foreground">{hint}</span> : null}
      </div>
      {children}
    </div>
  );
}

interface ChoiceProps<T extends string> {
  labelledBy: string;
  value: T;
  onChange: (value: T) => void;
  options: readonly { value: T; label: string }[];
}

/** Two choices as radio buttons, the app's way of showing a short select. */
function Choice<T extends string>({ labelledBy, value, onChange, options }: ChoiceProps<T>) {
  const id = useId();
  return (
    <RadioGroup
      aria-labelledby={labelledBy}
      value={value}
      onValueChange={(next) => onChange(next as T)}
      orientation="horizontal"
      className="flex h-9 items-center gap-6"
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
