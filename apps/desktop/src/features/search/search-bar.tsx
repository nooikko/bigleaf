import { Button, Input } from "@nok/ui/components";
import { cn } from "@nok/ui/lib/utils";
import { ChevronDown, ChevronUp } from "lucide-react";
import type { KeyboardEvent } from "react";
import type { SearchScope } from "@/features/json-tree/types";
import type { UseSearchResult } from "./use-search";

interface SearchBarProps {
  search: UseSearchResult;
  disabled: boolean;
}

const combineScope = (keys: boolean, values: boolean): SearchScope =>
  keys && values ? "both" : keys ? "keys" : "values";

interface ToggleButtonProps {
  active: boolean;
  disabled: boolean;
  label: string;
  title: string;
  onClick: () => void;
}

const ToggleButton = ({ active, disabled, label, title, onClick }: ToggleButtonProps) => (
  <Button
    type="button"
    size="icon"
    variant="ghost"
    disabled={disabled}
    onClick={onClick}
    title={title}
    className={cn("size-7 font-mono text-[10px]", active && "bg-accent text-accent-foreground")}
  >
    {label}
  </Button>
);

/** Header search controls: query input, scope/regex/case toggles, match nav. */
export const SearchBar = ({ search, disabled }: SearchBarProps) => {
  const { query, scope, isRegex, caseSensitive, hits, currentIndex, error, truncated } = search;
  const keysOn = scope !== "values";
  const valuesOn = scope !== "keys";
  const hasHits = hits.length > 0;
  const counter =
    query.length === 0
      ? ""
      : hasHits
        ? `${currentIndex + 1} / ${hits.length}${truncated ? "+" : ""}`
        : "0 / 0";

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
    <div className="flex items-center gap-1">
      <Input
        value={query}
        onChange={(event) => search.setQuery(event.target.value)}
        onKeyDown={onKeyDown}
        disabled={disabled}
        placeholder={disabled ? "Indexing…" : "Search…"}
        spellCheck={false}
        className="h-7 w-48 font-mono text-xs lg:w-64"
      />
      <ToggleButton
        active={keysOn}
        disabled={disabled}
        label="Key"
        title="Match keys"
        onClick={toggleKeys}
      />
      <ToggleButton
        active={valuesOn}
        disabled={disabled}
        label="Val"
        title="Match values"
        onClick={toggleValues}
      />
      <ToggleButton
        active={caseSensitive}
        disabled={disabled}
        label="Aa"
        title="Case sensitive"
        onClick={() => search.setCaseSensitive(!caseSensitive)}
      />
      <ToggleButton
        active={isRegex}
        disabled={disabled}
        label=".*"
        title="Regular expression"
        onClick={() => search.setIsRegex(!isRegex)}
      />
      <span
        className="min-w-14 text-right font-mono text-xs text-muted-foreground"
        title={error ?? undefined}
      >
        {error ? "error" : counter}
      </span>
      <Button
        size="icon"
        variant="ghost"
        className="size-7"
        disabled={disabled || !hasHits}
        onClick={search.goPrev}
        title="Previous match (Shift+Enter)"
      >
        <ChevronUp />
      </Button>
      <Button
        size="icon"
        variant="ghost"
        className="size-7"
        disabled={disabled || !hasHits}
        onClick={search.goNext}
        title="Next match (Enter)"
      >
        <ChevronDown />
      </Button>
    </div>
  );
};
