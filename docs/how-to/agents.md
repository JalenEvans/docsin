# How to use docsin with AI agents

docsin's output is deterministic and machine-readable, so an agent can use it
as a gate before handing work back. Copy the steps below into your
repository's `AGENTS.md` or `CLAUDE.md`.

## Steps

1. After editing docs, or code that docs reference, run
   `docsin check --changed <base> --format json`. Parse each finding's `path`,
   `line`, `column`, `rule` and `message`. Exit code 0 means clean, 1 means
   findings, and 2 means a tool error.
2. For `stale-reference` and `unlocked-reference` findings, re-read the
   referenced code and update the doc text first. Only then run
   `docsin accept <doc>`. Never accept blindly.
3. Before `docsin accept` or `docsin baseline`, run it with `--dry-run` to see
   what would change.
4. To create a doc, run `docsin new <type> <path> --set key=value`. It is
   non-interactive.
5. Before handing back, run `docsin fmt`, then `docsin check`.

## Troubleshooting

- For a quick overview, run `docsin status --format json`.
- When commands fail unexpectedly (for example a shallow clone breaking
  `--changed`), run `docsin doctor`.

See the [command reference](../reference/commands.md) for every flag, and
[Code references and staleness](../explanation/code-references.md) for why
accepting needs a review.
