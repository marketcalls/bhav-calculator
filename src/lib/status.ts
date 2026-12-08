import type { DayResult, DayStatus } from "@/lib/api";
import { formatCount } from "@/lib/format";

export const STATUS_LABEL: Record<DayStatus, string> = {
  saved: "Stored",
  exists: "Already stored",
  weekend: "Weekend",
  holiday: "Holiday",
  not_published: "Not published yet",
  failed: "Failed",
};

export const STATUS_TONE: Record<DayStatus, string> = {
  saved: "text-primary",
  exists: "text-primary/70",
  weekend: "text-muted-foreground",
  holiday: "text-muted-foreground",
  not_published: "text-awaiting",
  failed: "text-loss",
};

/** One line of detail for a processed day, with Indian digit grouping. */
export function statusDetail(result: DayResult): string {
  switch (result.status) {
    case "saved":
      return `${formatCount(result.rows ?? 0)} stock prices${result.format === "legacy" ? " (old file layout)" : ""}`;
    case "exists":
      return `${formatCount(result.rows ?? 0)} stock prices in the database`;
    case "weekend":
      return "No trading on weekends";
    default:
      return result.message;
  }
}
