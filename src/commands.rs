// The companion commands around the panel: register it in the Dock, pick the
// editor `e` opens, update the checkout, and undo all of the above.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{exit, Command};

use crate::config;

pub fn die(msg: &str) -> ! {
    eprintln!("cmux-changes: {}", msg);
    exit(1);
}

fn home() -> String {
    std::env::var("HOME").unwrap_or_default()
}

fn dock_json_path() -> PathBuf {
    PathBuf::from(format!("{}/.config/cmux/dock.json", home()))
}

// The binary lives at <root>/target/release/cmux-changes; everything that
// needs the checkout (the launcher path, update, uninstall) starts from there.
fn try_repo_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .nth(3)
        .map(Path::to_path_buf)
        .filter(|r| r.join("scripts/cmux-changes.sh").is_file())
}

fn repo_root() -> PathBuf {
    try_repo_root().unwrap_or_else(|| die("cannot locate the cmux-changes checkout"))
}

fn rung(in_use: bool, label: &str, value: &str) {
    if in_use {
        println!("  {:<14} {:<12} <- in use", label, value);
    } else {
        println!("  {:<14} {}", label, if value.is_empty() { "-" } else { value });
    }
}

pub fn show_editor() {
    let env_v = std::env::var("CMUX_DOCK_IDE").unwrap_or_default();
    let conf_v = config::config_ide().unwrap_or_default();
    let det = config::detect_ide().unwrap_or("").to_string();
    let win = if !env_v.is_empty() {
        "env"
    } else if !conf_v.is_empty() {
        "config"
    } else if !det.is_empty() {
        "detected"
    } else {
        "none"
    };
    rung(win == "env", "CMUX_DOCK_IDE", &env_v);
    rung(win == "config", "config ide=", &conf_v);
    rung(win == "detected", "installed", &det);
    println!();
    println!("config file: {}", config::config_path().display());
    if win == "none" {
        println!("nothing resolves - set one with: cmux-changes editor <command>");
    }
}

pub fn set_editor(v: &str) {
    let conf = config::config_path();
    let dir = conf.parent().unwrap();
    std::fs::create_dir_all(dir)
        .unwrap_or_else(|_| die(&format!("cannot create {}", dir.display())));
    let mut kept: Vec<String> = std::fs::read_to_string(&conf)
        .map(|t| t.lines().filter(|l| !l.starts_with("ide=")).map(|l| l.to_string()).collect())
        .unwrap_or_default();
    kept.push(format!("ide={}", v));
    let tmp = conf.with_extension("tmp");
    std::fs::write(&tmp, kept.join("\n") + "\n")
        .and_then(|_| std::fs::rename(&tmp, &conf))
        .unwrap_or_else(|_| die(&format!("cannot write {}", conf.display())));
    if !config::which(v) && !Path::new(v).is_file() {
        println!("warning: {} is not on PATH", v);
    }
    println!("ide={} -> {}", v, conf.display());
    println!("reload the cmux Dock config to restart the panel");
}

// ------------------------------------------------------------------ dock ------
// This binary registers "<checkout>/scripts/cmux-changes.sh run". Controls
// registered by earlier versions (the bash dock-changes.sh, or the binary
// directly) are recognised too, so `dock` repoints them instead of adding a
// second control.
fn ours(control: &serde_json::Value) -> bool {
    control
        .get("command")
        .and_then(|c| c.as_str())
        .map(|c| {
            // The path is quoted when it contains a space; compare without.
            let c = c.replace('"', "");
            c.ends_with("dock-changes.sh")
                || c.ends_with("cmux-changes run")
                || c.ends_with("cmux-changes.sh run")
        })
        .unwrap_or(false)
}

