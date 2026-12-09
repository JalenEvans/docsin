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

### Prebuilt binaries

Download the archive for your platform from
[GitHub Releases](https://github.com/JalenEvans/docsin/releases) (Linux
x86_64 and aarch64, macOS x86_64 and arm64, Windows x86_64). Verify it against
the SHA256 checksums file attached to the same release, then put `docsin` on
your `PATH`.

### From source

You need Rust 1.94 or newer and a C compiler (tree-sitter is built from
source). Install from crates.io:

```sh
cargo install docsin --locked
```

To install the latest source, use Git:

```sh
cargo install --git https://github.com/JalenEvans/docsin --locked
```

Or build from a checkout with `cargo build --release`.

## Usage

Start with `docsin init`. It writes a commented `docsin.toml` at the repository
root (never replacing an existing one), then reports the Markdown files found,
the files typed by convention, the number of findings, and next steps. For
example:

```text
Created docsin.toml
Found 12 Markdown files
Typed by convention:
  CONTRIBUTING.md: contributing
  README.md: readme
3 findings

Next steps:
  docsin check      # see the findings
  docsin baseline   # accept the current findings, then fix them over time
  Run it in CI: https://github.com/JalenEvans/docsin#using-docsin-in-ci
```

Then:

```sh
docsin check                # check every Markdown file under the current directory
docsin fmt --check          # list files that formatting would change
docsin fmt                  # format them in place
docsin new how-to docs/deploy.md --set goal="deploy the app"
```

`check` with no paths walks the current directory. Files and directories
you pass explicitly are always checked.

## Commands

| Command | What it does |
| --- | --- |
| `init` | Writes a starter `docsin.toml` (never replacing one) and reports what docsin finds. |
| `check` | Reports findings in Markdown files. |
| `fmt` | Formats Markdown with rumdl. `--check` writes nothing, lists the files that would change, and exits 1 if any. |
| `new <TYPE> <PATH>` | Creates a doc from a template. Never replaces an existing file. |
| `baseline` | Records current findings in `docsin.baseline.json` so `check` suppresses them. |
| `accept` | Records the code that docs reference in `docsin.lock`. |
| `status` | Read-only summary of files, types, findings, baseline and code references. `--format` is `human` or `json`. Exits 0. |
| `doctor` | Diagnoses the setup. Each check is `ok`, `warn` or `error`. Exits 1 only if a check reports an error. |

Run `docsin <command> --help` for all options.

### Status and doctor

Sample output from this repository:

```text
$ docsin status
Markdown files: 4
Typed docs: 2 (front matter 0, [types] 0, convention 2)
Findings: 0
Baseline: none
Code references: 0

$ docsin doctor
ok    git: git version 2.54.0 (Apple Git-157)
ok    repository: in a git repository; docsin reads its files from the root `.`
ok    history: full history
ok    config: docsin.toml is valid
ok    templates: built-in templates only (no .docsin/templates)
ok    baseline: none (docsin.baseline.json not present)
ok    lock: none (docsin.lock not present)
ok    rumdl: none (.rumdl.toml not present; rumdl defaults apply)
```

### Previewing changes

`baseline`, `accept` and `new` take `--dry-run`: they print a unified diff of
what they would write and write nothing. `init --dry-run` prints its report
with "Would create docsin.toml". A dry run exits 0 unless the tool fails.

### Rules

| Rule | Reports |
| --- | --- |
| `missing-target` | A link to a file that does not exist. |
| `missing-anchor` | A link to a heading anchor that does not exist. |
| `missing-section`, `section-order`, `missing-content`, `unknown-type` | A typed doc that does not match its template. |
| `missing-symbol` | A code reference to a symbol that is not in the file. |
| `unlocked-reference`, `stale-reference` | A code reference that is not in `docsin.lock`, or whose code changed since it was accepted. |

### Links

- A relative path resolves from the linking file's directory. A leading `/`
  resolves from the current directory.
- Paths are percent-decoded and any `?query` is ignored. A `#fragment` is
  checked against GitHub-style heading anchors in Markdown targets, or against
  symbols in `.cs` targets.
- Links with a URL scheme (`https:`, `mailto:` and so on) and `//host` links
  are skipped. docsin never uses the network.
- Paths always use `/`. A backslash is never a separator, on any OS.
- Target existence is case-sensitive on every OS.

### Formatting

`fmt` applies rumdl's fixable rules (rumdl 0.3.4) to the same files
`check` would check, and keeps front matter as written. It reads only
`.rumdl.toml` at the repository root, including per-file settings such as
`per-file-ignores` and `per-file-flavor`. Without that file, rumdl's defaults
apply. For files with a per-file flavor, the output can differ from running
`rumdl fmt` directly.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | No findings. `status` always exits 0, and `doctor` exits 0 unless a check reports an error. |
| 1 | Findings (or, for `fmt --check`, files that would change; for `doctor`, an error check). |
| 2 | A tool error, such as an unreadable file or invalid configuration. |

