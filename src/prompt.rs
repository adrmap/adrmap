//! Interactive questions for `adrmap new` without a title.
//!
//! Only the terminal I/O lives in [`ask`]; the rules (what a valid title is, how lists are split)
//! are plain functions so they can be tested without a terminal.

use std::io::{self, IsTerminal};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use dialoguer::{theme::ColorfulTheme, Input, Select};

use crate::adr::Status;
use crate::slug::slugify;

/// The fields of a new ADR, filled in either by the flags or by the questions.
#[derive(Debug, Clone, PartialEq)]
pub struct NewInput {
    pub title: String,
    pub status: Status,
    pub tags: Vec<String>,
    pub deciders: Vec<String>,
}

/// True when we can ask questions: both the keyboard (stdin) and the screen the questions are
/// written to (stderr) are a terminal. In CI or a pipe we must fail instead of waiting.
pub fn is_interactive() -> bool {
    io::stdin().is_terminal() && io::stderr().is_terminal()
}

/// Asks for the title, status, tags and deciders; `defaults` pre-fills them (from the flags).
/// Ctrl+C exits the process with 130 before anything is written.
pub fn ask(defaults: NewInput) -> Result<NewInput> {
    install_ctrlc_handler();
    PROMPTING.store(true, Ordering::SeqCst);
    let answers = ask_all(defaults);
    PROMPTING.store(false, Ordering::SeqCst);
    match answers {
        Err(dialoguer::Error::IO(err)) if err.kind() == io::ErrorKind::Interrupted => interrupted(),
        other => Ok(other?),
    }
}

fn ask_all(defaults: NewInput) -> dialoguer::Result<NewInput> {
    let theme = ColorfulTheme::default();

    let mut title = Input::<String>::with_theme(&theme)
        .with_prompt("Title")
        .validate_with(|t: &String| validate_title(t));
    if !defaults.title.is_empty() {
        title = title.with_initial_text(defaults.title.clone());
    }
    let title = title.interact_text()?.trim().to_string();

    let status = Status::ALL[Select::with_theme(&theme)
        .with_prompt("Status")
        .items(Status::ALL.iter().map(|s| s.as_str()))
        .default(
            Status::ALL
                .iter()
                .position(|s| *s == defaults.status)
                .unwrap_or(0),
        )
        .interact()?];

    let tags = ask_list(&theme, "Tags (comma-separated, optional)", &defaults.tags)?;
    let deciders = ask_list(
        &theme,
        "Deciders (comma-separated, optional)",
        &defaults.deciders,
    )?;

    Ok(NewInput {
        title,
        status,
        tags,
        deciders,
    })
}

fn ask_list(
    theme: &ColorfulTheme,
    prompt: &str,
    default: &[String],
) -> dialoguer::Result<Vec<String>> {
    let answer = Input::<String>::with_theme(theme)
        .with_prompt(prompt)
        .with_initial_text(default.join(", "))
        .allow_empty(true)
        .interact_text()?;
    Ok(split_list(&answer))
}

/// A title is valid if it is not blank and gives a non-empty file name.
pub fn validate_title(title: &str) -> Result<(), String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("the title is required".into());
    }
    if slugify(title).is_empty() {
        return Err("the title needs at least one letter or digit".into());
    }
    Ok(())
}

/// Splits a comma-separated answer, trimming the values and dropping the empty ones.
pub fn split_list(answer: &str) -> Vec<String> {
    answer
        .split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(String::from)
        .collect()
}

/// Set while a question is on screen. Outside of that (e.g. while the editor runs) Ctrl+C is
/// left to the foreground program, like `git commit` does.
static PROMPTING: AtomicBool = AtomicBool::new(false);

fn install_ctrlc_handler() {
    // Fails only if a handler is already set, which is fine.
    let _ = ctrlc::set_handler(|| {
        if PROMPTING.load(Ordering::SeqCst) {
            interrupted();
        }
    });
}

/// Ctrl+C during the questions: restore the cursor (a list hides it) and exit like a shell does.
fn interrupted() -> ! {
    let term = console::Term::stderr();
    let _ = term.show_cursor();
    let _ = term.write_line("");
    std::process::exit(130);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_titles_are_rejected() {
        assert!(validate_title("").is_err());
        assert!(validate_title("   ").is_err());
        assert!(validate_title("!!!").is_err());
        assert!(validate_title(" Use Redis ").is_ok());
    }

    #[test]
    fn lists_are_split_on_commas_and_trimmed() {
        assert_eq!(split_list(""), Vec::<String>::new());
        assert_eq!(split_list(" cache , ,db,"), vec!["cache", "db"]);
        assert_eq!(split_list("Alice, Bob Smith"), vec!["Alice", "Bob Smith"]);
    }
}
