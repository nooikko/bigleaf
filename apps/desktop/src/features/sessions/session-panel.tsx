import { Button } from "@bigleaf/ui/components";
import { X } from "lucide-react";
import { useEffect, useMemo } from "react";
import { MultiSelectField, type MultiSelectOption } from "./multi-select-field";
import { useSession } from "./use-session";

interface SessionPanelProps {
  onClose: () => void;
  /** Re-initialize the tree after any config change. */
  onApplied: () => void;
}

const coverage = (count: number, total: number): string =>
  total === 0 ? "" : `${Math.round((count / total) * 100)}%`;

/** Right-side panel for per-file settings: primary display key, hidden fields,
 * and preview fields. All edits persist to the file's config and re-seed the
 * tree so the new view applies immediately. */
export const SessionPanel = ({ onClose, onApplied }: SessionPanelProps) => {
  const {
    schema,
    primaryKey,
    hiddenFields,
    previewFields,
    isLoading,
    error,
    load,
    setPrimaryKey,
    setHiddenFields,
    setPreviewFields,
  } = useSession(onApplied);

  useEffect(() => {
    void load();
  }, [load]);

  const options: MultiSelectOption[] = useMemo(
    () =>
      schema?.keys.map((entry) => ({
        key: entry.key,
        meta: coverage(entry.count, schema.totalRecords),
      })) ?? [],
    [schema],
  );

  const noSchema = !isLoading && schema !== null && schema.keys.length === 0;

  return (
    <aside className="fixed top-9 right-0 bottom-0 z-20 flex w-80 flex-col border-l bg-background shadow-lg">
      <div className="flex h-9 shrink-0 items-center justify-between border-b px-3">
        <span className="font-mono text-[11px] text-foreground uppercase tracking-wider">
          File settings
        </span>
        <Button size="icon" variant="ghost" className="size-6" onClick={onClose} title="Close">
          <X className="size-3.5" />
        </Button>
      </div>

      <div className="flex flex-col gap-5 overflow-y-auto p-4">
        <div className="flex flex-col gap-1.5">
          <label
            htmlFor="primary-display-key"
            className="font-mono text-[10px] text-muted-foreground uppercase tracking-wider"
          >
            Primary display key
          </label>
          <select
            id="primary-display-key"
            value={primaryKey ?? ""}
            disabled={isLoading || options.length === 0}
            onChange={(event) => void setPrimaryKey(event.target.value || null)}
            className="h-8 w-full rounded-md border bg-card px-2 font-mono text-xs"
          >
            <option value="">None (show child count)</option>
            {schema?.keys.map((entry) => (
              <option key={entry.key} value={entry.key}>
                {entry.key} · {coverage(entry.count, schema.totalRecords)}
              </option>
            ))}
          </select>
          <p className="font-mono text-[10px] text-muted-foreground/60">
            Used to label each record next to its preview.
          </p>
        </div>

        <MultiSelectField
          label="Hidden fields"
          options={options}
          selected={hiddenFields}
          emptyMessage="No record schema detected"
          helperText="Selected keys are dropped from every object's child list."
          disabled={isLoading}
          onChange={(next) => void setHiddenFields(next)}
        />

        <MultiSelectField
          label="Preview fields"
          options={options}
          selected={previewFields}
          emptyMessage="No record schema detected"
          helperText="Override the auto preview with these keys, in order."
          disabled={isLoading}
          onChange={(next) => void setPreviewFields(next)}
        />

        {isLoading && (
          <p className="font-mono text-[10px] text-muted-foreground">Loading schema…</p>
        )}
        {error && <p className="font-mono text-[10px] text-destructive">{error}</p>}
        {noSchema && (
          <p className="font-mono text-[10px] text-muted-foreground/70">
            No record schema detected — these settings apply to root-array-of-objects files.
          </p>
        )}
      </div>
    </aside>
  );
};
