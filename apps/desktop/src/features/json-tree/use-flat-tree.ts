import { useCallback, useState } from "react";
import { logger } from "@/lib/logger";
import { getChildren } from "@/lib/tauri-ipc";
import type { NodeSummary, TreeNode } from "./types";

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
});

const isExpandable = (node: TreeNode): boolean =>
  (node.kind === "object" || node.kind === "array") && node.childCount > 0;

export interface UseFlatTreeResult {
  nodes: TreeNode[];
  reset: (root: NodeSummary) => void;
  toggle: (node: TreeNode) => void;
}

/**
 * Maintains the flattened list of currently-visible tree nodes. All updates
 * are immutable (new arrays), and children are lazily fetched from the Rust
 * engine on expand so the UI only ever holds the expanded slice of the tree.
 */
export const useFlatTree = (): UseFlatTreeResult => {
  const [nodes, setNodes] = useState<TreeNode[]>([]);

  const reset = useCallback((root: NodeSummary) => {
    setNodes([toTreeNode(root, 0)]);
  }, []);

  const collapse = useCallback((id: string) => {
    setNodes((current) => {
      const index = current.findIndex((entry) => entry.id === id);
      if (index === -1) {
        return current;
      }
      const target = current[index];
      if (!target) {
        return current;
      }
      let end = index + 1;
      while (end < current.length) {
        const candidate = current[end];
        if (!candidate || candidate.depth <= target.depth) {
          break;
        }
        end += 1;
      }
      return [...current.slice(0, index), { ...target, isExpanded: false }, ...current.slice(end)];
    });
  }, []);

  const expand = useCallback(async (node: TreeNode) => {
    setNodes((current) =>
      current.map((entry) => (entry.id === node.id ? { ...entry, isLoading: true } : entry)),
    );
    try {
      const children = await getChildren(node.ref, 0, CHILD_PAGE_LIMIT);
      setNodes((current) => {
        const index = current.findIndex((entry) => entry.id === node.id);
        if (index === -1) {
          return current;
        }
        const parent = current[index];
        if (!parent) {
          return current;
        }
        const childNodes = children.map((child) => toTreeNode(child, parent.depth + 1));
        return [
          ...current.slice(0, index),
          { ...parent, isExpanded: true, isLoading: false },
          ...childNodes,
          ...current.slice(index + 1),
        ];
      });
    } catch (cause) {
      const message = cause instanceof Error ? cause.message : String(cause);
      logger.error({ err: message }, "get_children failed");
      setNodes((current) =>
        current.map((entry) => (entry.id === node.id ? { ...entry, isLoading: false } : entry)),
      );
    }
  }, []);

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

  return { nodes, reset, toggle };
};
