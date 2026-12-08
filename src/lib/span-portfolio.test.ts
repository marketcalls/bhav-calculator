import { describe, expect, it } from "vitest";

import type { SpanLeg, SpanMargin, SpanResult } from "./span";
import { SpanPortfolio, type Calculate } from "./span-portfolio";

const future = (scrip: string, qty = 65, trade: SpanLeg["trade"] = "buy"): SpanLeg => ({
  exchange: "NFO",
  product: "FUT",
  scrip,
  optionType: null,
  strike: null,
  qty,
  trade,
});

/** A stand-in for the backend: a leg costs 10 a unit, a portfolio of several legs gets half off. */
function priced(legs: SpanLeg[]): SpanResult {
  const each = (leg: SpanLeg): SpanMargin => ({
    span: leg.qty * 9,
    exposure: leg.qty,
    netoptionvalue: 0,
    spread: 0,
    total: leg.qty * 10,
  });
  const sum = legs.map(each).reduce((a, b) => a + b.total, 0);
  const factor = legs.length > 1 ? 0.5 : 1;
  return {
    last: each(legs[legs.length - 1]),
    total: { span: sum * factor * 0.9, exposure: sum * factor * 0.1, netoptionvalue: 0, spread: 0, total: sum * factor },
  };
}

interface Harness {
  portfolio: SpanPortfolio;
  calls: string[][];
  errors: string[];
  dropped: string[][];
  /** Contracts the backend does not know. */
  missing: Set<string>;
  /** Holds the backend's answers until released. */
  hold: () => void;
  release: () => void;
  /** Waits until the backend was asked `count` times in all. */
  calledTimes: (count: number) => Promise<void>;
}

function harness(): Harness {
  const calls: string[][] = [];
  const errors: string[] = [];
  const dropped: string[][] = [];
  const missing = new Set<string>();
  let held: (() => void)[] | null = null;
  const calculate: Calculate = async (legs) => {
    calls.push(legs.map((leg) => leg.scrip));
    if (held) await new Promise<void>((resolve) => held!.push(resolve));
    const unknown = legs.find((leg) => missing.has(leg.scrip));
    if (unknown) throw `No contract ${unknown.scrip} in the SPAN file`;
    return priced(legs);
  };
  const portfolio = new SpanPortfolio(calculate, {
    error: (error) => errors.push(String(error)),
    dropped: (contracts) => dropped.push(contracts),
  });
  return {
    portfolio,
    calls,
    errors,
    dropped,
    missing,
    hold: () => {
      held = [];
    },
    release: () => {
      const waiting = held ?? [];
      held = null;
      waiting.forEach((resolve) => resolve());
    },
    calledTimes: async (count) => {
      for (let i = 0; i < 100 && calls.length < count; i++) await Promise.resolve();
      if (calls.length < count) throw new Error(`the backend was asked ${calls.length} times, not ${count}`);
    },
  };
}

const totals = (h: Harness) => h.portfolio.getSnapshot().rows.map((row) => row.margin?.total ?? null);

