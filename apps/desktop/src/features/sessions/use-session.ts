import { useCallback, useState } from "react";
import type { FileSchema } from "@/features/json-tree/types";
import { logger } from "@/lib/logger";
import { deriveSchema, getSession, setPrimaryDisplayKey } from "@/lib/tauri-ipc";

const SCHEMA_SAMPLE_LIMIT = 1000;

export interface UseSessionResult {
  schema: FileSchema | null;
  primaryKey: string | null;
  isLoading: boolean;
  error: string | null;
  load: () => Promise<void>;
  setPrimaryKey: (key: string | null) => Promise<void>;
}

/**
 * Loads the derived schema + persisted config for the open file, and persists
 * primary-display-key changes. `onApplied` re-initializes the tree so records
 * pick up (or drop) their labels.
 */
export const useSession = (onApplied: () => void): UseSessionResult => {
  const [schema, setSchema] = useState<FileSchema | null>(null);
  const [primaryKey, setPrimaryKeyState] = useState<string | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setIsLoading(true);
    setError(null);
    try {
      const [derived, session] = await Promise.all([
        deriveSchema(SCHEMA_SAMPLE_LIMIT),
        getSession(),
      ]);
      setSchema(derived);
      setPrimaryKeyState(session.primaryDisplayKey);
    } catch (cause) {
      const message = cause instanceof Error ? cause.message : String(cause);
      logger.error({ err: message }, "load session failed");
      setError(message);
    } finally {
      setIsLoading(false);
    }
  }, []);

  const setPrimaryKey = useCallback(
    async (key: string | null) => {
      try {
        await setPrimaryDisplayKey(key);
        setPrimaryKeyState(key);
        onApplied();
      } catch (cause) {
        const message = cause instanceof Error ? cause.message : String(cause);
        logger.error({ err: message }, "set primary display key failed");
        setError(message);
      }
    },
    [onApplied],
  );

  return { schema, primaryKey, isLoading, error, load, setPrimaryKey };
};
