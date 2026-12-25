import { cn } from "@bigleaf/ui/lib/utils";
import type { ReactNode } from "react";
import type { MatchSpan } from "@/features/json-tree/types";

interface HighlightedTextProps {
  text: string;
  /** Highlight ranges in UTF-16 code units (matching `String.slice`). */
  spans: MatchSpan[];
  isCurrent: boolean;
}

/**
 * Renders `text` with `spans` wrapped in `<mark>` — using real React nodes, not
 * `dangerouslySetInnerHTML`. The current match is emphasized over the rest.
 */
export const HighlightedText = ({ text, spans, isCurrent }: HighlightedTextProps) => {
  if (spans.length === 0) {
    return <>{text}</>;
  }

  const ordered = [...spans].sort((a, b) => a.start - b.start);
  const parts: ReactNode[] = [];
  let cursor = 0;

  for (const span of ordered) {
    const start = Math.max(span.start, cursor);
    const end = Math.max(span.end, start);
    if (start > cursor) {
      parts.push(text.slice(cursor, start));
    }
    if (end > start) {
      parts.push(
        <mark
          key={`${span.start}-${span.end}`}
          className={cn(
            "rounded-sm px-[1px]",
            isCurrent
              ? "bg-accent-amber-strong text-background"
              : "bg-accent-amber/60 text-foreground",
          )}
        >
          {text.slice(start, end)}
        </mark>,
      );
    }
    cursor = end;
  }
  if (cursor < text.length) {
    parts.push(text.slice(cursor));
  }

  return <>{parts}</>;
};
