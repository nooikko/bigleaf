import { Button } from "@nok/ui/components";
import { FolderOpen } from "lucide-react";
import { useOpenFile } from "@/features/file-open/use-open-file";
import { JsonTree } from "@/features/json-tree/json-tree";
import { useFlatTree } from "@/features/json-tree/use-flat-tree";

export const App = () => {
  const { nodes, reset, toggle } = useFlatTree();
  const { open, fileName, error, isOpening } = useOpenFile(reset);

  const hasContent = nodes.length > 0;

  return (
    <div className="flex h-screen w-screen flex-col bg-background text-foreground">
      <header className="flex h-12 shrink-0 items-center gap-3 border-b px-3">
        <Button size="sm" variant="outline" disabled={isOpening} onClick={() => void open()}>
          <FolderOpen />
          {isOpening ? "Opening…" : "Open JSON"}
        </Button>
        <span className="truncate text-sm text-muted-foreground">{fileName ?? "No file open"}</span>
      </header>
      <main className="min-h-0 flex-1">
        {error && <div className="p-4 text-sm text-destructive">{error}</div>}
        {!error && !hasContent && (
          <div className="flex h-full items-center justify-center text-sm text-muted-foreground">
            Open a JSON file to explore it.
          </div>
        )}
        {!error && hasContent && <JsonTree nodes={nodes} onToggle={toggle} />}
      </main>
    </div>
  );
};
