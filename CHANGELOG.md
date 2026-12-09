# Changelog

All notable changes to docsin are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
follows [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.2.0] - 2026-12-09

### Added

- Built-in templates include `<!-- docsin: ... -->` suggestion prompts, which
  `docsin new` writes and `check` ignores.

### Changed

- Built-in templates are checked flexibly by default: only a title and the
  type's core content (an ordered list for `tutorial` and `how-to`, a
  paragraph otherwise). Opt into the full templates with `strict = true` or a
  list of types such as `strict = ["readme", "adr"]` in `docsin.toml`. Project
  templates are always checked as written. Baseline entries recorded under
  v0.1.0 for structure findings the flexible default no longer reports simply
  stop matching (set `strict` to keep the old checks).

## [0.1.0] - 2026-12-09

First release.

### Added

- `docsin init` writes a starter `docsin.toml` and reports the files found,
  conventional types, findings and next steps.
- `docsin status` (read-only summary) and `docsin doctor` (setup diagnostics).
- `--dry-run` for `baseline`, `accept`, `new` and `init`.
- `docsin check` reports broken relative links (`missing-target`) and broken
  heading anchors (`missing-anchor`) in Markdown files.
- `.gitignore` handling, `exclude` in `docsin.toml`, and `--exclude`.
- Output formats: `human`, `json`, `github`, `azure` and `sarif`.
- `docsin baseline` to record current findings so `check` suppresses them.
- Doc templates selected by front matter `type:`, with built-in types
  (tutorial, how-to, reference, explanation, readme, adr), project templates in
  `.docsin/templates/`, and `docsin new` to create a doc from a template.
- `architecture` and `contributing` templates.
- Path-based doc types with `[types]` in `docsin.toml`.
- Conventional default types (root `README.md`, `CONTRIBUTING.md`,
  `ARCHITECTURE.md` and ADR folders), disabled with `conventions = false`.
- `docsin fmt` (rumdl 0.3.4) with `--check`, reading `.rumdl.toml`.
- C# code references (`File.cs#Type.Member`, with `?body`), reported as
  `missing-symbol` when the symbol is not found.
- Opt-in staleness checking with `docsin accept` and `docsin.lock`
  (`unlocked-reference`, `stale-reference`). Messages name the doc to review
  and the exact `docsin accept <doc>` command.
- `docsin check --changed <REF>` to check only docs affected by changes since
  the merge base. A `docsin.lock` change selects only docs whose lock entries
  changed.
- Linux, macOS and Windows support.
- CI integrations: a GitHub Action, an Azure Pipelines step template and
  pre-commit hooks.

[Unreleased]: https://github.com/JalenEvans/docsin/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/JalenEvans/docsin/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/JalenEvans/docsin/releases/tag/v0.1.0
