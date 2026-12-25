import { useVirtualizer } from "@tanstack/react-virtual";
import { type Ref, useCallback, useImperativeHandle, useMemo, useRef, useState } from "react";
import type { SearchHit } from "@/features/json-tree/types";
import { MatchMinimap } from "@/features/search/match-minimap";
import { BreadcrumbStrip } from "./breadcrumb-strip";
import { LoadMoreRow } from "./load-more-row";
import { ROW_HEIGHT, TreeRow } from "./tree-row";
import type { HitInfo, TreeNode } from "./types";

export interface JsonTreeHandle {
  scrollToNode: (nodeId: string, align?: "center" | "start") => void;
  /** The id of the node currently at the top of the visible viewport, or null
   * if the tree has nothing rendered. Used to restore scroll across refreshes. */
  getTopNodeId: () => string | null;
}

interface JsonTreeProps {
  nodes: TreeNode[];
  onToggle: (node: TreeNode) => void;
  onLoadMore: (nodeId: string) => void;
  onLoadEarlier: (nodeId: string) => void;
  hitMap: Map<string, HitInfo>;
  hits: SearchHit[];
  currentHitIndex: number;
  onJumpToHit: (hitIndex: number) => void;
  selectedId: string | null;
  focusPulseId: string | null;
  onSelect: (id: string) => void;
  onCopy: (node: TreeNode) => void;
  ref?: Ref<JsonTreeHandle>;
}

type VirtualRow =
  | { kind: "node"; node: TreeNode }
  | {
      kind: "load-more" | "load-earlier";
      parentId: string;
      depth: number;
      remaining: number | null;
      isLoading: boolean;
    };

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
        // `childCount` is structural and `loadedCount` counts rendered rows, so
        // their difference is only a usable "N more" while nothing is filtered
        // out. When it isn't meaningful the row just says "load more".
        remaining:
          top.countPending || top.childCount <= top.firstLoaded + top.loadedCount
            ? null
            : top.childCount - top.firstLoaded - top.loadedCount,
        isLoading: top.isLoading,
      });
    }
  };

  for (const node of nodes) {
    flush(node.depth);
    rows.push({ kind: "node", node });
    if (node.isExpanded && node.firstLoaded > 0) {
      rows.push({
        kind: "load-earlier",
        parentId: node.id,
        depth: node.depth + 1,
        remaining: node.firstLoaded,
        isLoading: node.isLoading,
      });
    }
    if (node.isExpanded && !node.allLoaded) {
      pending.push(node);
    }
  }
  flush(Number.NEGATIVE_INFINITY);
  return rows;
};

const rowKey = (row: VirtualRow): string =>
  row.kind === "node" ? `n-${row.node.id}` : `${row.kind}-${row.parentId}`;

/** Walks backwards from `fromIndex` through `rows`, collecting each strict
 * ancestor as identified by decreasing depth. Returns root → … → topmost. */
const trailFromIndex = (rows: VirtualRow[], fromIndex: number): TreeNode[] => {
  const trail: TreeNode[] = [];
  let depthFloor = Number.POSITIVE_INFINITY;
  for (let i = fromIndex; i >= 0; i--) {
    const row = rows[i];
    if (row?.kind !== "node") continue;
    const node = row.node;
    if (node.depth < depthFloor) {
      trail.unshift(node);
      depthFloor = node.depth;
      if (node.depth === 0) break;
    }
  }
  return trail;
};

const maxHitOffset = (hits: SearchHit[]): number => {
  let max = 0;
  for (const hit of hits) {
    const end = hit.node.offset + hit.node.len;
    if (end > max) max = end;
  }
  return max;
};

