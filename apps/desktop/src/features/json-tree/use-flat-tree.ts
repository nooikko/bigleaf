import { useCallback, useRef, useState } from "react";
import { logger } from "@/lib/logger";
import { getChildren } from "@/lib/tauri-ipc";
import type { NodeRef, NodeSummary, TreeNode } from "./types";

const CHILD_PAGE_LIMIT = 1000;

const toTreeNode = (summary: NodeSummary, depth: number): TreeNode => ({
  id: String(summary.node.offset),
  ref: summary.node,
  key: summary.key,
  kind: summary.kind,
  childCount: summary.childCount,
  preview: summary.preview,
  depth,
  isExpanded: false,
  isLoading: false,
  loadedCount: 0,
  label: summary.label,
  countPending: summary.countPending,
});

const isExpandable = (node: TreeNode): boolean =>
  (node.kind === "object" || node.kind === "array") && (node.childCount > 0 || node.countPending);

/** Index just past `index`'s subtree: the first later row at depth <= `depth`. */
const subtreeEnd = (nodes: TreeNode[], index: number, depth: number): number => {
  let end = index + 1;
  while (end < nodes.length) {
    const candidate = nodes[end];
    if (!candidate || candidate.depth <= depth) {
      break;
    }
    end += 1;
  }
  return end;
};

export interface UseFlatTreeResult {
  nodes: TreeNode[];
  reset: (root: NodeSummary) => void;
  /** Backfills the root node's childCount/preview once the index reports them. */
  patchRootNode: (summary: NodeSummary) => void;
  toggle: (node: TreeNode) => void;
  loadMore: (nodeId: string) => Promise<void>;
  /** Expands every ancestor in `path` (root → target), paging as needed, and
   * returns the target's flat index (or -1 if it can't be revealed). */
  expandPath: (path: NodeRef[]) => Promise<number>;
  /** Re-seeds from `root` and replays the current expansion topology, so
   * config changes (hidden / preview / display-key) refresh previews without
   * collapsing the user's open paths. Subtrees that no longer exist (e.g. now
   * hidden) silently drop. */
  refresh: (root: NodeSummary) => Promise<void>;
}

/**
 * Maintains the flattened list of currently-visible tree nodes. `nodesRef`
 * mirrors the committed array synchronously so async flows (expandPath) can
 * read the latest state immediately after each `await`, without waiting for a
 * React re-render. All updates are immutable.
 */
