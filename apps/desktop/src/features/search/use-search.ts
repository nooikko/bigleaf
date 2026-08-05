import { useCallback, useEffect, useRef, useState } from "react";
import type { SearchHit, SearchScope } from "@/features/json-tree/types";
import { searchFile } from "@/lib/tauri-ipc";

const DEBOUNCE_MS = 150;
const MAX_RESULTS = 5000;

export interface UseSearchResult {
  query: string;
  scope: SearchScope;
  isRegex: boolean;
  caseSensitive: boolean;
  hits: SearchHit[];
  currentIndex: number;
  isSearching: boolean;
  error: string | null;
  truncated: boolean;
  setQuery: (value: string) => void;
  setScope: (value: SearchScope) => void;
  setIsRegex: (value: boolean) => void;
  setCaseSensitive: (value: boolean) => void;
  goNext: () => void;
  goPrev: () => void;
  setCurrentIndex: (value: number) => void;
  clear: () => void;
}

/**
 * Owns search state and runs debounced queries against the engine once the
 * index is ready (`enabled`). Stale responses are ignored via a request token.
 */
export const useSearch = (enabled: boolean): UseSearchResult => {
  const [query, setQuery] = useState("");
  const [scope, setScope] = useState<SearchScope>("both");
  const [isRegex, setIsRegex] = useState(false);
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [hits, setHits] = useState<SearchHit[]>([]);
  const [currentIndex, setCurrentIndex] = useState(0);
  const [isSearching, setIsSearching] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const requestId = useRef(0);

  useEffect(() => {
    if (!enabled || query.length === 0) {
      requestId.current += 1; // invalidate any in-flight request
      setHits([]);
      setCurrentIndex(0);
      setError(null);
      setIsSearching(false);
      return;
    }
    requestId.current += 1;
    const id = requestId.current;
    setIsSearching(true);
    const timer = setTimeout(() => {
      searchFile({
        pattern: query,
        scope,
        mode: isRegex ? "regex" : "plain",
        caseSensitive,
        maxResults: MAX_RESULTS,
      })
        .then((results) => {
          if (id !== requestId.current) {
            return;
          }
          setHits(results);
          setCurrentIndex(0);
          setError(null);
        })
        .catch((cause: unknown) => {
          if (id !== requestId.current) {
            return;
          }
          setHits([]);
          setError(cause instanceof Error ? cause.message : String(cause));
        })
        .finally(() => {
          if (id === requestId.current) {
            setIsSearching(false);
          }
        });
    }, DEBOUNCE_MS);
    return () => clearTimeout(timer);
  }, [enabled, query, scope, isRegex, caseSensitive]);

  const goNext = useCallback(() => {
    setCurrentIndex((i) => (hits.length === 0 ? 0 : (i + 1) % hits.length));
  }, [hits.length]);

  const goPrev = useCallback(() => {
    setCurrentIndex((i) => (hits.length === 0 ? 0 : (i - 1 + hits.length) % hits.length));
  }, [hits.length]);

  const clear = useCallback(() => setQuery(""), []);

  const setCurrent = useCallback(
    (value: number) => {
      if (hits.length === 0) return;
      const clamped = Math.max(0, Math.min(hits.length - 1, value));
      setCurrentIndex(clamped);
    },
    [hits.length],
  );

  return {
    query,
    scope,
    isRegex,
    caseSensitive,
    hits,
    currentIndex,
    isSearching,
    error,
    truncated: hits.length >= MAX_RESULTS,
    setQuery,
    setScope,
    setIsRegex,
    setCaseSensitive,
    goNext,
    goPrev,
    setCurrentIndex: setCurrent,
    clear,
  };
};
