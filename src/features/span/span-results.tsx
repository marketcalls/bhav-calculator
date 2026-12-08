import { useRef, type ReactNode } from "react";

import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCell, TableFooter, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { contractName, type SpanRow } from "@/lib/span-portfolio";
import {
  numberFormat,
  PRODUCT_NAME,
  qtyLabel,
  rupees,
  strikeLabel,
  TIPS,
  type Tally,
} from "@/lib/span";
import { cn } from "@/lib/utils";
import { Tip } from "./listbox";

/* Combined margin requirements */

interface SpanTallyProps {
  tally: Tally;
  count: number;
  calculating: boolean;
  /** The combined figures are there; false when the last calculation of the portfolio failed. */
  priced: boolean;
}

/** Zerodha's tally box. Spread benefit, premium receivable and margin benefit show only above zero. */
export function SpanTally({ tally, count, calculating, priced }: SpanTallyProps) {
  return (
    <section
      aria-labelledby="span-tally-title"
      aria-busy={calculating}
      className="flex flex-col rounded-xl border bg-card shadow-[0_1px_0_var(--border)]"
    >
      <div className="px-5 pt-5">
        <h2 id="span-tally-title" className="text-base font-semibold">
          Combined margin requirements
        </h2>
        <p className="mt-0.5 text-xs text-muted-foreground" aria-live="polite">
          {calculating
            ? "Calculating"
            : count === 0
              ? "Add a contract to see the margin."
              : !priced
                ? "The combined margin could not be calculated."
                : `For ${count === 1 ? "1 contract" : `${count} contracts`} together.`}
        </p>
      </div>

      <dl className="flex-1 px-5 pt-3 pb-2 text-sm">
        <TallyLine label="Span" value={rupees(tally.span)} />
        <TallyLine label="Exposure margin" value={rupees(tally.exposure)} />
        {tally.spread != null ? (
          <TallyLine label={<Tip text={TIPS.spread}>Spread benefit</Tip>} value={rupees(tally.spread)} />
        ) : null}
        {tally.premium != null ? (
          <TallyLine label={<Tip text={TIPS.premium}>Premium receivable</Tip>} value={rupees(tally.premium)} />
        ) : null}
      </dl>

      <div className="mx-5 border-t-2 border-double border-border py-3">
        <div className="flex items-baseline justify-between gap-3">
          <span className="text-sm font-medium">
            <Tip text={TIPS.total}>Total margin</Tip>
          </span>
          <span className="text-2xl font-semibold tabular-nums" data-value="total" aria-live="polite">
            {rupees(tally.total)}
          </span>
        </div>
        <p className="mt-1 text-xs text-muted-foreground">{TIPS.totalFormula}</p>
      </div>

      {tally.benefit != null ? (
        <div className="mx-5 mb-5 flex items-baseline justify-between gap-3 rounded-lg bg-gain/10 px-3 py-2 text-sm">
          <span className="font-medium text-gain">Margin benefit</span>
          <span className="font-semibold text-gain tabular-nums" data-value="benefit">
            {rupees(tally.benefit)}
          </span>
        </div>
      ) : (
        <div className="pb-2" />
      )}
    </section>
  );
}

function TallyLine({ label, value }: { label: ReactNode; value: string }) {
  return (
    <div className="flex items-baseline justify-between gap-3 py-1">
      <dt className="text-foreground/80">{label}</dt>
      <dd className="text-right tabular-nums">{value}</dd>
    </div>
  );
}

/* Positions table */

interface SpanTableProps {
  rows: SpanRow[];
  rowsTotal: number;
  onRemove: (id: number) => void;
}

/** One leg as words, for the remove button of its row. */
const describe = (row: SpanRow) => `${contractName(row.leg)}, ${row.leg.trade} ${row.leg.qty}`;

