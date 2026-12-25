# NOK JSON Viewer

Open, browse and search JSON files that are too big for your editor.

[![CI](https://github.com/nooikko/nok-json-viewer/actions/workflows/ci.yml/badge.svg)](https://github.com/nooikko/nok-json-viewer/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

![A JSON file of orders open in NOK JSON Viewer, with search matches highlighted in the tree](docs/screenshot.png)

A 275 MB JSON file with 2.17 million nodes shows its tree immediately and is ready to search
in about a quarter of a second ([measured on a 14-core machine](docs/performance.md)). Your
files stay on your computer.

## What you can do with it

- **Open huge files without the wait.** A `.json` file is read from disk as you browse it, not
  loaded whole into memory first.
- **Find anything in the file.** Search keys, values or both, by plain text or regular
  expression, then step through the matches. The tree opens to each one and highlights it.
- **See where matches cluster.** Marks along the edge of the tree show each match's position in
  the document; click one to jump there.
- **Read log and export files as they are.** JSON Lines (`.jsonl`, `.ndjson`) opens as a list
  of records. GeoJSON opens too.
- **Make records recognisable.** Pick a field, such as `name` or `id`, to label every record in
  a list. Hide the fields you don't care about and choose which ones show in the preview.
  Settings are remembered for each file until its contents change.
- **Stay on the keyboard.** Arrow keys move and expand, <kbd>⌘/Ctrl</kbd>+<kbd>F</kbd> searches,
  <kbd>⌘/Ctrl</kbd>+<kbd>O</kbd> opens a file, and <kbd>Alt</kbd>+<kbd>C</kbd> copies the
  selected value.

There are light and dark themes, and you can drag a file straight onto the window.

## Quickstart

There are no prebuilt downloads yet, so you build it from source. You need
[Node.js](https://nodejs.org) 22+, [pnpm](https://pnpm.io/installation) 10+, stable
[Rust](https://rustup.rs), and the
[Tauri system dependencies](https://v2.tauri.app/start/prerequisites/) for your platform.

```bash
git clone https://github.com/nooikko/nok-json-viewer.git
cd nok-json-viewer
pnpm install
pnpm tauri:build
```

The app and its installer are written to `target/release/bundle/`. To run it without
installing, use `pnpm dev`.

## Where to go next

- [How it works](docs/architecture.md) and [performance measurements](docs/performance.md)
- [Report a bug or request a feature](https://github.com/nooikko/nok-json-viewer/issues/new/choose)
- [Contribute](CONTRIBUTING.md), following the [code of conduct](CODE_OF_CONDUCT.md)
- [Report a security problem privately](SECURITY.md)

Maintained by [@nooikko](https://github.com/nooikko). Released under the [MIT License](LICENSE).
