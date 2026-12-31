// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! MUI-054: the whole dependency graph is checked by `cargo deny` in the
//! tests: permissive licences only, no gui-slint or Slint, no unknown git
//! source. Needs `cargo-deny` installed. The graph is that of every target
//! the crate is built for, macOS and Windows included (MUI-060 PF-02).

use std::path::Path;
use std::process::Command;

#[test]
fn mui_054_the_dependency_graph_is_permissive() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .current_dir(&workspace)
        .args([
            "deny",
            "--log-level",
            "error",
            "check",
            "licenses",
            "bans",
            "sources",
        ])
        .output()
        .expect("cargo-deny must be installed (MUI-054)");
    assert!(
        output.status.success(),
        "cargo deny check failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// MUI-060 PF-02: `deny.toml` names the macOS and Windows targets beside
/// Linux, so that the check above covers their graphs.
#[test]
fn mui_060_the_licence_check_covers_macos_and_windows() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let config = std::fs::read_to_string(workspace.join("deny.toml")).expect("deny.toml");
    let graph = config
        .split_once("\n[graph]\n")
        .map(|(_, rest)| rest.split("\n[").next().unwrap_or(rest))
        .expect("a [graph] table in deny.toml");
    for target in [
        "x86_64-unknown-linux-gnu",
        "aarch64-apple-darwin",
        "x86_64-apple-darwin",
        "x86_64-pc-windows-msvc",
    ] {
        assert!(
            graph.contains(&format!("\"{target}\"")),
            "deny.toml's [graph] targets lack {target}"
        );
    }
}
