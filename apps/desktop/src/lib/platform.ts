/**
 * Platform detection for chrome that differs by OS.
 *
 * Read from the webview's user agent rather than a Tauri plugin so it stays a
 * synchronous, dependency-free check usable during the first render.
 */

const MAC_PATTERN = /\bMac(?:intosh|Intel|PPC|68K)\b|\bMac OS X\b/i;

/** True when running on macOS, where the window controls sit inside the
 * content area under `titleBarStyle: "Overlay"` and the header must leave
 * room for them. Every other platform draws its own controls. */
export const isMacOS = (): boolean => {
  if (typeof navigator === "undefined") return false;
  return MAC_PATTERN.test(navigator.userAgent);
};

/** Formats a primary-modifier shortcut the way the current OS writes it. */
export const shortcutLabel = (key: string): string => (isMacOS() ? `⌘${key}` : `Ctrl+${key}`);
