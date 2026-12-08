import { cn } from "@/lib/utils";
import type { DayResult } from "@/lib/api";
import { shortDate } from "@/lib/dates";
import { plural } from "@/lib/format";
import { STATUS_LABEL, STATUS_TONE, statusDetail } from "@/lib/status";

interface ActivityListProps {
  results: DayResult[];
}

export function ActivityList({ results }: ActivityListProps) {
  // Weekends are implied by the calendar; listing them only adds noise.
  const days = results.filter((r) => r.status !== "weekend").reverse();

  return (
    <section aria-labelledby="activity-title" className="px-1">
      <div className="flex items-baseline justify-between">
        <h2 id="activity-title" className="text-base font-semibold">
          Activity
        </h2>
        {days.length ? <span className="text-xs text-muted-foreground">{plural(days.length, "day")}</span> : null}
      </div>

      {days.length === 0 ? (
        <p className="mt-2 text-sm text-muted-foreground">
          Each day you download is listed here with what happened to it.
        </p>
      ) : (
        <ol className="mt-2 max-h-72 overflow-y-auto pr-1" aria-live="polite">
          {days.map((r) => (
            <li
              key={r.date}
              className="grid grid-cols-[6.75rem_minmax(0,1fr)] gap-3 border-b border-border/70 py-2 text-sm last:border-b-0"
            >
              <span className="text-muted-foreground tabular-nums">{shortDate(r.date)}</span>
              <div className="min-w-0">
                <span className={cn("font-medium", STATUS_TONE[r.status])}>{STATUS_LABEL[r.status]}</span>
                <p className="text-xs break-words text-muted-foreground">{statusDetail(r)}</p>
              </div>
            </li>
          ))}
        </ol>
      )}
    </section>
  );
}
