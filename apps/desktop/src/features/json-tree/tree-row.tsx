import { cn } from "@nok/ui/lib/utils";
import { ChevronDown, ChevronRight } from "lucide-react";
import { HighlightedText } from "@/features/search/highlighted-text";
import type { HitInfo, TreeNode } from "./types";

interface TreeRowProps {
  node: TreeNode;
  onToggle: (node: TreeNode) => void;
  hitInfo: HitInfo | undefined;
}

const INDENT_PX = 16;

const KIND_CLASS: Record<TreeNode["kind"], string> = {
  object: "text-muted-foreground",
  array: "text-muted-foreground",
  string: "text-emerald-600 dark:text-emerald-400",
  number: "text-sky-600 dark:text-sky-400",
  bool: "text-violet-600 dark:text-violet-400",
  null: "text-muted-foreground italic",
};

export const TreeRow = ({ node, onToggle, hitInfo }: TreeRowProps) => {
  const expandable = (node.kind === "object" || node.kind === "array") && node.childCount > 0;
  return (
    <button
      type="button"
      onClick={() => onToggle(node)}
      className={cn(
        "flex h-6 w-full items-center gap-1 px-2 text-left font-mono text-xs hover:bg-accent",
        hitInfo &&
          (hitInfo.isCurrent
            ? "bg-amber-100 dark:bg-amber-900/40"
            : "bg-amber-50 dark:bg-amber-950/30"),
      )}
      style={{ paddingLeft: `${node.depth * INDENT_PX + 8}px` }}
    >
      <span className="flex w-4 shrink-0 items-center justify-center text-muted-foreground">
        {node.isLoading ? (
          <span className="size-3 animate-spin rounded-full border border-current border-t-transparent" />
        ) : (
          expandable &&
          (node.isExpanded ? (
            <ChevronDown className="size-3" />
          ) : (
            <ChevronRight className="size-3" />
          ))
        )}
      </span>
      {node.key !== null && (
        <span className="shrink-0 text-foreground/80">
          {hitInfo ? (
            <HighlightedText
              text={node.key}
              spans={hitInfo.keySpans}
              isCurrent={hitInfo.isCurrent}
            />
          ) : (
            node.key
          )}
          :
        </span>
      )}
      {node.label !== null ? (
        <span className="truncate text-foreground">{node.label}</span>
      ) : (
        <span className={cn("truncate", KIND_CLASS[node.kind])}>
          {hitInfo ? (
            <HighlightedText
              text={node.preview}
              spans={hitInfo.previewSpans}
              isCurrent={hitInfo.isCurrent}
            />
          ) : (
            node.preview
          )}
        </span>
      )}
    </button>
  );
};
