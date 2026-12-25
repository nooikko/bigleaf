import { cn } from "@bigleaf/ui/lib/utils";
import { useMemo } from "react";
import type { SearchHit } from "@/features/json-tree/types";

interface MatchMinimapProps {
  hits: SearchHit[];
  currentIndex: number;
  bufferLength: number;
  onJump: (hitIndex: number) => void;
}

const MIN_TICK_HEIGHT = 2;
// Maximum ticks rendered. Multiple hits that fall in the same vertical band
// collapse into one tick (they'd overlap as a single pixel anyway). 200 gives
// us roughly half-percent resolution, which is finer than a human eye can
// resolve on a typical minimap height while keeping the DOM count bounded.
const TICK_BUCKETS = 200;

interface MinimapTick {
  bucket: number;
  pct: number;
  firstHitIndex: number;
  containsCurrent: boolean;
}

/** Vertical strip along the right edge of the tree showing every match by its
 * byte position in the document. Click a tick to jump. Hits that fall within
 * the same vertical band are coalesced so a query with thousands of matches
 * renders a bounded number of DOM nodes — clicking jumps to the first hit in
 * that band. */
export const MatchMinimap = ({ hits, currentIndex, bufferLength, onJump }: MatchMinimapProps) => {
  const ticks = useMemo<MinimapTick[]>(() => {
    if (hits.length === 0 || bufferLength === 0) return [];
    const byBucket = new Map<number, MinimapTick>();
    for (let i = 0; i < hits.length; i++) {
      const hit = hits[i];
      if (!hit) continue;
      const pct = Math.min(100, (hit.node.offset / bufferLength) * 100);
      const bucket = Math.min(TICK_BUCKETS - 1, Math.floor((pct / 100) * TICK_BUCKETS));
      const existing = byBucket.get(bucket);
      if (existing) {
        if (i === currentIndex) existing.containsCurrent = true;
      } else {
        byBucket.set(bucket, {
          bucket,
          pct,
          firstHitIndex: i,
          containsCurrent: i === currentIndex,
        });
      }
    }
    return Array.from(byBucket.values()).sort((a, b) => a.bucket - b.bucket);
  }, [hits, bufferLength, currentIndex]);

  if (ticks.length === 0) return null;

  return (
    <div
      aria-hidden
      className="pointer-events-none absolute top-0 right-0 bottom-0 z-10 w-3 select-none"
    >
      <div className="relative h-full w-full">
        {ticks.map((tick) => (
          <button
            key={tick.bucket}
            type="button"
            onClick={() => onJump(tick.firstHitIndex)}
            title={`Match ${tick.firstHitIndex + 1} of ${hits.length}`}
            className={cn(
              "pointer-events-auto absolute right-0 left-1 rounded-l-sm",
              tick.containsCurrent
                ? "z-10 bg-accent-amber-strong"
                : "bg-accent-amber/50 hover:bg-accent-amber",
            )}
            style={{
              top: `${tick.pct}%`,
              height: tick.containsCurrent ? `${MIN_TICK_HEIGHT + 4}px` : `${MIN_TICK_HEIGHT}px`,
              transform: `translateY(-${
                tick.containsCurrent ? MIN_TICK_HEIGHT / 2 + 2 : MIN_TICK_HEIGHT / 2
              }px)`,
            }}
          />
        ))}
      </div>
    </div>
  );
};
