import { Button } from "@bigleaf/ui/components";
import { FolderOpen, Moon, Settings, Sun } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { DropOverlay } from "@/features/file-open/drop-overlay";
import { EmptyState } from "@/features/file-open/empty-state";
import { IndexingBar } from "@/features/file-open/indexing-bar";
import { useFileDrop } from "@/features/file-open/use-file-drop";
import { useOpenFile } from "@/features/file-open/use-open-file";
import { JsonTree, type JsonTreeHandle } from "@/features/json-tree/json-tree";
import type { HitInfo, NodeSummary, TreeNode } from "@/features/json-tree/types";
import { useFlatTree } from "@/features/json-tree/use-flat-tree";
import { SearchBar, type SearchBarHandle } from "@/features/search/search-bar";
import { useSearch } from "@/features/search/use-search";
import { SessionPanel } from "@/features/sessions/session-panel";
import { logger } from "@/lib/logger";
import { isMacOS, shortcutLabel } from "@/lib/platform";
import { getValue } from "@/lib/tauri-ipc";
import { useTheme } from "@/lib/theme";

const containerPreview = (kind: NodeSummary["kind"], count: number): string => {
  const label = `${count} ${kind === "object" ? "key" : "item"}${count === 1 ? "" : "s"}`;
  return kind === "object" ? `{ ${label} }` : `[ ${label} ]`;
};

const FOCUS_PULSE_MS = 480;

/** Time for a revealed row to expand and be measured before its match is checked. */
const REVEAL_SETTLE_MS = 80;
/** Height of the header and breadcrumb, which cover the top of the window. */
const REVEAL_MARGIN_PX = 64;

// Room for the macOS traffic lights, which overlay the content area. Windows
// and Linux draw their controls in their own title bar, so the gap there would
// just be dead space at the wrong end of the header.
const TITLEBAR_INSET = isMacOS() ? "pl-[82px]" : "pl-3";

