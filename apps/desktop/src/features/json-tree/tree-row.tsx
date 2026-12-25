import { cn } from "@bigleaf/ui/lib/utils";
import { ChevronDown, ChevronRight } from "lucide-react";
import { type CSSProperties, useEffect, useState } from "react";
import { HighlightedText } from "@/features/search/highlighted-text";
import type { HitInfo, TreeNode } from "./types";
import { isExpandable } from "./use-flat-tree";

const INDENT_PX = 16;
export const ROW_HEIGHT = 26;

/** Length past which a string preview gets a "show more / less" affordance and
 * clamps to a few lines until expanded. Below this it's a single line of mono
 * text and clamping would just add visual noise. */
const LONG_STRING_THRESHOLD = 160;
const CLAMP_LINES = 3;

const KIND_CLASS: Record<TreeNode["kind"], string> = {
  object: "text-syntax-punct",
  array: "text-syntax-punct",
  string: "text-syntax-string",
  number: "text-syntax-number",
  bool: "text-syntax-bool",
  null: "text-muted-foreground italic",
};

/** Per-row indent guides: N stacked 1px vertical gradients, one at each ancestor
 * depth boundary. Drawn via background-image so virtualized rows stay light DOM. */
const buildIndentGuides = (depth: number): CSSProperties => {
  if (depth === 0) return {};
  const images: string[] = [];
  const positions: string[] = [];
  for (let i = 1; i <= depth; i++) {
    images.push("linear-gradient(to bottom, var(--grid-line), var(--grid-line))");
    positions.push(`${i * INDENT_PX}px 0`);
  }
  return {
    backgroundImage: images.join(", "),
    backgroundSize: images.map(() => "1px 100%").join(", "),
    backgroundPosition: positions.join(", "),
    backgroundRepeat: "no-repeat",
  };
};

const TYPE_CHIP_LABEL: Record<TreeNode["kind"], string> = {
  object: "obj",
  array: "arr",
  string: "str",
  number: "num",
  bool: "bool",
  null: "null",
};

interface TreeRowProps {
  node: TreeNode;
  onToggle: (node: TreeNode) => void;
  hitInfo: HitInfo | undefined;
  isSelected: boolean;
  isFocusPulse: boolean;
  onSelect: (id: string) => void;
  onCopy: (node: TreeNode) => void;
}