export const JsonTree = ({
  nodes,
  onToggle,
  onLoadMore,
  onLoadEarlier,
  hitMap,
  hits,
  currentHitIndex,
  onJumpToHit,
  selectedId,
  focusPulseId,
  onSelect,
  onCopy,
  ref,
}: JsonTreeProps) => {
  const parentRef = useRef<HTMLDivElement>(null);
  const rows = useMemo(() => buildRows(nodes), [nodes]);
  const [topIndex, setTopIndex] = useState(0);

  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 20,
    getItemKey: (index) => {
      const row = rows[index];
      return row ? rowKey(row) : index;
    },
  });

  const scrollToIndex = useCallback(
    (index: number, align: "center" | "start" = "center") => {
      if (index >= 0) {
        virtualizer.scrollToIndex(index, { align });
      }
    },
    [virtualizer],
  );

  // The virtualizer renders `overscan` rows above the actual viewport, so
  // `getVirtualItems()[0]` is the first *rendered* row — up to ~520px above
  // the visible top. The breadcrumb and scroll-restore want the first
  // *visible* row, which is the first item whose bottom edge is below the
  // current scroll offset.
  const firstVisibleIndex = useCallback((): number => {
    const scrollTop = parentRef.current?.scrollTop ?? 0;
    for (const item of virtualizer.getVirtualItems()) {
      if (item.end > scrollTop) return item.index;
    }
    return 0;
  }, [virtualizer]);

  useImperativeHandle(
    ref,
    () => ({
      scrollToNode: (nodeId: string, align: "center" | "start" = "center") => {
        const index = rows.findIndex((row) => row.kind === "node" && row.node.id === nodeId);
        scrollToIndex(index, align);
      },
      getTopNodeId: () => {
        const row = rows[firstVisibleIndex()];
        return row?.kind === "node" ? row.node.id : null;
      },
    }),
    [rows, scrollToIndex, firstVisibleIndex],
  );

  const handleScroll = useCallback(() => {
    setTopIndex(firstVisibleIndex());
  }, [firstVisibleIndex]);

  const trail = useMemo(() => trailFromIndex(rows, topIndex), [rows, topIndex]);

  const trailJump = useCallback(
    (nodeId: string) => {
      const index = rows.findIndex((row) => row.kind === "node" && row.node.id === nodeId);
      scrollToIndex(index);
    },
    [rows, scrollToIndex],
  );

  const minimapBuffer = useMemo(() => maxHitOffset(hits), [hits]);

  return (
    <div className="flex h-full w-full flex-col">
      <BreadcrumbStrip trail={trail} onJump={trailJump} />
      <div className="relative min-h-0 flex-1">
        <div ref={parentRef} onScroll={handleScroll} className="h-full w-full overflow-auto">
          <div
            role="tree"
            aria-label="JSON document"
            className="relative w-full"
            style={{ height: `${virtualizer.getTotalSize()}px` }}
          >
            {virtualizer.getVirtualItems().map((item) => {
              const row = rows[item.index];
              if (!row) {
                return null;
              }
              return (
                <div
                  key={rowKey(row)}
                  data-index={item.index}
                  ref={virtualizer.measureElement}
                  className="absolute top-0 left-0 w-full"
                  style={{
                    transform: `translateY(${item.start}px)`,
                  }}
                >
                  {row.kind === "node" ? (
                    <TreeRow
                      node={row.node}
                      onToggle={onToggle}
                      hitInfo={hitMap.get(row.node.id)}
                      isSelected={selectedId === row.node.id}
                      isFocusPulse={focusPulseId === row.node.id}
                      onSelect={onSelect}
                      onCopy={onCopy}
                    />
                  ) : (
                    <LoadMoreRow
                      parentId={row.parentId}
                      depth={row.depth}
                      remaining={row.remaining}
                      isLoading={row.isLoading}
                      direction={row.kind === "load-earlier" ? "earlier" : "more"}
                      onLoad={row.kind === "load-earlier" ? onLoadEarlier : onLoadMore}
                    />
                  )}
                </div>
              );
            })}
          </div>
        </div>
        <MatchMinimap
          hits={hits}
          currentIndex={currentHitIndex}
          bufferLength={minimapBuffer}
          onJump={onJumpToHit}
        />
      </div>
    </div>
  );
};
