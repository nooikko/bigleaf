import { Button } from "@nok/ui/components";
import { FolderOpen, Settings } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useOpenFile } from "@/features/file-open/use-open-file";
import { JsonTree, type JsonTreeHandle } from "@/features/json-tree/json-tree";
import type { HitInfo, NodeSummary } from "@/features/json-tree/types";
import { useFlatTree } from "@/features/json-tree/use-flat-tree";
import { SearchBar } from "@/features/search/search-bar";
import { useSearch } from "@/features/search/use-search";
import { SessionPanel } from "@/features/sessions/session-panel";

const containerPreview = (kind: NodeSummary["kind"], count: number): string => {
  const label = `${count} ${kind === "object" ? "key" : "item"}${count === 1 ? "" : "s"}`;
  return kind === "object" ? `{ ${label} }` : `[ ${label} ]`;
};

export const App = () => {
  const { nodes, reset, patchRootNode, toggle, loadMore, expandPath, refresh } = useFlatTree();
  const rootRef = useRef<NodeSummary | null>(null);

  const handleOpened = useCallback(
    (root: NodeSummary) => {
      rootRef.current = root;
      reset(root);
    },
    [reset],
  );
  // The root opens with a deferred child count; backfill it (and the preview)
  // in place once the background index reports the exact number.
  const handleRootCount = useCallback(
    (childCount: number) => {
      const root = rootRef.current;
      if (!root?.countPending || !Number.isFinite(childCount)) {
        return;
      }
      const patched: NodeSummary = {
        ...root,
        childCount,
        preview: containerPreview(root.kind, childCount),
        countPending: false,
      };
      rootRef.current = patched;
      patchRootNode(patched);
    },
    [patchRootNode],
  );

  const { open, fileName, error, isOpening, indexState, indexProgress } = useOpenFile(
    handleOpened,
    handleRootCount,
  );

  // After a config change, re-fetch with the new options but keep the user's
  // open paths + scroll position so they don't lose their place.
  const refreshAndPreservePlace = useCallback(async () => {
    if (!rootRef.current) return;
    const topNodeId = treeRef.current?.getTopNodeId() ?? null;
    await refresh(rootRef.current);
    if (topNodeId) {
      // Wait one frame so the virtualizer has measured the replayed rows.
      requestAnimationFrame(() => treeRef.current?.scrollToNode(topNodeId, "start"));
    }
  }, [refresh]);

  const hasContent = nodes.length > 0;
  const indexReady = indexState === "ready" || indexState === "partial";
  const search = useSearch(indexReady);

  const [panelOpen, setPanelOpen] = useState(false);
  const treeRef = useRef<JsonTreeHandle>(null);
  const currentHit = search.hits[search.currentIndex] ?? null;

  // Reveal the current match: expand its ancestor path (paging as needed), then
  // scroll it into view once the tree has re-rendered.
  useEffect(() => {
    if (!currentHit) {
      return;
    }
    let cancelled = false;
    void (async () => {
      const index = await expandPath([...currentHit.ancestorPath, currentHit.node]);
      if (cancelled || index < 0) {
        return;
      }
      requestAnimationFrame(() => treeRef.current?.scrollToNode(String(currentHit.node.offset)));
    })();
    return () => {
      cancelled = true;
    };
  }, [currentHit, expandPath]);

  const hitMap = useMemo(() => {
    const map = new Map<string, HitInfo>();
    search.hits.forEach((hit, i) => {
      map.set(String(hit.node.offset), {
        keySpans: hit.keySpans,
        previewSpans: hit.previewSpans,
        isCurrent: i === search.currentIndex,
      });
    });
    return map;
  }, [search.hits, search.currentIndex]);

  return (
    <div className="flex h-screen w-screen flex-col bg-background text-foreground">
      <header className="flex h-12 shrink-0 items-center gap-3 border-b px-3">
        <Button size="sm" variant="outline" disabled={isOpening} onClick={() => void open()}>
          <FolderOpen />
          {isOpening ? "Opening…" : "Open JSON"}
        </Button>
        <span className="truncate text-muted-foreground text-sm">{fileName ?? "No file open"}</span>
        {indexState === "indexing" && (
          <span className="shrink-0 text-muted-foreground text-xs">
            Indexing… {Math.round(indexProgress * 100)}%
          </span>
        )}
        {hasContent && (
          <div className="ml-auto flex items-center gap-1">
            <SearchBar search={search} disabled={!indexReady} />
            <Button
              size="icon"
              variant="ghost"
              className="size-7"
              onClick={() => setPanelOpen((open) => !open)}
              title="File settings"
            >
              <Settings />
            </Button>
          </div>
        )}
      </header>
      <main className="min-h-0 flex-1">
        {error && <div className="p-4 text-destructive text-sm">{error}</div>}
        {!error && !hasContent && (
          <div className="flex h-full items-center justify-center text-muted-foreground text-sm">
            Open a JSON file to explore it.
          </div>
        )}
        {!error && hasContent && (
          <JsonTree
            ref={treeRef}
            nodes={nodes}
            onToggle={toggle}
            onLoadMore={loadMore}
            hitMap={hitMap}
          />
        )}
      </main>
      {panelOpen && <SessionPanel
          onClose={() => setPanelOpen(false)}
          onApplied={() => void refreshAndPreservePlace()}
        />}
    </div>
  );
};
