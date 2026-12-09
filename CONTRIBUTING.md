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

Releases run from one button in GitHub Actions; there is no tag to push.

1. Bump `version` in `Cargo.toml`, and in `CHANGELOG.md` move the Unreleased
   entries under a dated `## [X.Y.Z] - YYYY-MM-DD` heading. Merge to `main`.
2. Wait for all 6 CI checks to pass on that commit.
3. Open Actions → Release → Run workflow on `main`. Tick `dry_run` first if
   you like: it builds and drafts the release, then deletes the draft, and
   publishes nothing.
4. The workflow checks that the version is higher than the newest tag, the tag
   does not exist, the changelog heading is dated, CI is green, and a crates.io
   publish dry run succeeds. It then builds the 5 platforms and drafts the
   release with notes (install, upgrade, changes, contributors). It publishes
   to crates.io through trusted publishing, then publishes the GitHub release,
   which creates the `vX.Y.Z` tag.
5. If any step fails, only the draft is deleted. Fix the problem and run it
   again. A version already on crates.io is skipped, so a run that failed after
   publishing to crates.io finishes the GitHub release.

Pre-release versions (such as `0.3.0-rc.1`) are not supported yet.

One-time setup: a GitHub environment named `release`, and a crates.io trusted
publisher for `m3w-dev/docsin` with workflow `release.yml` and environment
`release`.

## License

docsin is licensed under MIT OR Apache-2.0. Unless you explicitly state
otherwise, any contribution intentionally submitted for inclusion in the work
by you, as defined in the Apache-2.0 license, shall be dual licensed as above,
without any additional terms or conditions.
