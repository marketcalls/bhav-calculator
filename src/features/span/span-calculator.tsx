import { useCallback, useEffect, useMemo } from "react";

import { TooltipProvider } from "@/components/ui/tooltip";
import { useFileDrop, useSpanFile, useSpanPortfolio } from "@/hooks/use-span";
import { FOOTNOTE, isSpanPath, tally } from "@/lib/span";
import { SpanFilePanel } from "./span-file";
import { SpanForm } from "./span-form";
import { SpanTable, SpanTally } from "./span-results";

interface SpanCalculatorProps {
  /** The tab is showing; files dropped on the window are taken only then. */
  active: boolean;
}

/** The SPAN calculator tab: the SPAN file, Zerodha's entry form, the combined margin and the table. */
export function SpanCalculator({ active }: SpanCalculatorProps) {
  const file = useSpanFile();
  const portfolio = useSpanPortfolio();
  const { load, generation } = file;
  const { reprice } = portfolio;

  const onDrop = useCallback(
    (paths: string[]) => {
      if (paths.length === 0) return;
      // Several files: the first that can be a SPAN file, or the first one to explain why not.
      void load(paths.find(isSpanPath) ?? paths[0]);
    },
    [load],
  );
  const drag = useFileDrop(active, onDrop);

  // Another file was loaded: the rows are priced again with it.
  useEffect(() => {
    if (generation > 0) void reprice();
  }, [generation, reprice]);

  const figures = useMemo(
    () => tally(portfolio.rows.flatMap((row) => (row.margin ? [row.margin.total] : [])), portfolio.combined),
    [portfolio.rows, portfolio.combined],
  );
  const legs = useMemo(() => portfolio.rows.map((row) => row.leg), [portfolio.rows]);

  return (
    <TooltipProvider delayDuration={200}>
      <header className="border-b bg-card/70">
        <div className="mx-auto max-w-[1400px] px-8 pt-6 pb-5">
          <h1 className="text-2xl font-semibold tracking-tight">SPAN calculator</h1>
          <p className="mt-1 max-w-[80ch] text-sm text-muted-foreground">
            SPAN and exposure margin for a portfolio of NSE futures and options, worked out from NSE's SPAN file
            with the same rules as Zerodha's F&amp;O margin calculator.
          </p>
        </div>
      </header>

      <main className="mx-auto max-w-[1400px] space-y-6 px-8 py-7">
        <SpanFilePanel file={file} drag={drag} />

        {file.status ? (
          <>
            <div className="grid items-start gap-6 md:grid-cols-[minmax(0,1fr)_minmax(17rem,22rem)]">
              <SpanForm
                exchange={file.status.exchange}
                symbols={file.symbols}
                strikes={file.strikes}
                existing={legs}
                onAdd={portfolio.add}
                onReset={portfolio.reset}
              />
              <SpanTally
                tally={figures}
                count={portfolio.rows.length}
                calculating={portfolio.calculating}
                priced={portfolio.combined != null}
              />
            </div>
            <SpanTable rows={portfolio.rows} rowsTotal={figures.rowsTotal} onRemove={portfolio.remove} />
          </>
        ) : null}

        <p className="max-w-[110ch] text-xs text-muted-foreground">{FOOTNOTE}</p>
      </main>
    </TooltipProvider>
  );
}
