// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! MUI-054: the whole dependency graph is checked by `cargo deny` in the
//! tests: permissive licences only, no gui-slint or Slint, no unknown git
//! source. Needs `cargo-deny` installed.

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
