// Colors, glyphs, and the small text helpers the renderer leans on.

pub const RS: &str = "\x1b[0m";
pub const BOLD: &str = "\x1b[1m";
pub const NOBOLD: &str = "\x1b[22m";
pub const UL: &str = "\x1b[4m";
pub const NOUL: &str = "\x1b[24m";
pub const STRIKE: &str = "\x1b[9m";
pub const NOSTRIKE: &str = "\x1b[29m";
pub const DEFBG: &str = "\x1b[49m";
pub const C_DIM: &str = "\x1b[38;2;124;131;138m";
pub const C_NAME: &str = "\x1b[38;2;204;204;204m";
pub const C_SEL: &str = "\x1b[48;2;38;79;120m";
pub const C_AHEAD: &str = "\x1b[38;2;115;201;145m";
pub const C_BADGE: &str = "\x1b[48;2;165;201;216m\x1b[38;2;18;22;28m";

pub fn code_color(code: char) -> &'static str {
    match code {
        'M' => "\x1b[38;2;226;192;141m",
        'A' | 'U' => "\x1b[38;2;115;201;145m",
        'D' => "\x1b[38;2;241;76;76m",
        'R' => "\x1b[38;2;79;193;255m",
        'C' => "\x1b[38;2;228;103;107m",
        _ => C_DIM,
    }
}

pub fn icon_for(name: &str, icons: bool) -> char {
    if !icons {
        return '·';
    }
    let e = |s: &str| name.ends_with(s);
    if e(".tsx") || e(".jsx") {
        '\u{e7ba}'
    } else if e(".ts") || e(".mts") || e(".cts") {
        '\u{e628}'
    } else if e(".js") || e(".mjs") || e(".cjs") {
        '\u{e781}'
    } else if e(".json") || e(".jsonc") || e(".jbuilder") {
        '\u{e60b}'
    } else if e(".md") || e(".mdx") || e(".markdown") {
        '\u{e73e}'
    } else if e(".rb") || e(".gemspec") || name == "Gemfile" || name == "Rakefile" {
        '\u{e739}'
    } else if name == "Dockerfile"
        || name.starts_with("Dockerfile.")
        || e(".dockerfile")
        || (name.starts_with("docker-compose") && e(".yml"))
    {
        '\u{e650}'
    } else if e(".sh") || e(".bash") || e(".zsh") {
        '\u{e795}'
    } else if e(".css") || e(".scss") || e(".sass") || e(".less") {
        '\u{e749}'
    } else if e(".html") || e(".erb") || e(".haml") {
        '\u{e736}'
    } else if e(".py") {
        '\u{e73c}'
    } else if e(".yml") || e(".yaml") {
        '\u{e615}'
    } else if e(".go") {
        '\u{e627}'
    } else if e(".rs") {
        '\u{e7a8}'
    } else if e(".swift") {
        '\u{e755}'
    } else if e(".sql") {
        '\u{e706}'
    } else if name.starts_with(".git") {
        '\u{e702}'
    } else if e(".png") || e(".jpg") || e(".jpeg") || e(".gif") || e(".svg") || e(".webp") || e(".ico") {
        '\u{f03e}'
    } else if e(".lock") || e("-lock.json") || e(".lockb") {
        '\u{f023}'
    } else {
        '\u{ea7b}'
    }
}

// Lengths and truncation count characters, like bash's ${#s} under a UTF-8 LANG.
pub fn len(s: &str) -> usize {
    s.chars().count()
}

pub fn clip(s: &str, n: usize) -> String {
    if len(s) <= n {
        s.to_string()
    } else if n <= 1 {
        "…".to_string()
    } else {
        let mut out: String = s.chars().take(n - 1).collect();
        out.push('…');
        out
    }
}

pub fn pad(n: isize) -> String {
    if n > 0 {
        " ".repeat(n as usize)
    } else {
        String::new()
    }
}

pub fn basename(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

// "2 hours ago" is too wide for a Dock column; %ar is compacted to "2h ago".
pub fn short_date(ar: &str) -> String {
    let n = ar.split(' ').next().unwrap_or("");
    for (word, suffix) in [
        ("second", "now"),
        ("minute", "m"),
        ("hour", "h"),
        ("day", "d"),
        ("week", "w"),
        ("month", "mo"),
        ("year", "y"),
    ] {
        if ar.ends_with(&format!(" {}s ago", word)) || ar.ends_with(&format!(" {} ago", word)) {
            if suffix == "now" {
                return "now".to_string();
            }
            return format!("{}{} ago", n, suffix);
        }
    }
    ar.to_string()
}

// Author initials, coloured from the name — GitLens' own fallback when it has
// no avatar, and the only version of that idea that costs no network and no cache.
pub fn who_of(name: &str) -> (String, &'static str) {
    let first = name.split(' ').next().unwrap_or("");
    let last = name.rsplit(' ').next().unwrap_or("");
    let mut who: String = first.chars().take(1).chain(last.chars().take(1)).collect();
    if who.is_empty() {
        who = "??".to_string();
    }
    if len(&who) == 1 {
        who.push(' ');
    }
    let mut chars = name.chars();
    let c1 = chars.next().map(|c| c as u32).unwrap_or(0);
    let c2 = chars.next().map(|c| c as u32).unwrap_or(0);
    let color = match (c1 + c2) % 6 {
        0 => "\x1b[38;2;137;180;250m",
        1 => "\x1b[38;2;203;166;247m",
        2 => "\x1b[38;2;249;226;175m",
        3 => "\x1b[38;2;166;227;161m",
        4 => "\x1b[38;2;245;194;231m",
        _ => "\x1b[38;2;148;226;213m",
    };
    (who, color)
}
