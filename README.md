<div align="center">

<img src="docs/images/icon.png" width="112" alt="">

# Bigleaf

**Open, browse and search JSON files that are too big for your editor.**

[![CI](https://github.com/nooikko/bigleaf/actions/workflows/ci.yml/badge.svg)](https://github.com/nooikko/bigleaf/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[Download](https://github.com/nooikko/bigleaf/releases/latest) ·
[Get started](#get-started) ·
[How it works](docs/architecture.md)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/search-dark.webp">
  <img src="docs/images/search-light.webp" alt="A file of orders open in Bigleaf. A search for “trail” has opened the tree down to a matching product title and highlighted it, and marks along the right edge show where the other matches are.">
</picture>

A 300 MB file with 17.7 million values shows its tree straight away and is ready to search in
under a second ([measured on an M4 Max](docs/performance.md)).

- **Huge files, no wait.** A `.json` file is read from disk as you browse it, not loaded whole
  into memory first.
- **Find anything.** Search keys, values or both, by plain text or regular expression. The
  tree opens to each match and highlights it.
- **See where matches cluster.** Marks along the edge show where each match sits in the file.
  Click one to jump there.
- **Logs and exports, as they are.** JSON Lines (`.jsonl`, `.ndjson`) opens as a list of
  records. GeoJSON opens too.
- **Hands on the keyboard.** Arrow keys move and expand, <kbd>⌘/Ctrl</kbd>+<kbd>F</kbd>
  searches, <kbd>⌘/Ctrl</kbd>+<kbd>O</kbd> opens a file and <kbd>Alt</kbd>+<kbd>C</kbd> copies
  the selected value.
- **Your files stay on your computer.** No account and no telemetry.

### Make records recognizable

Pick a field to label every record in a list, hide the ones you don't care about, and choose
what the previews show. Bigleaf remembers your choices for each file until it changes.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/fields-dark.webp">
  <img src="docs/images/fields-light.webp" alt="A JSON Lines log open in Bigleaf with the file settings panel beside it. Each record is labeled with its message.">
</picture>

## Get started

Download the file for your system from the
[latest release](https://github.com/nooikko/bigleaf/releases/latest), then drop a JSON file
onto the window.

| System | File | First time you open it |
|---|---|---|
| macOS 13.3 or later, Apple silicon or Intel | `.dmg` | macOS blocks it, because the app isn't notarized by Apple yet. Try to open it once, then click **Open Anyway** in System Settings › Privacy & Security. |
| Windows 10 or 11, 64-bit | `.exe` | SmartScreen may warn you, because the installer isn't signed. Click **More info**, then **Run anyway**. |
| Linux, 64-bit: Ubuntu 24.04, Debian 13, Fedora 40 or later | `.deb` or `.rpm` | Nothing extra. |

### Build it yourself

You need [Node.js](https://nodejs.org) 22.12+, [pnpm](https://pnpm.io/installation) 10+, stable
[Rust](https://rustup.rs) and the
[Tauri system dependencies](https://v2.tauri.app/start/prerequisites/) for your platform.

```bash
git clone https://github.com/nooikko/bigleaf.git
cd bigleaf
pnpm install
pnpm tauri:build
```

The app and its installer are written to `target/release/bundle/`.

## More

- [How it works](docs/architecture.md) and [performance](docs/performance.md)
- [Ask a question](https://github.com/nooikko/bigleaf/discussions) or
  [report a bug](https://github.com/nooikko/bigleaf/issues/new/choose)
- [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md)

Made by [@nooikko](https://github.com/nooikko). [MIT licensed](LICENSE), with
[third-party licenses](THIRD_PARTY_LICENSES.md).