export const useFlatTree = (): UseFlatTreeResult => {
  const [nodes, setNodes] = useState<TreeNode[]>([]);
  const nodesRef = useRef<TreeNode[]>([]);

  const commit = useCallback((next: TreeNode[]) => {
    nodesRef.current = next;
    setNodes(next);
  }, []);

  const setLoading = useCallback(
    (id: string, isLoading: boolean) => {
      commit(nodesRef.current.map((entry) => (entry.id === id ? { ...entry, isLoading } : entry)));
    },
    [commit],
  );

  const reset = useCallback(
    (root: NodeSummary) => {
      commit([toTreeNode(root, 0)]);
    },
    [commit],
  );

  // The root opens with a deferred count; once the index reports it, patch the
  // root row's count/preview in place (its loaded children, if any, are kept).
  const patchRootNode = useCallback(
    (summary: NodeSummary) => {
      commit(
        nodesRef.current.map((node, i) =>
          i === 0
            ? {
                ...node,
                childCount: summary.childCount,
                preview: summary.preview,
                countPending: summary.countPending,
              }
            : node,
        ),
      );
    },
    [commit],
  );

  const collapse = useCallback(
    (id: string) => {
      const current = nodesRef.current;
      const index = current.findIndex((entry) => entry.id === id);
      const target = current[index];
      if (index === -1 || !target) {
        return;
      }
      const end = subtreeEnd(current, index, target.depth);
      commit([
        ...current.slice(0, index),
        { ...target, isExpanded: false, loadedCount: 0 },
        ...current.slice(end),
      ]);
    },
    [commit],
  );

  const expand = useCallback(
    async (node: TreeNode) => {
      setLoading(node.id, true);
      try {
        const children = await getChildren(node.ref, 0, CHILD_PAGE_LIMIT);
        const current = nodesRef.current;
        const index = current.findIndex((entry) => entry.id === node.id);
        const parent = current[index];
        if (index === -1 || !parent) {
          return;
        }
        const childNodes = children.map((child) => toTreeNode(child, parent.depth + 1));
        // A short first page means all children are loaded — pin the exact count
        // and clear the pending flag (resolves a deferred-count root in place).
        const complete = childNodes.length < CHILD_PAGE_LIMIT;
        commit([
          ...current.slice(0, index),
          {
            ...parent,
            isExpanded: true,
            isLoading: false,
            loadedCount: childNodes.length,
            ...(complete ? { childCount: childNodes.length, countPending: false } : {}),
          },
          ...childNodes,
          ...current.slice(index + 1),
        ]);
      } catch (cause) {
        const message = cause instanceof Error ? cause.message : String(cause);
        logger.error({ err: message }, "get_children failed");
        setLoading(node.id, false);
      }
    },
    [commit, setLoading],
  );

  const loadMore = useCallback(
    async (nodeId: string) => {
      const node = nodesRef.current.find((entry) => entry.id === nodeId);
      // While the count is pending we don't know the total, so always try the
      // next page; otherwise stop once everything is loaded.
      if (!node || (!node.countPending && node.loadedCount >= node.childCount)) {
        return;
      }
      setLoading(nodeId, true);
      try {
        const more = await getChildren(node.ref, node.loadedCount, CHILD_PAGE_LIMIT);
        const current = nodesRef.current;
        const index = current.findIndex((entry) => entry.id === nodeId);
        const parent = current[index];
        if (index === -1 || !parent) {
          return;
        }
        const insertAt = subtreeEnd(current, index, parent.depth);
        const childNodes = more.map((child) => toTreeNode(child, parent.depth + 1));
        const loadedCount = parent.loadedCount + childNodes.length;
        // A short page means the end — pin the exact count and clear pending.
        const complete = childNodes.length < CHILD_PAGE_LIMIT;
        commit([
          ...current.slice(0, index),
          {
            ...parent,
            isLoading: false,
            loadedCount,
            ...(complete ? { childCount: loadedCount, countPending: false } : {}),
          },
          ...current.slice(index + 1, insertAt),
          ...childNodes,
          ...current.slice(insertAt),
        ]);
      } catch (cause) {
        const message = cause instanceof Error ? cause.message : String(cause);
        logger.error({ err: message }, "get_children (load more) failed");
        setLoading(nodeId, false);
      }
    },
    [commit, setLoading],
  );

  const expandPath = useCallback(
    async (path: NodeRef[]): Promise<number> => {
      // `path` is root → … → parent → target; expand every entry except the
      // target, paging each ancestor until the next entry becomes visible.
      for (let i = 0; i < path.length - 1; i += 1) {
        const ancestorRef = path[i];
        const nextRef = path[i + 1];
        if (!ancestorRef || !nextRef) {
          return -1;
        }
        const ancestorId = String(ancestorRef.offset);
        const nextId = String(nextRef.offset);

        const ancestor = nodesRef.current.find((entry) => entry.id === ancestorId);
        if (!ancestor) {
          return -1;
        }
        if (isExpandable(ancestor) && !ancestor.isExpanded) {
          await expand(ancestor);
        }
        while (!nodesRef.current.some((entry) => entry.id === nextId)) {
          const current = nodesRef.current.find((entry) => entry.id === ancestorId);
          if (!current || current.loadedCount >= current.childCount) {
            break;
          }
          await loadMore(ancestorId);
        }
      }

      const target = path[path.length - 1];
      if (!target) {
        return -1;
      }
      return nodesRef.current.findIndex((entry) => entry.id === String(target.offset));
    },
    [expand, loadMore],
  );

  const toggle = useCallback(
    (node: TreeNode) => {
      if (node.isExpanded) {
        collapse(node.id);
        return;
      }
      if (isExpandable(node)) {
        void expand(node);
      }
    },
    [collapse, expand],
  );

  const refresh = useCallback(
    async (root: NodeSummary) => {
      // Snapshot expansion: for each currently-expanded node, build its
      // [root → … → node] ref chain by walking the flat array backward looking
      // for the next-shallower depth (the flat tree is in pre-order).
      const current = nodesRef.current;
      const chains: NodeRef[][] = [];
      for (let i = 0; i < current.length; i += 1) {
        const target = current[i];
        if (!target?.isExpanded) continue;
        const chain: NodeRef[] = [target.ref];
        let neededDepth = target.depth - 1;
        for (let j = i - 1; j >= 0 && neededDepth >= 0; j -= 1) {
          const candidate = current[j];
          if (candidate && candidate.depth === neededDepth) {
            chain.unshift(candidate.ref);
            neededDepth -= 1;
          }
        }
        chains.push(chain);
      }
      commit([toTreeNode(root, 0)]);
      // Replay shortest chains first so each ancestor is in place before its
      // descendants try to expand under it.
      chains.sort((a, b) => a.length - b.length);
      for (const chain of chains) {
        // `expandPath` opens everything *up to* its last entry, because for
        // search reveal that entry is the match being scrolled to, not a node
        // to open. Here the last entry is itself a node the user had expanded,
        // so it has to be opened too — otherwise every chain loses its deepest
        // level, and a root-only expansion is lost entirely.
        await expandPath(chain);
        const deepest = chain[chain.length - 1];
        if (!deepest) continue;
        const node = nodesRef.current.find((entry) => entry.id === String(deepest.offset));
        if (node && !node.isExpanded && isExpandable(node)) {
          await expand(node);
        }
      }
    },
    [commit, expand, expandPath],
  );

  return { nodes, reset, patchRootNode, toggle, loadMore, expandPath, refresh };
};
