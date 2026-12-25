# Contributing

Bug reports, fixes and features are welcome. For anything large, open an issue first so we can
agree on the approach before you spend time on it.

## Set up

You need Node.js 22.12+, pnpm 10+, stable Rust with `rustfmt` and `clippy`, and the
[Tauri system dependencies](https://v2.tauri.app/start/prerequisites/) for your platform.

```bash
git clone https://github.com/nooikko/bigleaf.git
cd bigleaf
pnpm install
pnpm dev
```

`pnpm dev` compiles the Rust side and opens the app, reloading as you edit.
[docs/architecture.md](docs/architecture.md) explains how the pieces fit together.

## Check your change

```bash
pnpm check        # types, lint, frontend tests, rustfmt and clippy
pnpm test:rust    # Rust tests
```

`pnpm lint:fix` and `pnpm fmt:rust` fix formatting. Add a test for any behaviour you change:
frontend tests sit next to the code they cover, engine tests are in `crates/json-engine/tests/`.

If you change how files are scanned, indexed or searched, include before and after numbers
from the benchmark on the same input:

```bash
cargo run --release --example bench-index -- 256    # synthetic 256 MB document
```

If you change dependencies, check them with
[`cargo deny check`](https://github.com/EmbarkStudios/cargo-deny) and run
`pnpm licenses:generate` to update the notices that ship with the app.

## Send a pull request

1. Fork the repository and branch from `main`.
2. Keep each commit to one change, with a
   [conventional](https://www.conventionalcommits.org) message such as
   `fix(engine): handle empty arrays`. The usual scopes are `desktop` and `engine`.
3. Open the pull request against `main` and fill in the template.

CI runs the checks above, with the Rust ones on macOS, Windows and Linux. All of it has to pass before a merge.

## Questions

Ask in [Discussions](https://github.com/nooikko/bigleaf/discussions). Report security
problems [privately](SECURITY.md) instead.

Contributions are released under the [MIT License](LICENSE).
