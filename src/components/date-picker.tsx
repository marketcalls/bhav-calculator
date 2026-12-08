import { useState } from "react";
import { CalendarIcon } from "lucide-react";

import { Button } from "@/components/ui/button";
import { Calendar } from "@/components/ui/calendar";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { fromIso, longDate, toIso } from "@/lib/dates";

/** Earliest month offered: NSE's bhavcopy archive starts in the mid 1990s. */
const FIRST_MONTH = new Date(1995, 0, 1);

interface DatePickerProps {
  id: string;
  value: string;
  onChange: (iso: string) => void;
  /** Latest selectable day, as YYYY-MM-DD. */
  max: string;
  min?: string;
  disableWeekends?: boolean;
  disabled?: boolean;
  hint?: string;
}

export function DatePicker({ id, value, onChange, max, min, disableWeekends, disabled, hint }: DatePickerProps) {
  const [open, setOpen] = useState(false);
  const selected = fromIso(value);
  const maxDate = fromIso(max);

  const rules = [
    { after: maxDate },
    ...(min ? [{ before: fromIso(min) }] : []),
    ...(disableWeekends ? [{ dayOfWeek: [0, 6] }] : []),
  ];

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button
          id={id}
          variant="outline"
          disabled={disabled}
          className="h-9 w-full justify-between bg-card px-3 font-normal"
        >
          <span className="tabular-nums">{longDate(value)}</span>
          <span className="flex items-center gap-2 text-muted-foreground">
            {hint ? <span className="text-xs">{hint}</span> : null}
            <CalendarIcon />
          </span>
        </Button>
      </PopoverTrigger>
      <PopoverContent className="w-auto p-0" align="start">
        <Calendar
          mode="single"
          selected={selected}
          defaultMonth={selected}
          captionLayout="dropdown"
          startMonth={FIRST_MONTH}
          endMonth={maxDate}
          weekStartsOn={1}
          disabled={rules}
          onSelect={(date) => {
            if (!date) return;
            onChange(toIso(date));
            setOpen(false);
          }}
          autoFocus
        />
      </PopoverContent>
    </Popover>
  );
}
