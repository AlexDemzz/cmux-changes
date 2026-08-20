// cmux-changes: the cmux "Changes" Dock control and its companion CLI, in one
// binary. `run` is the panel; the rest manages registration and configuration.

mod commands;
mod config;
mod git;
mod panel;
mod theme;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()).unwrap_or("help") {
        "run" => {
            if let Err(e) = panel::run() {
                commands::die(&e.to_string());
            }
        }
        "dock" => commands::dock_edit(true),
        "undock" => commands::dock_edit(false),
        "editor" => {
            if let Some(v) = args.get(1) {
                commands::set_editor(v);
            } else {
                commands::show_editor();
            }
        }
        "update" => commands::update(),
        "uninstall" => commands::uninstall(),
        "help" | "-h" | "--help" => commands::usage(),
        other => {
            commands::usage();
            commands::die(&format!("unknown command: {}", other));
        }
    }
}
