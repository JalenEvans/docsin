# Doc types and templates

A doc type tells docsin what a document is for, and its template describes the
structure that usually serves that purpose. This page explains where the types
come from, how strictly docsin checks them, and how a doc gets its type.

## Inspired by Diátaxis

docsin's doc types and templates are **inspired by
[Diátaxis](https://diataxis.fr/)**, Daniele Procida's framework of tutorials,
how-to guides, reference and explanation. They are not a strict
implementation of it. docsin borrows those four kinds of documentation and the
idea that structure should serve the reader. How a doc is written is left to
its author, human or agent.

Built-in types are `tutorial`, `how-to`, `reference`, `explanation`, `readme`,
`adr`, `architecture` and `contributing`.

## Flexible and strict checks

By default a built-in type's structure is a suggestion. `check` requires only
its core: a top-level title, plus an ordered list of steps (`tutorial`,
`how-to`) or a paragraph (every other type) below the title. That content
counts anywhere after the title, including under subsections, until the next
top-level heading. Content above the title, such as a badge block, does not
count. Other sections, their names and their order are up to you.

To check the full built-in layout every time, with the same headings in the
same order, set `strict` in `docsin.toml`:

```toml
strict = true                 # every built-in type
# strict = ["readme", "adr"]  # or only these types
```

## Suggestion prompts

`docsin new` writes the full conventional layout, with `<!-- docsin: ... -->`
prompts that suggest what each section is for. They are invisible when
rendered and never produce findings, so keep or delete them freely.
`docsin new` writes built-in templates already formatted.

## Project templates

Add your own types, or replace a built-in, in `.docsin/templates/` at the
repository root. Project templates are always checked as written: each heading
is a section a doc of that type must contain, in order and at the same level.
`strict` does not change them. `docsin new` writes them as authored, so format
them like any Markdown.

Heading markers adjust a template (and the built-ins under `strict`):

- `<!-- optional -->` makes the section optional.
- `<!-- requires: KIND -->` requires content in the section. `KIND` is
  `paragraph`, `ordered-list`, `unordered-list`, `code-block` or `table`.
- `{{name}}` in a heading matches one or more characters. `docsin new` fills
  it from `--set name=value`, and leaves unset placeholders as written.

## How a doc gets its type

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
   `conventions = false` turns these off.
4. Otherwise the doc is untyped and gets no structure checks.

Front matter looks like this:

```markdown
---
type: how-to
---
```

A document that starts with a `---` rule is treated as front matter. If the
front matter is never closed, docsin runs no structure checks on that doc.

If the defaults flag files you already have, run `docsin baseline`, map those
files to `"none"`, or set `conventions = false`. See the
[configuration reference](../reference/configuration.md#docsintoml) for the
settings and their errors.
