#!/usr/bin/env bash
# Prints GitHub Release notes for a docsin version as Markdown on stdout:
# Install, Upgrade, Changes (that version's CHANGELOG.md section), Contributors
# and a Full Changelog link.
#
# Usage:
#   scripts/release-notes.sh <version> [options]      (version without the leading v)
#
# Options:
#   --previous-tag TAG       Previous release tag (e.g. v0.1.0). Omit for the first release.
#   --target REF             Commit SHA or ref the release is built from (default: v<version>).
#   --repo OWNER/NAME        GitHub repository (default: m3w-dev/docsin).
#   --no-contributors        Skip the Contributors section (no network, no gh needed).
#   --contributors-file FILE Read contributors from FILE (one login or name per line,
#                            logins prefixed with @) instead of querying GitHub.
#
# The Contributors section uses `gh api` (needs `gh` and a token, e.g. GH_TOKEN).
# Everything else is offline. Exits 1 if CHANGELOG.md has no section for the version.
set -euo pipefail

usage() {
  sed -n '6,16p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//' >&2
  exit 2
}

[[ $# -ge 1 && -n "$1" && "$1" != -* ]] || usage
version="${1#v}"
shift
tag="v${version}"
previous_tag=""
target=""
repo="m3w-dev/docsin"
contributors_mode="github"
contributors_file=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --previous-tag) [[ $# -ge 2 ]] || usage; previous_tag="$2"; shift 2 ;;
    --target) [[ $# -ge 2 ]] || usage; target="$2"; shift 2 ;;
    --repo) [[ $# -ge 2 ]] || usage; repo="$2"; shift 2 ;;
    --no-contributors) contributors_mode="none"; shift ;;
    --contributors-file) [[ $# -ge 2 ]] || usage; contributors_mode="file"; contributors_file="$2"; shift 2 ;;
    *) usage ;;
  esac
done
target="${target:-$tag}"

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
changelog="${root}/CHANGELOG.md"
base="https://github.com/${repo}/releases/download/${tag}"

if [[ ! -f "$changelog" ]]; then
  echo "error: ${changelog} not found" >&2
  exit 1
fi

# Body of the `## [<version>]` section: from after its heading up to the next
# `## [` heading or the trailing link-reference definitions (`[x]: url`).
changes="$(
  VERSION="$version" awk '
    BEGIN { heading = "## [" ENVIRON["VERSION"] "]" }
    found && (/^## \[/ || /^\[[^]]+\]: /) { exit }
    found { print }
    !found && (index($0, heading) == 1) { found = 1; seen = 1 }
    END { if (!seen) exit 1 }
  ' "$changelog"
)" || {
  echo "error: CHANGELOG.md has no '## [${version}]' section" >&2
  exit 1
}

# Trim leading and trailing blank lines.
changes="$(printf '%s\n' "$changes" | awk 'NF { started = 1 } started { lines[++n] = $0 } END { while (n > 0 && lines[n] ~ /^[[:space:]]*$/) n--; for (i = 1; i <= n; i++) print lines[i] }')"

# Contributors: unique commit-author logins (author name when there is no
# linked GitHub account), bots excluded, sorted, one per line.
contributors() {
  local raw
  case "$contributors_mode" in
    none) return 0 ;;
    file) raw="$(cat "$contributors_file")" ;;
    github)
      if ! command -v gh > /dev/null 2>&1; then
        echo "error: gh is required for the Contributors section (or pass --no-contributors)" >&2
        return 1
      fi
      local jq_entry='if .author.login then "@" + .author.login else .commit.author.name end'
      if [[ -n "$previous_tag" ]]; then
        raw="$(gh api --paginate "repos/${repo}/compare/${previous_tag}...${target}?per_page=100" \
          --jq ".commits[] | ${jq_entry}")"
      else
        raw="$(gh api --paginate "repos/${repo}/commits?sha=${target}&per_page=100" \
          --jq ".[] | ${jq_entry}")"
      fi
      ;;
  esac
  printf '%s\n' "$raw" | awk 'NF' | grep -v '\[bot\]$' | LC_ALL=C sort -u || true
}

