#!/usr/bin/env bash
# Prints GitHub Release notes for a docsin version as Markdown on stdout:
# install instructions plus that version's section of CHANGELOG.md.
# Usage: scripts/release-notes.sh <version>   (e.g. 0.2.0, without the leading v)
# No network access. Exits 1 if CHANGELOG.md has no section for the version.
set -euo pipefail

if [[ $# -ne 1 || -z "$1" ]]; then
  echo "usage: $0 <version>" >&2
  exit 2
fi
version="${1#v}"
tag="v${version}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
changelog="${root}/CHANGELOG.md"
base="https://github.com/JalenEvans/docsin/releases/download/${tag}"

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
- uses: JalenEvans/docsin@${tag}
\`\`\`

## Changes

${changes}
EOF
