import { cn } from "@nok/ui/lib/utils";
import { ChevronDown, ChevronRight } from "lucide-react";
import type { TreeNode } from "./types";

interface TreeRowProps {
  node: TreeNode;
  onToggle: (node: TreeNode) => void;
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

export const TreeRow = ({ node, onToggle }: TreeRowProps) => {
  const expandable = (node.kind === "object" || node.kind === "array") && node.childCount > 0;
  return (
    <button
      type="button"
      onClick={() => onToggle(node)}
      className="flex h-6 w-full items-center gap-1 px-2 text-left font-mono text-xs hover:bg-accent"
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
      {node.key !== null && <span className="shrink-0 text-foreground/80">{node.key}:</span>}
      <span className={cn("truncate", KIND_CLASS[node.kind])}>{node.preview}</span>
    </button>
  );
};