pub fn dock_edit(add: bool) {
    let path = dock_json_path();
    // Only `add` needs the launcher path; `remove` must keep working after
    // uninstall has already deleted the checkout.
    let command = if add {
        // cmux runs the command through `$shell -lc`, so a path with a space
        // must be quoted or the shell word-splits it.
        let script = format!("{}/scripts/cmux-changes.sh", repo_root().display());
        if script.contains(' ') {
            format!("\"{}\" run", script)
        } else {
            format!("{} run", script)
        }
    } else {
        String::new()
    };

    std::fs::create_dir_all(path.parent().unwrap())
        .unwrap_or_else(|_| die(&format!("cannot create {}", path.parent().unwrap().display())));

    let mut config: serde_json::Value = match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|_| {
            die(&format!("{} is not valid JSON - leaving it alone", path.display()))
        }),
        Err(_) => serde_json::json!({}),
    };
    if !config.is_object() {
        die(&format!("{} is not a JSON object - leaving it alone", path.display()));
    }
    let controls = config
        .as_object_mut()
        .unwrap()
        .entry("controls")
        .or_insert_with(|| serde_json::json!([]));
    let Some(list) = controls.as_array_mut() else {
        die(&format!("\"controls\" in {} is not a list - leaving it alone", path.display()));
    };

    let done;
    if add {
        if let Some(control) = list.iter_mut().find(|c| ours(c)) {
            if control.get("command").and_then(|c| c.as_str()) == Some(command.as_str()) {
                println!("already registered in {}", path.display());
                return;
            }
            // repoint it, keep the id and title you chose
            control["command"] = serde_json::json!(command);
            done = format!("repointed the Changes control at {}", command);
        } else {
            list.push(serde_json::json!({
                "id": "changes", "title": "Changes", "command": command, "height": 500
            }));
            done = format!("added the Changes control to {}", path.display());
        }
    } else {
        let before = list.len();
        list.retain(|c| !ours(c));
        if list.len() == before {
            println!("no Changes control in {}", path.display());
            return;
        }
        done = format!("removed the Changes control from {}", path.display());
    }

    if path.exists() {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let backup = PathBuf::from(format!("{}.{}.bak", path.display(), ts));
        std::fs::copy(&path, &backup).unwrap_or_else(|_| die("cannot back up dock.json"));
        println!("backed up {}", backup.display());
    }
    let mut out = serde_json::to_string_pretty(&config).unwrap();
    out.push('\n');
    std::fs::write(&path, out).unwrap_or_else(|_| die(&format!("cannot write {}", path.display())));
    println!("{}", done);
    println!("reload the cmux Dock config to pick it up");
}

// ---------------------------------------------------------------- update ------
pub fn update() {
    let root = repo_root();
    if !root.join(".git").exists() {
        die(&format!("{} is not a git checkout", root.display()));
    }
    let dirty = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["status", "--porcelain"])
        .output()
        .map(|o| !o.stdout.is_empty())
        .unwrap_or(true);
    if dirty {
        die(&format!("{} has local changes - commit or stash them first", root.display()));
    }
    let ok = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["pull", "--ff-only"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        exit(1);
    }
    println!("the launcher rebuilds the panel on its next start");
    println!("reload the cmux Dock config to restart it now");
}

// -------------------------------------------------------------- uninstall -----
pub fn uninstall() {
    let link = PathBuf::from(format!("{}/.local/bin/cmux-changes", home()));
    if link.symlink_metadata().map(|m| m.file_type().is_symlink()).unwrap_or(false)
        && std::fs::remove_file(&link).is_ok()
    {
        println!("removed {}", link.display());
    }
    let conf_dir = config::config_path().parent().unwrap().to_path_buf();
    if conf_dir.is_dir() && std::fs::remove_dir_all(&conf_dir).is_ok() {
        println!("removed {}", conf_dir.display());
    }

    // Deleting the checkout deletes the running binary, which is safe: the
    // kernel keeps the inode alive until the process exits. Only the copy
    // install.sh made goes; a clone you cloned yourself is yours. The checkout
    // step is best-effort: the cleanups above must happen even when the
    // checkout cannot be located any more.
    let installed = std::env::var("CMUX_CHANGES_DIR")
        .unwrap_or_else(|_| format!("{}/.local/share/cmux-changes", home()));
    if let Some(root) = try_repo_root() {
        if root == PathBuf::from(&installed) {
            if std::fs::remove_dir_all(&root).is_ok() {
                println!("removed {}", root.display());
            }
        } else {
            println!("kept your clone at {}", root.display());
        }
    }

    dock_edit(false);
}

pub fn usage() {
    let conf = config::config_path();
    print!(
        "usage: cmux-changes <command>\n\n  \
run               run the panel here, in this terminal\n  \
dock              register the control in {dock}\n  \
undock            remove the control from {dock}\n  \
editor            show how the IDE for the `e` key resolves\n  \
editor <command>  set it, e.g. cmux-changes editor code\n  \
update            git pull the checkout; it rebuilds on the next launch\n  \
uninstall         undo all of the above\n  \
help              this\n\n\
Resolution order: $CMUX_DOCK_IDE, then ide= in {conf},\n\
then the first of cursor / code found on PATH.\n",
        dock = dock_json_path().display(),
        conf = conf.display(),
    );
    let _ = std::io::stdout().flush();
}
