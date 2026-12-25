import { useCallback, useRef, useState } from "react";
import { logger } from "@/lib/logger";
import { getChildPosition, getChildren } from "@/lib/tauri-ipc";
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
  firstLoaded: 0,
  label: summary.label,
  countPending: summary.countPending,
  allLoaded: false,
});

export const isExpandable = (
  node: Pick<TreeNode, "kind" | "childCount" | "countPending">,
): boolean =>
  (node.kind === "object" || node.kind === "array") && (node.childCount > 0 || node.countPending);

/** Whether the same run of children is loaded in both snapshots of a node. */
const hasSameWindow = (a: TreeNode, b: TreeNode): boolean =>
  a.isExpanded === b.isExpanded &&
  a.firstLoaded === b.firstLoaded &&
  a.loadedCount === b.loadedCount;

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
  /** Replaces the tree with `root`, opened to its first page of children. */
  open: (root: NodeSummary) => void;
  reset: (root: NodeSummary) => void;
  /** Backfills the root node's childCount/preview once the index reports them. */
  patchRootNode: (summary: NodeSummary) => void;
  toggle: (node: TreeNode) => void;
  loadMore: (nodeId: string) => Promise<void>;
  /** Fetches the page before the first loaded child. */
  loadEarlier: (nodeId: string) => Promise<void>;
  /** Expands every ancestor in `path` (root → target), loading the page that
   * holds each step, and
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
  // Node ids are byte offsets, so two files share them. A page requested before
  // a re-seed must not be spliced into the tree that replaced it.
  const epochRef = useRef(0);
  const revealRef = useRef(0);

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
      epochRef.current += 1;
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
        { ...target, isExpanded: false, loadedCount: 0, firstLoaded: 0 },
        ...current.slice(end),
      ]);
    },
    [commit],
  );

  const expand = useCallback(
    async (node: TreeNode) => {
      const epoch = epochRef.current;
      setLoading(node.id, true);
      try {
        const children = await getChildren(node.ref, 0, CHILD_PAGE_LIMIT);
        if (epoch !== epochRef.current) return;
        const current = nodesRef.current;
        const index = current.findIndex((entry) => entry.id === node.id);
        const parent = current[index];
        // Already expanded: a second click landed while the first was loading.
        if (index === -1 || !parent || parent.isExpanded) {
          return;
        }
        const childNodes = children.map((child) => toTreeNode(child, parent.depth + 1));
        // A short page proves there is nothing more to fetch. It does not
        // establish `childCount`: rows are post-filter, the count is structural,
        // and the two diverge whenever a hidden field is configured. The count
        // comes from the index (via `patchRootNode`), never from paging.
        const allLoaded = childNodes.length < CHILD_PAGE_LIMIT;
        commit([
          ...current.slice(0, index),
          {
            ...parent,
            isExpanded: true,
            isLoading: false,
            loadedCount: childNodes.length,
            firstLoaded: 0,
            allLoaded,
          },
          ...childNodes,
          ...current.slice(index + 1),
        ]);
      } catch (cause) {
        if (epoch !== epochRef.current) return;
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
      // Termination is `allLoaded`, not a comparison against `childCount` —
      // filtered rows make `loadedCount` stop short of the structural total.
      if (!node || node.allLoaded) {
        return;
      }
      const epoch = epochRef.current;
      setLoading(nodeId, true);
      try {
        const more = await getChildren(
          node.ref,
          node.firstLoaded + node.loadedCount,
          CHILD_PAGE_LIMIT,
        );
        if (epoch !== epochRef.current) return;
        const current = nodesRef.current;
        const index = current.findIndex((entry) => entry.id === nodeId);
        const parent = current[index];
        // The same page may have been spliced, or the node collapsed, meanwhile.
        if (index === -1 || !parent || !hasSameWindow(parent, node)) {
          return;
        }
        const insertAt = subtreeEnd(current, index, parent.depth);
        const childNodes = more.map((child) => toTreeNode(child, parent.depth + 1));
        const loadedCount = parent.loadedCount + childNodes.length;
        const allLoaded = childNodes.length < CHILD_PAGE_LIMIT;
        commit([
          ...current.slice(0, index),
          {
            ...parent,
            isLoading: false,
            loadedCount,
            allLoaded,
          },
          ...current.slice(index + 1, insertAt),
          ...childNodes,
          ...current.slice(insertAt),
        ]);
      } catch (cause) {
        if (epoch !== epochRef.current) return;
        const message = cause instanceof Error ? cause.message : String(cause);
        logger.error({ err: message }, "get_children (load more) failed");
        setLoading(nodeId, false);
      }
    },
    [commit, setLoading],
  );

  const loadEarlier = useCallback(
    async (nodeId: string) => {
      const node = nodesRef.current.find((entry) => entry.id === nodeId);
      if (!node || node.firstLoaded === 0) {
        return;
      }
      const epoch = epochRef.current;
      const start = Math.max(0, node.firstLoaded - CHILD_PAGE_LIMIT);
      setLoading(nodeId, true);
      try {
        const earlier = await getChildren(node.ref, start, node.firstLoaded - start);
        if (epoch !== epochRef.current) return;
        const current = nodesRef.current;
        const index = current.findIndex((entry) => entry.id === nodeId);
        const parent = current[index];
        if (index === -1 || !parent || !hasSameWindow(parent, node)) {
          return;
        }
        commit([
          ...current.slice(0, index),
          {
            ...parent,
            isLoading: false,
            firstLoaded: start,
            loadedCount: parent.loadedCount + earlier.length,
          },
          ...earlier.map((child) => toTreeNode(child, parent.depth + 1)),
          ...current.slice(index + 1),
        ]);
      } catch (cause) {
        if (epoch !== epochRef.current) return;
        const message = cause instanceof Error ? cause.message : String(cause);
        logger.error({ err: message }, "get_children (load earlier) failed");
        setLoading(nodeId, false);
      }
    },
    [commit, setLoading],
  );

  /** Makes the child starting at `target` visible under an expanded node. The
   * next page is appended; anything further replaces the loaded children with
   * the page around the target, so the cost does not grow with its position. */
  const revealChild = useCallback(
    async (nodeId: string, target: NodeRef) => {
      const node = nodesRef.current.find((entry) => entry.id === nodeId);
      if (!node?.isExpanded) return;
      const epoch = epochRef.current;
      setLoading(nodeId, true);
      try {
        const position = await getChildPosition(node.ref, target.offset);
        if (epoch !== epochRef.current) return;
        const loadedEnd = node.firstLoaded + node.loadedCount;
        if (position === null) {
          setLoading(nodeId, false);
          return;
        }
        if (!node.allLoaded && position >= loadedEnd && position < loadedEnd + CHILD_PAGE_LIMIT) {
          await loadMore(nodeId);
          return;
        }
        const start = position - (position % CHILD_PAGE_LIMIT);
        const page = await getChildren(node.ref, start, CHILD_PAGE_LIMIT);
        if (epoch !== epochRef.current) return;
        const current = nodesRef.current;
        const index = current.findIndex((entry) => entry.id === nodeId);
        const parent = current[index];
        if (!parent?.isExpanded) return;
        commit([
          ...current.slice(0, index),
          {
            ...parent,
            isLoading: false,
            firstLoaded: start,
            loadedCount: page.length,
            allLoaded: page.length < CHILD_PAGE_LIMIT,
          },
          ...page.map((child) => toTreeNode(child, parent.depth + 1)),
          ...current.slice(subtreeEnd(current, index, parent.depth)),
        ]);
      } catch (cause) {
        if (epoch !== epochRef.current) return;
        const message = cause instanceof Error ? cause.message : String(cause);
        logger.error({ err: message }, "revealing a child failed");
        setLoading(nodeId, false);
      }
    },
    [commit, setLoading, loadMore],
  );

  const expandPath = useCallback(
    async (path: NodeRef[]): Promise<number> => {
      const epoch = epochRef.current;
      revealRef.current += 1;
      const reveal = revealRef.current;
      // `path` is root → … → parent → target; expand every entry except the
      // target, loading the page of each ancestor that holds the next entry.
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
        if (!nodesRef.current.some((entry) => entry.id === nextId)) {
          await revealChild(ancestorId, nextRef);
        }
        // A newer reveal may already have replaced the rows this one loaded.
        if (epoch !== epochRef.current || reveal !== revealRef.current) return -1;
      }

      const target = path[path.length - 1];
      if (!target) {
        return -1;
      }
      return nodesRef.current.findIndex((entry) => entry.id === String(target.offset));
    },
    [expand, revealChild],
  );

  const open = useCallback(
    (root: NodeSummary) => {
      reset(root);
      const node = nodesRef.current[0];
      if (node && isExpandable(node)) {
        void expand(node);
      }
    },
    [reset, expand],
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
      const chains: Array<{ path: NodeRef[]; opensLast: boolean }> = [];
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
        chains.push({ path: chain, opensLast: true });
        // Return to the loaded page too, by way of the first child on it.
        const firstChild = current[i + 1];
        if (target.firstLoaded > 0 && firstChild) {
          chains.push({ path: [...chain, firstChild.ref], opensLast: false });
        }
      }
      reset(root);
      const epoch = epochRef.current;
      // Replay shortest chains first so each ancestor is in place before its
      // descendants try to expand under it.
      chains.sort((a, b) => a.path.length - b.path.length);
      for (const { path, opensLast } of chains) {
        // `expandPath` opens everything *up to* its last entry, because for
        // search reveal that entry is the match being scrolled to, not a node
        // to open. Here the last entry is itself a node the user had expanded,
        // so it has to be opened too — otherwise every chain loses its deepest
        // level, and a root-only expansion is lost entirely.
        await expandPath(path);
        if (epoch !== epochRef.current) return;
        const deepest = path[path.length - 1];
        if (!deepest || !opensLast) continue;
        const node = nodesRef.current.find((entry) => entry.id === String(deepest.offset));
        if (node && !node.isExpanded && isExpandable(node)) {
          await expand(node);
        }
      }
    },
    [reset, expand, expandPath],
  );

  return { nodes, open, reset, patchRootNode, toggle, loadMore, loadEarlier, expandPath, refresh };
};
