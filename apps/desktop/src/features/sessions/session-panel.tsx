import { Button } from "@nok/ui/components";
import { X } from "lucide-react";
import { useEffect } from "react";
import { useSession } from "./use-session";

interface SessionPanelProps {
  onClose: () => void;
  /** Re-initialize the tree after the display key changes. */
  onApplied: () => void;
}

const coverage = (count: number, total: number): string =>
  total === 0 ? "" : ` · ${Math.round((count / total) * 100)}%`;

/** Right-side panel for per-file settings (currently the primary display key). */
export const SessionPanel = ({ onClose, onApplied }: SessionPanelProps) => {
  const { schema, primaryKey, isLoading, error, load, setPrimaryKey } = useSession(onApplied);

  useEffect(() => {
    void load();
  }, [load]);

  return (
    <aside className="fixed top-12 right-0 bottom-0 z-20 flex w-72 flex-col border-l bg-background shadow-lg">
      <div className="flex h-10 shrink-0 items-center justify-between border-b px-3">
        <span className="font-medium text-sm">File settings</span>
        <Button size="icon" variant="ghost" className="size-7" onClick={onClose} title="Close">
          <X />
        </Button>
      </div>
      <div className="space-y-2 p-3">
        <label htmlFor="primary-display-key" className="block text-muted-foreground text-xs">
          Primary display key
        </label>
        <select
          id="primary-display-key"
          value={primaryKey ?? ""}
          disabled={isLoading}
          onChange={(event) => void setPrimaryKey(event.target.value || null)}
          className="h-9 w-full rounded-md border border-input bg-background px-2 text-sm"
        >
          <option value="">None (show child count)</option>
          {schema?.keys.map((entry) => (
            <option key={entry.key} value={entry.key}>
              {entry.key}
              {coverage(entry.count, schema.totalRecords)}
            </option>
          ))}
        </select>
        {isLoading && <p className="text-muted-foreground text-xs">Loading schema…</p>}
        {error && <p className="text-destructive text-xs">{error}</p>}
        {schema && !isLoading && schema.keys.length === 0 && (
          <p className="text-muted-foreground text-xs">No record schema detected.</p>
        )}
      </div>
    </aside>
  );
};
