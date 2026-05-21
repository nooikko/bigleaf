/**
 * IPC DTOs — these mirror the `serde`-serialized structs in
 * `crates/json-engine` (camelCase field names). Keep them in sync with
 * `index.rs`; a future iteration can generate them with `ts-rs`.
 */
export type NodeKind = "object" | "array" | "string" | "number" | "bool" | "null";

export interface NodeRef {
  offset: number;
  len: number;
}

export interface NodeSummary {
  node: NodeRef;
  key: string | null;
  kind: NodeKind;
  childCount: number;
  preview: string;
}

/** A node as tracked in the flattened, virtualized tree view. */
export interface TreeNode {
  /** Stable React key — the node's byte offset is unique within the file. */
  id: string;
  ref: NodeRef;
  key: string | null;
  kind: NodeKind;
  childCount: number;
  preview: string;
  depth: number;
  isExpanded: boolean;
  isLoading: boolean;
}
