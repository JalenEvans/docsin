# How to run docsin in CI

Run `docsin check` on every pull request, with GitHub Actions, Azure Pipelines
or pre-commit hooks. None of these install docsin from crates.io; each builds
it from source. The GitHub Action builds from its pinned checkout of this
repository (or from git at the `version` you set), the Azure template builds
from git, and the pre-commit hooks build it as a Rust hook.

## Prerequisites

- A `docsin.toml` at the repository root (run `docsin init`).
- For `--changed`, enough git history to find the merge base. A shallow clone
  needs more history, for example `fetch-depth: 0` in GitHub Actions.

## Steps

1. Pick the integration for your platform.

   **GitHub Actions:** use `JalenEvans/docsin@<ref>`. The optional `args` input
   defaults to `check --format github` and is split on whitespace. The optional
   `version` input is a tag, branch or full commit SHA, and defaults to `<ref>`.

   ```yaml
   - uses: actions/checkout@v7
     with:
       fetch-depth: 0
   - uses: JalenEvans/docsin@v0.2.0
     with:
       args: check --changed origin/main --format github
   ```

   **Azure Pipelines:** use the step template `ci/azure-pipelines-docsin.yml`
   through a repository resource. Its `args` parameter defaults to
   `check --format azure`, and `version` pins the docsin ref. The agent needs
   `cargo`, `git` and a C compiler.

   **pre-commit:** add the hooks `docsin-check` (checks the whole repository
   on every commit) and `docsin-fmt` (when Markdown is staged, formats the whole
   repository, so excludes apply).

2. Check only what a pull request affects with `--changed`:

   ```sh
   docsin check --changed origin/main --format github
   ```

   See [Checking only changed docs](../reference/commands.md#checking-only-changed-docs)
   for what gets selected.

3. Use the output format your CI understands: `github` or `azure` for
   annotations, `sarif` for code-scanning tools. Run docsin from the repository
   root so reported paths match the repository.

4. For a faster local check before pushing, run `docsin check --changed HEAD`.

## Troubleshooting

- If `--changed` fails, run `docsin doctor`. Its `history` check reports a
  shallow clone.
- If existing findings block adoption, record them with `docsin baseline` and
  commit `docsin.baseline.json`.
