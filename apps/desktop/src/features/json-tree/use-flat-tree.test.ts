import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { NodeSummary } from "./types";
import { useFlatTree } from "./use-flat-tree";

vi.mock("@/lib/tauri-ipc", () => ({ getChildren: vi.fn() }));
vi.mock("@/lib/logger", () => ({ logger: { error: vi.fn(), warn: vi.fn() } }));

const { getChildren } = await import("@/lib/tauri-ipc");
const mockGetChildren = vi.mocked(getChildren);

const CHILD_PAGE_LIMIT = 1000;

/** A container summary. Offsets double as node ids, so they must be unique. */
const container = (offset: number, childCount: number, extra?: Partial<NodeSummary>) =>
  ({
    node: { offset, len: 100 },
    key: null,
    kind: "array",
    childCount,
    preview: `[ ${childCount} items ]`,
    label: null,
    countPending: false,
    ...extra,
  }) satisfies NodeSummary;

const leaf = (offset: number) =>
  ({
    node: { offset, len: 1 },
    key: `k${offset}`,
    kind: "number",
    childCount: 0,
    preview: String(offset),
    label: null,
    countPending: false,
  }) satisfies NodeSummary;

/** `n` leaf children with ids offset from `base`, for page-boundary cases. */
const leaves = (base: number, n: number) => Array.from({ length: n }, (_, i) => leaf(base + i));

beforeEach(() => {
  mockGetChildren.mockReset();
});

