import { cn } from "@bigleaf/ui/lib/utils";
import { ChevronRight } from "lucide-react";
import type { TreeNode } from "./types";

interface BreadcrumbStripProps {
  trail: TreeNode[];
  onJump: (nodeId: string) => void;
}

const formatSegment = (node: TreeNode): string => {
  if (node.key !== null) return node.key;
  if (node.depth === 0) return node.kind === "array" ? "root[]" : "root{}";
  return node.kind === "array" ? "[]" : "{}";
};

/** Shows the ancestor path of the topmost visible row, anchored above the tree.
 * Each segment is clickable and scrolls back to that ancestor. */
export const BreadcrumbStrip = ({ trail, onJump }: BreadcrumbStripProps) => {
  if (trail.length === 0) return null;
  return (
    <div
      className={cn(
        "pointer-events-none flex h-7 shrink-0 items-center gap-1 overflow-hidden",
        "border-b bg-background/85 px-3 backdrop-blur-sm",
      )}
    >
      <div className="pointer-events-auto flex min-w-0 items-center gap-1 font-mono text-[10px] text-muted-foreground">
        {trail.map((node, index) => {
          const isLast = index === trail.length - 1;
          return (
            <span key={node.id} className="flex min-w-0 shrink-0 items-center gap-1">
              <button
                type="button"
                onClick={() => onJump(node.id)}
                className={cn(
                  "max-w-[28ch] truncate rounded px-1 py-0.5 transition-colors hover:bg-accent",
                  isLast ? "text-foreground" : "text-muted-foreground hover:text-foreground",
                )}
                title={node.key ?? node.kind}
              >
                {formatSegment(node)}
              </button>
              {!isLast && <ChevronRight className="size-2.5 shrink-0 text-muted-foreground/40" />}
            </span>
          );
        })}
      </div>
    </div>
  );
};
