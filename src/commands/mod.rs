pub mod build;
pub mod check;
pub mod init;
pub mod mcp;
pub mod migrate;
pub mod new;
pub mod preview;
pub mod status;
pub mod supersede;
pub mod templates;

use crate::repo::Project;
use crate::validate::Diagnostic;

/// Prints the diagnostics to stderr, one per line, and returns how many are
/// errors and how many are warnings. `build` and `check` share it, so their
/// output is the same.
pub fn report(diagnostics: &[Diagnostic]) -> (usize, usize) {
    for diagnostic in diagnostics {
        eprintln!("{diagnostic}");
    }
    let errors = diagnostics.iter().filter(|d| d.is_error()).count();
    (errors, diagnostics.len() - errors)
}

/// `"12 ADRs"`, or with several ADR directories (a monorepo) `"12 ADRs from 3 locations"`.
pub fn adr_count(project: &Project) -> String {
    let count = project.adrs.len();
    let plural = if count == 1 { "" } else { "s" };
    let locations = match project.dirs.len() {
        0 | 1 => String::new(),
        n => format!(" from {n} locations"),
    };
    format!("{count} ADR{plural}{locations}")
}

/// `"1 error"`, `"2 warnings"`.
pub fn plural(n: usize, word: &str) -> String {
    let s = if n == 1 { "" } else { "s" };
    format!("{n} {word}{s}")
}
