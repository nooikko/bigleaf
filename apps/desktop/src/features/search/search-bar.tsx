import { cn } from "@bigleaf/ui/lib/utils";
import { ChevronDown, ChevronUp, Search } from "lucide-react";
import { type KeyboardEvent, type Ref, useImperativeHandle, useRef } from "react";
import type { SearchScope } from "@/features/json-tree/types";
import type { UseSearchResult } from "./use-search";

export interface SearchBarHandle {
  focus: () => void;
}

interface SearchBarProps {
  search: UseSearchResult;
  disabled: boolean;
  ref?: Ref<SearchBarHandle>;
}

const combineScope = (keys: boolean, values: boolean): SearchScope =>
  keys && values ? "both" : keys ? "keys" : "values";

interface ChipProps {
  active: boolean;
  disabled: boolean;
  label: string;
  title: string;
  onClick: () => void;
}

const Chip = ({ active, disabled, label, title, onClick }: ChipProps) => (
  <button
    type="button"
    onClick={onClick}
    disabled={disabled}
    title={title}
    className={cn(
      "h-5 rounded px-1.5 font-mono text-[10px] tracking-wider transition-colors",
      "disabled:cursor-not-allowed disabled:opacity-40",
      active
        ? "bg-primary/15 text-primary"
        : "text-muted-foreground/70 hover:bg-accent hover:text-foreground",
    )}
  >
    {label}
  </button>
);

interface NavButtonProps {
  disabled: boolean;
  onClick: () => void;
  title: string;
  children: React.ReactNode;
}

const NavButton = ({ disabled, onClick, title, children }: NavButtonProps) => (
  <button
    type="button"
    onClick={onClick}
    disabled={disabled}
    title={title}
    className={cn(
      "flex h-5 w-5 items-center justify-center rounded transition-colors",
      "disabled:cursor-not-allowed disabled:opacity-40",
      "text-muted-foreground hover:bg-accent hover:text-foreground",
    )}
  >
    {children}
  </button>
);

/** Header search pill: one bordered container holding the input, mode chips,
 * match counter, and prev/next nav. Cmd+F focuses the input via `ref.focus()`. */
export const SearchBar = ({ search, disabled, ref }: SearchBarProps) => {
  const {
    query,
    scope,
    isRegex,
    caseSensitive,
    hits,
    currentIndex,
    isSearching,
    error,
    truncated,
  } = search;
  const inputRef = useRef<HTMLInputElement>(null);

  useImperativeHandle(
    ref,
    () => ({
      focus: () => inputRef.current?.focus(),
    }),
    [],
  );

  const keysOn = scope !== "values";
  const valuesOn = scope !== "keys";
  const hasHits = hits.length > 0;
  const counter =
    query.length === 0
      ? ""
      : hasHits
        ? `${currentIndex + 1}/${hits.length}${truncated ? "+" : ""}`
        : isSearching
          ? "…"
          : "0/0";

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter") {
      event.preventDefault();
      if (event.shiftKey) {
        search.goPrev();
      } else {
        search.goNext();
      }
    } else if (event.key === "Escape") {
      search.clear();
      inputRef.current?.blur();
    }
  };

  const toggleKeys = () => {
    const next = !keysOn;
    if (next || valuesOn) {
      search.setScope(combineScope(next, valuesOn));
    }
  };
  const toggleValues = () => {
    const next = !valuesOn;
    if (keysOn || next) {
      search.setScope(combineScope(keysOn, next));
    }
  };

  return (
    <div
      data-tauri-drag-region={false}
      className={cn(
        "flex h-7 items-center gap-1.5 rounded-full border bg-card pr-1.5 pl-3",
        "transition-shadow focus-within:ring-1 focus-within:ring-ring",
        disabled && "opacity-60",
      )}
    >
      <Search className="size-3 shrink-0 text-muted-foreground/70" />
      <input
        ref={inputRef}
        type="text"
        value={query}
        onChange={(event) => search.setQuery(event.target.value)}
        onKeyDown={onKeyDown}
        disabled={disabled}
        placeholder={disabled ? "indexing…" : "search"}
        spellCheck={false}
        className={cn(
          "h-full w-40 min-w-0 flex-1 bg-transparent font-mono text-xs outline-none lg:w-52",
          "placeholder:text-muted-foreground/60",
        )}
      />
      <span className="h-4 w-px shrink-0 bg-border/70" />
      <div className="flex shrink-0 items-center gap-0.5">
        <Chip
          active={keysOn}
          disabled={disabled}
          label="Key"
          title="Match keys"
          onClick={toggleKeys}
        />
        <Chip
          active={valuesOn}
          disabled={disabled}
          label="Val"
          title="Match values"
          onClick={toggleValues}
        />
        <Chip
          active={caseSensitive}
          disabled={disabled}
          label="Aa"
          title="Case sensitive"
          onClick={() => search.setCaseSensitive(!caseSensitive)}
        />
        <Chip
          active={isRegex}
          disabled={disabled}
          label=".*"
          title="Regular expression"
          onClick={() => search.setIsRegex(!isRegex)}
        />
      </div>
      <span className="h-4 w-px shrink-0 bg-border/70" />
      <span
        role="status"
        className={cn(
          "min-w-10 shrink-0 text-right font-mono text-[10px] tabular-nums",
          error ? "text-destructive" : "text-muted-foreground",
        )}
        title={error ?? undefined}
      >
        {error ? (isRegex ? "invalid regex" : "search failed") : counter}
      </span>
      <NavButton
        disabled={disabled || !hasHits}
        onClick={search.goPrev}
        title="Previous match (Shift+Enter)"
      >
        <ChevronUp className="size-3" />
      </NavButton>
      <NavButton disabled={disabled || !hasHits} onClick={search.goNext} title="Next match (Enter)">
        <ChevronDown className="size-3" />
      </NavButton>
    </div>
  );
};
