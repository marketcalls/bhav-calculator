import { useCallback, useRef, useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { CommodityNoteDialog, EquityNoteDialog } from "./contract-note-dialog";
import {
  commodityNoteEntry,
  equityNoteEntry,
  SEGMENT_LABEL,
  type CommodityNoteEntry,
  type EquityNoteEntry,
} from "./contract-note";
import { CommodityPane, CurrencyPane, EquityPane, type AddCommodityTrade, type AddEquityTrade } from "./segments";

type Segment = "equity" | "currency" | "commodity";
type NoteView = "equity" | "commodity" | null;

const FOOTNOTES = [
  "* Levied by the government and exchanges",
  "DP charges applicable on equity delivery sell transactions.",
  "Exchange transaction charges may vary depending on the category of the stock.",
];

export function BrokerageCalculator() {
  const [segment, setSegment] = useState<Segment>("equity");
  const [equityNote, setEquityNote] = useState<EquityNoteEntry[]>([]);
  const [commodityNote, setCommodityNote] = useState<CommodityNoteEntry[]>([]);
  const [noteView, setNoteView] = useState<NoteView>(null);
  // Row numbers keep counting until the note is cleared, like the published page.
  const equityCounter = useRef(0);
  const commodityCounter = useRef(0);

  const addEquity = useCallback<AddEquityTrade>((kind, input, sheet) => {
    const id = ++equityCounter.current;
    setEquityNote((rows) => [...rows, equityNoteEntry(id, kind, input, sheet)]);
    toast(`${SEGMENT_LABEL[kind]} added to the contract note`, {
      action: { label: "Open", onClick: () => setNoteView("equity") },
    });
  }, []);

  const addCommodity = useCallback<AddCommodityTrade>((kind, commodity, input, sheet) => {
    const id = ++commodityCounter.current;
    const entry = commodityNoteEntry(id, kind, commodity, input, sheet);
    setCommodityNote((rows) => [...rows, entry]);
    toast(`${entry.label} added to the contract note`, {
      action: { label: "Open", onClick: () => setNoteView("commodity") },
    });
  }, []);

  const total = equityNote.length + commodityNote.length;

  return (
    <>
      <header className="border-b bg-card/70">
        <div className="mx-auto flex max-w-[1400px] flex-wrap items-end justify-between gap-x-10 gap-y-4 px-8 pt-6 pb-5">
          <div className="min-w-0">
            <h1 className="text-2xl font-semibold tracking-tight">Brokerage calculator</h1>
            <p className="mt-1 max-w-[75ch] text-sm text-muted-foreground">
              Brokerage, statutory charges and net P&amp;L for one buy and one sell, at Zerodha's rates and with the
              same rounding as Zerodha's published calculator.
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
            <p className="text-sm text-muted-foreground" aria-live="polite">
              Sample contract note ({total === 0 ? "ECN" : total})
            </p>
            <Button
              variant="outline"
              size="sm"
              disabled={equityNote.length === 0}
              onClick={() => setNoteView("equity")}
            >
              Equity &amp; currency ({equityNote.length})
            </Button>
            <Button
              variant="outline"
              size="sm"
              disabled={commodityNote.length === 0}
              onClick={() => setNoteView("commodity")}
            >
              {commodityNote.length === 0 ? "Commodities (0)" : `Commodity (${commodityNote.length})`}
            </Button>
          </div>
        </div>
      </header>

      <main className="mx-auto max-w-[1400px] px-8 py-7">
        <Tabs value={segment} onValueChange={(value) => setSegment(value as Segment)} className="gap-5">
          <TabsList>
            <TabsTrigger value="equity" className="px-3">
              Equities - F&amp;O
            </TabsTrigger>
            <TabsTrigger value="currency" className="px-3">
              Currency
            </TabsTrigger>
            <TabsTrigger value="commodity" className="px-3">
              Commodities
            </TabsTrigger>
          </TabsList>

          {/* Every segment stays mounted so its inputs survive a tab switch. */}
          <TabsContent value="equity" forceMount className="text-base data-[state=inactive]:hidden">
            <EquityPane onAdd={addEquity} />
          </TabsContent>
          <TabsContent value="currency" forceMount className="text-base data-[state=inactive]:hidden">
            <CurrencyPane onAdd={addEquity} />
          </TabsContent>
          <TabsContent value="commodity" forceMount className="text-base data-[state=inactive]:hidden">
            <CommodityPane onAdd={addCommodity} />
          </TabsContent>
        </Tabs>

        <ul className="mt-6 space-y-0.5 text-xs text-muted-foreground">
          {FOOTNOTES.map((note) => (
            <li key={note}>{note}</li>
          ))}
        </ul>
      </main>

      <EquityNoteDialog
        open={noteView === "equity"}
        onOpenChange={(open) => setNoteView(open ? "equity" : null)}
        entries={equityNote}
        onClear={() => {
          setEquityNote([]);
          equityCounter.current = 0;
          setNoteView(null);
        }}
      />
      <CommodityNoteDialog
        open={noteView === "commodity"}
        onOpenChange={(open) => setNoteView(open ? "commodity" : null)}
        entries={commodityNote}
        onClear={() => {
          setCommodityNote([]);
          commodityCounter.current = 0;
          setNoteView(null);
        }}
      />
    </>
  );
}
