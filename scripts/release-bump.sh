#!/usr/bin/env bash
# Bumps skif to one version across every release surface.
#
# Usage: scripts/release-bump.sh <version>
#
#   Cargo.toml                              [workspace.package] version and internal dependency pins
#   crates/*/Cargo.toml                     internal dependency pins
#   npm-package/package.json                version (the platform packages take it from `napi version`)
#   plugin/.ai-rulez/config.plugins.toml    the agent plugin version and the @polylint/skif version its MCP server runs;
#                                           the plugin manifests and plugin/skills are then regenerated with ai-rulez
#   poly-hooks.toml                         pinned npm channel version
#   scripts/pre-commit/run-skif.sh          SKIF_VERSION default
#   action.yml                              BAKED_VERSION, the version the Action installs by default
#   README.md, CONTRIBUTING.md, website,    the Action, pre-commit and Poly pins of the examples (lib/doc-pins.sh);
#   plugin/.ai-rulez/skills                 a pre-release leaves them on the previous release; skills/ is regenerated
#   Cargo.lock                              refreshed with `cargo update --workspace`; a failure fails the bump
#
# Set SKIP_CARGO_UPDATE=1 to leave Cargo.lock alone (offline bumps). AI_RULEZ names the ai-rulez command that
# regenerates the plugin (default: npx -y ai-rulez@latest).
set -euo pipefail

version="${1:?usage: release-bump.sh <version>}"

if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-(rc|beta|alpha)\.[0-9]+)?$ ]]; then
  echo "error: version must be MAJOR.MINOR.PATCH or MAJOR.MINOR.PATCH-rc.N (got '${version}')" >&2
  exit 1
fi

cd "$(dirname "$0")/.."

rewrite() {
  local file="$1" expression="$2" tmp
  tmp="$(mktemp)"
  sed -E "$expression" "$file" >"$tmp"
  cat "$tmp" >"$file"
  rm -f "$tmp"
}

echo "Cargo.toml [workspace.package] -> ${version}"
tmp="$(mktemp)"
awk -v v="$version" '
  /^\[workspace\.package\]/ { in_pkg = 1; print; next }
  /^\[/ { in_pkg = 0 }
  in_pkg && /^version *= *"/ { print "version = \"" v "\""; next }
  { print }
' Cargo.toml >"$tmp"
cat "$tmp" >Cargo.toml
rm -f "$tmp"

echo "internal dependency pins -> =${version}"
for manifest in Cargo.toml crates/*/Cargo.toml; do
  rewrite "$manifest" "/^ *skif[A-Za-z0-9_-]* *= *\{.*path *=.*version *= *\"/ s/(version *= *\")=?[^\"]+(\")/\1=${version}\2/"
done

echo "npm-package -> ${version}"
tmp="$(mktemp)"
jq --arg v "$version" '.version = $v' npm-package/package.json >"$tmp"
cat "$tmp" >npm-package/package.json
rm -f "$tmp"

# The plugin's single source: the `[plugin]` version and the `@polylint/skif@` pin of its MCP server.
echo "plugin/.ai-rulez/config.plugins.toml -> ${version}"
rewrite plugin/.ai-rulez/config.plugins.toml "s/^(version = \")[^\"]*(\")/\1${version}\2/"
rewrite plugin/.ai-rulez/config.plugins.toml "s#(\"@polylint/skif@)[^\"]*(\")#\1${version}\2#g"

echo "poly-hooks.toml, scripts/pre-commit/run-skif.sh -> ${version}"
rewrite poly-hooks.toml "s#(@polylint/skif@)[0-9][^ \"]*#\1${version}#g"
rewrite scripts/pre-commit/run-skif.sh "s/^(SKIF_VERSION=\"\\$\\{SKIF_VERSION:-)v?[^}]+(\\}\")$/\1v${version}\2/"

echo "action.yml -> ${version}"
rewrite action.yml "s/^( *BAKED_VERSION: \")[^\"]*(\")/\1${version}\2/"

# shellcheck source=lib/doc-pins.sh
source scripts/lib/doc-pins.sh
if [[ "$version" == *-* ]]; then
  echo "documentation pins: ${version} is a pre-release, left unchanged"
else
  echo "documentation pins -> v$(skif_release_line "$version"), v${version}"
  skif_rewrite_doc_pins "$version"
fi

if [[ "${SKIP_CARGO_UPDATE:-0}" != "1" ]]; then
  update_log="$(mktemp)"
  if ! cargo update --workspace >/dev/null 2>"$update_log"; then
    cat "$update_log" >&2
    rm -f "$update_log"
    echo "error: cargo update --workspace failed, so Cargo.lock still names the old version (SKIP_CARGO_UPDATE=1 skips it)" >&2
    exit 1
  fi
  rm -f "$update_log"
fi

# The plugin manifests, plugin/skills and the public skills/ export are generated from plugin/.ai-rulez; the bump
# edits only that source, so they are regenerated rather than rewritten.
# shellcheck disable=SC2086 # AI_RULEZ is a command line
${AI_RULEZ:-npx -y ai-rulez@latest} lock --recursive --content-only
# shellcheck disable=SC2086
${AI_RULEZ:-npx -y ai-rulez@latest} generate --plugin --no-local --strict-config
python3 scripts/sync_public_skills.py

bash scripts/check-versions.sh "$version"
bash scripts/check-doc-pins.sh "$version"
