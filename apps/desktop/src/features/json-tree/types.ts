/**
 * IPC DTOs — these mirror the `serde`-serialized structs in
 * `crates/json-engine` (camelCase field names). Keep them in sync with
 * `index.rs` / `search.rs`; a future iteration can generate them with `ts-rs`.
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
  /** Primary-display-key value for object records, when configured. */
  label: string | null;
  /** True when `childCount` is not yet known (deferred to the background index). */
  countPending: boolean;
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
  /** How many of `childCount` children are currently spliced into the view. */
  loadedCount: number;
  label: string | null;
  /** True while the exact `childCount` is still being computed by the index. */
  countPending: boolean;
}

export type SearchScope = "keys" | "values" | "both";
export type SearchMode = "plain" | "regex";

/** Mirrors the engine's `SearchQuery`. */
export interface SearchQuery {
  pattern: string;
  scope: SearchScope;
  mode: SearchMode;
  caseSensitive: boolean;
  maxResults: number;
}

/** A highlight range in UTF-16 code units of the displayed string. */
export interface MatchSpan {
  start: number;
  end: number;
}

/** Mirrors the engine's `SearchHit`. */
export interface SearchHit {
  node: NodeRef;
  /** Root → … → parent (excludes the node itself); expand these to reveal it. */
  ancestorPath: NodeRef[];
  keySpans: MatchSpan[];
  previewSpans: MatchSpan[];
}

/** Per-node highlight info threaded into rows during a search. */
export interface HitInfo {
  keySpans: MatchSpan[];
  previewSpans: MatchSpan[];
  isCurrent: boolean;
}

/** One key in the derived record schema. */
export interface SchemaKey {
  key: string;
  count: number;
}

/** Mirrors the engine's `DerivedSchema`. */
export interface FileSchema {
  totalRecords: number;
  keys: SchemaKey[];
}

/** Mirrors the relevant part of the persisted `FileConfig`. */
export interface SessionConfig {
  primaryDisplayKey: string | null;
  /** Object keys to hide entirely when listing children of any object. */
  hiddenFields: string[];
  /** Object keys to inline in container previews (in the given order). */
  previewFields: string[];
}
