import { useCallback, useState } from "react";
import type { NodeSummary } from "@/features/json-tree/types";
import { logger } from "@/lib/logger";
import { recordRecentFile } from "@/lib/recent-files";
import { type IndexProgress, openFile, pickJsonFile } from "@/lib/tauri-ipc";

/** Lifecycle of the background index build for the open file. */
export type IndexState = "idle" | "indexing" | "ready" | "partial" | "error";

export interface UseOpenFileResult {
  /** Native picker → open. */
  open: () => Promise<void>;
  /** Open a known path directly (drag-drop, recent files). */
  openPath: (path: string) => Promise<void>;
  fileName: string | null;
  error: string | null;
  isOpening: boolean;
  /** Whether the searchable index is ready (search waits on this). */
  indexState: IndexState;
  /** Index build progress, 0–1, while `indexState` is "indexing". */
  indexProgress: number;
}

/** Drives the open-file flow: native picker (or supplied path) -> engine open -> `onOpened`.
 * `onRootCount` backfills the root's child count when the index finishes. */
export const useOpenFile = (
  onOpened: (root: NodeSummary) => void,
  onRootCount: (count: number) => void,
): UseOpenFileResult => {
  const [fileName, setFileName] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [isOpening, setIsOpening] = useState(false);
  const [indexState, setIndexState] = useState<IndexState>("idle");
  const [indexProgress, setIndexProgress] = useState(0);

  const handleProgress = useCallback(
    (event: IndexProgress) => {
      switch (event.kind) {
        case "indexing":
          setIndexProgress(event.totalBytes > 0 ? event.bytesScanned / event.totalBytes : 0);
          break;
        case "indexComplete":
          setIndexProgress(1);
          setIndexState(event.isPartial ? "partial" : "ready");
          onRootCount(event.rootChildCount);
          break;
        case "error":
          setIndexState("error");
          // Surface it, don't just log it. The open path renders the tree from
          // an O(1) root shell before the index runs, so a file the index later
          // rejects (multi-document input, malformed values) is already on
          // screen showing only its first value. Setting the error replaces
          // that misleading tree with the reason.
          setError(event.message);
          logger.error({ err: event.message }, "index build failed");
          break;
      }
    },
    [onRootCount],
  );

  const openPath = useCallback(
    async (path: string) => {
      setError(null);
      setIsOpening(true);
      setIndexState("indexing");
      setIndexProgress(0);
      try {
        const root = await openFile(path, handleProgress);
        onOpened(root);
        setFileName(path.split(/[/\\]/).pop() ?? path);
        recordRecentFile(path);
      } catch (cause) {
        const message = cause instanceof Error ? cause.message : String(cause);
        logger.error({ err: message }, "open_file failed");
        setError(message);
        setIndexState("error");
      } finally {
        setIsOpening(false);
      }
    },
    [onOpened, handleProgress],
  );

  const open = useCallback(async () => {
    setError(null);
    const path = await pickJsonFile();
    if (!path) {
      return;
    }
    await openPath(path);
  }, [openPath]);

  return { open, openPath, fileName, error, isOpening, indexState, indexProgress };
};
