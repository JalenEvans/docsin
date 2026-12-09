# Configuration reference

docsin reads `docsin.toml` and `.rumdl.toml` from the repository root, or from
the current directory outside a repository. Both are optional. `docsin init`
writes a commented `docsin.toml` with every setting at its default.

## Which files are checked

- Directory walks honor `.gitignore` (even outside a Git repository) and skip
  hidden entries.
- `exclude` in `docsin.toml` lists `.gitignore`-syntax patterns relative to
  that file.
- `--exclude <PATTERN>` adds patterns, matched relative to the current
  directory. It is repeatable and applies only below the current directory.
- Explicit paths are always checked. The contents of a passed directory still
  follow the excludes.

## docsin.toml

```toml
exclude = ["tests/fixtures/", "drafts/"]
conventions = true
strict = ["readme"]

[types]
"docs/**/*.md" = "explanation"
"docs/guides/*.md" = "how-to"
"docs/drafts/**" = "none"
```

| Key | Default | Meaning |
| --- | --- | --- |
| `exclude` | `[]` | Paths to skip, in `.gitignore` syntax. |
| `conventions` | `true` | Type conventional files by path: root `README.md`, `CONTRIBUTING.md` and `ARCHITECTURE.md`, and `docs/adr/*.md` and `doc/adr/*.md`. |
| `[types]` | empty | Glob patterns mapped to a doc type or `"none"`. |
| `strict` | `false` | `true` checks every built-in type against its full template; a list such as `["readme", "adr"]` checks only those types. |

`[types]` patterns are full paths from the repository root, with glob
semantics (unlike `exclude`): `*` stays within one folder, `**` crosses
folders and can match zero of them. The last matching entry wins, so list
general patterns before specific ones. See
[How a doc gets its type](../explanation/doc-types.md#how-a-doc-gets-its-type)
and [Flexible and strict checks](../explanation/doc-types.md#flexible-and-strict-checks).

## .rumdl.toml

`docsin fmt` reads only `.rumdl.toml` at the repository root, including
per-file settings such as `per-file-ignores` and `per-file-flavor`. Without
that file, rumdl's defaults apply. For files with a per-file flavor, the output
can differ from running `rumdl fmt` directly.

## Other files

docsin also reads these, at the repository root:

- `.docsin/templates/*.md`: project templates.
- `docsin.baseline.json`: written by `docsin baseline`.
- `docsin.lock`: written by `docsin accept`.

## Errors

Configuration errors are tool errors (exit 2):

- Unknown keys or values of the wrong type in `docsin.toml`, such as a
  non-boolean `conventions`.
- An invalid `[types]` pattern, or a `[types]` type with no built-in or
  project template.
- A `strict` value that is not `true`, `false` or a list of doc type names, or
  a list naming an unknown type.

An unknown front matter `type:` is not a tool error; `check` reports it as an
`unknown-type` finding.
