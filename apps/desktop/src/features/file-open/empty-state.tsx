import { cn } from "@bigleaf/ui/lib/utils";
import { ArrowUpRight, FileJson, Upload } from "lucide-react";
import { useEffect, useState } from "react";
import { shortcutLabel } from "@/lib/platform";
import { getRecentFiles, type RecentFile } from "@/lib/recent-files";

interface EmptyStateProps {
  onOpenPicker: () => void;
  onOpenPath: (path: string) => void;
  isOpening: boolean;
}

const formatRelative = (timestamp: number, now: number): string => {
  const diff = now - timestamp;
  const minutes = Math.floor(diff / 60_000);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.floor(hours / 24);
  if (days < 7) return `${days}d ago`;
  const weeks = Math.floor(days / 7);
  if (weeks < 4) return `${weeks}w ago`;
  const months = Math.floor(days / 30);
  return `${months}mo ago`;
};

interface RecentRowProps {
  file: RecentFile;
  now: number;
  onPick: (path: string) => void;
}

const RecentRow = ({ file, now, onPick }: RecentRowProps) => (
  <button
    type="button"
    onClick={() => onPick(file.path)}
    title={file.path}
    className={cn(
      "group flex w-full items-center gap-3 rounded-md px-2 py-1.5 text-left",
      "transition-colors hover:bg-accent",
    )}
  >
    <ArrowUpRight className="size-3.5 shrink-0 text-muted-foreground/60 transition-transform group-hover:-translate-y-0.5 group-hover:translate-x-0.5 group-hover:text-foreground" />
    <span className="flex-1 truncate font-mono text-foreground/90 text-xs">{file.name}</span>
    <span className="shrink-0 font-mono text-[10px] text-muted-foreground/60 tabular-nums">
      {formatRelative(file.openedAt, now)}
    </span>
  </button>
);

/** Launch surface: dashed dropzone (click or drop) above recent files. */
export const EmptyState = ({ onOpenPicker, onOpenPath, isOpening }: EmptyStateProps) => {
  const [recent, setRecent] = useState<RecentFile[]>([]);
  const now = Date.now();

  useEffect(() => {
    setRecent(getRecentFiles());
  }, []);

  return (
    <div className="flex min-h-0 w-full flex-1 items-stretch justify-center p-8">
      <div className="flex w-full max-w-3xl flex-col gap-6">
        <button
          type="button"
          disabled={isOpening}
          onClick={onOpenPicker}
          className={cn(
            "group relative flex flex-1 flex-col items-center justify-center gap-5 rounded-xl",
            "border-2 border-border border-dashed bg-card/30",
            "transition-all duration-200",
            "hover:border-primary/60 hover:bg-card/60",
            "focus-visible:border-primary focus-visible:bg-card/60 focus-visible:outline-none",
            "disabled:cursor-wait disabled:opacity-60",
          )}
        >
          <div
            className={cn(
              "flex size-16 items-center justify-center rounded-full",
              "bg-muted/50 text-muted-foreground",
              "transition-colors group-hover:bg-primary/15 group-hover:text-primary",
            )}
          >
            {isOpening ? (
              <span className="size-6 animate-spin rounded-full border-2 border-current border-t-transparent" />
            ) : (
              <Upload className="size-6" />
            )}
          </div>
          <div className="flex flex-col items-center gap-1.5">
            <span className="font-mono text-base text-foreground">
              {isOpening ? "Opening…" : "Drop a file here"}
            </span>
            <span className="font-mono text-muted-foreground/70 text-xs">
              or click to browse{" "}
              <span className="ml-1 text-muted-foreground/50">{shortcutLabel("O")}</span>
            </span>
          </div>
          <div className="mt-2 flex items-center gap-2 font-mono text-[10px] text-muted-foreground/50 uppercase tracking-[0.18em]">
            <FileJson className="size-3" />
            <span>json · jsonl · ndjson · geojson</span>
          </div>
        </button>

        {recent.length > 0 && (
          <div className="flex shrink-0 flex-col">
            <div className="mb-1 flex items-center gap-2 px-2">
              <span className="font-mono text-[10px] text-muted-foreground/60 uppercase tracking-[0.18em]">
                Recent
              </span>
              <span className="h-px flex-1 bg-border/60" />
            </div>
            <ul className="flex flex-col">
              {recent.map((file) => (
                <li key={file.path}>
                  <RecentRow file={file} now={now} onPick={onOpenPath} />
                </li>
              ))}
            </ul>
          </div>
        )}
      </div>
    </div>
  );
};
