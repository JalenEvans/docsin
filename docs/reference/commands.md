# Command reference

Every docsin command, its flags, the rules `check` reports, exit codes, output
formats and how links resolve. Run `docsin <command> --help` for the same
details from the binary.

| Command | What it does |
| --- | --- |
| `init` | Writes a starter `docsin.toml` (never replacing one) and reports what docsin finds. |
| `check` | Reports findings in Markdown files. |
| `fmt` | Formats Markdown with rumdl. |
| `new <TYPE> <PATH>` | Creates a doc from a template. Never replaces an existing file. |
| `baseline` | Records current findings in `docsin.baseline.json` so `check` suppresses them. |
| `accept` | Records the code that docs reference in `docsin.lock`. |
| `status` | Read-only summary of files, types, findings, baseline and code references. |
| `doctor` | Diagnoses the setup. |

## Paths and excludes

`check`, `fmt`, `baseline`, `accept` and `status` take `[PATHS]...`: files or
directories to check. The default is the current directory, unless it is
itself ignored. Files and directories you pass explicitly are always checked.

`--exclude <PATTERN>` skips paths below the current directory that match a
`.gitignore`-syntax pattern relative to it. It is repeatable and adds to
`exclude` in `docsin.toml`. See [Configuration](configuration.md#which-files-are-checked).

## init

Writes `docsin.toml` at the repository root (or the current directory outside a
repository) with every setting at its default and explained. It then reports
the Markdown files found, the files typed by convention, the number of
findings, and next steps. An existing `docsin.toml` is never replaced.

- `--dry-run`: write nothing; print the report with "Would create
  docsin.toml".

## check

Checks Markdown files and prints one finding per problem.

- `--exclude <PATTERN>`: see [Paths and excludes](#paths-and-excludes).
- `--no-baseline`: report every finding, ignoring `docsin.baseline.json`.
- `--changed <REF>`: only check docs affected by changes since the merge base
  of `REF` and `HEAD`.
- `--format <FORMAT>`: `human` (default), `json`, `github`, `azure` or
  `sarif`. See [Output formats](#output-formats).

### Checking only changed docs

`check --changed <REF>` checks only the docs affected by changes since
`git merge-base <REF> HEAD`. A doc is checked when it changed (committed,
staged, unstaged or untracked) or links to a file that changed. A link can be
plain, an anchor, or a code reference, and the target may be deleted or
renamed.

It needs a git repository. In a shallow clone, fetch enough history to find the
merge base (for example `fetch-depth: 0` in GitHub Actions). A link to a
directory is not selected by changes inside that directory. A change to
`docsin.lock` selects only the docs whose lock entries changed.

## fmt

Applies rumdl's fixable rules (rumdl 0.3.4) to the same files `check` would
check, keeping front matter as written. See
[Configuration](configuration.md#rumdltoml) for its settings.

- `--exclude <PATTERN>`: see [Paths and excludes](#paths-and-excludes).
- `--check`: write nothing; list the files that would change and exit 1 if
  any.

## new

`docsin new <TYPE> <PATH>` writes the template for `TYPE` (built-in, or from
`.docsin/templates/`) to `PATH`, with template markers removed. Parent
directories are created; an existing file is never replaced.

- `--set <KEY=VALUE>`: fill in a `{{KEY}}` placeholder (repeatable). Unset
  placeholders stay as written.
- `--dry-run`: write nothing; print the new file as a diff.

```sh
docsin new how-to docs/deploy.md --set goal="deploy the app"
```

## baseline

Runs the same checks as `check` and writes every finding, without its line and
column, to `docsin.baseline.json` at the repository root. `check` then
suppresses matching findings. Matching ignores line numbers, so findings
survive edits above them. Each entry suppresses one finding. The whole file is
replaced with the findings from the selected paths, so entries for other paths
are dropped. Use `check --no-baseline` to see everything.

- `--exclude <PATTERN>`: see [Paths and excludes](#paths-and-excludes).
- `--dry-run`: write nothing; print the change to `docsin.baseline.json` as a
  diff.

## accept

Fingerprints every resolvable code reference in the selected docs and writes
them to `docsin.lock` at the repository root. With paths, only those docs'
entries are replaced and the rest are kept. With no paths, entries for docs
that no longer exist are also dropped. See
[Code references and staleness](../explanation/code-references.md).

- `--exclude <PATTERN>`: see [Paths and excludes](#paths-and-excludes).
- `--dry-run`: write nothing; print the change to `docsin.lock` as a diff.

## status

Runs the same checks as `check` (including staleness and the baseline) and
reports counts instead of findings. Read-only; exits 0 unless a tool error
occurs.

- `--exclude <PATTERN>`: see [Paths and excludes](#paths-and-excludes).
- `--format <FORMAT>`: `human` (default) or `json`.

```text
$ docsin status
Markdown files: 4
Typed docs: 2 (front matter 0, [types] 0, convention 2)
Findings: 0
Baseline: none
Code references: 0
```

## doctor

Diagnoses the setup: git, repository, history, config, templates, baseline,
lock and rumdl. Each check reports `ok`, `warn` or `error` with a hint.
Read-only; exits 1 if any check reports an error, otherwise 0.

- `--format <FORMAT>`: `human` (default) or `json`.

```text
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

## Rules

| Rule | Reports |
| --- | --- |
| `missing-target` | A link to a file that does not exist. |
| `missing-anchor` | A link to a heading anchor that does not exist. |
| `missing-section`, `section-order`, `missing-content`, `unknown-type` | A typed doc that does not match its template. |
| `missing-symbol` | A code reference to a symbol that is not in the file. |
| `unlocked-reference`, `stale-reference` | A code reference that is not in `docsin.lock`, or whose code changed since it was accepted. |

## Links

- A relative path resolves from the linking file's directory. A leading `/`
  resolves from the current directory.
- Paths are percent-decoded and any `?query` is ignored. A `#fragment` is
  checked against GitHub-style heading anchors in Markdown targets, or against
  symbols in `.cs` targets.
- Links with a URL scheme (`https:`, `mailto:` and so on) and `//host` links
  are skipped. docsin never uses the network.
- Paths always use `/`. A backslash is never a separator, on any OS.
- Target existence is case-sensitive on every OS.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | No findings. `status` always exits 0, and `doctor` exits 0 unless a check reports an error. A `--dry-run` exits 0 unless the tool fails. |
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