describe("useFlatTree", () => {
  it("seeds the tree from the root", () => {
    const { result } = renderHook(() => useFlatTree());
    act(() => result.current.reset(container(0, 3)));

    expect(result.current.nodes).toHaveLength(1);
    expect(result.current.nodes[0]?.id).toBe("0");
    expect(result.current.nodes[0]?.depth).toBe(0);
    expect(result.current.nodes[0]?.isExpanded).toBe(false);
  });

  it("splices children in on expand and removes them on collapse", async () => {
    mockGetChildren.mockResolvedValue([leaf(10), leaf(11), leaf(12)]);
    const { result } = renderHook(() => useFlatTree());
    act(() => result.current.reset(container(0, 3)));

    const root = result.current.nodes[0];
    if (!root) throw new Error("no root");
    await act(async () => result.current.toggle(root));

    await waitFor(() => expect(result.current.nodes).toHaveLength(4));
    expect(result.current.nodes.slice(1).map((n) => n.id)).toEqual(["10", "11", "12"]);
    expect(result.current.nodes.slice(1).every((n) => n.depth === 1)).toBe(true);

    const expanded = result.current.nodes[0];
    if (!expanded) throw new Error("no root");
    await act(async () => result.current.toggle(expanded));
    expect(result.current.nodes).toHaveLength(1);
  });

  describe("deferred root count", () => {
    it("treats a count-pending root as expandable despite childCount 0", async () => {
      mockGetChildren.mockResolvedValue([leaf(10)]);
      const { result } = renderHook(() => useFlatTree());
      act(() => result.current.reset(container(0, 0, { countPending: true, preview: "[ … ]" })));

      const root = result.current.nodes[0];
      if (!root) throw new Error("no root");
      await act(async () => result.current.toggle(root));

      // childCount is 0 while pending, so an isExpandable check that ignored
      // countPending would refuse to expand and the file would look empty.
      await waitFor(() => expect(result.current.nodes).toHaveLength(2));
    });

    it("pins the exact count when a short first page proves the end", async () => {
      mockGetChildren.mockResolvedValue(leaves(10, 2));
      const { result } = renderHook(() => useFlatTree());
      act(() => result.current.reset(container(0, 0, { countPending: true })));

      const root = result.current.nodes[0];
      if (!root) throw new Error("no root");
      await act(async () => result.current.toggle(root));

      await waitFor(() => expect(result.current.nodes[0]?.countPending).toBe(false));
      expect(result.current.nodes[0]?.childCount).toBe(2);
    });

    it("keeps the count pending when the first page is full", async () => {
      mockGetChildren.mockResolvedValue(leaves(1000, CHILD_PAGE_LIMIT));
      const { result } = renderHook(() => useFlatTree());
      act(() => result.current.reset(container(0, 0, { countPending: true })));

      const root = result.current.nodes[0];
      if (!root) throw new Error("no root");
      await act(async () => result.current.toggle(root));

      // A full page proves nothing about the total, so the flag must survive.
      await waitFor(() => expect(result.current.nodes).toHaveLength(CHILD_PAGE_LIMIT + 1));
      expect(result.current.nodes[0]?.countPending).toBe(true);
    });

    it("loads another page while the count is unknown", async () => {
      mockGetChildren.mockResolvedValueOnce(leaves(1000, CHILD_PAGE_LIMIT));
      const { result } = renderHook(() => useFlatTree());
      act(() => result.current.reset(container(0, 0, { countPending: true })));

      const root = result.current.nodes[0];
      if (!root) throw new Error("no root");
      await act(async () => result.current.toggle(root));
      await waitFor(() => expect(result.current.nodes).toHaveLength(CHILD_PAGE_LIMIT + 1));

      // loadMore must not short-circuit on `loadedCount >= childCount` (0) here.
      mockGetChildren.mockResolvedValueOnce(leaves(9000, 3));
      await act(async () => {
        await result.current.loadMore("0");
      });

      await waitFor(() => expect(result.current.nodes[0]?.countPending).toBe(false));
      expect(result.current.nodes[0]?.childCount).toBe(CHILD_PAGE_LIMIT + 3);
    });

    it("backfills the root count from the index", () => {
      const { result } = renderHook(() => useFlatTree());
      act(() => result.current.reset(container(0, 0, { countPending: true, preview: "[ … ]" })));
      act(() =>
        result.current.patchRootNode(
          container(0, 1517, { preview: "[ 1,517 items ]", countPending: false }),
        ),
      );

      expect(result.current.nodes[0]?.childCount).toBe(1517);
      expect(result.current.nodes[0]?.preview).toBe("[ 1,517 items ]");
      expect(result.current.nodes[0]?.countPending).toBe(false);
    });
  });

  describe("refresh", () => {
    it("replays the expansion topology instead of collapsing to the root", async () => {
      // root > 10 (container) > 20, so refresh has a two-level chain to replay.
      mockGetChildren.mockImplementation(async (ref: { offset: number }) =>
        ref.offset === 0 ? [container(10, 1)] : [leaf(20)],
      );
      const { result } = renderHook(() => useFlatTree());
      act(() => result.current.reset(container(0, 1)));

      const root = result.current.nodes[0];
      if (!root) throw new Error("no root");
      await act(async () => result.current.toggle(root));
      await waitFor(() => expect(result.current.nodes).toHaveLength(2));

      const child = result.current.nodes[1];
      if (!child) throw new Error("no child");
      await act(async () => result.current.toggle(child));
      await waitFor(() => expect(result.current.nodes).toHaveLength(3));

      await act(async () => {
        await result.current.refresh(container(0, 1));
      });

      await waitFor(() => expect(result.current.nodes).toHaveLength(3));
      expect(result.current.nodes.map((n) => n.id)).toEqual(["0", "10", "20"]);
      expect(result.current.nodes[0]?.isExpanded).toBe(true);
      expect(result.current.nodes[1]?.isExpanded).toBe(true);
    });

    it("drops subtrees that no longer exist", async () => {
      mockGetChildren.mockResolvedValueOnce([leaf(10), leaf(11)]);
      const { result } = renderHook(() => useFlatTree());
      act(() => result.current.reset(container(0, 2)));

      const root = result.current.nodes[0];
      if (!root) throw new Error("no root");
      await act(async () => result.current.toggle(root));
      await waitFor(() => expect(result.current.nodes).toHaveLength(3));

      // A field was hidden, so the refreshed page comes back shorter.
      mockGetChildren.mockResolvedValue([leaf(10)]);
      await act(async () => {
        await result.current.refresh(container(0, 1));
      });

      await waitFor(() => expect(result.current.nodes).toHaveLength(2));
      expect(result.current.nodes.map((n) => n.id)).toEqual(["0", "10"]);
    });
  });

  it("surfaces a failed page load without wedging the loading flag", async () => {
    mockGetChildren.mockRejectedValue(new Error("no file open"));
    const { result } = renderHook(() => useFlatTree());
    act(() => result.current.reset(container(0, 3)));

    const root = result.current.nodes[0];
    if (!root) throw new Error("no root");
    await act(async () => result.current.toggle(root));

    await waitFor(() => expect(result.current.nodes[0]?.isLoading).toBe(false));
    expect(result.current.nodes).toHaveLength(1);
  });
});