export const App = () => {
  const {
    nodes,
    open: openTree,
    patchRootNode,
    toggle,
    loadMore,
    loadEarlier,
    expandPath,
    refresh,
  } = useFlatTree();
  const rootRef = useRef<NodeSummary | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  // Identifies the open document, so per-file UI is rebuilt when it changes.
  const [documentId, setDocumentId] = useState(0);

  const handleOpened = useCallback(
    (root: NodeSummary) => {
      rootRef.current = root;
      openTree(root);
      setSelectedId(null);
      setDocumentId((id) => id + 1);
    },
    [openTree],
  );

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

  const { open, openPath, fileName, error, isOpening, indexState, indexProgress } = useOpenFile(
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

  const hasContent = nodes.length > 0 && error === null;
  const indexReady = indexState === "ready" || indexState === "partial";
  const search = useSearch(indexReady);
  const { theme, toggle: toggleTheme } = useTheme();

  const [panelOpen, setPanelOpen] = useState(false);
  const [revealed, setRevealed] = useState<{ id: string } | null>(null);
  const [focusPulseId, setFocusPulseId] = useState<string | null>(null);
  const treeRef = useRef<JsonTreeHandle>(null);
  const searchRef = useRef<SearchBarHandle>(null);
  const pulseTimeoutRef = useRef<number | null>(null);
  const currentHit = search.hits[search.currentIndex] ?? null;

  const handleDrop = useCallback(
    (path: string) => {
      void openPath(path);
    },
    [openPath],
  );
  const isDragging = useFileDrop(handleDrop);

  const triggerPulse = useCallback((nodeId: string) => {
    setFocusPulseId(nodeId);
    if (pulseTimeoutRef.current !== null) {
      window.clearTimeout(pulseTimeoutRef.current);
    }
    pulseTimeoutRef.current = window.setTimeout(() => {
      setFocusPulseId((current) => (current === nodeId ? null : current));
      pulseTimeoutRef.current = null;
    }, FOCUS_PULSE_MS);
  }, []);

  useEffect(
    () => () => {
      if (pulseTimeoutRef.current !== null) {
        window.clearTimeout(pulseTimeoutRef.current);
      }
    },
    [],
  );

  // Track whether the user is currently driving the UI with the keyboard.
  // Arrow-key navigation scrolls the viewport but the mouse stays put on
  // screen, so each scroll step moves a different row under the cursor —
  // which then picks up `:hover` and reads as a second selection drifting
  // alongside the real one. While in keyboard mode, CSS suppresses hover
  // on tree rows; the very next mousemove restores it.
  useEffect(() => {
    const setMode = (mode: "keyboard" | "mouse") => {
      if (document.documentElement.dataset.inputMode !== mode) {
        document.documentElement.dataset.inputMode = mode;
      }
    };
    setMode("mouse");
    const onKey = (event: KeyboardEvent) => {
      if (event.key.startsWith("Arrow")) setMode("keyboard");
    };
    const onMove = () => setMode("mouse");
    window.addEventListener("keydown", onKey);
    window.addEventListener("mousemove", onMove, { passive: true });
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("mousemove", onMove);
    };
  }, []);

  const handleCopy = useCallback(async (node: TreeNode) => {
    try {
      const raw = await getValue(node.ref);
      await navigator.clipboard.writeText(raw);
    } catch (cause) {
      const message = cause instanceof Error ? cause.message : String(cause);
      logger.warn({ err: message }, "copy_value_failed");
    }
  }, []);

  // Cmd/Ctrl+F focuses search; Cmd/Ctrl+O opens the file picker; arrows move the
  // selection; Enter expands/collapses; Alt+C copies the selected value.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const mod = event.metaKey || event.ctrlKey;
      if (mod && (event.key === "f" || event.key === "F")) {
        if (hasContent && indexReady) {
          event.preventDefault();
          searchRef.current?.focus();
        }
        return;
      }
      if (mod && (event.key === "o" || event.key === "O")) {
        event.preventDefault();
        void open();
        return;
      }
      if (!hasContent) return;
      const target = event.target as HTMLElement | null;
      if (target?.closest("input, textarea, select, [role=dialog]")) return;
      if (event.key === "Enter" && target?.closest("button")) return;

      const currentIndex = selectedId ? nodes.findIndex((n) => n.id === selectedId) : -1;
      // Keyboard navigation must move DOM focus together with selection state.
      // Otherwise the originally-clicked button keeps the focus outline while
      // the selection background marches off with each arrow press, leaving
      // two visibly offset highlights. `preventScroll` avoids fighting our
      // own `scrollToNode` centering; the row may not be in the DOM yet (the
      // virtualizer renders on the next frame), so focus on rAF.
      const selectAndFocus = (id: string) => {
        setSelectedId(id);
        treeRef.current?.scrollToNode(id);
        requestAnimationFrame(() => {
          const el = document.querySelector<HTMLElement>(`[data-node-id="${id}"]`);
          el?.focus({ preventScroll: true });
        });
      };
      const moveTo = (idx: number) => {
        if (idx < 0 || idx >= nodes.length) return;
        const target = nodes[idx];
        if (!target) return;
        selectAndFocus(target.id);
      };

      if (event.key === "ArrowDown") {
        event.preventDefault();
        moveTo(currentIndex === -1 ? 0 : Math.min(nodes.length - 1, currentIndex + 1));
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        moveTo(Math.max(0, currentIndex - 1));
      } else if (event.key === "ArrowRight") {
        event.preventDefault();
        const node = nodes[currentIndex];
        if (node && !node.isExpanded) toggle(node);
      } else if (event.key === "ArrowLeft") {
        event.preventDefault();
        const node = nodes[currentIndex];
        if (node?.isExpanded) {
          toggle(node);
        } else if (node) {
          const parent = nodes
            .slice(0, currentIndex)
            .reverse()
            .find((n) => n.depth < node.depth);
          if (parent) selectAndFocus(parent.id);
        }
      } else if (event.key === "Enter") {
        const node = nodes[currentIndex];
        if (node && (node.kind === "object" || node.kind === "array")) {
          event.preventDefault();
          toggle(node);
        }
      } else if (event.altKey && event.code === "KeyC") {
        // Matched by physical key: Option+C types "ç" on macOS.
        const node = nodes[currentIndex];
        if (node) {
          event.preventDefault();
          void handleCopy(node);
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, hasContent, indexReady, nodes, selectedId, toggle, handleCopy]);

  // Reveal the current match: expand its ancestor path, scroll, and pulse.
  // biome-ignore lint/correctness/useExhaustiveDependencies: a repeated request for the same match must run again
  useEffect(() => {
    if (!currentHit) return;
    let cancelled = false;
    void (async () => {
      const index = await expandPath([...currentHit.ancestorPath, currentHit.node]);
      if (cancelled || index < 0) return;
      setRevealed({ id: String(currentHit.node.offset) });
    })();
    return () => {
      cancelled = true;
    };
  }, [currentHit, search.revealRequest, expandPath]);

  // Runs once the rows `expandPath` loaded are rendered, so the target exists.
  useEffect(() => {
    if (!revealed) return;
    treeRef.current?.scrollToNode(revealed.id);
    triggerPulse(revealed.id);
    // Centring a tall row can still leave its match off screen.
    const timer = window.setTimeout(() => {
      const mark = document.querySelector(`[data-node-id="${revealed.id}"] mark`);
      const box = mark?.getBoundingClientRect();
      if (box && (box.top < REVEAL_MARGIN_PX || box.bottom > window.innerHeight)) {
        mark?.scrollIntoView({ block: "center" });
      }
    }, REVEAL_SETTLE_MS);
    return () => window.clearTimeout(timer);
  }, [revealed, triggerPulse]);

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

  const indexingActive = indexState === "indexing";

  const jumpToHit = useCallback(
    (hitIndex: number) => {
      search.setCurrentIndex(hitIndex);
    },
    [search.setCurrentIndex],
  );

  return (
    <div className="flex h-screen w-screen flex-col bg-background text-foreground">
      <header
        data-tauri-drag-region
        className={`relative flex h-9 shrink-0 items-center gap-3 border-b pr-2 ${TITLEBAR_INSET}`}
      >
        <div data-tauri-drag-region className="flex shrink-0 items-center gap-1.5 select-none">
          <span
            className="font-display text-[15px] leading-none tracking-tight text-foreground"
            style={{ fontVariationSettings: '"opsz" 96, "SOFT" 50' }}
          >
            bigleaf<span className="text-primary">.</span>
          </span>
          <span className="font-mono text-[10px] text-muted-foreground/50 leading-none">/</span>
          <span className="font-mono text-[10px] text-muted-foreground/80 leading-none tracking-tight">
            json viewer
          </span>
        </div>

        {hasContent && (
          <Button
            size="sm"
            variant="ghost"
            disabled={isOpening}
            onClick={() => void open()}
            className="h-6 gap-1.5 px-2 font-mono text-[10px]"
            title={`Open another file (${shortcutLabel("O")})`}
          >
            <FolderOpen className="size-3" />
            {isOpening ? "opening…" : "open"}
          </Button>
        )}

        {hasContent && fileName && (
          <span
            className="min-w-0 truncate font-mono text-[11px] text-muted-foreground"
            title={fileName}
          >
            {fileName}
          </span>
        )}

        {indexingActive && (
          <span className="shrink-0 font-mono text-[9px] text-muted-foreground/70 uppercase tracking-[0.15em]">
            indexing
          </span>
        )}

        {hasContent && indexState === "partial" && (
          <span
            className="shrink-0 font-mono text-[9px] text-muted-foreground/70 uppercase tracking-[0.15em]"
            title="This file is too large to index completely. Browsing covers all of it; search covers only the indexed part."
          >
            partial search
          </span>
        )}

        <div className="ml-auto flex shrink-0 items-center gap-1.5">
          {hasContent && <SearchBar ref={searchRef} search={search} disabled={!indexReady} />}
          <Button
            size="icon"
            variant="ghost"
            className="size-6"
            onClick={toggleTheme}
            title={theme === "dark" ? "Switch to light" : "Switch to dark"}
          >
            {theme === "dark" ? <Sun className="size-3.5" /> : <Moon className="size-3.5" />}
          </Button>
          {hasContent && (
            <Button
              size="icon"
              variant="ghost"
              className="size-6"
              onClick={() => setPanelOpen((next) => !next)}
              title="File settings"
            >
              <Settings className="size-3.5" />
            </Button>
          )}
        </div>

        <IndexingBar active={indexingActive} progress={indexProgress} />
      </header>

      <main className="relative flex min-h-0 flex-1 flex-col">
        {error && (
          <div
            role="alert"
            className="m-4 mb-0 shrink-0 rounded-md border border-destructive/30 bg-destructive/10 p-3 font-mono text-destructive text-xs"
          >
            {error}
          </div>
        )}
        {!hasContent && (
          <EmptyState
            key={error}
            onOpenPicker={() => void open()}
            onOpenPath={(path) => void openPath(path)}
            isOpening={isOpening}
          />
        )}
        {hasContent && (
          <JsonTree
            ref={treeRef}
            nodes={nodes}
            onToggle={toggle}
            onLoadMore={loadMore}
            onLoadEarlier={loadEarlier}
            hitMap={hitMap}
            hits={search.hits}
            currentHitIndex={search.currentIndex}
            onJumpToHit={jumpToHit}
            selectedId={selectedId}
            focusPulseId={focusPulseId}
            onSelect={setSelectedId}
            onCopy={(node) => void handleCopy(node)}
          />
        )}
      </main>

      <DropOverlay isVisible={isDragging} />
      {panelOpen && hasContent && (
        <SessionPanel
          key={documentId}
          onClose={() => setPanelOpen(false)}
          onApplied={() => void refreshAndPreservePlace().then(search.rerun)}
        />
      )}
    </div>
  );
};
