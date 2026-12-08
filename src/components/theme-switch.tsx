import { cn } from "cn";
import { useTheme } from "@/lib/theme";

const THEMES = [
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
] as const;

/** Two-way switch between the light and dark themes. */
export function ThemeSwitch({ className }: { className?: string }) {
  const { theme: current, setTheme } = useTheme();

  return (
    <div
      role="radiogroup"
      aria-label="Theme"
      className={cn("inline-flex h-8 items-center rounded-lg bg-muted p-[3px] text-sm", className)}
      onKeyDown={(event) => {
        if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
          event.preventDefault();
          const next = current === "light" ? "dark" : "light";
          setTheme(next);
          event.currentTarget.querySelector<HTMLButtonElement>(`[data-theme="${next}"]`)?.focus();
        }
      }}
    >
      {THEMES.map((theme) => {
        const active = current === theme.value;
        return (
          <button
            key={theme.value}
            type="button"
            role="radio"
            aria-checked={active}
            tabIndex={active ? 0 : -1}
            data-theme={theme.value}
            onClick={() => setTheme(theme.value)}
            className={cn(
              "h-full rounded-md px-3 font-medium transition-colors outline-none focus-visible:ring-3 focus-visible:ring-ring/50",
              active
                ? "bg-background text-foreground shadow-sm dark:bg-input/40"
                : "text-muted-foreground hover:text-foreground",
            )}
          >
            {theme.label}
          </button>
        );
      })}
    </div>
  );
}
