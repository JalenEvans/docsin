<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
    <img src="assets/logo.svg" alt="docsin logo" width="160">
  </picture>
</p>

# docsin

Deterministic documentation checks for your repo. docsin runs offline,
prints the same output on every run, and uses no LLMs.

It checks that Markdown links and anchors resolve, that docs follow a
template for their type, and that docs referencing code (C#) notice when
that code changes. It also formats Markdown with [rumdl](https://github.com/rvben/rumdl).
Its doc types are inspired by [Diátaxis](https://diataxis.fr/).

## Installation

Linux, macOS and Windows are supported.

- **Prebuilt binaries:** download the archive for your platform from
  [GitHub Releases](https://github.com/JalenEvans/docsin/releases) and verify
  it against the SHA256 checksums file attached to the same release.
- **From crates.io** (needs Rust 1.94 or newer and a C compiler):

  ```sh
  cargo install docsin --locked
  ```

- **From git**, for the latest source:

  ```sh
  cargo install --git https://github.com/JalenEvans/docsin --locked
  ```

## Usage

```sh
docsin init         # write a starter docsin.toml and report what docsin finds
docsin check        # report broken links, anchors, structure and code references
docsin fmt          # format Markdown in place (--check to only list changes)
```

In GitHub Actions, check only what a pull request affects:

```yaml
- uses: actions/checkout@v7
  with:
    fetch-depth: 0
- uses: JalenEvans/docsin@v0.2.0
  with:
    args: check --changed origin/main --format github
```

New to docsin? Start with the [getting started tutorial](docs/tutorial/getting-started.md).

## Documentation

- Tutorial: [Get started with docsin](docs/tutorial/getting-started.md)
- How-to: [Run docsin in CI](docs/how-to/ci.md)
- How-to: [Use docsin with AI agents](docs/how-to/agents.md)
- Reference: [Commands](docs/reference/commands.md) (flags, rules, exit codes,
  output formats, link resolution)
- Reference: [Configuration](docs/reference/configuration.md)
- Explanation: [Doc types and templates](docs/explanation/doc-types.md)
- Explanation: [Code references and staleness](docs/explanation/code-references.md)

## Configuration

See the [configuration reference](docs/reference/configuration.md).

## Using docsin in CI

See [How to run docsin in CI](docs/how-to/ci.md).

## Contributing and changes

See [CONTRIBUTING.md](CONTRIBUTING.md) to build and test docsin, and
[CHANGELOG.md](CHANGELOG.md) for release notes.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE),
at your option.

The logo (a dachshund peeking from behind a page) is adapted from the CC0
silhouette in "Dog Breeds Silhouettes" by Karen Arnold, vectorized by GDJ
([Openclipart #333887](https://openclipart.org/detail/333887)), under
[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/).