## Output formats

`check --format` takes one of:

- `human` (default): `path:line:col: rule message` lines.
- `json`: an array of findings.
- `github`: GitHub Actions `::error` commands.
- `azure`: Azure Pipelines `##vso[task.logissue]` commands.
- `sarif`: a SARIF 2.1.0 log.

The CI formats expect you to run docsin from the repository root so that
reported paths match the repository.

## Checking only changed docs

`check --changed <REF>` checks only the docs affected by changes since
`git merge-base <REF> HEAD`. A doc is checked when it changed (committed,
staged, unstaged or untracked) or links to a file that changed. A link can be
plain, an anchor, or a code reference, and the target may be deleted or renamed.

```sh
docsin check --changed origin/main --format github
```

It needs a git repository. In a shallow clone, fetch enough history to find the
merge base (for example `fetch-depth: 0` in GitHub Actions). A link to a
directory is not selected by changes inside that directory. A change to
`docsin.lock` selects only the docs whose lock entries changed.

## Configuration

Which files are checked:

- Directory walks honor `.gitignore` (even outside a Git repository) and skip
  hidden entries.
- `exclude` in `docsin.toml` at the repository root (or the current directory
  outside a repository) lists `.gitignore`-syntax patterns relative to that file.
- `--exclude <PATTERN>` adds patterns, matched relative to the current
  directory. It is repeatable and applies only below the current directory.
- Explicit paths are always checked. The contents of a passed directory still
  follow the excludes.

```toml
exclude = ["tests/fixtures/", "drafts/"]
strict = ["readme"]   # check these built-in types against their full template
```

