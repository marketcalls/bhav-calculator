import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { toast } from "sonner";

import { errorMessage } from "@/lib/api";
import { formatCount } from "@/lib/format";
import { fileNameOf, isSpanPath, type OptionType, type SpanStatus, type SpanSymbol } from "@/lib/span";
import { pickSpanFile, spanApi } from "@/lib/span-api";
import { SpanPortfolio, type Calculate } from "@/lib/span-portfolio";

/** The message for a file that cannot be a SPAN file. */
export const notSpanFileMessage = (path: string) =>
  `${fileNameOf(path)} is not a SPAN file. Choose the .zip or .spn file from NSE's daily reports.`;

/* The loaded SPAN file */

export interface SpanFile {
  /** The first status check is still running (it may be loading the newest stored file). */
  checking: boolean;
  status: SpanStatus | null;
  symbols: SpanSymbol[];
  /** Name of the file being loaded right now. */
  loadingName: string | null;
  /** Why the last attempt to load a file failed. */
  error: string | null;
  /** Counts the files loaded in this session, so the portfolio can be priced again. */
  generation: number;
  load: (path: string) => Promise<boolean>;
  pick: () => Promise<void>;
  strikes: (key: string, optionType: OptionType) => Promise<number[]>;
}

export function useSpanFile(): SpanFile {
  const [checking, setChecking] = useState(true);
  const [status, setStatus] = useState<SpanStatus | null>(null);
  const [symbols, setSymbols] = useState<SpanSymbol[]>([]);
  const [loadingName, setLoadingName] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [generation, setGeneration] = useState(0);
  // The newest request wins: a file picked while the stored one is still opening replaces it.
  const ticket = useRef(0);
  const busy = useRef(false);
  const strikeCache = useRef(new Map<string, Promise<number[]>>());
  // The status on screen, for code that runs after an await.
  const shown = useRef<SpanStatus | null>(null);

  const show = useCallback((next: SpanStatus | null, list: SpanSymbol[]) => {
    strikeCache.current.clear();
    shown.current = next;
    setStatus(next);
    setSymbols(list);
  }, []);

  useEffect(() => {
    const mine = ++ticket.current;
    const current = () => mine === ticket.current;
    spanApi
      .status()
      .then(async (next) => {
        const list = next ? await spanApi.symbols() : [];
        if (!current()) return;
        show(next, list);
      })
      .catch((e) => current() && setError(errorMessage(e)))
      .finally(() => current() && setChecking(false));
    return () => {
      // A second mount (React strict mode) asks again; the answer of the first one is dropped.
      if (current()) ticket.current++;
    };
  }, [show]);

  const load = useCallback(async (path: string) => {
    if (!isSpanPath(path)) {
      const message = notSpanFileMessage(path);
      setError(message);
      toast.error(message);
      return false;
    }
    if (busy.current) {
      toast.info("A SPAN file is loading already. Wait for it to finish.");
      return false;
    }
    busy.current = true;
    const mine = ++ticket.current;
    const current = () => mine === ticket.current;
    setLoadingName(fileNameOf(path));
    setError(null);
    try {
      const next = await spanApi.load(path);
      const list = await spanApi.symbols();
      if (!current()) return false;
      show(next, list);
      setChecking(false);
      setGeneration((g) => g + 1);
      toast.success(`Loaded ${next.fileName}`, {
        description: `${formatCount(next.contracts)} contracts of ${formatCount(next.underlyings)} underlyings.`,
      });
      return true;
    } catch (e) {
      const message = errorMessage(e);
      toast.error(message);
      if (current()) {
        setError(message);
        // A load started during the first status check took that check's answer away, but the
        // backend went on to load the stored file before trying this one. Ask again, so the stored
        // file shows instead of the empty state.
        if (shown.current == null) {
          try {
            const loaded = await spanApi.status();
            const list = loaded ? await spanApi.symbols() : [];
            if (loaded && current()) show(loaded, list);
          } catch {
            // The load's own error is the one to show.
          }
        }
        if (current()) setChecking(false);
      }
      return false;
    } finally {
      busy.current = false;
      if (current()) setLoadingName(null);
    }
  }, [show]);

  const pick = useCallback(async () => {
    try {
      const path = await pickSpanFile();
      if (path) await load(path);
    } catch (e) {
      toast.error(`The file dialog could not open: ${errorMessage(e)}`);
    }
  }, [load]);

  const strikes = useCallback((key: string, optionType: OptionType) => {
    const id = `${key}|${optionType}`;
    let pending = strikeCache.current.get(id);
    if (!pending) {
      pending = spanApi.strikes(key, optionType);
      strikeCache.current.set(id, pending);
      // A failed lookup is asked again next time.
      pending.catch(() => strikeCache.current.delete(id));
    }
    return pending;
  }, []);

  return { checking, status, symbols, loadingName, error, generation, load, pick, strikes };
}

/** Opens NSE's derivatives reports in the browser; a failure becomes a toast. */
export function openNseReports() {
  spanApi.openNseReports().catch((e) => toast.error(`The NSE reports page could not open: ${errorMessage(e)}`));
}

/* Files dropped on the window */

export interface FileDrag {
  /** Files are being dragged over the window. */
  over: boolean;
  /** The paths being dragged, when the system reports them. */
  paths: string[];
}

/**
 * Follows files dragged onto the window while `enabled` (the SPAN tab is showing) and hands the
 * dropped paths to `onDrop`. Outside the desktop app there is no webview and nothing happens.
 */
export function useFileDrop(enabled: boolean, onDrop: (paths: string[]) => void): FileDrag {
  const [drag, setDrag] = useState<FileDrag>({ over: false, paths: [] });
  const enabledRef = useRef(enabled);
  const onDropRef = useRef(onDrop);

  useEffect(() => {
    enabledRef.current = enabled;
    if (!enabled) setDrag((d) => (d.over ? { over: false, paths: [] } : d));
  }, [enabled]);

  useEffect(() => {
    onDropRef.current = onDrop;
  }, [onDrop]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    let webview: ReturnType<typeof getCurrentWebview>;
    try {
      webview = getCurrentWebview();
    } catch {
      return;
    }
    webview
      .onDragDropEvent((event) => {
        if (!enabledRef.current) return;
        const payload = event.payload;
        switch (payload.type) {
          case "enter":
            setDrag({ over: true, paths: payload.paths });
            break;
          case "over":
            setDrag((d) => (d.over ? d : { over: true, paths: d.paths }));
            break;
          case "leave":
            setDrag({ over: false, paths: [] });
            break;
          case "drop":
            setDrag({ over: false, paths: [] });
            onDropRef.current(payload.paths);
            break;
        }
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  return drag;
}

/* The portfolio */

export type { SpanRow } from "@/lib/span-portfolio";

/** The table rows and combined figures; failures become toasts. */
export function useSpanPortfolio(calculate: Calculate = spanApi.calculate) {
  const [portfolio] = useState(
    () =>
      new SpanPortfolio(calculate, {
        error: (error) => toast.error(errorMessage(error)),
        dropped: (contracts) =>
          toast.warning(`Removed from the portfolio: ${contracts.join(", ")}`, {
            description: "The new SPAN file does not have these contracts.",
          }),
      }),
  );
  const state = useSyncExternalStore(portfolio.subscribe, portfolio.getSnapshot);
  return {
    rows: state.rows,
    combined: state.combined,
    calculating: state.running > 0,
    add: portfolio.add,
    remove: portfolio.remove,
    reset: portfolio.reset,
    reprice: portfolio.reprice,
  };
}
