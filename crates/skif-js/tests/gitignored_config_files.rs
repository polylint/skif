//! A tool config file that git ignores (the `vitest.config.js` that `tsc` emits beside `vitest.config.mts`) takes no
//! part in config discovery, so a run finds what it finds on a clean checkout.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::sync::Arc;

use skif_config::Config;
use skif_core::{Diagnostic, FileSystem, MemoryFs};
use skif_js::{JsProvider, PluginSource};
use skif_lint::{Registry, RunOptions, run_unsorted};
use skif_workspace::Workspace;

const ROOT: &str = "/ws";
const VITEST_MTS: &str = "import { defineConfig } from 'vitest/config';\n\
                          export default defineConfig({ test: { include: ['test/**/*.test.ts'] } });\n";
const VITEST_COMPILED_JS: &str = "\"use strict\";\nconst config_1 = require(\"vitest/config\");\n\
                                  exports.default = (0, config_1.defineConfig)({ test: { include: [\"test/**/*.test.ts\"] } });\n";

fn lint(files: &[(&str, &str)], toml: &str) -> Vec<Diagnostic> {
    let memory = files.iter().fold(MemoryFs::new(), |memory, (path, text)| {
        memory.with_file(Path::new(ROOT).join(path), text)
    });
    let config = Config::from_toml_str(toml).unwrap();
    let workspace = Workspace::discover_with_fs(Path::new(ROOT), &config, &memory).unwrap();
    let fs: Arc<dyn FileSystem> = Arc::new(memory);
    let source = PluginSource::new(config.js.plugins.clone()).with_workspaces(&config.js.workspaces);
    let provider = JsProvider::new(fs).with_input_source(Arc::new(source));
    let registry = Registry::new(vec![Box::new(provider)]).unwrap();
    run_unsorted(&registry, &workspace, &config, &RunOptions::default()).unwrap()
}

fn unused_exports(diagnostics: &[Diagnostic]) -> Vec<String> {
    let mut found: Vec<String> = diagnostics
        .iter()
        .filter(|d| d.rule.as_str() == "unused-exports")
        .map(|d| format!("{}: {}", d.location.path.display(), d.message))
        .collect();
    found.sort();
    found
}

/// The package of the issue, with `extra` files added to it.
fn package_with(extra: &[(&'static str, &'static str)]) -> Vec<(&'static str, &'static str)> {
    let mut files = vec![
        ("package.json", r#"{"name":"root","private":true}"#),
        ("pnpm-workspace.yaml", "packages:\n  - pkg\n"),
        (
            "pkg/package.json",
            r#"{"name":"pkg","private":true,"devDependencies":{"vitest":"*"}}"#,
        ),
        ("pkg/app/main.ts", "import { used } from './lib';\nconsole.log(used);\n"),
        ("pkg/app/lib.ts", "export const used = 1;\nexport const unused = 2;\n"),
        ("pkg/vitest.config.mts", VITEST_MTS),
        (
            "pkg/test/a.test.ts",
            "import { used } from '../app/lib';\nconsole.log(used);\n",
        ),
    ];
    files.extend_from_slice(extra);
    files
}

const UNUSED: &str = "pkg/app/lib.ts: export `unused` is never imported by another module";
const TOML: &str = "[js.workspaces.pkg]\nentry = [\"app/main.ts\"]\n";

#[test]
fn the_findings_of_a_clean_checkout_are_the_baseline() {
    let diagnostics = lint(&package_with(&[]), TOML);
    assert_eq!(unused_exports(&diagnostics), [UNUSED]);
}

#[test]
fn a_gitignored_compiled_config_beside_the_config_changes_no_finding() {
    let cases = [
        ("package-local ignore file", "pkg/.gitignore", "*.js\n*.d.ts\n"),
        ("root ignore file", ".gitignore", "pkg/vitest.config.js\n"),
        (
            "ignore file of the package, by name",
            "pkg/.gitignore",
            "vitest.config.js\n",
        ),
        ("`.ignore` file", "pkg/.ignore", "*.js\n"),
    ];
    for (name, ignore_file, ignored) in cases {
        let diagnostics = lint(
            &package_with(&[(ignore_file, ignored), ("pkg/vitest.config.js", VITEST_COMPILED_JS)]),
            TOML,
        );
        assert_eq!(unused_exports(&diagnostics), [UNUSED], "{name}");
    }
}
