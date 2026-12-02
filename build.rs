//! Embeds the git commit into the binary for `adrmap --version`.
//!
//! `ADRMAP_GIT_HASH` overrides it (e.g. when building from a source tarball without `.git`);
//! without git it falls back to `unknown`.

use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (!s.is_empty()).then_some(s)
}

fn main() {
    println!("cargo:rerun-if-env-changed=ADRMAP_GIT_HASH");
    // Rebuild when HEAD moves (commit, checkout). `--git-path` also works in worktrees.
    for name in ["HEAD", "logs/HEAD"] {
        if let Some(path) = git(&["rev-parse", "--git-path", name]) {
            println!("cargo:rerun-if-changed={path}");
        }
    }

    let hash = std::env::var("ADRMAP_GIT_HASH")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| git(&["rev-parse", "--short", "HEAD"]))
        .unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=ADRMAP_GIT_HASH={hash}");
}
