import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent, type Ref } from "react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { formatCount } from "@/lib/format";
import { searchSymbols, type SpanSymbol } from "@/lib/span";
import { cn } from "@/lib/utils";
import { keepInView, nextActive, OPTION_CLASS } from "./listbox";

interface SymbolPickerProps {
  id: string;
  symbols: SpanSymbol[];
  value: string;
  onChange: (key: string) => void;
  invalid?: boolean;
  describedBy?: string;
  disabled?: boolean;
  triggerRef?: Ref<HTMLButtonElement>;
}

/**
 * A select with a search box, like the select2 list on Zerodha's page. The button shows the chosen
 * contract; the list filters as you type (symbol, expiry or key) and works with the arrow keys.
 */
export function SymbolPicker({ id, symbols, value, onChange, invalid, describedBy, disabled, triggerRef }: SymbolPickerProps) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(-1);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const listId = useId();
  const optionId = (index: number) => `${listId}-option-${index}`;

  const selected = symbols.find((symbol) => symbol.key === value) ?? null;
  const matches = useMemo(() => searchSymbols(symbols, query), [symbols, query]);

  /** Opens the list, with `text` already typed when the user started typing on the button. */
  const openWith = (text: string) => {
    setQuery(text);
    const list = text ? searchSymbols(symbols, text) : symbols;
    const current = list.findIndex((symbol) => symbol.key === value);
    setActive(text ? (list.length ? 0 : -1) : current);
    setOpen(true);
  };

  const choose = (symbol: SpanSymbol) => {
    onChange(symbol.key);
    setOpen(false);
  };

  useEffect(() => {
    if (!open || active < 0) return;
    const list = listRef.current;
    keepInView(list, (list?.children[active] as HTMLElement | undefined) ?? null);
  }, [open, active, matches]);

  const onTriggerKeyDown = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      openWith("");
    } else if (event.key.length === 1 && event.key !== " " && !event.ctrlKey && !event.metaKey && !event.altKey) {
      // Typing on the closed list starts a search, as select2 does.
      event.preventDefault();
      openWith(event.key);
    }
  };

  const onSearchKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    const next = nextActive(event.key, active, matches.length);
    if (next != null) {
      event.preventDefault();
      setActive(next);
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      const pick = matches[active] ?? (matches.length === 1 ? matches[0] : undefined);
      if (pick) choose(pick);
    } else if (event.key === "Tab") {
      // The list sits in a portal at the end of the page; Tab goes back to the button instead.
      event.preventDefault();
      setOpen(false);
    }
  };

  return (
    <Popover open={open} onOpenChange={(next) => (next ? openWith("") : setOpen(false))}>
      <PopoverTrigger asChild>
        <Button
          ref={triggerRef}
          id={id}
          type="button"
          variant="outline"
          role="combobox"
          aria-haspopup="listbox"
          aria-expanded={open}
          aria-controls={open ? listId : undefined}
          aria-invalid={invalid || undefined}
          aria-describedby={describedBy}
          disabled={disabled}
          onKeyDown={onTriggerKeyDown}
          className="h-9 w-full justify-between gap-3 bg-card px-3 font-normal"
        >
          <span className={cn("truncate", !selected && "text-muted-foreground")}>
            {selected ? selected.label : symbols.length ? "Choose a symbol" : "No contracts"}
          </span>
          {selected ? (
            <span className="shrink-0 text-xs text-muted-foreground">{selected.weekly ? "Weekly" : "Monthly"}</span>
          ) : null}
        </Button>
      </PopoverTrigger>
      <PopoverContent
        align="start"
        className="w-(--radix-popover-trigger-width) min-w-72 gap-0 p-0"
        onOpenAutoFocus={(event) => {
          event.preventDefault();
          const input = inputRef.current;
          if (!input) return;
          input.focus();
          input.setSelectionRange(input.value.length, input.value.length);
        }}
      >
        <div className="border-b p-2">
          <Input
            ref={inputRef}
            role="combobox"
            aria-label="Search symbols"
            aria-autocomplete="list"
            aria-expanded
            aria-controls={listId}
            aria-activedescendant={active >= 0 && matches[active] ? optionId(active) : undefined}
            value={query}
            placeholder="Search, e.g. NIFTY DEC"
            autoComplete="off"
            spellCheck={false}
            onChange={(event) => {
              setQuery(event.target.value);
              setActive(event.target.value.trim() ? 0 : -1);
            }}
            onKeyDown={onSearchKeyDown}
            className="bg-card uppercase placeholder:normal-case"
          />
        </div>
        <ul
          ref={listRef}
          id={listId}
          role="listbox"
          aria-label="Symbols"
          className="relative max-h-72 overflow-y-auto p-1"
          // Scrolling or clicking the list must not take focus from the search box.
          onMouseDown={(event) => event.preventDefault()}
        >
          {matches.map((symbol, index) => (
            <li
              key={symbol.key}
              id={optionId(index)}
              role="option"
              aria-selected={symbol.key === value}
              data-active={index === active}
              className={OPTION_CLASS}
              onMouseMove={() => index !== active && setActive(index)}
              onClick={() => choose(symbol)}
            >
              <span className="truncate">{symbol.label}</span>
              <span className="shrink-0 text-xs text-muted-foreground tabular-nums">Lot {formatCount(symbol.lot)}</span>
            </li>
          ))}
        </ul>
        {matches.length === 0 ? (
          <p className="px-3 pt-1 pb-3 text-sm text-muted-foreground">No contract matches {query.trim().toUpperCase()}.</p>
        ) : null}
        <p className="sr-only" aria-live="polite">
          {matches.length === 1 ? "1 contract" : `${formatCount(matches.length)} contracts`}
        </p>
      </PopoverContent>
    </Popover>
  );
}
