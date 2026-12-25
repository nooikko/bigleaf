import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { NodeSummary } from "@/features/json-tree/types";
import type { IndexProgress } from "@/lib/tauri-ipc";
import { useOpenFile } from "./use-open-file";

vi.mock("@/lib/tauri-ipc", () => ({ openFile: vi.fn(), pickJsonFile: vi.fn() }));
vi.mock("@/lib/logger", () => ({ logger: { error: vi.fn(), warn: vi.fn() } }));

const { openFile } = await import("@/lib/tauri-ipc");
const mockOpenFile = vi.mocked(openFile);

const root: NodeSummary = {
  node: { offset: 0, len: 10 },
  key: null,
  kind: "array",
  childCount: 0,
  preview: "[ … ]",
  label: null,
  countPending: true,
};

const complete = (rootChildCount: number): IndexProgress => ({
  kind: "indexComplete",
  nodeCount: 1,
  isPartial: false,
  rootChildCount,
});

beforeEach(() => {
  mockOpenFile.mockReset();
});

describe("useOpenFile", () => {
  it("delivers a count that arrives before the root does", async () => {
    mockOpenFile.mockImplementation(async (_path, onProgress) => {
      onProgress(complete(3));
      return root;
    });
    const calls: string[] = [];
    const { result } = renderHook(() =>
      useOpenFile(
        () => calls.push("opened"),
        (count) => calls.push(`count ${count}`),
      ),
    );
    await act(async () => result.current.openPath("/small.json"));

    expect(calls).toEqual(["opened", "count 3"]);
    expect(result.current.indexState).toBe("ready");
  });

  it("ignores events from a file that has been superseded", async () => {
    const listeners: Array<(event: IndexProgress) => void> = [];
    mockOpenFile.mockImplementation(async (_path, onProgress) => {
      listeners.push(onProgress);
      return root;
    });
    const onRootCount = vi.fn();
    const { result } = renderHook(() => useOpenFile(vi.fn(), onRootCount));
    await act(async () => result.current.openPath("/first.json"));
    await act(async () => result.current.openPath("/second.json"));
    act(() => {
      listeners[0]?.({ kind: "error", message: "first is broken" });
      listeners[0]?.(complete(9));
    });

    expect(result.current.error).toBeNull();
    expect(result.current.indexState).toBe("indexing");
    expect(onRootCount).not.toHaveBeenCalled();
  });

  it("keeps a failure on screen until the next file has opened", async () => {
    mockOpenFile.mockRejectedValueOnce(new Error("the file is empty"));
    const { result } = renderHook(() => useOpenFile(vi.fn(), vi.fn()));
    await act(async () => result.current.openPath("/empty.json"));
    expect(result.current.error).toBe("the file is empty");

    let finishOpening: (summary: NodeSummary) => void = () => {};
    mockOpenFile.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finishOpening = resolve;
        }),
    );
    let opening: Promise<void> = Promise.resolve();
    act(() => {
      opening = result.current.openPath("/good.json");
    });
    expect(result.current.error).toBe("the file is empty");

    await act(async () => {
      finishOpening(root);
      await opening;
    });
    expect(result.current.error).toBeNull();
  });

  it("reports a file the index rejects before its root arrives", async () => {
    mockOpenFile.mockImplementation(async (_path, onProgress) => {
      onProgress({ kind: "error", message: "not valid JSON" });
      return root;
    });
    const { result } = renderHook(() => useOpenFile(vi.fn(), vi.fn()));
    await act(async () => result.current.openPath("/broken.json"));

    expect(result.current.error).toBe("not valid JSON");
  });
});
