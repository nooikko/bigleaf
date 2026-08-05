import { useVirtualizer } from "@tanstack/react-virtual";
import { type Ref, useImperativeHandle, useMemo, useRef } from "react";
import { LoadMoreRow } from "./load-more-row";
import { TreeRow } from "./tree-row";
import type { HitInfo, TreeNode } from "./types";

export interface JsonTreeHandle {
  /** Scrolls the row for the node with the given id into view. */
  scrollToNode: (nodeId: string, align?: "center" | "start") => void;
  /** The id of the node currently at the top of the visible viewport, or null
   * if the tree has nothing rendered. Used to restore scroll across refreshes. */
  getTopNodeId: () => string | null;
}

interface JsonTreeProps {
  nodes: TreeNode[];
  onToggle: (node: TreeNode) => void;
  onLoadMore: (nodeId: string) => void;
  hitMap: Map<string, HitInfo>;
  ref?: Ref<JsonTreeHandle>;
}

type VirtualRow =
  | { kind: "node"; node: TreeNode }
  | {
      kind: "load-more";
      parentId: string;
      depth: number;
      remaining: number | null;
      isLoading: boolean;
    };

const ROW_HEIGHT = 24;

/** Flattens nodes into virtual rows, inserting a "load more" row at the end of
 * each partially-loaded container's subtree. */
const buildRows = (nodes: TreeNode[]): VirtualRow[] => {
  const rows: VirtualRow[] = [];
  const pending: TreeNode[] = [];

  const flush = (boundaryDepth: number) => {
    while (pending.length > 0) {
      const top = pending[pending.length - 1];
      if (!top || top.depth < boundaryDepth) {
        break;
      }
      pending.pop();
      rows.push({
        kind: "load-more",
        parentId: top.id,
        depth: top.depth + 1,
        remaining: top.countPending ? null : top.childCount - top.loadedCount,
        isLoading: top.isLoading,
      });
    }
  };

  for (const node of nodes) {
    flush(node.depth);
    rows.push({ kind: "node", node });
    if (node.isExpanded && (node.countPending || node.loadedCount < node.childCount)) {
      pending.push(node);
    }
  }
  flush(Number.NEGATIVE_INFINITY);
  return rows;
};

/**
 * Virtualized JSON tree: only the rows in (and just around) the viewport are
 * mounted, so the DOM stays small regardless of how many nodes are expanded.
 */
export const JsonTree = ({ nodes, onToggle, onLoadMore, hitMap, ref }: JsonTreeProps) => {
  const parentRef = useRef<HTMLDivElement>(null);
  const rows = useMemo(() => buildRows(nodes), [nodes]);
  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 20,
  });

  useImperativeHandle(
    ref,
    () => ({
      scrollToNode: (nodeId: string, align: "center" | "start" = "center") => {
        const index = rows.findIndex((row) => row.kind === "node" && row.node.id === nodeId);
        if (index >= 0) {
          virtualizer.scrollToIndex(index, { align });
        }
      },
      getTopNodeId: () => {
        const [first] = virtualizer.getVirtualItems();
        if (!first) return null;
        const row = rows[first.index];
        return row?.kind === "node" ? row.node.id : null;
      },
    }),
    [rows, virtualizer],
  );

  return (
    <div ref={parentRef} className="h-full w-full overflow-auto">
      <div className="relative w-full" style={{ height: `${virtualizer.getTotalSize()}px` }}>
        {virtualizer.getVirtualItems().map((item) => {
          const row = rows[item.index];
          if (!row) {
            return null;
          }
          const key = row.kind === "node" ? row.node.id : `load-more-${row.parentId}`;
          return (
            <div
              key={key}
              className="absolute top-0 left-0 w-full"
              style={{ height: `${item.size}px`, transform: `translateY(${item.start}px)` }}
            >
              {row.kind === "node" ? (
                <TreeRow node={row.node} onToggle={onToggle} hitInfo={hitMap.get(row.node.id)} />
              ) : (
                <LoadMoreRow
                  parentId={row.parentId}
                  depth={row.depth}
                  remaining={row.remaining}
                  isLoading={row.isLoading}
                  onLoadMore={onLoadMore}
                />
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
};
