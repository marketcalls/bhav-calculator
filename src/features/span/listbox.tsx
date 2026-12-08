import type { ReactNode } from "react";

import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";

/**
 * The next highlighted option of a listbox for a navigation key, or null when the key is not one.
 * -1 means nothing is highlighted yet.
 */
export function nextActive(key: string, active: number, count: number): number | null {
  if (count === 0) return null;
  switch (key) {
    case "ArrowDown":
      return active < 0 ? 0 : Math.min(active + 1, count - 1);
    case "ArrowUp":
      return active < 0 ? count - 1 : Math.max(active - 1, 0);
    case "PageDown":
      return Math.min(Math.max(active, 0) + 8, count - 1);
    case "PageUp":
      return Math.max(active - 8, 0);
    default:
      return null;
  }
}

/** Scrolls a list just enough to show one of its options, without moving the page. */
export function keepInView(list: HTMLElement | null, option: HTMLElement | null) {
  if (!list || !option) return;
  const top = option.offsetTop;
  const bottom = top + option.offsetHeight;
  if (top < list.scrollTop) list.scrollTop = top;
  else if (bottom > list.scrollTop + list.clientHeight) list.scrollTop = bottom - list.clientHeight;
}

/** Shared look of an option row in the pickers. */
export const OPTION_CLASS =
  "flex cursor-default items-center justify-between gap-3 rounded-md px-2 py-1.5 text-sm select-none data-[active=true]:bg-accent data-[active=true]:text-accent-foreground aria-selected:font-medium";

/** A label with an explanation on hover or keyboard focus, like the help marks on Zerodha's page. */
export function Tip({ text, children, className }: { text: string; children: ReactNode; className?: string }) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <button
          type="button"
          className={cn(
            "cursor-help rounded-sm text-left underline decoration-muted-foreground/60 decoration-dotted underline-offset-4 outline-none focus-visible:ring-3 focus-visible:ring-ring/50",
            className,
          )}
        >
          {children}
        </button>
      </TooltipTrigger>
      <TooltipContent side="top" className="max-w-xs leading-snug">
        {text}
      </TooltipContent>
    </Tooltip>
  );
}
