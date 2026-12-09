# Code references and staleness

Docs that describe code drift when the code changes. docsin lets a doc link to
a specific C# symbol, checks that the symbol exists, and, once you opt in,
reports when its code changes so someone reviews the doc.

## Linking to a symbol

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

A symbol that is not in the file is a `missing-symbol` finding.

## Signature or body

By default a reference covers the symbol's signature, so a body-only edit is
not a change. Append `?body` to cover the whole declaration:

```markdown
[Submit](src/Svc.cs#Svc.Submit?body)
```

## Accepting references

Staleness checking is opt-in. Run `docsin accept` to fingerprint every
resolvable reference in the selected docs into `docsin.lock` at the repository
root. Once that file exists, `check` reports references whose code changed
(`stale-reference`) and references that were never accepted
(`unlocked-reference`).

Each message names the doc to review and the exact `docsin accept <doc>`
command to run afterwards. A path that needs quoting is single-quoted, for
POSIX shells and PowerShell. Review the doc against the code before accepting:
the point of the lock is that a person, or an agent, has confirmed the doc
still matches. With paths, `accept` replaces only those docs' entries and keeps
the rest. With no paths, it also drops entries for docs that no longer exist.

## What counts as a change

Fingerprints are computed from the parsed tokens of the covered code.
Comments, formatting, line endings and overload order never count as a change.
`///` doc comments are not covered either.

## Limits

- C# is the only language with code references.
- A `.cs` file that is not valid UTF-8 is a tool error.
- Upgrading the tree-sitter C# grammar can change fingerprints and make
  references stale.

See [accept](../reference/commands.md#accept) in the command reference for its
flags.
