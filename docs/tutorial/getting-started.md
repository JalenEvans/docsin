# Get started with docsin

In this tutorial you run docsin on a repository for the first time. By the end
you will have a `docsin.toml`, a clean `docsin check`, a baseline for the
findings you are not fixing yet, and a CI job that keeps the docs honest.

## Before you start

- docsin installed (see [Installation](../../README.md#installation)).
- A git repository with some Markdown docs. Run every command from its root.

## Steps

1. Create a starter configuration:

   ```sh
   docsin init
   ```

   docsin writes a commented `docsin.toml` at the repository root (it never
   replaces an existing one) and reports what it found:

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

   Your numbers will differ. Use `docsin init --dry-run` to see the report
   without writing anything.

2. Read the findings:

   ```sh
   docsin check
   ```

   Each finding is one `path:line:col: rule message` line, such as a
   `missing-target` for a link to a file that does not exist. The
   [rules table](../reference/commands.md#rules) lists every rule. The exit
   code is 1 while there are findings.

3. Fix one finding. Open the file at the reported line, correct the link or
   heading, and run `docsin check` again. The finding is gone.

4. Record the rest in a baseline, so you can fix them over time:

   ```sh
   docsin baseline --dry-run   # see what would be recorded
   docsin baseline
   ```

   This writes `docsin.baseline.json`. `docsin check` now exits 0, while any
   new finding still fails it. Commit the file. Run
   `docsin check --no-baseline` whenever you want to see everything.

5. Run docsin in CI. For GitHub Actions, add these steps to a workflow:

   ```yaml
   - uses: actions/checkout@v7
     with:
       fetch-depth: 0
   - uses: JalenEvans/docsin@v0.2.0
     with:
       args: check --changed origin/main --format github
   ```

   Pull requests now report doc findings as annotations.

## Next steps

- [How to run docsin in CI](../how-to/ci.md) covers Azure Pipelines and
  pre-commit too.
- [How to use docsin with AI agents](../how-to/agents.md).
- [Doc types and templates](../explanation/doc-types.md) explains the
  structure checks.
- [Code references and staleness](../explanation/code-references.md) explains
  links into C# code.