describe("SpanPortfolio", () => {
  it("keeps the leg's own margin on its row and the whole portfolio as combined", async () => {
    const h = harness();
    expect(await h.portfolio.add(future("NIFTY26DEC"), "29-DEC-2026")).toBe(true);
    expect(await h.portfolio.add(future("BANKNIFTY26DEC", 30), "29-DEC-2026")).toBe(true);
    expect(h.calls).toEqual([["NIFTY26DEC"], ["NIFTY26DEC", "BANKNIFTY26DEC"]]);
    expect(totals(h)).toEqual([650, 300]);
    expect(h.portfolio.getSnapshot().combined?.total).toBe(475);
    expect(h.portfolio.getSnapshot().running).toBe(0);
  });

  it("takes a refused leg out again and reports the backend's message", async () => {
    const h = harness();
    await h.portfolio.add(future("NIFTY26DEC"), "");
    h.missing.add("NIFTY26JUN");
    expect(await h.portfolio.add(future("NIFTY26JUN"), "")).toBe(false);
    expect(h.portfolio.getSnapshot().rows.map((row) => row.leg.scrip)).toEqual(["NIFTY26DEC"]);
    expect(h.portfolio.getSnapshot().combined?.total).toBe(650);
    expect(h.errors).toEqual(["No contract NIFTY26JUN in the SPAN file"]);
  });

  it("recalculates the combined figures on remove while the other rows keep their values", async () => {
    const h = harness();
    await h.portfolio.add(future("NIFTY26DEC"), "");
    await h.portfolio.add(future("BANKNIFTY26DEC", 30), "");
    await h.portfolio.add(future("RELIANCE26DEC", 500), "");
    const first = h.portfolio.getSnapshot().rows[0];
    await h.portfolio.remove(h.portfolio.getSnapshot().rows[1].id);
    expect(h.calls.at(-1)).toEqual(["NIFTY26DEC", "RELIANCE26DEC"]);
    expect(totals(h)).toEqual([650, 5000]);
    expect(h.portfolio.getSnapshot().rows[0]).toBe(first);
    expect(h.portfolio.getSnapshot().combined?.total).toBe(2825);
  });

  it("clears the combined figures when the last row goes, without asking the backend", async () => {
    const h = harness();
    await h.portfolio.add(future("NIFTY26DEC"), "");
    const before = h.calls.length;
    await h.portfolio.remove(h.portfolio.getSnapshot().rows[0].id);
    expect(h.calls.length).toBe(before);
    expect(h.portfolio.getSnapshot().combined).toBeNull();
  });

  it("drops the combined figures of the old portfolio when pricing the rows left after a remove fails", async () => {
    const h = harness();
    await h.portfolio.add(future("NIFTY26DEC"), "");
    await h.portfolio.add(future("BANKNIFTY26DEC", 30), "");
    // Another file was loaded in the backend that no longer has the first contract.
    h.missing.add("NIFTY26DEC");
    await h.portfolio.remove(h.portfolio.getSnapshot().rows[1].id);
    expect(h.portfolio.getSnapshot().rows.map((row) => row.leg.scrip)).toEqual(["NIFTY26DEC"]);
    expect(h.errors).toEqual(["No contract NIFTY26DEC in the SPAN file"]);
    // Not the 475 of the two rows that were there before.
    expect(h.portfolio.getSnapshot().combined).toBeNull();
    // Pricing again with the new file sorts it out.
    await h.portfolio.reprice();
    expect(h.portfolio.getSnapshot()).toMatchObject({ rows: [], combined: null });
    expect(h.dropped).toEqual([["NIFTY26DEC"]]);
  });

  it("prices quick adds one after another, each with the rows priced before it", async () => {
    const h = harness();
    const a = h.portfolio.add(future("NIFTY26DEC"), "");
    const b = h.portfolio.add(future("BANKNIFTY26DEC", 30), "");
    expect(totals(h)).toEqual([null, null]);
    expect(h.portfolio.getSnapshot().running).toBe(2);
    await Promise.all([a, b]);
    expect(h.calls).toEqual([["NIFTY26DEC"], ["NIFTY26DEC", "BANKNIFTY26DEC"]]);
    expect(h.portfolio.getSnapshot().combined?.total).toBe(475);
  });

  it("skips the request of a row removed before it was priced", async () => {
    const h = harness();
    await h.portfolio.add(future("NIFTY26DEC"), "");
    const pending = h.portfolio.add(future("BANKNIFTY26DEC", 30), "");
    const removing = h.portfolio.remove(h.portfolio.getSnapshot().rows[1].id);
    expect(await pending).toBe(false);
    expect(h.calls.flat()).not.toContain("BANKNIFTY26DEC");
    await removing;
    expect(h.portfolio.getSnapshot().rows.map((row) => row.leg.scrip)).toEqual(["NIFTY26DEC"]);
    expect(h.portfolio.getSnapshot().combined?.total).toBe(650);
  });

  it("drops answers that arrive after a reset", async () => {
    const h = harness();
    h.hold();
    const pending = h.portfolio.add(future("NIFTY26DEC"), "");
    await h.calledTimes(1);
    h.portfolio.reset();
    h.release();
    expect(await pending).toBe(false);
    expect(h.portfolio.getSnapshot()).toMatchObject({ rows: [], combined: null });
  });

  it("prices every row again for a new file and takes out contracts it does not have", async () => {
    const h = harness();
    await h.portfolio.add(future("NIFTY26D08"), "08-DEC-2026");
    await h.portfolio.add(future("NIFTY26DEC"), "29-DEC-2026");
    h.missing.add("NIFTY26D08");
    h.calls.length = 0;
    await h.portfolio.reprice();
    expect(h.calls).toEqual([["NIFTY26D08"], ["NIFTY26DEC"], ["NIFTY26DEC"]]);
    expect(h.dropped).toEqual([["NIFTY26D08"]]);
    expect(h.portfolio.getSnapshot().rows.map((row) => row.leg.scrip)).toEqual(["NIFTY26DEC"]);
    expect(h.portfolio.getSnapshot().combined?.total).toBe(650);
  });

  it("keeps a row added while the rows were being priced again", async () => {
    const h = harness();
    await h.portfolio.add(future("NIFTY26DEC"), "");
    h.hold();
    const repricing = h.portfolio.reprice();
    await h.calledTimes(2);
    const adding = h.portfolio.add(future("BANKNIFTY26DEC", 30), "");
    expect(totals(h)).toEqual([650, null]);
    h.release();
    await repricing;
    expect(await adding).toBe(true);
    expect(h.portfolio.getSnapshot().rows.map((row) => row.leg.scrip)).toEqual(["NIFTY26DEC", "BANKNIFTY26DEC"]);
    expect(h.portfolio.getSnapshot().combined?.total).toBe(475);
  });

  it("tells subscribers about every change", async () => {
    const h = harness();
    let changes = 0;
    const unsubscribe = h.portfolio.subscribe(() => changes++);
    await h.portfolio.add(future("NIFTY26DEC"), "");
    expect(changes).toBeGreaterThan(0);
    unsubscribe();
    const seen = changes;
    h.portfolio.reset();
    expect(changes).toBe(seen);
  });
});
