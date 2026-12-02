use assert_cmd::Command;
use predicates::prelude::*;

#[test]
fn version_shows_crate_version_and_commit() {
    let expected = format!("adrmap {} (", env!("CARGO_PKG_VERSION"));
    Command::cargo_bin("adrmap")
        .unwrap()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::starts_with(expected))
        .stdout(predicate::str::is_match(r"\([0-9a-f]{7,}|unknown\)\n$").unwrap());
}
