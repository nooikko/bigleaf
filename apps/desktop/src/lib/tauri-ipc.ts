import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import type { NodeRef, NodeSummary } from "@/features/json-tree/types";

const JSON_EXTENSIONS = ["json", "jsonl", "ndjson", "geojson"];

/** Opens the native file picker and returns the chosen path, if any. */
export const pickJsonFile = async (): Promise<string | null> => {
  const selected = await openDialog({
    multiple: false,
    directory: false,
    filters: [{ name: "JSON", extensions: JSON_EXTENSIONS }],
  });
  return typeof selected === "string" ? selected : null;
};

/** Opens + indexes a file, returning a summary of its root node. */
export const openFile = (path: string): Promise<NodeSummary> =>
  invoke<NodeSummary>("open_file", { path });

/** Fetches a page of a node's immediate children from the Rust engine. */
export const getChildren = (node: NodeRef, offset: number, limit: number): Promise<NodeSummary[]> =>
  invoke<NodeSummary[]>("get_children", { node, offset, limit });

/** Fetches the raw JSON text of a node. */
export const getValue = (node: NodeRef): Promise<string> => invoke<string>("get_value", { node });
