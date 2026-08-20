// git subprocess helpers and the workspace-selection query.

use std::process::{Command, Stdio};

pub fn git_out(repo: &str, args: &[&str]) -> Option<String> {
    let out = Command::new("git").arg("-C").arg(repo).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn git_ok(repo: &str, args: &[&str]) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn git_toplevel(dir: &str) -> Option<String> {
    git_out(dir, &["rev-parse", "--show-toplevel"]).map(|s| s.trim_end().to_string())
}

// "<workspace-ref>\t<worktree-root>" of the selected workspace. `cmux identify`
// reports no window for a Dock terminal, so this resolves against the focused
// window: with several cmux windows open, the Dock follows the one you work in.
pub fn selected_target(cmux_bin: &str, start_dir: &str) -> String {
    if let Ok(out) = Command::new(cmux_bin)
        .args(["workspace", "list", "--json"])
        .stderr(Stdio::null())
        .output()
    {
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
            if let Some(ws) = v.get("workspaces").and_then(|w| w.as_array()) {
                if let Some(w) = ws
                    .iter()
                    .find(|w| w.get("selected").and_then(|s| s.as_bool()) == Some(true))
                {
                    let r = w.get("ref").and_then(|x| x.as_str()).unwrap_or("");
                    let d = w
                        .get("current_directory")
                        .and_then(|x| x.as_str())
                        .unwrap_or("");
                    let top = git_toplevel(d).unwrap_or_else(|| d.to_string());
                    return format!("{}\t{}", r, top);
                }
            }
        }
    }
    // Outside cmux: fall back to the directory the panel was started in.
    match git_toplevel(start_dir) {
        Some(top) => format!("\t{}", top),
        None => String::new(),
    }
}