`docsin.toml` also takes `conventions` and `[types]` (see
[How a doc gets its type](#how-a-doc-gets-its-type)) and `strict` (see
[Suggested structure and strict mode](#suggested-structure-and-strict-mode)).

## Templates

A doc opts into structure checks with a `type` in its front matter:

```markdown
---
type: how-to
---
```

> docsin's doc types and templates are **inspired by
> [Diátaxis](https://diataxis.fr/)**, Daniele Procida's framework of
> tutorials, how-to guides, reference and explanation. They are not a strict
> implementation of it. docsin borrows those four kinds of documentation and
> the idea that structure should serve the reader. How a doc is written is
> left to its author, human or agent.

Built-in types are `tutorial`, `how-to`, `reference`, `explanation`, `readme`,
`adr`, `architecture` and `contributing`.

### Suggested structure and strict mode

By default a built-in type's structure is a suggestion. `check` requires only
its core: a top-level title, plus an ordered list of steps (`tutorial`,
`how-to`) or a paragraph (every other type) below the title. That content
counts anywhere after the title, including under subsections, until the next
top-level heading. Content above the title, such as a badge block, does not
count. Other sections, their names and their order are up to you.

`docsin new` writes the full conventional layout, with
`<!-- docsin: ... -->` prompts that suggest what each section is for. They are
invisible when rendered and never produce findings, so keep or delete them
freely.

To check the full built-in layout every time, with the same headings in the
same order, set `strict` in `docsin.toml`:

```toml
strict = true                 # every built-in type
# strict = ["readme", "adr"]  # or only these types
```

### Project templates

Add your own types, or replace a built-in, in `.docsin/templates/` at the
repository root. Project templates are always checked as written: each heading
is a section a doc of that type must contain, in order and at the same level.
`strict` does not change them.

Heading markers adjust a template (and the built-ins under `strict`):

- `<!-- optional -->` makes the section optional.
- `<!-- requires: KIND -->` requires content in the section. `KIND` is
  `paragraph`, `ordered-list`, `unordered-list`, `code-block` or `table`.
- `{{name}}` in a heading matches one or more characters. `docsin new` fills
  it from `--set name=value`, and leaves unset placeholders as written.

`docsin new` writes built-in templates already formatted. Project templates
are written as authored, so format them like any Markdown.

A document that starts with a `---` rule is treated as front matter. If the
front matter is never closed, docsin runs no structure checks on that doc.

### How a doc gets its type

The first match wins, in this order:

1. The front matter `type:`. `type: none` opts the doc out.
2. A `[types]` entry in `docsin.toml`, mapping a glob to a type or `"none"`.
   Patterns are full paths from the repository root (or the current directory
   outside a repository). `*` stays within one folder, `**` crosses folders
   (and can match zero of them, so `**/README.md` includes the root README),
   and the last matching entry wins. A `"none"` match leaves the doc untyped
   without falling back to the defaults. Docs outside that root are never
   typed by path, though front matter still applies.
3. A conventional default: root `README.md` is `readme`, root
   `CONTRIBUTING.md` is `contributing`, root `ARCHITECTURE.md` is
   `architecture`, and `docs/adr/*.md` and `doc/adr/*.md` are `adr`.
4. Otherwise the doc is untyped and gets no structure checks.

```toml
conventions = false

[types]
"docs/**/*.md" = "explanation"
"docs/guides/*.md" = "how-to"
"docs/drafts/**" = "none"
```

List general patterns before specific ones. `[types]` patterns use glob
semantics, unlike `exclude`, which uses `.gitignore` semantics.
`conventions = false` turns the defaults off.

If the defaults flag files you already have, run `docsin baseline`, map those
files to `"none"`, or set `conventions = false`. An unknown type in `[types]`
or an invalid pattern is a tool error (exit 2); an unknown front matter `type:`
is reported as an `unknown-type` finding.

## Code references

A link to a C# file with a symbol fragment is checked against the code:

```markdown
[Submit](src/Svc.cs#Svc.Submit)
```

- The fragment is a symbol path such as `Type.Member`. The namespace is
  optional, and nested types need their enclosing types.
- Types (class, struct, interface, record, enum, delegate), methods,
  constructors (`Type.Type`), properties, fields, events and enum members can
  be referenced. Operators, indexers, destructors and local functions cannot.
- A name that matches several overloads refers to all of them.
- A `.cs` file that is not valid UTF-8 is a tool error.

### Staleness

Staleness checking is opt-in. Run `docsin accept` to fingerprint every
resolvable reference in the selected docs into `docsin.lock` at the
repository root. Once that file exists, `check` reports references whose code
changed (`stale-reference`) and references that were never accepted
(`unlocked-reference`). Each message names the doc to review and the exact
`docsin accept <doc>` command to run afterwards. A path that needs quoting is
single-quoted, for POSIX shells and PowerShell. Review the doc against the
code before accepting.
With paths, `accept` replaces only those docs' entries and keeps the rest.
With no paths, it also drops entries for docs that no longer exist.

By default a reference covers the symbol's signature, so a body-only edit is
not a change. Append `?body` to cover the whole declaration:

```markdown
[Submit](src/Svc.cs#Svc.Submit?body)
```

Comments, formatting, line endings and overload order never count as a
change. `///` doc comments are not covered either. Fingerprints are computed
from the parsed tokens, so upgrading the tree-sitter C# grammar can change
them and make references stale.

## Baseline

`docsin baseline` writes every current finding (without line and column) to
`docsin.baseline.json` at the repository root, and `check` then suppresses
matching findings. Matching ignores line numbers, so findings survive edits
above them. Each entry suppresses one finding. The whole file is replaced with
the findings from the selected paths, so entries for other paths are dropped.
Use `check --no-baseline` to see everything.

## Using docsin in CI

None of these install docsin from crates.io; each builds it from source. The
GitHub Action builds from its pinned checkout of this repository (or from git
at the `version` you set), the Azure template builds from git, and the
pre-commit hooks build it as a Rust hook.

- **GitHub Actions:** `uses: JalenEvans/docsin@<ref>` with an optional `args`
  input (default `check --format github`, split on whitespace) and an optional
  `version` input (tag, branch or full commit SHA; defaults to `<ref>`).
- **Azure Pipelines:** the step template `ci/azure-pipelines-docsin.yml`, via a
  repository resource, with `args` (default `check --format azure`) and
  `version` parameters. It needs `cargo`, `git` and a C compiler on the agent.
- **pre-commit:** hooks `docsin-check` (whole repo, on every commit) and
  `docsin-fmt` (when Markdown is staged, formats the whole repository, so
  excludes apply). For a faster local check, run `docsin check --changed HEAD`.

```yaml
- uses: actions/checkout@v7
  with:
    fetch-depth: 0
- uses: JalenEvans/docsin@v0.2.0
  with:
    args: check --changed origin/main --format github
```

## Using docsin with AI agents

docsin's output is deterministic and machine-readable, so agents can use it
as a gate. Consider adding these lines to your repo's `AGENTS.md` or
`CLAUDE.md`:

- After editing docs or code they reference, run
  `docsin check --changed <base> --format json`. Parse each finding's `path`,
  `line`, `column`, `rule` and `message`. Exit code 0 means clean, 1 means
  findings, and 2 means a tool error.
- For `stale-reference` and `unlocked-reference` findings, re-read the
  referenced code and update the doc text first. Only then run
  `docsin accept <doc>`. Never accept blindly.
- To create docs, run `docsin new <type> <path> --set key=value`. It is
  non-interactive.
- For a quick overview, run `docsin status --format json`. When commands fail
  unexpectedly (for example a shallow clone breaking `--changed`), run
  `docsin doctor`.
- Before `docsin accept` or `docsin baseline`, run it with `--dry-run` to see
  what would change.
- Before handing back, run `docsin fmt`, then `docsin check`.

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
