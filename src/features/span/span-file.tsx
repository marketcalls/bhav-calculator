import { useEffect, useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { openNseReports, type FileDrag, type SpanFile } from "@/hooks/use-span";
import { longDate } from "@/lib/dates";
import { formatCount } from "@/lib/format";
import { fileNameOf, isFallbackSource, isSpanPath, NSE_REPORTS_URL, SOURCE_LABEL, type Source } from "@/lib/span";
import { cn } from "@/lib/utils";

/** A date from the backend as "Mon, 7 Dec 2026", or the text itself if it is not a date. */
function dayLabel(iso: string): string {
  try {
    return longDate(iso);
  } catch {
    return iso;
  }
}

/** "2026-12-07 18:17" as "7 Dec 2026, 18:17". */
function createdLabel(createdAt: string): string {
  const match = /^(\d{4}-\d{2}-\d{2})[ T](\d{2}:\d{2})/.exec(createdAt);
  if (!match) return createdAt;
  return `${dayLabel(match[1]).replace(/^\w+, /, "")}, ${match[2]}`;
}

/** What the dragged files would do if dropped now. */
function dragMessage(drag: FileDrag, replacing: boolean): { text: string; ok: boolean } {
  const usable = drag.paths.find(isSpanPath);
  if (usable) return { text: `${replacing ? "Drop to replace the file with" : "Drop to load"} ${fileNameOf(usable)}`, ok: true };
  if (drag.paths.length > 0) {
    return { text: `${fileNameOf(drag.paths[0])} is not a .zip or .spn file`, ok: false };
  }
  return { text: replacing ? "Drop the SPAN file to replace the loaded one" : "Drop the SPAN file to load it", ok: true };
}

/** Seconds since `running` turned true, for the loading line. */
function useElapsed(running: boolean): number {
  const [elapsed, setElapsed] = useState(0);
  useEffect(() => {
    if (!running) return;
    const start = performance.now();
    setElapsed(0);
    const timer = window.setInterval(() => setElapsed((performance.now() - start) / 1000), 200);
    return () => window.clearInterval(timer);
  }, [running]);
  return elapsed;
}

function LoadingLine({ name, className }: { name: string; className?: string }) {
  const elapsed = useElapsed(true);
  return (
    <div className={cn("space-y-1.5", className)} role="status" aria-live="polite">
      <div className="flex justify-between gap-3 text-xs">
        <span className="min-w-0 truncate">Reading {name}</span>
        <span className="shrink-0 text-muted-foreground tabular-nums">{elapsed.toFixed(1)} s</span>
      </div>
      <div className="h-1.5 overflow-hidden rounded-full bg-muted" aria-hidden>
        <div className="h-full w-full animate-pulse rounded-full bg-primary/70" />
      </div>
      <p className="text-xs text-muted-foreground">Parsing the SPAN file takes a second or two.</p>
    </div>
  );
}

function ReportsLink({ className }: { className?: string }) {
  return (
    <Button
      type="button"
      variant="link"
      title={NSE_REPORTS_URL}
      onClick={openNseReports}
      className={cn("h-auto p-0 text-sm", className)}
    >
      NSE daily reports (derivatives)
    </Button>
  );
}

interface SpanFilePanelProps {
  file: SpanFile;
  drag: FileDrag;
}

/** The empty state before any SPAN file, or a strip describing the loaded one. */
export function SpanFilePanel({ file, drag }: SpanFilePanelProps) {
  const { checking, status, loadingName, error } = file;

  if (status == null && checking && !loadingName) {
    return (
      <section aria-label="SPAN file" className="rounded-xl border bg-card p-5">
        <p className="text-sm font-medium" role="status">
          Looking for a stored SPAN file
        </p>
        <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-muted" aria-hidden>
          <div className="h-full w-full animate-pulse rounded-full bg-primary/50" />
        </div>
      </section>
    );
  }

  if (status == null) {
    const hint = drag.over ? dragMessage(drag, false) : null;
    return (
      <section
        aria-labelledby="span-empty-title"
        className={cn(
          "rounded-xl border-2 border-dashed bg-card/60 px-6 py-12 text-center transition-colors",
          drag.over && (hint?.ok ? "border-primary bg-accent/70" : "border-loss bg-loss/5"),
        )}
      >
        <h2 id="span-empty-title" className="text-lg font-semibold">
          Upload the SPAN file from NSE's daily reports
        </h2>
        <p className="mx-auto mt-2 max-w-[62ch] text-sm text-muted-foreground">
          NSE publishes the SPAN risk parameter file for derivatives after every trading day, named like
          nsccl.20261207.s.zip. Drop the .zip, or the .spn inside it, on this window or choose it below. Lot sizes
          and ELM rates are fetched from NSE for you.
        </p>

        <div className="mt-6 flex flex-wrap items-center justify-center gap-x-5 gap-y-3">
          <Button size="lg" className="h-10 px-5" onClick={() => void file.pick()} disabled={loadingName != null}>
            Upload SPAN file
          </Button>
          <ReportsLink />
        </div>
        <p className="mt-3 text-xs text-muted-foreground">Accepted types: .zip and .spn</p>

        {hint ? (
          <p className={cn("mt-4 text-sm font-medium", hint.ok ? "text-primary" : "text-loss")} aria-live="polite">
            {hint.text}
          </p>
        ) : null}
        {loadingName ? <LoadingLine name={loadingName} className="mx-auto mt-6 max-w-md text-left" /> : null}
        {error && !loadingName ? (
          <p role="alert" className="mx-auto mt-4 max-w-[62ch] text-sm text-loss">
            {error}
          </p>
        ) : null}
      </section>
    );
  }

  const hint = drag.over ? dragMessage(drag, true) : null;
  const sources: { label: string; source: Source }[] = [
    { label: "Lot sizes", source: status.lotSizes },
    { label: "ELM rates", source: status.elm },
    { label: "Underlying prices", source: status.prices },
  ];

  return (
    <section
      aria-labelledby="span-file-title"
      className={cn(
        "relative rounded-xl border bg-card p-5 shadow-[0_1px_0_var(--border)] transition-colors",
        drag.over && (hint?.ok ? "border-primary ring-2 ring-primary/40" : "border-loss ring-2 ring-loss/30"),
      )}
    >
      <div className="flex flex-wrap items-start justify-between gap-x-10 gap-y-4">
        <div className="min-w-0 space-y-1">
          <p className="text-xs text-muted-foreground">SPAN file</p>
          <h2 id="span-file-title" className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 text-base font-semibold">
            <span className="min-w-0 truncate" title={status.fileName}>
              {status.fileName}
            </span>
            <Badge variant="secondary">{status.isSettlement ? "Settlement file" : "Intraday file"}</Badge>
          </h2>
          <p className="text-sm text-muted-foreground">
            Business date {dayLabel(status.businessDate)}
            {status.createdAt ? `, created ${createdLabel(status.createdAt)}` : ""}.{" "}
            <span className="tabular-nums">
              {formatCount(status.underlyings)} underlyings, {formatCount(status.contracts)} contracts.
            </span>
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-x-8 gap-y-3">
          <div>
            <p className="text-xs text-muted-foreground">Margins for</p>
            <p className="text-lg font-semibold">{dayLabel(status.tradeDate)}</p>
          </div>
          <div className="flex flex-col items-start gap-1.5">
            <Button variant="outline" size="sm" onClick={() => void file.pick()} disabled={loadingName != null}>
              Replace file
            </Button>
            <ReportsLink className="text-xs" />
          </div>
        </div>
      </div>

      <dl className="mt-4 grid gap-x-8 gap-y-2 border-t pt-3 text-sm md:grid-cols-3">
        {sources.map(({ label, source }) => (
          <div key={label} className="min-w-0">
            <dt className="text-xs text-muted-foreground">{label}</dt>
            <dd className="mt-0.5">
              <span className={cn("font-medium", isFallbackSource(source) && "text-awaiting")}>
                {SOURCE_LABEL[source.kind] ?? source.kind}
              </span>
              {source.detail ? <span className="text-muted-foreground">: {source.detail}</span> : null}
            </dd>
          </div>
        ))}
      </dl>

      {status.warnings.length > 0 ? (
        <ul
          aria-label="Warnings"
          className="mt-4 space-y-1 rounded-lg border border-awaiting/40 bg-awaiting/10 px-3 py-2 text-sm"
        >
          {status.warnings.map((warning, index) => (
            <li key={`${index}-${warning}`}>{warning}</li>
          ))}
        </ul>
      ) : null}

      {loadingName ? <LoadingLine name={loadingName} className="mt-4 border-t pt-3" /> : null}
      {error && !loadingName ? (
        <p role="alert" className="mt-4 text-sm text-loss">
          {error}
        </p>
      ) : null}

      {hint ? (
        <div className="pointer-events-none absolute inset-0 flex items-center justify-center rounded-xl bg-card/90 px-6 text-center">
          <p className={cn("text-base font-medium", hint.ok ? "text-primary" : "text-loss")} aria-live="polite">
            {hint.text}
          </p>
        </div>
      ) : null}
    </section>
  );
}
