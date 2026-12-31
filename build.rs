//! Stamps the build with its git commit and that commit's date, for
//! `--version`: compare the commit with the latest one on GitHub to tell
//! whether this is the newest build.

use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !text.is_empty()).then_some(text)
}

/// The commit in `.cargo_vcs_info.json`, which `cargo package` writes.
fn packaged_commit() -> Option<String> {
    let info = std::fs::read_to_string(".cargo_vcs_info.json").ok()?;
    let sha = info.split("\"sha1\"").nth(1)?.split('"').nth(1)?;
    Some(sha.chars().take(7).collect())
}

fn main() {
    let version = env!("CARGO_PKG_VERSION");
    let stamp = match git(&["rev-parse", "--short", "HEAD"]) {
        Some(commit) => {
            // Built with uncommitted changes to this package: say so.
            let changed =
                git(&["status", "--porcelain", "--untracked-files=no", "--", "."]).is_some();
            let date = git(&["log", "-1", "--format=%cs"]).unwrap_or_default();
            let commit = if changed {
                format!("{commit}+changes")
            } else {
                commit
            };
            format!("{version} ({commit}, {date})")
        }
        // Built from a crates.io package: Cargo records the commit it was made from.
        None => match packaged_commit() {
            Some(commit) => format!("{version} ({commit})"),
            None => format!("{version} (commit unknown)"),
        },
    };
    println!("cargo:rustc-env=BUILD_VERSION={stamp}");
    // Rebuild the stamp when the checkout moves or its files change.
    if let Some(dir) = git(&["rev-parse", "--absolute-git-dir"]) {
        println!("cargo:rerun-if-changed={dir}/HEAD");
        println!("cargo:rerun-if-changed={dir}/refs");
        println!("cargo:rerun-if-changed={dir}/index");
    }
    println!("cargo:rerun-if-changed=src");
}