export const TreeRow = ({
  node,
  onToggle,
  hitInfo,
  isSelected,
  isFocusPulse,
  onSelect,
  onCopy,
}: TreeRowProps) => {
  const expandable = isExpandable(node);
  const indentStyle = buildIndentGuides(node.depth);

  const valueText = node.label ?? node.preview;
  const isLongString =
    node.kind === "string" &&
    node.label === null &&
    (valueText.length > LONG_STRING_THRESHOLD || valueText.includes("\n"));
  const [stringExpanded, setStringExpanded] = useState(false);
  // The match may sit below the clamped lines, where stepping to it shows nothing.
  const holdsCurrentMatch = hitInfo?.isCurrent === true && hitInfo.previewSpans.length > 0;
  useEffect(() => {
    if (holdsCurrentMatch) setStringExpanded(true);
  }, [holdsCurrentMatch]);

  const handleClick = (event: React.MouseEvent<HTMLDivElement>) => {
    onSelect(node.id);
    if (event.altKey) {
      onCopy(node);
      return;
    }
    if (expandable) {
      onToggle(node);
    }
  };

  const toggleStringExpand = (event: React.MouseEvent<HTMLButtonElement>) => {
    event.stopPropagation();
    setStringExpanded((prev) => !prev);
  };

  return (
    // Not a <button>: long strings nest a real one. Keys are handled app-wide.
    // biome-ignore lint/a11y/useKeyWithClickEvents: the app-level key handler covers rows
    <div
      role="treeitem"
      tabIndex={-1}
      aria-level={node.depth + 1}
      aria-selected={isSelected}
      aria-expanded={expandable ? node.isExpanded : undefined}
      onClick={handleClick}
      data-node-id={node.id}
      data-selected={isSelected || undefined}
      data-hit={hitInfo ? "true" : undefined}
      style={{
        ...indentStyle,
        paddingLeft: `${node.depth * INDENT_PX + 8}px`,
        minHeight: `${ROW_HEIGHT}px`,
      }}
      className={cn(
        "group relative flex w-full cursor-default items-start gap-1 px-2 py-[5px] text-left font-mono text-xs leading-[16px]",
        "transition-colors hover:bg-accent/60",
        isSelected && "bg-accent/80",
        hitInfo && !hitInfo.isCurrent && "bg-accent-amber/20",
        hitInfo?.isCurrent && "bg-accent-amber/30",
        isFocusPulse && "animate-row-pulse",
      )}
    >
      {hitInfo?.isCurrent && (
        <span
          aria-hidden
          className="pointer-events-none absolute inset-y-0 left-0 w-[2px] bg-accent-amber-strong"
        />
      )}
      {isSelected && !hitInfo?.isCurrent && (
        <span
          aria-hidden
          data-selection-marker
          className="pointer-events-none absolute inset-y-0 left-0 w-[2px] bg-foreground/40"
        />
      )}
      <span className="flex h-4 w-4 shrink-0 items-center justify-center text-muted-foreground">
        {node.isLoading ? (
          <span className="size-3 animate-spin rounded-full border border-current border-t-transparent" />
        ) : (
          expandable &&
          (node.isExpanded ? (
            <ChevronDown className="size-3 transition-transform duration-150" />
          ) : (
            <ChevronRight className="size-3 transition-transform duration-150" />
          ))
        )}
      </span>
      {node.key !== null && (
        <span className="shrink-0">
          <span className="text-syntax-key">
            {hitInfo ? (
              <HighlightedText
                text={node.key}
                spans={hitInfo.keySpans}
                isCurrent={hitInfo.isCurrent}
              />
            ) : (
              node.key
            )}
          </span>
          <span className="text-syntax-punct">:</span>
        </span>
      )}
      {node.label !== null ? (
        <span className="min-w-0 flex-1 whitespace-pre-wrap break-words text-foreground/90">
          <span className="text-muted-foreground/60">{node.preview}</span>
          <span className="ml-2 text-foreground">{node.label}</span>
        </span>
      ) : node.kind === "bool" ? (
        <div className="min-w-0 flex-1">
          <span className="inline-block rounded-sm bg-syntax-bool/12 px-1.5 py-px font-mono text-[10.5px] text-syntax-bool uppercase tracking-wide">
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
        </div>
      ) : isLongString ? (
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <div
            className={cn(
              "relative whitespace-pre-wrap break-words",
              KIND_CLASS[node.kind],
              !stringExpanded && "[mask-image:linear-gradient(to_bottom,black_70%,transparent)]",
            )}
            style={
              stringExpanded
                ? undefined
                : {
                    display: "-webkit-box",
                    WebkitLineClamp: CLAMP_LINES,
                    WebkitBoxOrient: "vertical",
                    overflow: "hidden",
                  }
            }
          >
            {hitInfo ? (
              <HighlightedText
                text={node.preview}
                spans={hitInfo.previewSpans}
                isCurrent={hitInfo.isCurrent}
              />
            ) : (
              node.preview
            )}
          </div>
          <button
            type="button"
            onClick={toggleStringExpand}
            className={cn(
              "self-start rounded px-1 py-0.5 font-mono text-[10px] uppercase tracking-wider",
              "text-muted-foreground/70 transition-colors hover:bg-accent hover:text-foreground",
            )}
          >
            {stringExpanded ? "less" : `more · ${valueText.length.toLocaleString()} chars`}
          </button>
        </div>
      ) : (
        <span
          className={cn("min-w-0 flex-1 whitespace-pre-wrap break-words", KIND_CLASS[node.kind])}
        >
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
      <span
        aria-hidden
        className={cn(
          "shrink-0 select-none font-mono text-[9px] text-muted-foreground/40 tabular-nums uppercase tracking-wider",
          "opacity-0 transition-opacity group-hover:opacity-100",
        )}
      >
        {TYPE_CHIP_LABEL[node.kind]}
        {node.kind === "string" && node.label === null ? `·${node.preview.length}` : ""}
      </span>
    </div>
  );
};
