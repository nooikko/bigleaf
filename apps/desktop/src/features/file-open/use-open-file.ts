import { useCallback, useState } from "react";
import type { NodeSummary } from "@/features/json-tree/types";
import { logger } from "@/lib/logger";
import { openFile, pickJsonFile } from "@/lib/tauri-ipc";

export interface UseOpenFileResult {
  open: () => Promise<void>;
  fileName: string | null;
  error: string | null;
  isOpening: boolean;
}

/** Drives the open-file flow: native picker -> engine open -> `onOpened`. */
export const useOpenFile = (onOpened: (root: NodeSummary) => void): UseOpenFileResult => {
  const [fileName, setFileName] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [isOpening, setIsOpening] = useState(false);

  const open = useCallback(async () => {
    setError(null);
    const path = await pickJsonFile();
    if (!path) {
      return;
    }
    setIsOpening(true);
    try {
      const root = await openFile(path);
      onOpened(root);
      setFileName(path.split(/[/\\]/).pop() ?? path);
    } catch (cause) {
      const message = cause instanceof Error ? cause.message : String(cause);
      logger.error({ err: message }, "open_file failed");
      setError(message);
    } finally {
      setIsOpening(false);
    }
  }, [onOpened]);

  return { open, fileName, error, isOpening };
};
