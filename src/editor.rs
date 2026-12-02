//! Opening a file in the user's editor: `$VISUAL`, then `$EDITOR`, then `vi` / `notepad`.

use std::path::Path;
use std::process::Command;

use anyhow::{bail, Context, Result};

/// Opens `path` in the editor and waits until it is closed.
/// Errors if the editor cannot be started or exits with a failure.
pub fn open_in_editor(path: &Path) -> Result<()> {
    let argv = editor_command(
        std::env::var("VISUAL").ok(),
        std::env::var("EDITOR").ok(),
        cfg!(windows),
    )?;
    let (program, args) = argv.split_first().expect("editor_command is never empty");
    let status = Command::new(program)
        .args(args)
        .arg(path)
        .status()
        .with_context(|| format!("cannot start the editor `{}`", argv.join(" ")))?;
    if !status.success() {
        bail!("the editor `{}` exited with {status}", argv.join(" "));
    }
    Ok(())
}

/// The editor command line split into program and arguments (`code --wait` → `["code", "--wait"]`).
/// Unset or blank variables are skipped.
pub fn editor_command(
    visual: Option<String>,
    editor: Option<String>,
    windows: bool,
) -> Result<Vec<String>> {
    let Some(cmd) = [visual, editor]
        .into_iter()
        .flatten()
        .find(|c| !c.trim().is_empty())
    else {
        return Ok(vec![default_editor(windows).to_string()]);
    };
    let argv = shell_words::split(&cmd)
        .with_context(|| format!("cannot parse the editor command `{cmd}`"))?;
    if argv.is_empty() {
        bail!("the editor command `{cmd}` is empty");
    }
    Ok(argv)
}

fn default_editor(windows: bool) -> &'static str {
    if windows {
        "notepad"
    } else {
        "vi"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(visual: Option<&str>, editor: Option<&str>, windows: bool) -> Vec<String> {
        editor_command(visual.map(String::from), editor.map(String::from), windows).unwrap()
    }

    #[test]
    fn arguments_are_split() {
        assert_eq!(cmd(None, Some("code --wait"), false), ["code", "--wait"]);
        assert_eq!(cmd(None, Some("nano"), false), ["nano"]);
    }

    #[test]
    fn quotes_keep_spaces_together() {
        assert_eq!(
            cmd(
                None,
                Some(r#""/Applications/My Editor/bin/ed" -w 'a b'"#),
                false
            ),
            ["/Applications/My Editor/bin/ed", "-w", "a b"]
        );
    }

    #[test]
    fn visual_wins_over_editor() {
        assert_eq!(cmd(Some("subl -w"), Some("nano"), false), ["subl", "-w"]);
        assert_eq!(cmd(Some("  "), Some("nano"), false), ["nano"]);
    }

    #[test]
    fn default_editor_per_platform() {
        assert_eq!(cmd(None, None, false), ["vi"]);
        assert_eq!(cmd(None, Some(""), true), ["notepad"]);
    }

    #[test]
    fn unbalanced_quotes_are_an_error() {
        assert!(editor_command(None, Some("code \"--wait".into()), false).is_err());
    }
}
