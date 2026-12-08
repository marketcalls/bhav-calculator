import { strikeLabel, type SpanLeg, type SpanMargin, type SpanResult } from "./span";

export interface SpanRow {
  id: number;
  leg: SpanLeg;
  /** The expiry as the catalogue label shows it, such as 29-DEC-2026. */
  expiry: string;
  /** The leg's own margin, captured when it was added; null while it is being calculated. */
  margin: SpanMargin | null;
}

export interface PortfolioState {
  rows: SpanRow[];
  /** The whole portfolio, or null when there is nothing priced or it could not be priced. */
  combined: SpanMargin | null;
  /** Requests queued or running. */
  running: number;
}

export interface PortfolioEvents {
  /** A request failed; the error comes from the backend. */
  error: (error: unknown) => void;
  /** A new SPAN file does not have these contracts, so their rows were taken out. */
  dropped: (contracts: string[]) => void;
}

export type Calculate = (legs: SpanLeg[]) => Promise<SpanResult>;

/** Legs that were priced already; rows still waiting for their own request are left out. */
const pricedLegs = (rows: readonly SpanRow[]) => rows.filter((row) => row.margin).map((row) => row.leg);

/** A contract in words for messages: NIFTY26DEC, or NIFTY26DEC 26000 CE. */
export const contractName = (leg: SpanLeg) => (leg.strike == null ? leg.scrip : `${leg.scrip} ${strikeLabel(leg)}`);

/**
 * The rows of the table and the combined figures, as Zerodha's page keeps them: each row holds the
 * margin of its leg on its own (`last`) from when it was added, the combined box holds the whole
 * portfolio (`total`). Requests run one after another and each reads the rows as they are when it
 * starts, so quick adds and removes always end with the right totals.
 */
export class SpanPortfolio {
  private state: PortfolioState = { rows: [], combined: null, running: 0 };
  private readonly listeners = new Set<() => void>();
  private queue: Promise<void> = Promise.resolve();
  private nextId = 0;
  // Bumped by reset, so answers to requests made before it are dropped.
  private epoch = 0;

  private readonly calculate: Calculate;
  private readonly events: PortfolioEvents;

  constructor(calculate: Calculate, events: PortfolioEvents) {
    this.calculate = calculate;
    this.events = events;
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  getSnapshot = () => this.state;

  /** Resolves once every queued request has finished. */
  idle = () => this.queue;

  private update(patch: Partial<PortfolioState>) {
    this.state = { ...this.state, ...patch };
    for (const listener of this.listeners) listener();
  }

  private setRows(rows: SpanRow[]) {
    this.update({ rows });
  }

  private enqueue(op: () => Promise<void>): Promise<void> {
    this.update({ running: this.state.running + 1 });
    this.queue = this.queue
      .then(op)
      .catch((error) => this.events.error(error))
      .finally(() => this.update({ running: this.state.running - 1 }));
    return this.queue;
  }

  private recalculate = async () => {
    const mine = this.epoch;
    const legs = pricedLegs(this.state.rows);
    if (legs.length === 0) {
      this.update({ combined: null });
      return;
    }
    try {
      const result = await this.calculate(legs);
      if (mine === this.epoch) this.update({ combined: result.total });
    } catch (error) {
      if (mine !== this.epoch) return;
      // The figures before belong to a portfolio that is gone now (a row was removed), so they go too.
      this.update({ combined: null });
      this.events.error(error);
    }
  };

  /** Adds a leg as a row and prices it. Resolves to false when the backend refused it; the row is gone then. */
  add = async (leg: SpanLeg, expiry: string): Promise<boolean> => {
    const row: SpanRow = { id: ++this.nextId, leg, expiry, margin: null };
    this.setRows([...this.state.rows, row]);
    let added = false;
    await this.enqueue(async () => {
      const mine = this.epoch;
      const exists = () => this.state.rows.some((r) => r.id === row.id);
      if (!exists()) return;
      try {
        // The new leg goes last, so `last` is this leg on its own.
        const result = await this.calculate([...pricedLegs(this.state.rows), leg]);
        if (mine !== this.epoch || !exists()) return;
        this.update({
          rows: this.state.rows.map((r) => (r.id === row.id ? { ...r, margin: result.last } : r)),
          combined: result.total,
        });
        added = true;
      } catch (error) {
        if (mine !== this.epoch) return;
        this.setRows(this.state.rows.filter((r) => r.id !== row.id));
        this.events.error(error);
      }
    });
    return added;
  };

  /** Removes a row; the combined figures are calculated again and the other rows keep their values. */
  remove = (id: number): Promise<void> => {
    this.setRows(this.state.rows.filter((row) => row.id !== id));
    return this.enqueue(this.recalculate);
  };

  /** Empties the table, like Zerodha's Reset. */
  reset = () => {
    this.epoch++;
    this.update({ rows: [], combined: null });
  };

  /**
   * Prices every row again after another SPAN file was loaded. Contracts the new file does not
   * have are taken out and reported.
   */
  reprice = (): Promise<void> => {
    if (this.state.rows.length === 0) return this.queue;
    return this.enqueue(async () => {
      const mine = this.epoch;
      const repriced = new Map<number, SpanMargin>();
      const droppedIds = new Set<number>();
      const dropped: string[] = [];
      // Rows still waiting for their own request are priced by it, with the new file.
      for (const row of this.state.rows.filter((r) => r.margin)) {
        try {
          repriced.set(row.id, (await this.calculate([row.leg])).last);
        } catch {
          droppedIds.add(row.id);
          dropped.push(contractName(row.leg));
        }
      }
      if (mine !== this.epoch) return;
      // Applied to the rows as they are now: rows removed meanwhile stay removed, rows added meanwhile stay.
      this.setRows(
        this.state.rows
          .filter((row) => !droppedIds.has(row.id))
          .map((row) => {
            const next = repriced.get(row.id);
            return next ? { ...row, margin: next } : row;
          }),
      );
      if (dropped.length > 0) this.events.dropped(dropped);
      await this.recalculate();
    });
  };
}
