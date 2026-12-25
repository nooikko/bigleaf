import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SearchHit } from "@/features/json-tree/types";
import { useSearch } from "./use-search";

vi.mock("@/lib/tauri-ipc", () => ({ searchFile: vi.fn() }));

const { searchFile } = await import("@/lib/tauri-ipc");
const mockSearchFile = vi.mocked(searchFile);

const hit = (offset: number): SearchHit => ({
  node: { offset, len: 1 },
  ancestorPath: [],
  keySpans: [],
  previewSpans: [],
});

beforeEach(() => {
  mockSearchFile.mockReset();
});

describe("useSearch", () => {
  it("asks for a reveal again when the only match is stepped to", async () => {
    mockSearchFile.mockResolvedValue([hit(1)]);
    const { result } = renderHook(() => useSearch(true));
    act(() => result.current.setQuery("a"));
    await waitFor(() => expect(result.current.hits).toHaveLength(1));

    const before = result.current.revealRequest;
    act(() => result.current.goNext());
    expect(result.current.currentIndex).toBe(0);
    expect(result.current.revealRequest).not.toBe(before);
  });

  it("stays on the same match when rerun, and starts over for a new query", async () => {
    mockSearchFile.mockResolvedValue([hit(1), hit(2), hit(3)]);
    const { result } = renderHook(() => useSearch(true));
    act(() => result.current.setQuery("a"));
    await waitFor(() => expect(result.current.hits).toHaveLength(3));
    act(() => result.current.setCurrentIndex(2));

    mockSearchFile.mockResolvedValue([hit(2), hit(3)]);
    act(() => result.current.rerun());
    await waitFor(() => expect(result.current.hits).toHaveLength(2));
    expect(result.current.currentIndex).toBe(1);

    mockSearchFile.mockResolvedValue([hit(3), hit(4), hit(5)]);
    act(() => result.current.setQuery("ab"));
    await waitFor(() => expect(result.current.hits).toHaveLength(3));
    expect(result.current.currentIndex).toBe(0);
  });
});
