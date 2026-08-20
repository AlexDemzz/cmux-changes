// Companion CLI for the cmux "Changes" Dock control: run the panel, register
// it in the Dock, and pick the editor `e` opens. Rust port of the bash
// `cmux-changes` + `dock-changes.sh` pair, in a single binary.

mod tui;

use std::io::Write;
use std::path::PathBuf;
use std::process::exit;

fn die(msg: &str) -> ! {
    eprintln!("cmux-changes: {}", msg);
    exit(1);
}

fn home() -> String {
    std::env::var("HOME").unwrap_or_default()
}

fn dock_json_path() -> PathBuf {
    PathBuf::from(format!("{}/.config/cmux/dock.json", home()))
}

// ---------------------------------------------------------------- editor ------
fn detect_ide() -> Option<&'static str> {
    // Mirrors the panel's resolution; keep the two in step.
    ["cursor", "code"].into_iter().find(|c| {
        std::env::var_os("PATH")
            .map(|paths| {
                std::env::split_paths(&paths).any(|dir| {
                    let p = dir.join(c);
                    p.is_file()
                        && std::fs::metadata(&p)
                            .map(|m| std::os::unix::fs::MetadataExt::mode(&m) & 0o111 != 0)
                            .unwrap_or(false)
                })
            })
            .unwrap_or(false)
    })
}

fn rung(in_use: bool, label: &str, value: &str) {
    if in_use {
        println!("  {:<14} {:<12} <- in use", label, value);
    } else {
        println!("  {:<14} {}", label, if value.is_empty() { "-" } else { value });
    }
}

fn show_editor() {
    let env_v = std::env::var("CMUX_DOCK_IDE").unwrap_or_default();
    let conf_v = tui::config_ide().unwrap_or_default();
    let det = detect_ide().unwrap_or("").to_string();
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
    println!("config file: {}", tui::config_path().display());
    if win == "none" {
        println!("nothing resolves - set one with: cmux-changes editor <command>");
    }
}

fn set_editor(v: &str) {
    let conf = tui::config_path();
    let dir = conf.parent().unwrap();
    std::fs::create_dir_all(dir).unwrap_or_else(|_| die(&format!("cannot create {}", dir.display())));
    let mut kept: Vec<String> = std::fs::read_to_string(&conf)
        .map(|t| t.lines().filter(|l| !l.starts_with("ide=")).map(|l| l.to_string()).collect())
        .unwrap_or_default();
    kept.push(format!("ide={}", v));
    let tmp = conf.with_extension("tmp");
    std::fs::write(&tmp, kept.join("\n") + "\n")
        .and_then(|_| std::fs::rename(&tmp, &conf))
        .unwrap_or_else(|_| die(&format!("cannot write {}", conf.display())));
    if detect_path(v).is_none() {
        println!("warning: {} is not on PATH", v);
    }
    println!("ide={} -> {}", v, conf.display());
    println!("reload the cmux Dock config to restart the panel");
}

fn detect_path(cmd: &str) -> Option<PathBuf> {
    if cmd.contains('/') {
        let p = PathBuf::from(cmd);
        return p.is_file().then_some(p);
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(cmd))
        .find(|p| p.is_file())
}

// ------------------------------------------------------------------ dock ------
// The control this binary registers is "<path-to-this-binary> run". A control
// registered by the bash version (…/dock-changes.sh) is recognised too, so
// `dock` repoints it instead of adding a second one.
fn ours(control: &serde_json::Value) -> bool {
    control
        .get("command")
        .and_then(|c| c.as_str())
        .map(|c| c.ends_with("dock-changes.sh") || c.ends_with("cmux-changes run"))
        .unwrap_or(false)
}

fn dock_edit(add: bool) {
    let path = dock_json_path();
    let exe = std::env::current_exe().unwrap_or_else(|_| die("cannot resolve own path"));
    let command = format!("{} run", exe.display());

    std::fs::create_dir_all(path.parent().unwrap())
        .unwrap_or_else(|_| die(&format!("cannot create {}", path.parent().unwrap().display())));

    let mut config: serde_json::Value = match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text)
            .unwrap_or_else(|_| die(&format!("{} is not valid JSON - leaving it alone", path.display()))),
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

fn usage() {
    let conf = tui::config_path();
    print!(
        "usage: cmux-changes <command>\n\n  \
run               run the panel here, in this terminal\n  \
dock              register the control in {dock}\n  \
undock            remove the control from {dock}\n  \
editor            show how the IDE for the `e` key resolves\n  \
editor <command>  set it, e.g. cmux-changes editor code\n  \
help              this\n\n\
Resolution order: $CMUX_DOCK_IDE, then ide= in {conf},\n\
then the first of cursor / code found on PATH.\n",
        dock = dock_json_path().display(),
        conf = conf.display(),
    );
    let _ = std::io::stdout().flush();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()).unwrap_or("help") {
        "run" => {
            if let Err(e) = tui::run() {
                die(&e.to_string());
            }
        }
        "dock" => dock_edit(true),
        "undock" => dock_edit(false),
        "editor" => {
            if let Some(v) = args.get(1) {
                set_editor(v);
            } else {
                show_editor();
            }
        }
        "help" | "-h" | "--help" => usage(),
        other => {
            usage();
            die(&format!("unknown command: {}", other));
        }
    }
}
