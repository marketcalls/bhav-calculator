import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import {
  SEGMENT_LABEL,
  summarizeCommodityNote,
  summarizeEquityNote,
  type CommodityNoteEntry,
  type EquityNoteEntry,
  type NoteSummary,
} from "./contract-note";
import { display } from "./engine";

interface NoteDialogProps<T> {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  entries: T[];
  onClear: () => void;
}

function Totals({ summary }: { summary: NoteSummary }) {
  return (
    <dl className="grid grid-cols-3 gap-4 rounded-lg border bg-card px-4 py-3">
      <div>
        <dt className="text-xs text-muted-foreground">Total gross profit</dt>
        <dd className="mt-0.5 text-base font-medium tabular-nums" data-value="gross">
          {display(summary.gross)}
        </dd>
      </div>
      <div>
        <dt className="text-xs text-muted-foreground">Total charges</dt>
        <dd className="mt-0.5 text-base font-medium tabular-nums" data-value="charges">
          {summary.charges}
        </dd>
      </div>
      <div>
        <dt className="text-xs text-muted-foreground">Net P&amp;L</dt>
        <dd className="mt-0.5 text-base font-semibold tabular-nums" data-value="net">
          {summary.net}
        </dd>
      </div>
    </dl>
  );
}

function Breakdown({ items }: { items: [string, string][] }) {
  return (
    <section aria-label="Charges breakdown">
      <h3 className="text-sm font-semibold">Charges breakdown</h3>
      <dl className="mt-2 columns-2 gap-x-8 sm:columns-3">
        {items.map(([label, value]) => (
          <div
            key={label}
            className="flex break-inside-avoid items-baseline justify-between gap-3 border-b border-border/70 py-1.5"
          >
            <dt className="text-foreground/80">{label}</dt>
            <dd className="tabular-nums">{value}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

function Footer({ onClear }: { onClear: () => void }) {
  return (
    <DialogFooter>
      <Button variant="ghost" className="sm:mr-auto" onClick={onClear}>
        Clear contract note
      </Button>
      <DialogClose asChild>
        <Button variant="outline">Close</Button>
      </DialogClose>
    </DialogFooter>
  );
}

const number = "text-right tabular-nums";

export function EquityNoteDialog({ open, onOpenChange, entries, onClear }: NoteDialogProps<EquityNoteEntry>) {
  const summary = summarizeEquityNote(entries);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent showCloseButton={false} className="gap-5 sm:max-w-3xl">
        <DialogHeader>
          <DialogTitle className="text-lg font-semibold">Sample contract note</DialogTitle>
          <DialogDescription>Equity &amp; Currency</DialogDescription>
        </DialogHeader>

        <Table containerClassName="max-h-[40vh] rounded-lg border">
          <TableHeader className="sticky top-0 bg-popover">
            <TableRow>
              <TableHead className="w-10">#</TableHead>
              <TableHead>Exchange</TableHead>
              <TableHead>
                <span className="sr-only">Exchange name</span>
              </TableHead>
              <TableHead className={number}>Buy Price</TableHead>
              <TableHead className={number}>Sell Price</TableHead>
              <TableHead className={number}>Qty</TableHead>
              <TableHead className={number}>Gross profit</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {entries.map((entry) => (
              <TableRow key={entry.id}>
                <TableCell className="text-muted-foreground tabular-nums">{entry.id}</TableCell>
                <TableCell>{SEGMENT_LABEL[entry.segment]}</TableCell>
                <TableCell>{entry.exchange}</TableCell>
                <TableCell className={number}>{display(entry.bp)}</TableCell>
                <TableCell className={number}>{display(entry.sp)}</TableCell>
                <TableCell className={number}>{display(entry.qty)}</TableCell>
                <TableCell className={number}>{entry.gross}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>

        <Totals summary={summary} />
        <Breakdown
          items={[
            ["Brokerage", summary.brokerage],
            ["STT", summary.stt],
            ["Exchange txn charge", summary.etc],
            ["GST", summary.stax],
            ["Stamp duty", summary.stamp],
            ["SEBI charges", summary.sebi],
          ]}
        />
        <Footer onClear={onClear} />
      </DialogContent>
    </Dialog>
  );
}

export function CommodityNoteDialog({ open, onOpenChange, entries, onClear }: NoteDialogProps<CommodityNoteEntry>) {
  const summary = summarizeCommodityNote(entries);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent showCloseButton={false} className="gap-5 sm:max-w-3xl">
        <DialogHeader>
          <DialogTitle className="text-lg font-semibold">Sample contract note</DialogTitle>
          <DialogDescription>Commodity</DialogDescription>
        </DialogHeader>

        <Table containerClassName="max-h-[40vh] rounded-lg border">
          <TableHeader className="sticky top-0 bg-popover">
            <TableRow>
              <TableHead className="w-10">#</TableHead>
              <TableHead>
                <span className="sr-only">Contract</span>
              </TableHead>
              <TableHead className={number}>Buy Price</TableHead>
              <TableHead className={number}>Sell Price</TableHead>
              <TableHead className={number}>Qty</TableHead>
              <TableHead className={number}>Profit</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {entries.map((entry) => (
              <TableRow key={entry.id}>
                <TableCell className="text-muted-foreground tabular-nums">{entry.id}</TableCell>
                <TableCell>{entry.label}</TableCell>
                <TableCell className={number}>{display(entry.bp)}</TableCell>
                <TableCell className={number}>{display(entry.sp)}</TableCell>
                <TableCell className={number}>{display(entry.qty)}</TableCell>
                <TableCell className={number}>{entry.gross}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>

        <Totals summary={summary} />
        <Breakdown
          items={[
            ["Brokerage", summary.brokerage],
            ["CTT", summary.stt],
            ["Exchange txn charge", summary.etc],
            ["Stamp duty", summary.stamp],
            ["SEBI charges", summary.sebi],
            ["GST", summary.stax],
          ]}
        />
        <Footer onClear={onClear} />
      </DialogContent>
    </Dialog>
  );
}
