import { useCallback, useState } from "react";
import type { FileSchema } from "@/features/json-tree/types";
import { logger } from "@/lib/logger";
import {
  deriveSchema,
  getSession,
  setHiddenFields as ipcSetHiddenFields,
  setPreviewFields as ipcSetPreviewFields,
  setPrimaryDisplayKey,
} from "@/lib/tauri-ipc";

const SCHEMA_SAMPLE_LIMIT = 1000;

export interface UseSessionResult {
  schema: FileSchema | null;
  primaryKey: string | null;
  hiddenFields: string[];
  previewFields: string[];
  isLoading: boolean;
  error: string | null;
  load: () => Promise<void>;
  setPrimaryKey: (key: string | null) => Promise<void>;
  setHiddenFields: (fields: string[]) => Promise<void>;
  setPreviewFields: (fields: string[]) => Promise<void>;
}

/**
 * Loads the derived schema + persisted config for the open file and persists
 * config edits. `onApplied` re-seeds the tree so previews and visibility pick
 * up the new settings.
 */
export const useSession = (onApplied: () => void): UseSessionResult => {
  const [schema, setSchema] = useState<FileSchema | null>(null);
  const [primaryKey, setPrimaryKeyState] = useState<string | null>(null);
  const [hiddenFields, setHiddenFieldsState] = useState<string[]>([]);
  const [previewFields, setPreviewFieldsState] = useState<string[]>([]);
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
      setHiddenFieldsState(session.hiddenFields ?? []);
      setPreviewFieldsState(session.previewFields ?? []);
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

  const setHiddenFields = useCallback(
    async (fields: string[]) => {
      try {
        await ipcSetHiddenFields(fields);
        setHiddenFieldsState(fields);
        onApplied();
      } catch (cause) {
        const message = cause instanceof Error ? cause.message : String(cause);
        logger.error({ err: message }, "set hidden fields failed");
        setError(message);
      }
    },
    [onApplied],
  );

  const setPreviewFields = useCallback(
    async (fields: string[]) => {
      try {
        await ipcSetPreviewFields(fields);
        setPreviewFieldsState(fields);
        onApplied();
      } catch (cause) {
        const message = cause instanceof Error ? cause.message : String(cause);
        logger.error({ err: message }, "set preview fields failed");
        setError(message);
      }
    },
    [onApplied],
  );

  return {
    schema,
    primaryKey,
    hiddenFields,
    previewFields,
    isLoading,
    error,
    load,
    setPrimaryKey,
    setHiddenFields,
    setPreviewFields,
  };
};
