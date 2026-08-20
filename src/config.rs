// ~/.config/cmux-changes/config and the resolution of what the `e` key opens.

use std::path::{Path, PathBuf};

pub fn config_path() -> PathBuf {
    let base = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| format!("{}/.config", std::env::var("HOME").unwrap_or_default()));
    Path::new(&base).join("cmux-changes/config")
}

fn config_value(key: &str) -> Option<String> {
    let text = std::fs::read_to_string(config_path()).ok()?;
    let prefix = format!("{}=", key);
    text.lines()
        .filter_map(|l| l.strip_prefix(prefix.as_str()))
        .last()
        .map(|s| s.to_string())
}

pub fn config_ide() -> Option<String> {
    config_value("ide")
}

// icons=0 replaces the Nerd Font glyphs by a dot.
pub fn config_icons() -> bool {
    config_value("icons").as_deref() != Some("0")
}

pub fn which(cmd: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths).any(|dir| {
                let p = dir.join(cmd);
                p.is_file()
                    && std::fs::metadata(&p)
                        .map(|m| std::os::unix::fs::MetadataExt::mode(&m) & 0o111 != 0)
                        .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

// Which editor `e` opens. cmux starts a Dock control with `$shell -lc`: a login
// but non-interactive shell, so $VISUAL and $EDITOR are usually empty here, and
// where they are set they name a terminal editor, which has nowhere to render
// from a detached GUI launch. Hence an explicit setting, then this tool's
// config, then whatever is installed.
pub fn resolve_ide() -> Option<String> {
    if let Ok(v) = std::env::var("CMUX_DOCK_IDE") {
        if !v.is_empty() {
            return Some(v);
        }
    }
    if let Some(v) = config_ide() {
        if !v.is_empty() {
            return Some(v);
        }
    }
    detect_ide().map(|c| c.to_string())
}

// The installed-editor fallback, shared with `cmux-changes editor` so the
// diagnostic can never disagree with what the `e` key actually opens.
pub fn detect_ide() -> Option<&'static str> {
    ["cursor", "code"].into_iter().find(|c| which(c))
}
