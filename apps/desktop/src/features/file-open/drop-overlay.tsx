import { Download } from "lucide-react";

interface DropOverlayProps {
  isVisible: boolean;
}

/** Full-window overlay shown while the user is dragging a file into the app. */
export const DropOverlay = ({ isVisible }: DropOverlayProps) => {
  if (!isVisible) return null;
  return (
    <div className="pointer-events-none fixed inset-0 z-50 flex items-center justify-center bg-background/70 backdrop-blur-sm">
      <div className="flex flex-col items-center gap-4 rounded-xl border-2 border-primary border-dashed bg-card/90 px-12 py-10 shadow-2xl">
        <Download className="size-9 text-primary" />
        <div className="text-center">
          <p className="font-display text-2xl tracking-tight text-foreground">Drop to open</p>
          <p className="mt-1 font-mono text-[11px] text-muted-foreground uppercase tracking-wider">
            JSON · JSONL · NDJSON · GeoJSON
          </p>
        </div>
      </div>
    </div>
  );
};
