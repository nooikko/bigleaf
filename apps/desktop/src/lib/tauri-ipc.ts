import { Channel, invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import type { NodeRef, NodeSummary, SearchHit, SearchQuery } from "@/features/json-tree/types";

const JSON_EXTENSIONS = ["json", "jsonl", "ndjson", "geojson"];

/** Streamed by the backend while the structural index builds after open. */
export type IndexProgress =
  | { kind: "indexing"; nodesScanned: number; bytesScanned: number; totalBytes: number }
  | { kind: "indexComplete"; nodeCount: number; isPartial: boolean }
  | { kind: "error"; message: string };

/** Opens the native file picker and returns the chosen path, if any. */
export const pickJsonFile = async (): Promise<string | null> => {
  const selected = await openDialog({
    multiple: false,
    directory: false,
    filters: [{ name: "JSON", extensions: JSON_EXTENSIONS }],
  });
  return typeof selected === "string" ? selected : null;
};

/**
 * Opens a file, returning its root node immediately. The structural index is
 * built in the background; `onProgress` receives streamed build events.
 */
export const openFile = (
  path: string,
  onProgress: (event: IndexProgress) => void,
): Promise<NodeSummary> => {
  const channel = new Channel<IndexProgress>();
  channel.onmessage = onProgress;
  return invoke<NodeSummary>("open_file", { path, channel });
};

/** Fetches a page of a node's immediate children from the Rust engine. */
export const getChildren = (node: NodeRef, offset: number, limit: number): Promise<NodeSummary[]> =>
  invoke<NodeSummary[]>("get_children", { node, offset, limit });

/** Fetches the raw JSON text of a node. */
export const getValue = (node: NodeRef): Promise<string> => invoke<string>("get_value", { node });

/** Runs a full-document search against the (already built) structural index. */
export const searchFile = (query: SearchQuery): Promise<SearchHit[]> =>
  invoke<SearchHit[]>("search", { query });
