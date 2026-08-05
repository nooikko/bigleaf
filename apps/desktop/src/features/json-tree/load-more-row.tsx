import { ROW_HEIGHT } from "./tree-row";

interface LoadMoreRowProps {
  parentId: string;
  depth: number;
  /** Children left to load, or `null` when the count is still pending. */
  remaining: number | null;
  isLoading: boolean;
  onLoadMore: (nodeId: string) => void;
}

const INDENT_PX = 16;

/** A row rendered after a partially-loaded container to fetch the next page. */
export const LoadMoreRow = ({
  parentId,
  depth,
  remaining,
  isLoading,
  onLoadMore,
}: LoadMoreRowProps) => (
  <button
    type="button"
    onClick={() => onLoadMore(parentId)}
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
          ? "load more…"
          : `load ${remaining.toLocaleString()} more…`}
    </span>
  </button>
);
