# Contributing

Thanks for helping improve docsin. This page covers how to build and test it,
and what a change needs before it is merged.

## Development setup

You need Rust 1.94 or newer (the minimum supported version) and a C compiler,
because tree-sitter is built from source.

```sh
cargo build
```

## Running tests

```sh
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

Documentation must pass docsin's own checks:

```sh
cargo run -- check
cargo run -- fmt --check
```

### Test layout

Integration tests live in `tests/*.rs`, one file per feature (for example
`tests/baseline.rs`, `tests/fmt.rs` and `tests/staleness.rs`). Fixture trees
are under `tests/fixtures/`. They contain intentionally broken links, so
`docsin.toml` excludes them from docsin's own checks.

## Adding a language

Code references resolve symbols per language. To add one, implement the
`Language` trait in a new module under `src/lang/` and list it in `LANGUAGES`
in `src/lang/mod.rs`. `src/lang/csharp.rs` is the existing example.

## Submitting changes

Open a pull request. CI must pass, and docs must pass `cargo run -- check` and
`cargo run -- fmt --check`.

## Releases

The release workflow refuses a version whose `CHANGELOG.md` heading is still
`Unreleased`. Date the heading (for example `## [0.1.0] - 2026-12-10`) before
tagging.

## License

docsin is licensed under MIT OR Apache-2.0. Unless you explicitly state
otherwise, any contribution intentionally submitted for inclusion in the work
by you, as defined in the Apache-2.0 license, shall be dual licensed as above,
without any additional terms or conditions.
