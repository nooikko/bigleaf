import { cn } from "@bigleaf/ui/lib/utils";

interface IndexingBarProps {
  active: boolean;
  progress: number;
}

/** Slim animated progress bar pinned to the bottom edge of its positioned parent. */
export const IndexingBar = ({ active, progress }: IndexingBarProps) => (
  <div
    aria-hidden={!active}
    className={cn(
      "pointer-events-none absolute right-0 bottom-[-1px] left-0 z-10 h-[2px] overflow-hidden",
      "transition-opacity duration-300",
      active ? "opacity-100" : "opacity-0",
    )}
  >
    <div
      className="h-full bg-primary transition-[width] duration-200 ease-out"
      style={{ width: `${Math.max(0, Math.min(1, progress)) * 100}%` }}
    />
  </div>
);
