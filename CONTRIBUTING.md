# Contributing

## How changes are made

A change to behavior starts as an OpenSpec proposal, not as a code patch.
Each change in [`openspec/changes/`](openspec/changes/) has a proposal, a
design, delta specs and tasks; once implemented it is archived and its
deltas are merged into the specs of [`openspec/specs/`](openspec/specs/),
which are the source of truth for what the program does. See
[How it's built](README.md#how-its-built) for how the project uses an AI
coding assistant in this flow.

Refactorings that keep the behavior as the existing tests check it go
straight to code.

## Source layout

- `src/lib/`: the `pixel_perfect` library, the engine and its data model.
- `src/cli/`: the `pixel-perfect` binary: argument parsing, messages on
  standard error, `watch` and the agent skill.
- `schema/`: the JSON Schemas of worksheets, manifests and log messages.
- `skills/pixel-perfect/`: the agent skill, embedded in the binary.
- `tests/`: integration tests, with their fixtures and golden files.
- `dev-tools/gen-alphabet/`: generates the importer's character table; see its
  [README](dev-tools/gen-alphabet/README.md).
- `tools/`: examples of integration tools, not part of pixel-perfect; see their
  [README](tools/README.md).

The library never depends on the binary. Why the two are one package and not
a Cargo workspace is explained in the "Layout" section of the library
documentation (`src/lib/lib.rs`).

## Checks

Every pull request to `main` runs
[`.github/workflows/checks.yml`](.github/workflows/checks.yml):

```sh
cargo check --all-targets --locked          # with the minimum Rust version, rust-version in Cargo.toml
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked                         # debug build, on Linux
cargo test --release --locked               # on Linux, macOS and Windows
```

Output must be byte-identical on every system: the golden files are checked
on all three. Some tests run only in debug builds (such as those that trigger
a panic on purpose), so run `cargo test` both with and without `--release`.
