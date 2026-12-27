//! Copying text to the system clipboard.

use std::io::Write;
use std::process::{Command, Stdio};

/// Copies `text` to the clipboard. Uses the system's clipboard tool
/// (pbcopy, wl-copy, xclip or xsel); over ssh, or when none is installed,
/// asks the terminal to do it (OSC 52, which kitty, Ghostty, WezTerm and
/// most others support).
pub fn copy(text: &str) -> bool {
    if std::env::var_os("SSH_TTY").is_none() {
        let tools: &[(&str, &[&str])] = &[
            ("pbcopy", &[]),
            ("wl-copy", &[]),
            ("xclip", &["-selection", "clipboard"]),
            ("xsel", &["--clipboard", "--input"]),
        ];
        for (tool, args) in tools {
            if pipe_to(tool, args, text) {
                return true;
            }
        }
    }
    copy_via_terminal(text)
}

/// Runs `tool` with `text` on its standard input; whether it succeeded.
fn pipe_to(tool: &str, args: &[&str], text: &str) -> bool {
    let Ok(mut child) = Command::new(tool)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let written = child
        .stdin
        .take()
        .is_some_and(|mut stdin| stdin.write_all(text.as_bytes()).is_ok());
    child.wait().is_ok_and(|status| status.success()) && written
}

/// Asks the terminal to set its clipboard (OSC 52).
fn copy_via_terminal(text: &str) -> bool {
    use base64::Engine;
    let encoded = base64::engine::general_purpose::STANDARD.encode(text);
    let mut out = std::io::stdout();
    write!(out, "\x1b]52;c;{encoded}\x07").is_ok() && out.flush().is_ok()
}
