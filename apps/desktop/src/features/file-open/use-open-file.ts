import { useCallback, useRef, useState } from "react";
import type { NodeSummary } from "@/features/json-tree/types";
import { logger } from "@/lib/logger";
import { recordRecentFile, removeRecentFile } from "@/lib/recent-files";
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

  const requestRef = useRef(0);

  const handleProgress = useCallback((event: IndexProgress) => {
    switch (event.kind) {
      case "indexing":
        setIndexProgress(event.totalBytes > 0 ? event.bytesScanned / event.totalBytes : 0);
        break;
      case "indexComplete":
        setIndexProgress(1);
        setIndexState(event.isPartial ? "partial" : "ready");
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
  }, []);

  const openPath = useCallback(
    async (path: string) => {
      // Events from a build this open has superseded describe another file.
      requestRef.current += 1;
      const request = requestRef.current;
      const isCurrent = () => request === requestRef.current;
      // A small file can finish indexing before `openFile` resolves, so the
      // root's count may arrive before there is a root to give it to.
      let isRootOpen = false;
      let earlyRootCount: number | null = null;
      let isRejected = false;
      const onProgress = (event: IndexProgress) => {
        if (!isCurrent()) return;
        handleProgress(event);
        if (event.kind === "error") isRejected = true;
        if (event.kind !== "indexComplete") return;
        if (isRootOpen) {
          onRootCount(event.rootChildCount);
        } else {
          earlyRootCount = event.rootChildCount;
        }
      };
      setIsOpening(true);
      setIndexState("indexing");
      setIndexProgress(0);
      try {
        const root = await openFile(path, onProgress);
        if (!isCurrent()) return;
        // Cleared only now: an error hides the tree of the file that failed, and
        // dropping it sooner would show that tree while this one opens.
        if (!isRejected) setError(null);
        onOpened(root);
        isRootOpen = true;
        if (earlyRootCount !== null) onRootCount(earlyRootCount);
        setFileName(path.split(/[/\\]/).pop() ?? path);
        recordRecentFile(path);
      } catch (cause) {
        if (!isCurrent()) return;
        removeRecentFile(path);
        const message = cause instanceof Error ? cause.message : String(cause);
        logger.error({ err: message }, "open_file failed");
        setError(message);
        setIndexState("error");
      } finally {
        if (isCurrent()) setIsOpening(false);
      }
    },
    [onOpened, onRootCount, handleProgress],
  );

  const open = useCallback(async () => {
    const path = await pickJsonFile();
    if (!path) {
      return;
    }
    await openPath(path);
  }, [openPath]);

  return { open, openPath, fileName, error, isOpening, indexState, indexProgress };
};
