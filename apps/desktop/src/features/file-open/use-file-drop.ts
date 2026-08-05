import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useEffect, useState } from "react";

const JSON_EXTENSIONS = /\.(json|jsonl|ndjson|geojson)$/i;

const findJsonPath = (paths: string[]): string | null =>
  paths.find((path) => JSON_EXTENSIONS.test(path)) ?? null;

/** Listens for OS-level file drops on the Tauri webview.
 * Returns `isDragging` for the overlay; the dropped JSON path goes to `onDrop`. */
export const useFileDrop = (onDrop: (path: string) => void): boolean => {
  const [isDragging, setIsDragging] = useState(false);

  useEffect(() => {
    let unlisten: UnlistenFn | null = null;
    let cancelled = false;

    void getCurrentWebview()
      .onDragDropEvent((event) => {
        switch (event.payload.type) {
          case "enter":
          case "over":
            setIsDragging(true);
            break;
          case "leave":
            setIsDragging(false);
            break;
          case "drop": {
            setIsDragging(false);
            const path = findJsonPath(event.payload.paths);
            if (path) {
              onDrop(path);
            }
            break;
          }
        }
      })
      .then((u) => {
        if (cancelled) {
          u();
        } else {
          unlisten = u;
        }
      })
      .catch(() => {
        /* webview not available (e.g. dev:web outside Tauri) */
      });

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [onDrop]);

  return isDragging;
};
