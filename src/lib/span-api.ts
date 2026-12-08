import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

import type { OptionType, SpanLeg, SpanResult, SpanStatus, SpanSymbol } from "./span";

/** The SPAN commands of the Rust backend. Errors arrive as plain strings meant for the user. */
export const spanApi = {
  /** Null when nothing is loaded and no SPAN file is stored. The first call loads the newest stored file. */
  status: () => invoke<SpanStatus | null>("span_status"),
  /** Parses an uploaded .zip or .spn file; this takes a second or two. */
  load: (path: string) => invoke<SpanStatus>("span_load", { path }),
  symbols: () => invoke<SpanSymbol[]>("span_symbols"),
  /** Ascending strikes available for one contract and option type. */
  strikes: (key: string, optionType: OptionType) => invoke<number[]>("span_strikes", { key, optionType }),
  calculate: (legs: SpanLeg[]) => invoke<SpanResult>("span_calculate", { legs }),
  /** Opens NSE's derivatives reports page in the default browser. */
  openNseReports: () => invoke<void>("open_nse_reports"),
};

/** Asks for a SPAN file. Resolves to its path, or null when the dialog was cancelled. */
export async function pickSpanFile(): Promise<string | null> {
  const picked = await open({
    title: "Choose the SPAN file",
    multiple: false,
    directory: false,
    filters: [{ name: "SPAN file (.zip, .spn)", extensions: ["zip", "spn"] }],
  });
  return typeof picked === "string" ? picked : null;
}
