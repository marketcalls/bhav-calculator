import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent, type RefObject } from "react";

import { Input } from "@/components/ui/input";
import { Popover, PopoverAnchor, PopoverContent } from "@/components/ui/popover";
import { formatStrike, strikeSuggestions } from "@/lib/span";
import { keepInView, nextActive, OPTION_CLASS } from "./listbox";

interface StrikeInputProps {
  id: string;
  value: string;
  onChange: (value: string) => void;
  /** Strikes the SPAN file has for the chosen contract and option type. */
  strikes: number[];
  invalid?: boolean;
  describedBy?: string;
  inputRef: RefObject<HTMLInputElement | null>;
}

/**
 * The strike price is free text, as on Zerodha's page, with the strikes of the SPAN file offered
 * as suggestions. Arrow keys walk the list, Enter takes the highlighted strike (or adds the
 * contract when nothing is highlighted), Escape closes the list.
 */
export function StrikeInput({ id, value, onChange, strikes, invalid, describedBy, inputRef }: StrikeInputProps) {
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  const listRef = useRef<HTMLUListElement>(null);
  const listId = useId();
  const optionId = (index: number) => `${listId}-option-${index}`;

  const matches = useMemo(() => strikeSuggestions(strikes, value), [strikes, value]);
  const showing = open && matches.length > 0;

  useEffect(() => {
    if (!showing || active < 0) return;
    const list = listRef.current;
    keepInView(list, (list?.children[active] as HTMLElement | undefined) ?? null);
  }, [showing, active, matches]);

  const close = () => {
    setOpen(false);
    setActive(-1);
  };

  const choose = (strike: number) => {
    onChange(formatStrike(strike));
    close();
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (!showing) {
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        setOpen(true);
        // Start on the strike already typed, if it is in the list.
        const typed = matches.findIndex((strike) => formatStrike(strike) === value.trim());
        setActive(event.altKey ? -1 : typed >= 0 ? typed : 0);
      }
      return;
    }
    const next = nextActive(event.key, active, matches.length);
    if (next != null) {
      event.preventDefault();
      setActive(next);
    } else if (event.key === "Enter" && active >= 0 && matches[active] != null) {
      event.preventDefault();
      choose(matches[active]);
    } else if (event.key === "Enter" || event.key === "Tab") {
      close();
    } else if (event.key === "Escape") {
      event.preventDefault();
      close();
    }
  };

  return (
    <Popover open={showing} onOpenChange={(next) => !next && close()}>
      <PopoverAnchor asChild>
        <Input
          ref={inputRef}
          id={id}
          type="text"
          inputMode="decimal"
          autoComplete="off"
          role="combobox"
          aria-autocomplete="list"
          aria-expanded={showing}
          aria-controls={showing ? listId : undefined}
          aria-activedescendant={showing && active >= 0 ? optionId(active) : undefined}
          aria-invalid={invalid || undefined}
          aria-describedby={describedBy}
          value={value}
          onChange={(event) => {
            onChange(event.target.value);
            setOpen(true);
            setActive(-1);
          }}
          onClick={() => (showing ? close() : setOpen(true))}
          onBlur={close}
          onKeyDown={onKeyDown}
          className="h-9 bg-card tabular-nums"
        />
      </PopoverAnchor>
      <PopoverContent
        align="start"
        className="w-(--radix-popover-trigger-width) min-w-40 gap-0 p-0"
        // Focus stays in the text field while the list is open.
        onOpenAutoFocus={(event) => event.preventDefault()}
        onCloseAutoFocus={(event) => event.preventDefault()}
        onInteractOutside={(event) => {
          if (event.target instanceof Node && inputRef.current?.contains(event.target)) event.preventDefault();
        }}
      >
        <ul
          ref={listRef}
          id={listId}
          role="listbox"
          aria-label="Strikes"
          className="relative max-h-64 overflow-y-auto p-1"
          // Scrolling or clicking the list must not take focus from the text field.
          onMouseDown={(event) => event.preventDefault()}
        >
          {matches.map((strike, index) => (
            <li
              key={strike}
              id={optionId(index)}
              role="option"
              aria-selected={formatStrike(strike) === value.trim()}
              data-active={index === active}
              className={`${OPTION_CLASS} tabular-nums`}
              onMouseMove={() => index !== active && setActive(index)}
              onClick={() => choose(strike)}
            >
              {formatStrike(strike)}
            </li>
          ))}
        </ul>
      </PopoverContent>
    </Popover>
  );
}
