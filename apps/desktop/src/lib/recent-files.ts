const STORAGE_KEY = "bigleaf.recent-files";
const MAX_ENTRIES = 8;

export interface RecentFile {
  path: string;
  name: string;
  openedAt: number;
}

const isRecentFile = (value: unknown): value is RecentFile => {
  if (typeof value !== "object" || value === null) return false;
  const v = value as Record<string, unknown>;
  return typeof v.path === "string" && typeof v.name === "string" && typeof v.openedAt === "number";
};

const basename = (path: string): string => path.split(/[/\\]/).pop() ?? path;

/** Reads the recent-files list from localStorage, most recent first. */
export const getRecentFiles = (): RecentFile[] => {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed.filter(isRecentFile) : [];
  } catch {
    return [];
  }
};

/** Prepends `path` to the recent-files list, deduplicating + capping the size. */
export const recordRecentFile = (path: string): RecentFile[] => {
  const entry: RecentFile = { path, name: basename(path), openedAt: Date.now() };
  const next = [entry, ...getRecentFiles().filter((file) => file.path !== path)].slice(
    0,
    MAX_ENTRIES,
  );
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
  } catch {
    /* localStorage unavailable */
  }
  return next;
};

/** Removes `path` from the recent-files list. */
export const removeRecentFile = (path: string): RecentFile[] => {
  const next = getRecentFiles().filter((file) => file.path !== path);
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
  } catch {
    /* localStorage unavailable */
  }
  return next;
};