people="$(contributors)"

linux_x64="docsin-${tag}-x86_64-unknown-linux-gnu.tar.gz"

cat <<EOF
## Install

### Prebuilt binaries

| Platform | Archive |
|---|---|
| Linux x86_64 | \`docsin-${tag}-x86_64-unknown-linux-gnu.tar.gz\` |
| Linux ARM64 | \`docsin-${tag}-aarch64-unknown-linux-gnu.tar.gz\` |
| macOS Intel | \`docsin-${tag}-x86_64-apple-darwin.tar.gz\` |
| macOS Apple silicon | \`docsin-${tag}-aarch64-apple-darwin.tar.gz\` |
| Windows x86_64 | \`docsin-${tag}-x86_64-pc-windows-msvc.zip\` |

Each archive contains the \`docsin\` binary, README, licenses and changelog. \`SHA256SUMS\` lists the checksum of every archive.

**macOS / Linux** (pick the archive for your platform):

\`\`\`sh
archive=${linux_x64}
curl -LO ${base}/\$archive
curl -LO ${base}/SHA256SUMS
sha256sum -c --ignore-missing SHA256SUMS   # macOS: shasum -a 256 -c --ignore-missing SHA256SUMS
tar -xzf "\$archive"
sudo mv "\${archive%.tar.gz}/docsin" /usr/local/bin/   # or any directory on your PATH
docsin --version
\`\`\`

**Windows** (PowerShell):

\`\`\`powershell
\$archive = "docsin-${tag}-x86_64-pc-windows-msvc.zip"
Invoke-WebRequest -Uri "${base}/\$archive" -OutFile \$archive
Invoke-WebRequest -Uri "${base}/SHA256SUMS" -OutFile SHA256SUMS
\$expected = ((Select-String -Path SHA256SUMS -Pattern ([regex]::Escape(\$archive))).Line -split '\s+')[0]
if (-not \$expected) { throw "no checksum for \$archive in SHA256SUMS" }
if ((Get-FileHash \$archive -Algorithm SHA256).Hash -ne \$expected.ToUpper()) { throw "checksum mismatch" }
Expand-Archive \$archive -DestinationPath .
# Move docsin-${tag}-x86_64-pc-windows-msvc\\docsin.exe to a directory on your PATH.
\`\`\`

### Cargo

\`\`\`sh
cargo install docsin --locked --version ${version}
\`\`\`

### GitHub Action

\`\`\`yaml
- uses: m3w-dev/docsin@${tag}
\`\`\`

## Upgrade

- **Prebuilt binary:** download the new archive as above and replace your existing \`docsin\` binary.
- **Cargo:** \`cargo install docsin --locked --force\` (or \`--version ${version}\` to pin this release).
EOF

# The backticks below are literal Markdown, not command substitution.
# shellcheck disable=SC2016
if [[ -n "$previous_tag" ]]; then
  printf -- '- **GitHub Action:** bump `m3w-dev/docsin@%s` to `m3w-dev/docsin@%s`.\n' "$previous_tag" "$tag"
else
  printf -- '- **GitHub Action:** use `m3w-dev/docsin@%s`.\n' "$tag"
fi
if printf '%s\n' "$changes" | grep -q '^### Changed'; then
  printf -- '- Review the **Changed** section below before upgrading: it lists behavior that differs from earlier releases.\n'
fi

printf '\n## Changes\n\n%s\n' "$changes"

if [[ "$contributors_mode" != none ]]; then
  printf '\n## Contributors\n\n'
  if [[ -n "$people" ]]; then
    printf '%s\n' "$people" | sed 's/^/- /'
  else
    printf -- '- (none found)\n'
  fi
fi

printf '\n## Full Changelog\n\n'
if [[ -n "$previous_tag" ]]; then
  printf 'https://github.com/%s/compare/%s...%s\n' "$repo" "$previous_tag" "$tag"
else
  printf 'https://github.com/%s/commits/%s\n' "$repo" "$tag"
fi