/** Zerodha's table: each row keeps the margin of its leg on its own, as it was when added. */
export function SpanTable({ rows, rowsTotal, onRemove }: SpanTableProps) {
  const sectionRef = useRef<HTMLElement>(null);
  const headingRef = useRef<HTMLHeadingElement>(null);

  // A removed row takes its button along; focus moves to the row that takes its place.
  const remove = (id: number, index: number) => {
    onRemove(id);
    requestAnimationFrame(() => {
      const buttons = sectionRef.current?.querySelectorAll<HTMLButtonElement>("[data-remove]");
      const next = buttons && buttons.length > 0 ? buttons[Math.min(index, buttons.length - 1)] : null;
      (next ?? headingRef.current)?.focus();
    });
  };

  return (
    <section ref={sectionRef} aria-labelledby="span-table-title" className="rounded-xl border bg-card">
      <div className="flex flex-wrap items-baseline justify-between gap-x-6 gap-y-1 border-b px-5 py-4">
        <h2 id="span-table-title" ref={headingRef} tabIndex={-1} className="text-base font-semibold outline-none">
          Contracts
        </h2>
        <p className="text-xs text-muted-foreground">
          Initial margin, exposure and total of each contract on its own, as calculated when it was added.
        </p>
      </div>

      {rows.length === 0 ? (
        <p className="px-5 py-10 text-center text-sm text-muted-foreground">
          No contracts yet. Add one above and its margin appears here.
        </p>
      ) : (
        <Table>
          <TableHeader>
            <TableRow className="hover:bg-transparent">
              <TableHead className="pl-5">Exchange</TableHead>
              <TableHead>Contract</TableHead>
              <TableHead>Product</TableHead>
              <TableHead className="text-right">Strike</TableHead>
              <TableHead className="text-right">Qty</TableHead>
              <TableHead className="text-right">
                <Tip text={TIPS.initialMargin}>Initial margin</Tip>
              </TableHead>
              <TableHead className="text-right">Exposure</TableHead>
              <TableHead className="pr-5 text-right">Total</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody className="tabular-nums">
            {rows.map((row, index) => (
              <TableRow key={row.id}>
                <TableCell className="pl-5">
                  <span className="mr-2">{row.leg.exchange}</span>
                  <Button
                    type="button"
                    variant="ghost"
                    size="xs"
                    data-remove
                    aria-label={`Remove ${describe(row)}`}
                    onClick={() => remove(row.id, index)}
                    className="text-muted-foreground hover:text-loss"
                  >
                    Remove
                  </Button>
                </TableCell>
                <TableCell>
                  <span className="font-medium">{row.leg.scrip}</span>
                  <span className="ml-2 text-xs text-muted-foreground">{row.expiry}</span>
                </TableCell>
                <TableCell>{PRODUCT_NAME[row.leg.product]}</TableCell>
                <TableCell className="text-right">{strikeLabel(row.leg)}</TableCell>
                <TableCell className="text-right">{qtyLabel(row.leg)}</TableCell>
                <MoneyCell value={row.margin?.span} />
                <MoneyCell value={row.margin?.exposure} />
                <MoneyCell value={row.margin?.total} className="pr-5 font-medium" />
              </TableRow>
            ))}
          </TableBody>
          <TableFooter>
            <TableRow className="hover:bg-transparent">
              <TableCell colSpan={7} className="text-right">
                Total
              </TableCell>
              <TableCell className="pr-5 text-right font-semibold tabular-nums" data-value="rows-total">
                {numberFormat(rowsTotal)}
              </TableCell>
            </TableRow>
          </TableFooter>
        </Table>
      )}
    </section>
  );
}

function MoneyCell({ value, className }: { value: number | undefined; className?: string }) {
  return (
    <TableCell className={cn("text-right", className)}>
      {value == null ? (
        <span role="status" aria-label="Calculating" className="inline-block h-3 w-14 animate-pulse rounded bg-muted align-middle" />
      ) : (
        numberFormat(value)
      )}
    </TableCell>
  );
}
