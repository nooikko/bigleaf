import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { NodeSummary } from "./types";
import { useFlatTree } from "./use-flat-tree";

vi.mock("@/lib/tauri-ipc", () => ({ getChildren: vi.fn(), getChildPosition: vi.fn() }));
vi.mock("@/lib/logger", () => ({ logger: { error: vi.fn(), warn: vi.fn() } }));

const { getChildPosition, getChildren } = await import("@/lib/tauri-ipc");
const mockGetChildren = vi.mocked(getChildren);
const mockGetChildPosition = vi.mocked(getChildPosition);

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
  mockGetChildPosition.mockReset();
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

    it("marks a short first page as fully loaded without inventing a count", async () => {
      mockGetChildren.mockResolvedValue(leaves(10, 2));
      const { result } = renderHook(() => useFlatTree());
      act(() => result.current.reset(container(0, 0, { countPending: true })));

      const root = result.current.nodes[0];
      if (!root) throw new Error("no root");
      await act(async () => result.current.toggle(root));

      // Paging knows it reached the end. It must not conclude the node has two
      // children from that: rows are post-filter and `childCount` is
      // structural, so a hidden field would make the inferred number wrong.
      // The count is the index's to supply.
      await waitFor(() => expect(result.current.nodes[0]?.allLoaded).toBe(true));
      expect(result.current.nodes[0]?.countPending).toBe(true);
    });

    it("keeps the count pending when the first page is full", async () => {
      mockGetChildren.mockResolvedValue(leaves(1000, CHILD_PAGE_LIMIT));
      const { result } = renderHook(() => useFlatTree());
      act(() => result.current.reset(container(0, 0, { countPending: true })));

      const root = result.current.nodes[0];
      if (!root) throw new Error("no root");
      await act(async () => result.current.toggle(root));

      // A full page proves nothing about the total, so neither flag may be set.
      await waitFor(() => expect(result.current.nodes).toHaveLength(CHILD_PAGE_LIMIT + 1));
      expect(result.current.nodes[0]?.countPending).toBe(true);
      expect(result.current.nodes[0]?.allLoaded).toBe(false);
    });

    it("loads another page while the count is unknown", async () => {
      mockGetChildren.mockResolvedValueOnce(leaves(1000, CHILD_PAGE_LIMIT));
      const { result } = renderHook(() => useFlatTree());
      act(() => result.current.reset(container(0, 0, { countPending: true })));

      const root = result.current.nodes[0];
      if (!root) throw new Error("no root");
      await act(async () => result.current.toggle(root));
      await waitFor(() => expect(result.current.nodes).toHaveLength(CHILD_PAGE_LIMIT + 1));

      // loadMore must not short-circuit by comparing loadedCount to childCount,
      // which is 0 while pending and post-filter-incomparable in general.
      mockGetChildren.mockResolvedValueOnce(leaves(9000, 3));
      await act(async () => {
        await result.current.loadMore("0");
      });

      await waitFor(() => expect(result.current.nodes[0]?.allLoaded).toBe(true));
      expect(result.current.nodes[0]?.loadedCount).toBe(CHILD_PAGE_LIMIT + 3);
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

  it("keeps the index count when fewer rows come back than the node has", async () => {
    // The regression this rule exists to prevent. An object root with a hidden
    // field: the index reports 4 children, the page renders 3. The count must
    // stay 4 rather than being rewritten to the number of visible rows, or the
    // displayed number changes under the user as the page settles.
    mockGetChildren.mockResolvedValue(leaves(10, 3));
    const { result } = renderHook(() => useFlatTree());
    act(() => result.current.reset(container(0, 0, { countPending: true })));

    act(() =>
      result.current.patchRootNode(container(0, 4, { preview: "{ 4 keys }", countPending: false })),
    );
    const root = result.current.nodes[0];
    if (!root) throw new Error("no root");
    await act(async () => result.current.toggle(root));

    await waitFor(() => expect(result.current.nodes[0]?.allLoaded).toBe(true));
    expect(result.current.nodes[0]?.childCount).toBe(4);
    expect(result.current.nodes[0]?.loadedCount).toBe(3);
    expect(result.current.nodes[0]?.preview).toBe("{ 4 keys }");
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

  it("opens the root to its first page, before its count is known", async () => {
    mockGetChildren.mockResolvedValue([leaf(10)]);
    const { result } = renderHook(() => useFlatTree());
    await act(async () => result.current.open(container(0, 0, { countPending: true })));

    expect(result.current.nodes.map((n) => n.id)).toEqual(["0", "10"]);
  });

  it("splices children once when a node is toggled twice while loading", async () => {
    mockGetChildren.mockResolvedValue([leaf(10), leaf(11)]);
    const { result } = renderHook(() => useFlatTree());
    act(() => result.current.reset(container(0, 2)));
    const root = result.current.nodes[0];
    if (!root) throw new Error("no root");
    await act(async () => {
      result.current.toggle(root);
      result.current.toggle(root);
    });

    expect(result.current.nodes.map((n) => n.id)).toEqual(["0", "10", "11"]);
  });

  it("drops a page requested for a tree that has since been replaced", async () => {
    let resolveStale: (page: NodeSummary[]) => void = () => {};
    mockGetChildren.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveStale = resolve;
        }),
    );
    const { result } = renderHook(() => useFlatTree());
    act(() => result.current.open(container(0, 1)));
    act(() => result.current.reset(container(0, 5)));
    await act(async () => resolveStale([leaf(10)]));

    expect(result.current.nodes.map((n) => n.id)).toEqual(["0"]);
  });

  it("gives up revealing a match when a page fails to load", async () => {
    mockGetChildren.mockResolvedValueOnce(leaves(1, CHILD_PAGE_LIMIT));
    mockGetChildPosition.mockResolvedValue(3999);
    mockGetChildren.mockRejectedValue(new Error("unreadable"));
    const { result } = renderHook(() => useFlatTree());
    act(() => result.current.reset(container(0, 5000)));
    let index = 0;
    await act(async () => {
      index = await result.current.expandPath([
        { offset: 0, len: 100 },
        { offset: 4000, len: 1 },
      ]);
    });

    expect(index).toBe(-1);
    expect(mockGetChildren).toHaveBeenCalledTimes(2);
  });

  it("reveals a distant match by loading only the page around it", async () => {
    // Children sit at offsets 1..5000, so position = offset - 1.
    mockGetChildPosition.mockImplementation(async (_node, target) => target - 1);
    mockGetChildren.mockImplementation(async (_node, offset, limit) =>
      leaves(offset + 1, Math.min(limit, 5000 - offset)),
    );
    const { result } = renderHook(() => useFlatTree());
    await act(async () => result.current.open(container(0, 5000)));
    let index = -1;
    await act(async () => {
      index = await result.current.expandPath([
        { offset: 0, len: 100 },
        { offset: 3501, len: 1 },
      ]);
    });

    expect(result.current.nodes[index]?.id).toBe("3501");
    expect(result.current.nodes[0]).toMatchObject({ firstLoaded: 3000, loadedCount: 1000 });
    expect(mockGetChildren).toHaveBeenCalledTimes(2);

    await act(async () => result.current.loadEarlier("0"));
    await act(async () => result.current.loadMore("0"));
    expect(result.current.nodes[0]).toMatchObject({ firstLoaded: 2000, loadedCount: 3000 });
    expect(result.current.nodes.slice(1).map((n) => n.id)).toEqual(
      leaves(2001, 3000).map((n) => String(n.node.offset)),
    );

    await act(async () => result.current.refresh(container(0, 5000)));
    expect(result.current.nodes[0]?.firstLoaded).toBe(2000);
  });
});
