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
  /** Runs the current query again, staying on the same match if it survives. */
  rerun: () => void;
  /** Changes each time the user asks to be taken to a match, including the one
   * they are already on. */
  revealRequest: number;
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

  const [revision, setRevision] = useState(0);
  const [revealRequest, setRevealRequest] = useState(0);

  const requestId = useRef(0);
  const currentOffsetRef = useRef<number | null>(null);
  currentOffsetRef.current = hits[currentIndex]?.node.offset ?? null;
  const lastRevisionRef = useRef(revision);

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
    const keepOffset = lastRevisionRef.current === revision ? null : currentOffsetRef.current;
    lastRevisionRef.current = revision;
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
          const kept = results.findIndex((hit) => hit.node.offset === keepOffset);
          setHits(results);
          setCurrentIndex(Math.max(0, kept));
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
  }, [enabled, query, scope, isRegex, caseSensitive, revision]);

  const goNext = useCallback(() => {
    setCurrentIndex((i) => (hits.length === 0 ? 0 : (i + 1) % hits.length));
    setRevealRequest((n) => n + 1);
  }, [hits.length]);

  const goPrev = useCallback(() => {
    setCurrentIndex((i) => (hits.length === 0 ? 0 : (i - 1 + hits.length) % hits.length));
    setRevealRequest((n) => n + 1);
  }, [hits.length]);

  const clear = useCallback(() => setQuery(""), []);
  const rerun = useCallback(() => setRevision((n) => n + 1), []);

  const setCurrent = useCallback(
    (value: number) => {
      if (hits.length === 0) return;
      const clamped = Math.max(0, Math.min(hits.length - 1, value));
      setCurrentIndex(clamped);
      setRevealRequest((n) => n + 1);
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
    rerun,
    revealRequest,
  };
};
