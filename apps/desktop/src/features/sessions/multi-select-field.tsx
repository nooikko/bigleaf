import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@bigleaf/ui/components";
import { cn } from "@bigleaf/ui/lib/utils";
import { Check, ChevronDown, X } from "lucide-react";
import { useId, useState } from "react";

export interface MultiSelectOption {
  key: string;
  /** Optional secondary label (e.g., coverage percentage). */
  meta?: string;
}

interface MultiSelectFieldProps {
  label: string;
  /** All choices the user can pick from. */
  options: MultiSelectOption[];
  /** Currently-selected keys, in order. */
  selected: string[];
  /** Empty-state copy when there are no options to pick from. */
  emptyMessage: string;
  /** Hint text shown under the field — e.g., what an empty selection means. */
  helperText?: string;
  disabled?: boolean;
  onChange: (next: string[]) => void;
}

/** Multi-select dropdown: a floating shadcn Popover containing a Command list
 * with checkboxes and a typeahead filter. Selecting an item toggles it without
 * dismissing the popover, so users can flip several keys in one open. */
export const MultiSelectField = ({
  label,
  options,
  selected,
  emptyMessage,
  helperText,
  disabled,
  onChange,
}: MultiSelectFieldProps) => {
  const [isOpen, setIsOpen] = useState(false);
  const fieldId = useId();

  const summary = selected.length === 0 ? "None" : `${selected.length} selected`;
  const hasOptions = options.length > 0;

  const toggle = (key: string) => {
    if (selected.includes(key)) {
      onChange(selected.filter((k) => k !== key));
    } else {
      onChange([...selected, key]);
    }
  };

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-center justify-between">
        <label
          htmlFor={fieldId}
          className="font-mono text-[10px] text-muted-foreground uppercase tracking-wider"
        >
          {label}
        </label>
        {selected.length > 0 && (
          <button
            type="button"
            onClick={() => onChange([])}
            disabled={disabled}
            className="flex items-center gap-1 font-mono text-[10px] text-muted-foreground/70 transition-colors hover:text-foreground"
            title="Clear selection"
          >
            <X className="size-2.5" />
            clear
          </button>
        )}
      </div>

      <Popover open={isOpen} onOpenChange={setIsOpen}>
        <PopoverTrigger asChild>
          <button
            type="button"
            id={fieldId}
            disabled={disabled || !hasOptions}
            className={cn(
              "flex h-8 w-full items-center justify-between rounded-md border bg-card px-2.5",
              "text-left font-mono text-xs transition-colors",
              "hover:bg-accent/40",
              "disabled:cursor-not-allowed disabled:opacity-50",
              "data-[state=open]:ring-1 data-[state=open]:ring-ring",
            )}
          >
            <span className={cn(selected.length === 0 && "text-muted-foreground/70")}>
              {hasOptions ? summary : emptyMessage}
            </span>
            <ChevronDown
              className={cn(
                "size-3 text-muted-foreground transition-transform",
                isOpen && "rotate-180",
              )}
            />
          </button>
        </PopoverTrigger>
        <PopoverContent
          align="start"
          sideOffset={4}
          className="w-(--radix-popover-trigger-width) p-0"
        >
          <Command>
            <CommandInput placeholder="Filter fields…" className="font-mono text-xs" />
            <CommandList>
              <CommandEmpty className="py-4 font-mono text-[11px] text-muted-foreground">
                No matching fields.
              </CommandEmpty>
              <CommandGroup>
                {options.map((option) => {
                  const isChecked = selected.includes(option.key);
                  return (
                    <CommandItem
                      key={option.key}
                      value={option.key}
                      onSelect={() => toggle(option.key)}
                      className="font-mono text-xs"
                    >
                      <span
                        className={cn(
                          "flex size-3.5 shrink-0 items-center justify-center rounded-sm border",
                          isChecked
                            ? "border-primary bg-primary text-primary-foreground"
                            : "border-border bg-background",
                        )}
                      >
                        {isChecked && <Check className="size-2.5" />}
                      </span>
                      <span className="min-w-0 flex-1 truncate text-foreground/90">
                        {option.key}
                      </span>
                      {option.meta && (
                        <span className="shrink-0 text-[10px] text-muted-foreground/60 tabular-nums">
                          {option.meta}
                        </span>
                      )}
                    </CommandItem>
                  );
                })}
              </CommandGroup>
            </CommandList>
          </Command>
        </PopoverContent>
      </Popover>

      {helperText && <p className="font-mono text-[10px] text-muted-foreground/60">{helperText}</p>}
    </div>
  );
};
