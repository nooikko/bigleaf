import { useVirtualizer } from "@tanstack/react-virtual";
import { useRef } from "react";
import { TreeRow } from "./tree-row";
import type { TreeNode } from "./types";

interface JsonTreeProps {
  nodes: TreeNode[];
  onToggle: (node: TreeNode) => void;
}

const ROW_HEIGHT = 24;

/**
 * Virtualized JSON tree: only the rows in (and just around) the viewport are
 * mounted, so the DOM stays small regardless of how many nodes are expanded.
 */
export const JsonTree = ({ nodes, onToggle }: JsonTreeProps) => {
  const parentRef = useRef<HTMLDivElement>(null);
  const virtualizer = useVirtualizer({
    count: nodes.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 20,
  });

  return (
    <div ref={parentRef} className="h-full w-full overflow-auto">
      <div className="relative w-full" style={{ height: `${virtualizer.getTotalSize()}px` }}>
        {virtualizer.getVirtualItems().map((item) => {
          const node = nodes[item.index];
          if (!node) {
            return null;
          }
          return (
            <div
              key={node.id}
              className="absolute top-0 left-0 w-full"
              style={{ height: `${item.size}px`, transform: `translateY(${item.start}px)` }}
            >
              <TreeRow node={node} onToggle={onToggle} />
            </div>
          );
        })}
      </div>
    </div>
  );
};
