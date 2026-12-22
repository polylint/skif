---
status: accepted
date: 2026-12-22
decision-makers: ["Na'aman Hirschfeld"]
amends: ["0013"]
---

# The Agent Plugin Is Generated with ai-rulez

## Context and Problem Statement

[ADR 0013](0013-editors-agents-and-git-hooks.md) ships the agent skill and the plugin manifests from the repository
root, each written by hand: two plugin manifests, two marketplaces, an icon and the skill under `skills/`. polylint and
uncomment generate their plugins with ai-rulez, which renders every runtime's manifest, the marketplaces and the bundled
skills from one source and fails CI when an output was edited by hand.

Does skif keep its hand-written manifests or generate the plugin from one source?

## Decision Drivers

* One source for the metadata, the MCP server pin and the skill, so the manifests cannot drift from each other
* The install commands and the `skills` installer keep working unchanged
* The version and the `@polylint/skif` pin stay release surfaces ([ADR 0015](0015-distribution-release-and-supported-versions.md))
* The same layout as polylint and uncomment, so a new runtime is a one-line change

## Considered Options

* Keep the hand-written manifests
* Generate the plugin with ai-rulez from `plugin/.ai-rulez/`

## Decision Outcome

Chosen option: "Generate the plugin with ai-rulez from `plugin/.ai-rulez/`", because the metadata, the MCP server and
the skill are written once. `plugin/.ai-rulez/config.plugins.toml` holds the metadata (including the brand color, the
icon and the logo, which is `plugin/.ai-rulez/assets/icon.png`) and the MCP server `npx -y @polylint/skif@<version> mcp`;
`plugin/.ai-rulez/skills/skif/` holds the skill. The Claude Code and Codex runtimes are generated into `plugin/`, the
two marketplaces at the repository root are generated with `plugin/` as the plugin source, and `skills/` is a generated
copy of `plugin/skills/` for the `skills` installer. Every other file named above stays as ADR 0013 decided.

### Consequences

* Good, because `ai-rulez verify --plugin` and `scripts/sync_public_skills.py --check` fail on any hand edit
* Good, because the release bump edits one version and one pin in the plugin source and regenerates the rest
* Bad, because the Codex manifest names its MCP server through `.mcp.json` instead of inline, and the Claude manifest
  carries no `icon` until the ai-rulez release that renders it
* Bad, because a bump needs ai-rulez (`npx`) to regenerate the plugin

### Confirmation

`scripts/check-versions.sh` compares the plugin source, the generated manifests and the generated MCP configuration with
the workspace version; `scripts/test-release-scripts.sh` bumps a copy of the tree with a stub generator and checks each
of them; the `AI-Rulez validation` workflow runs `ai-rulez verify --plugin`.

## Pros and Cons of the Options

### Keep the hand-written manifests

* Good, because nothing new is needed to edit them
* Bad, because every runtime added is another manifest to keep in step with the others

### Generate the plugin with ai-rulez

* Good, because a runtime is a name in `runtimes`
* Bad, because the generated files are not editable and the plugin lives one directory down
