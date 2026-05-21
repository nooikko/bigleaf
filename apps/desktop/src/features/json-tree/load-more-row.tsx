interface LoadMoreRowProps {
  parentId: string;
  depth: number;
  remaining: number;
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
    className="flex h-6 w-full items-center px-2 text-left font-mono text-xs text-muted-foreground italic hover:bg-accent"
    style={{ paddingLeft: `${depth * INDENT_PX + 8}px` }}
  >
    {isLoading ? "Loading…" : `Load ${remaining.toLocaleString()} more…`}
  </button>
);
