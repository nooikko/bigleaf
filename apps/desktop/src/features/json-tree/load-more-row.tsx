import { ROW_HEIGHT } from "./tree-row";

interface LoadMoreRowProps {
  parentId: string;
  depth: number;
  /** Children left to load, or `null` when the count is still pending. */
  remaining: number | null;
  isLoading: boolean;
  direction: "earlier" | "more";
  onLoad: (nodeId: string) => void;
}

const INDENT_PX = 16;

/** A row at either end of a partially-loaded container that fetches the next
 * page in its direction. */
export const LoadMoreRow = ({
  parentId,
  depth,
  remaining,
  isLoading,
  direction,
  onLoad,
}: LoadMoreRowProps) => (
  <button
    type="button"
    onClick={() => onLoad(parentId)}
    disabled={isLoading}
    className="flex w-full items-center px-2 text-left font-mono text-[11px] text-muted-foreground italic transition-colors hover:bg-accent hover:text-foreground/80"
    style={{
      paddingLeft: `${depth * INDENT_PX + 8}px`,
      height: `${ROW_HEIGHT}px`,
    }}
  >
    <span className="border-muted-foreground/30 border-b border-dashed pb-px">
      {isLoading
        ? "loading…"
        : remaining === null
          ? `load ${direction}…`
          : `load ${remaining.toLocaleString()} ${direction}…`}
    </span>
  </button>
);
