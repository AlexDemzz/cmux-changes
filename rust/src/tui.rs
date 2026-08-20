// The Dock panel: an IDE-style list of staged / unstaged changes for the git
// worktree of the selected workspace. A faithful port of dock-changes.sh —
// same layout, same escape sequences, same keys.

use std::collections::HashSet;
use std::io::{BufRead, BufReader, IsTerminal, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossterm::event::{
    self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use crossterm::terminal;

const ICONS: bool = true;
const DBL_MS: u128 = 400; // double-click window, matching macOS' default

// ---------------------------------------------------------------- theme -------
const RS: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const NOBOLD: &str = "\x1b[22m";
const UL: &str = "\x1b[4m";
const NOUL: &str = "\x1b[24m";
const STRIKE: &str = "\x1b[9m";
const NOSTRIKE: &str = "\x1b[29m";
const DEFBG: &str = "\x1b[49m";
const C_DIM: &str = "\x1b[38;2;124;131;138m";
const C_NAME: &str = "\x1b[38;2;204;204;204m";
const C_SEL: &str = "\x1b[48;2;38;79;120m";
const C_AHEAD: &str = "\x1b[38;2;115;201;145m";
const C_BADGE: &str = "\x1b[48;2;165;201;216m\x1b[38;2;18;22;28m";

fn code_color(code: char) -> &'static str {
    match code {
        'M' => "\x1b[38;2;226;192;141m",
        'A' | 'U' => "\x1b[38;2;115;201;145m",
        'D' => "\x1b[38;2;241;76;76m",
        'R' => "\x1b[38;2;79;193;255m",
        'C' => "\x1b[38;2;228;103;107m",
        _ => C_DIM,
    }
}

fn icon_for(name: &str) -> char {
    if !ICONS {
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

// ------------------------------------------------------------- small utils ----
// Lengths and truncation count characters, like bash's ${#s} under a UTF-8 LANG.
fn len(s: &str) -> usize {
    s.chars().count()
}

fn clip(s: &str, n: usize) -> String {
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

fn pad(n: isize) -> String {
    if n > 0 {
        " ".repeat(n as usize)
    } else {
        String::new()
    }
}

fn basename(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

// "2 hours ago" is too wide for a Dock column; %ar is compacted to "2h ago".
fn short_date(ar: &str) -> String {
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
fn who_of(name: &str) -> (String, &'static str) {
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

fn which(cmd: &str) -> bool {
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
    ["cursor", "code"]
        .iter()
        .find(|c| which(c))
        .map(|c| c.to_string())
}

pub fn config_path() -> std::path::PathBuf {
    let base = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| format!("{}/.config", std::env::var("HOME").unwrap_or_default()));
    Path::new(&base).join("cmux-changes/config")
}

pub fn config_ide() -> Option<String> {
    let text = std::fs::read_to_string(config_path()).ok()?;
    text.lines()
        .filter_map(|l| l.strip_prefix("ide="))
        .last()
        .map(|s| s.to_string())
}

// ------------------------------------------------------------------ git -------
fn git_out(repo: &str, args: &[&str]) -> Option<String> {
    let out = Command::new("git").arg("-C").arg(repo).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn git_ok(repo: &str, args: &[&str]) -> bool {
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

fn git_toplevel(dir: &str) -> Option<String> {
    git_out(dir, &["rev-parse", "--show-toplevel"]).map(|s| s.trim_end().to_string())
}

// ------------------------------------------------------- workspace tracking ---
// "<workspace-ref>\t<worktree-root>" of the selected workspace. `cmux identify`
// reports no window for a Dock terminal, so this resolves against the focused
// window: with several cmux windows open, the Dock follows the one you work in.
fn selected_target(cmux_bin: &str, start_dir: &str) -> String {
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

// ------------------------------------------------------------------ state -----
#[derive(Clone, Copy, PartialEq)]
enum RowKind {
    Head,
    File,
    Blank,
}

#[derive(Clone)]
struct Row {
    kind: RowKind,
    sec: char, // 'S' or 'U'
    path: String,
    code: char,
}

struct CommitRow {
    sha: String,
    msg: String,
    who: String,
    whoc: &'static str,
    date: String,
    new: bool,
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Files,
    Commits,
}

struct App {
    cmux_bin: String,
    ide_bin: Option<String>,
    ws_ref: String,
    repo: String,
    branch: String,

    staged: Vec<(String, char)>,
    unstaged: Vec<(String, char)>,
    rows_list: Vec<Row>,
    commits: Vec<CommitRow>,
    up_ahead: usize,
    up_behind: usize,
    tracked: bool,

    fold_s: bool,
    fold_u: bool,
    cur: usize,
    top: usize,
    tab: Tab,
    ccur: usize,
    ctop: usize,
    msg: String,

    rows: usize,
    cols: usize,
    lview: usize,
    tabf: (usize, usize),
    tabc: (usize, usize),

    click_row: String,
    click_at: Option<Instant>,
}

impl App {
    fn scan(&mut self) {
        self.staged.clear();
        self.unstaged.clear();
        self.branch = git_out(&self.repo, &["symbolic-ref", "--short", "HEAD"])
            .or_else(|| git_out(&self.repo, &["rev-parse", "--short", "HEAD"]))
            .map(|s| s.trim_end().to_string())
            .unwrap_or_else(|| "-".to_string());

        let out = git_out(&self.repo, &["status", "--porcelain", "-z", "-uall"])
            .unwrap_or_default();
        let mut fields = out.split('\0');
        while let Some(entry) = fields.next() {
            if entry.len() < 4 {
                continue;
            }
            let mut chars = entry.chars();
            let x = chars.next().unwrap();
            let y = chars.next().unwrap();
            chars.next(); // the space
            let p: String = chars.collect();
            // Renames and copies carry the original path as an extra NUL field.
            if x == 'R' || x == 'C' || y == 'R' || y == 'C' {
                fields.next();
            }
            match (x, y) {
                ('?', '?') => {
                    self.unstaged.push((p, 'U'));
                    continue;
                }
                ('!', '!') => continue,
                ('D', 'D') | ('A', 'U') | ('U', 'D') | ('U', 'A') | ('D', 'U') | ('A', 'A')
                | ('U', 'U') => {
                    self.unstaged.push((p, 'C'));
                    continue;
                }
                _ => {}
            }
            if x != ' ' {
                self.staged.push((p.clone(), x));
            }
            if y != ' ' {
                self.unstaged.push((p, y));
            }
        }
    }

    // Branch history, with the commits `git push` would send marked. The
    // ahead/behind counts come from the upstream range; without a tracking
    // branch, ahead is whatever is on no remote at all.
    fn scan_commits(&mut self) {
        self.commits.clear();
        self.up_ahead = 0;
        self.up_behind = 0;
        self.tracked = false;

        if let Some(counts) =
            git_out(&self.repo, &["rev-list", "--left-right", "--count", "@{upstream}...HEAD"])
        {
            let counts = counts.trim_end();
            if !counts.is_empty() {
                self.tracked = true;
                let mut it = counts.split('\t');
                self.up_behind = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
                self.up_ahead = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            }
        }

        let mut unpub: HashSet<String> = HashSet::new();
        if let Some(out) =
            git_out(&self.repo, &["rev-list", "-n", "200", "HEAD", "--not", "--remotes"])
        {
            for sha in out.lines() {
                unpub.insert(sha.to_string());
            }
        }
        if !self.tracked {
            self.up_ahead = unpub.len();
        }

        if let Some(out) = git_out(
            &self.repo,
            &["log", "-n", "100", "--format=%H%x1f%s%x1f%an%x1f%ar", "HEAD"],
        ) {
            for line in out.lines() {
                let mut f = line.split('\x1f');
                let sha = f.next().unwrap_or("").to_string();
                let msg = f.next().unwrap_or("").to_string();
                let an = f.next().unwrap_or("");
                let ar = f.next().unwrap_or("");
                let (who, whoc) = who_of(an);
                self.commits.push(CommitRow {
                    new: unpub.contains(&sha),
                    sha,
                    msg,
                    who,
                    whoc,
                    date: short_date(ar),
                });
            }
        }
    }

    fn build_rows(&mut self) {
        self.rows_list.clear();
        let blank = Row { kind: RowKind::Blank, sec: ' ', path: String::new(), code: ' ' };
        if !self.staged.is_empty() {
            self.rows_list.push(Row { kind: RowKind::Head, sec: 'S', ..blank.clone() });
            if !self.fold_s {
                for (p, c) in &self.staged {
                    self.rows_list.push(Row {
                        kind: RowKind::File,
                        sec: 'S',
                        path: p.clone(),
                        code: *c,
                    });
                }
            }
        }
        if !self.unstaged.is_empty() {
            if !self.rows_list.is_empty() {
                self.rows_list.push(blank.clone());
            }
            self.rows_list.push(Row { kind: RowKind::Head, sec: 'U', ..blank });
            if !self.fold_u {
                for (p, c) in &self.unstaged {
                    self.rows_list.push(Row {
                        kind: RowKind::File,
                        sec: 'U',
                        path: p.clone(),
                        code: *c,
                    });
                }
            }
        }
    }

    // ---------------------------------------------------------------- render ---
    // A row must not emit a full reset before its end, or the selection
    // background would stop at the first one: colors are changed in place,
    // reset only at EOL.
    fn line_head(&self, sec: char, sel: bool) -> String {
        let (title, count, folded) = if sec == 'S' {
            ("Staged Changes", self.staged.len(), self.fold_s)
        } else {
            ("Changes", self.unstaged.len(), self.fold_u)
        };
        let arrow = if folded { '›' } else { '⌄' };
        let badge = format!(" {} ", count);
        let free = self.cols as isize - 3 - len(title) as isize - len(&badge) as isize - 1;
        let bg = if sel { C_SEL } else { "" };
        format!(
            "{bg} {arrow} {BOLD}{C_NAME}{title}{NOBOLD}{}{C_BADGE}{badge}{DEFBG}{bg} {RS}",
            pad(free)
        )
    }

    fn line_file(&self, p: &str, code: char, sel: bool) -> String {
        let name = basename(p);
        let mut dir = if p == name {
            String::new()
        } else {
            p[..p.len() - name.len() - 1].to_string()
        };
        // left pad + icon, gap + status letter + right pad
        let mut avail = self.cols as isize - 4 - 3;
        if avail < 4 {
            avail = 4;
        }
        let name = clip(name, avail as usize);
        let maxdir = avail - len(&name) as isize - 2;
        if maxdir < 5 {
            dir.clear();
        } else {
            dir = clip(&dir, maxdir as usize);
        }
        let free = if !dir.is_empty() {
            avail - len(&name) as isize - len(&dir) as isize - 2
        } else {
            avail - len(&name) as isize
        };
        let st = if code == 'D' { STRIKE } else { "" };
        let ccol = code_color(code);
        let icon = icon_for(&name);
        let bg = if sel { C_SEL } else { "" };
        let mut line = format!("{bg}  {icon} {st}{C_NAME}{name}");
        if !dir.is_empty() {
            line.push_str(&format!("  {C_DIM}{dir}"));
        }
        line.push_str(&format!("{NOSTRIKE}{} {ccol}{code} {RS}", pad(free)));
        line
    }

    // Repo, branch, and the upstream state right-aligned. The ahead count lives
    // on the Commits tab instead: only what the tabs cannot carry lands here.
    fn line_title(&self) -> String {
        let state = if !self.tracked {
            "no upstream".to_string()
        } else if self.up_ahead == 0 && self.up_behind == 0 {
            "up to date".to_string()
        } else {
            format!("{}↓", self.up_behind)
        };
        let w = len(&state) as isize;
        let name = clip(basename(&self.repo), self.cols.saturating_sub(2));
        let mut free = self.cols as isize - 2 - len(&name) as isize - w;
        let mut bran = String::new();
        if free > 5 {
            bran = clip(&self.branch, (free - 3) as usize); // -3 keeps a gap before the state
            free -= 2 + len(&bran) as isize;
        }
        if free < 0 {
            free = 0;
        }
        let mut line = format!(" {C_NAME}{name}");
        if !bran.is_empty() {
            line.push_str(&format!("  {C_DIM}{bran}"));
        }
        line.push_str(&format!("{}{C_DIM}{state}{RS}", pad(free)));
        line
    }

    // Also records the clickable column range of each label, which moves with
    // the counts: the mouse handler has no other way to know where a label ends.
    fn line_tabs(&mut self) -> String {
        let n = self.staged.len() + self.unstaged.len();
        let mut lf = "Changes".to_string();
        let mut lc = "Commits".to_string();
        if n > 0 {
            lf = format!("Changes {}", n);
        }
        if self.up_ahead > 0 {
            lc = format!("Commits {}↑", self.up_ahead);
        }
        if len(&lf) + len(&lc) + 5 > self.cols {
            lf = "Changes".to_string();
            lc = "Commits".to_string();
        }
        self.tabf = (2, 1 + len(&lf));
        self.tabc = (self.tabf.1 + 4, self.tabf.1 + 4 + len(&lc) - 1);
        if self.tab == Tab::Files {
            format!(" {BOLD}{UL}{C_NAME}{lf}{NOUL}{NOBOLD}   {C_DIM}{lc}{RS}")
        } else {
            format!(" {C_DIM}{lf}   {BOLD}{UL}{C_NAME}{lc}{NOUL}{NOBOLD}{RS}")
        }
    }

    fn line_commit(&self, i: usize, sel: bool) -> String {
        let c = &self.commits[i];
        // " " + 2-col marker + " " + message + pad + " " + date + " " == cols
        let mut date = c.date.clone();
        let mut avail = self.cols as isize - 6 - len(&date) as isize;
        if avail < 8 {
            date.clear();
            avail = self.cols as isize - 6;
        }
        let msg = clip(&c.msg, avail.max(0) as usize);
        let (mark, markc) = if c.new {
            ("↑ ".to_string(), C_AHEAD)
        } else {
            (c.who.clone(), c.whoc)
        };
        let free = self.cols as isize - 6 - len(&msg) as isize - len(&date) as isize;
        let bg = if sel { C_SEL } else { "" };
        format!(
            "{bg} {markc}{mark}{RS}{bg} {C_NAME}{msg}{} {C_DIM}{date} {RS}",
            pad(free)
        )
    }

    // Title, tab bar, then the active tab's list down to the help bar on the
    // last row.
    fn layout(&mut self) {
        self.lview = if self.rows > 4 { self.rows - 3 } else { 1 };
    }

    fn render(&mut self) {
        let mut out = String::new();

        // Every line is clipped to cols: an overlong one would wrap and scroll
        // the frame.
        out.push_str(&format!("\x1b[1;1H{}\x1b[K", self.line_title()));
        let tabs = self.line_tabs();
        out.push_str(&format!("\x1b[2;1H{}\x1b[K", tabs));

        let last = 2 + self.lview;
        let mut r = 3;
        if self.tab == Tab::Files {
            let mut i = self.top;
            while r <= last {
                out.push_str(&format!("\x1b[{};1H", r));
                if self.rows_list.is_empty() {
                    if r == 4 {
                        out.push_str(&format!("  {C_DIM}No changes{RS}"));
                    }
                } else if i < self.rows_list.len() {
                    let sel = i == self.cur;
                    let row = self.rows_list[i].clone();
                    match row.kind {
                        RowKind::Head => out.push_str(&self.line_head(row.sec, sel)),
                        RowKind::File => out.push_str(&self.line_file(&row.path, row.code, sel)),
                        RowKind::Blank => {}
                    }
                }
                out.push_str("\x1b[K");
                r += 1;
                i += 1;
            }
        } else {
            let mut i = self.ctop;
            while r <= last {
                out.push_str(&format!("\x1b[{};1H", r));
                if self.commits.is_empty() {
                    if r == 4 {
                        out.push_str(&format!("  {C_DIM}No commits{RS}"));
                    }
                } else if i < self.commits.len() {
                    out.push_str(&self.line_commit(i, i == self.ccur));
                }
                out.push_str("\x1b[K");
                r += 1;
                i += 1;
            }
        }

        let help = if !self.msg.is_empty() {
            self.msg.clone()
        } else if self.tab == Tab::Commits {
            // Thresholds are the string's own width plus the leading space.
            if self.cols >= 47 {
                "↑↓ move   ⏎ diff   o github   ←→ tabs   q quit".to_string()
            } else {
                "↑↓  ⏎ diff  o github  ←→ tabs  q".to_string()
            }
        } else if self.cols >= 67 {
            "↑↓ move   ⏎ diff   e edit   ←→ tabs   ␣ stage   x discard   q quit".to_string()
        } else if self.cols >= 43 {
            "↑↓  ⏎ diff  ←→ tabs  ␣ stage  x discard  q".to_string()
        } else {
            "↑↓ ⏎diff ←→tabs ␣stage x·del q".to_string()
        };
        let help = clip(&help, self.cols.saturating_sub(1));
        out.push_str(&format!("\x1b[{};1H{C_DIM} {help}{RS}\x1b[K", self.rows));

        let mut stdout = std::io::stdout().lock();
        let _ = stdout.write_all(out.as_bytes());
        let _ = stdout.flush();
    }

    // ---------------------------------------------------------------- actions --
    fn open_diff(&mut self, sec: char, p: &str, code: char) {
        let (patch, title) = if sec == 'S' {
            (
                git_out(&self.repo, &["diff", "--cached", "--", p]).unwrap_or_default(),
                format!("{} (staged)", basename(p)),
            )
        } else if code == 'U' {
            // diff --no-index exits 1 on differences; take the output regardless.
            let out = Command::new("git")
                .args(["-C", &self.repo, "diff", "--no-index", "--", "/dev/null", p])
                .stderr(Stdio::null())
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
                .unwrap_or_default();
            (out, format!("{} (new)", basename(p)))
        } else {
            (
                git_out(&self.repo, &["diff", "--", p]).unwrap_or_default(),
                basename(p).to_string(),
            )
        };
        if patch.trim().is_empty() {
            self.msg = format!("no diff to show for {}", basename(p));
            return;
        }
        self.send_patch(&title, &patch);
    }

    // Hand a patch to cmux's diff viewer. Every call opens its own tab: closing
    // the previous one right after opening the new one deadlocks cmux
    // (manaflow-ai/cmux#9648).
    fn send_patch(&mut self, title: &str, patch: &str) {
        // --no-focus keeps the keyboard in this list, so you can keep arrowing
        // through files.
        let mut cmd = Command::new(&self.cmux_bin);
        cmd.args(["diff", "-", "--title", title, "--cwd", &self.repo, "--no-focus"]);
        if !self.ws_ref.is_empty() {
            cmd.args(["--workspace", &self.ws_ref]);
        }
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let out = cmd.spawn().and_then(|mut child| {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(patch.trim_end_matches('\n').as_bytes());
                let _ = stdin.write_all(b"\n");
            }
            child.wait_with_output()
        });
        match out {
            Ok(o) if o.status.success() => self.msg = format!("diff: {}", title),
            Ok(o) => {
                let text = format!(
                    "{}{}",
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                );
                self.msg = format!("cmux diff failed: {}", text.trim());
            }
            Err(e) => self.msg = format!("cmux diff failed: {}", e),
        }
    }

    // `git show` prints nothing for a merge commit: --first-parent -m diffs
    // against the first parent instead.
    fn open_commit_diff(&mut self, i: usize) {
        let sha = self.commits[i].sha.clone();
        let patch = git_out(&self.repo, &["show", "--first-parent", "-m", "--no-color", &sha])
            .unwrap_or_default();
        if patch.trim().is_empty() {
            self.msg = format!("{} has no diff", &sha[..7]);
            return;
        }
        let title = format!("{} {}", &sha[..7], clip(&self.commits[i].msg, 32));
        self.send_patch(&title, &patch);
    }

    fn github_url(&self, sha: &str) -> Option<String> {
        let url = git_out(&self.repo, &["remote", "get-url", "origin"])?
            .trim_end()
            .to_string();
        let https = if let Some(rest) = url.strip_prefix("git@github.com:") {
            format!("https://github.com/{}", rest)
        } else if let Some(rest) = url.strip_prefix("ssh://git@github.com/") {
            format!("https://github.com/{}", rest)
        } else if url.starts_with("https://github.com/") {
            url
        } else {
            return None;
        };
        Some(format!("{}/commit/{}", https.trim_end_matches(".git"), sha))
    }

    fn open_commit_url(&mut self, i: usize) {
        let sha = self.commits[i].sha.clone();
        let pushed = git_out(&self.repo, &["branch", "-r", "--contains", &sha])
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        if !pushed {
            self.msg = format!("{} not pushed yet", &sha[..7]);
            return;
        }
        let Some(url) = self.github_url(&sha) else {
            self.msg = "origin is not a github remote".to_string();
            return;
        };
        let mut cmd = Command::new(&self.cmux_bin);
        cmd.args(["open", &url]);
        if !self.ws_ref.is_empty() {
            cmd.args(["--workspace", &self.ws_ref]);
        }
        cmd.args(["--focus", "true"]);
        let _ = cmd.stdout(Stdio::null()).stderr(Stdio::null()).status();
        self.msg = format!("github: {}", &sha[..7]);
    }

    // An IDE CLI takes ~170 ms to boot Electron and returns nothing we need, so
    // it is detached instead of waited on.
    fn open_in_ide(&mut self, p: &str) {
        let Some(ide) = self.ide_bin.clone() else {
            self.msg = "no IDE found - set CMUX_DOCK_IDE".to_string();
            return;
        };
        let full = format!("{}/{}", self.repo, p);
        if !Path::new(&full).exists() {
            self.msg = format!("{} is no longer in the worktree", basename(p));
            return;
        }
        let _ = Command::new(&ide)
            .arg(&full)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        self.msg = format!("{}: {}", ide, basename(p));
    }

    fn toggle_stage(&mut self, sec: char, p: &str) {
        if sec == 'S' {
            self.msg = if git_ok(&self.repo, &["restore", "--staged", "--", p]) {
                format!("unstaged {}", basename(p))
            } else {
                format!("unstage failed for {}", basename(p))
            };
        } else {
            self.msg = if git_ok(&self.repo, &["add", "--", p]) {
                format!("staged {}", basename(p))
            } else {
                format!("stage failed for {}", basename(p))
            };
        }
    }

    fn discard(&mut self, sec: char, p: &str, code: char) {
        self.msg = format!("discard {}? (y/N)", basename(p));
        self.render();
        let ans = read_one_key();
        self.msg.clear();
        if !matches!(ans, Some('y') | Some('Y')) {
            self.msg = "cancelled".to_string();
            return;
        }
        let ok = if sec == 'S' {
            git_ok(&self.repo, &["restore", "--staged", "--worktree", "--", p])
        } else if code == 'U' {
            git_ok(&self.repo, &["clean", "-f", "-q", "--", p])
        } else {
            git_ok(&self.repo, &["restore", "--", p])
        };
        self.msg = if ok {
            format!("discarded {}", basename(p))
        } else {
            format!("discard failed for {}", basename(p))
        };
    }

    // ------------------------------------------------------------------ nav ----
    // Each tab keeps its own cursor and scroll, so switching back lands where
    // you left.
    fn mv(&mut self, step: isize) {
        if self.tab == Tab::Files {
            let mut i = self.cur as isize;
            loop {
                i += step;
                if i < 0 || i as usize >= self.rows_list.len() {
                    return;
                }
                if self.rows_list[i as usize].kind == RowKind::Blank {
                    continue;
                }
                self.cur = i as usize;
                return;
            }
        }
        let i = self.ccur as isize + step;
        if i < 0 || i as usize >= self.commits.len() {
            return;
        }
        self.ccur = i as usize;
    }

    fn clamp(&mut self) {
        if self.cur >= self.rows_list.len() {
            self.cur = self.rows_list.len().saturating_sub(1);
        }
        if !self.rows_list.is_empty() && self.rows_list[self.cur].kind == RowKind::Blank {
            if self.cur + 1 < self.rows_list.len() {
                self.cur += 1;
            } else {
                self.cur -= 1;
            }
        }
        if self.cur < self.top {
            self.top = self.cur;
        }
        if self.cur >= self.top + self.lview {
            self.top = self.cur - self.lview + 1;
        }

        if self.ccur >= self.commits.len() {
            self.ccur = self.commits.len().saturating_sub(1);
        }
        if self.ccur < self.ctop {
            self.ctop = self.ccur;
        }
        if self.ccur >= self.ctop + self.lview {
            self.ctop = self.ccur - self.lview + 1;
        }
        if self.ctop + self.lview > self.commits.len() {
            self.ctop = self.commits.len().saturating_sub(self.lview);
        }
    }

    fn fold_at(&mut self, sec: char) {
        if sec == 'S' {
            self.fold_s = !self.fold_s;
        } else {
            self.fold_u = !self.fold_u;
        }
    }

    // ---------------------------------------------------------------- mouse ----
    // A click always selects; only a second one on the same row within DBL_MS
    // opens. Clearing click_row after a hit stops a third click from opening
    // again.
    fn dbl_click(&mut self, hit: &str) -> bool {
        let now = Instant::now();
        if hit == self.click_row {
            if let Some(at) = self.click_at {
                if now.duration_since(at).as_millis() <= DBL_MS {
                    self.click_row.clear();
                    return true;
                }
            }
        }
        self.click_row = hit.to_string();
        self.click_at = Some(now);
        false
    }

    // x and y are 1-based, like SGR reports.
    fn handle_click(&mut self, x: usize, y: usize) -> bool {
        if y == 2 {
            if x >= self.tabf.0 && x <= self.tabf.1 {
                self.tab = Tab::Files;
            } else if x >= self.tabc.0 && x <= self.tabc.1 {
                self.tab = Tab::Commits;
            }
            return false;
        }
        if y < 3 || y >= self.rows {
            return false; // title line or help bar
        }
        if self.tab == Tab::Commits {
            let i = self.ctop + y - 3;
            if i >= self.commits.len() {
                return false;
            }
            self.ccur = i;
            if self.dbl_click(&format!("C:{}", i)) {
                self.open_commit_diff(i);
            }
            return true;
        }
        let i = self.top + y - 3;
        if i >= self.rows_list.len() {
            return false;
        }
        let row = self.rows_list[i].clone();
        if row.kind == RowKind::Blank {
            return false;
        }
        self.cur = i;
        if row.kind == RowKind::Head {
            self.fold_at(row.sec); // folding is instant and reversible: one click
            self.click_row.clear();
            return true;
        }
        if self.dbl_click(&format!("F:{}", i)) {
            self.open_diff(row.sec, &row.path, row.code);
        }
        true
    }
}

fn read_one_key() -> Option<char> {
    loop {
        match event::read() {
            Ok(Event::Key(k)) if k.kind != KeyEventKind::Release => {
                return match k.code {
                    KeyCode::Char(c) => Some(c),
                    _ => None,
                };
            }
            Ok(_) => continue,
            Err(_) => return None,
        }
    }
}

fn read_size() -> (usize, usize) {
    let (c, r) = terminal::size().unwrap_or((80, 24));
    (r.max(6) as usize, c.max(24) as usize)
}

// Restores the terminal even on panic; the events child dies on its own when
// the pipe to it closes.
struct Term {
    events_child: Option<Child>,
}

impl Drop for Term {
    fn drop(&mut self) {
        if let Some(child) = self.events_child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let mut stdout = std::io::stdout();
        let _ = stdout.write_all(b"\x1b[?1006l\x1b[?1000l\x1b[?25h\x1b[?1049l");
        let _ = stdout.flush();
        let _ = terminal::disable_raw_mode();
    }
}

pub fn run() -> std::io::Result<()> {
    // A Dock terminal exports its own surface, which lives in no workspace:
    // cmux diff would take it as the source surface and fail with "Source
    // surface not found". Every call targets a workspace explicitly instead.
    for var in ["CMUX_SURFACE_ID", "CMUX_WORKSPACE_ID", "CMUX_TAB_ID", "CMUX_PANEL_ID"] {
        std::env::remove_var(var);
    }
    let cmux_bin =
        std::env::var("CMUX_BUNDLED_CLI_PATH").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "cmux".to_string());
    let start_dir = std::env::current_dir()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_else(|_| ".".to_string());

    // ----------------------------------------------------- workspace tracking -
    let target = Arc::new(Mutex::new(selected_target(&cmux_bin, &start_dir)));

    let events_child = Command::new(&cmux_bin)
        .args(["events", "--name", "workspace.selected", "--reconnect", "--no-ack", "--no-heartbeat"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok();

    let mut term = Term { events_child };
    if let Some(stdout) = term.events_child.as_mut().and_then(|c| c.stdout.take()) {
        let target = Arc::clone(&target);
        let cmux_bin = cmux_bin.clone();
        let start_dir = start_dir.clone();
        // The event is only a trigger; the workspace query is the source of truth.
        std::thread::spawn(move || {
            for _line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let next = selected_target(&cmux_bin, &start_dir);
                let mut cur = target.lock().unwrap();
                if *cur != next {
                    *cur = next;
                }
            }
        });
    }

    // 1000 = report button press/release, 1006 = SGR coordinates (no
    // 223-column cap).
    {
        let mut stdout = std::io::stdout().lock();
        stdout.write_all(b"\x1b[?1049h\x1b[?25l\x1b[?1000h\x1b[?1006h")?;
        stdout.flush()?;
    }
    terminal::enable_raw_mode()?;
    let tty_in = std::io::stdin().is_terminal();

    let mut app = App {
        cmux_bin: cmux_bin.clone(),
        ide_bin: resolve_ide(),
        ws_ref: String::new(),
        repo: String::new(),
        branch: "-".to_string(),
        staged: Vec::new(),
        unstaged: Vec::new(),
        rows_list: Vec::new(),
        commits: Vec::new(),
        up_ahead: 0,
        up_behind: 0,
        tracked: false,
        fold_s: false,
        fold_u: false,
        cur: 0,
        top: 0,
        tab: Tab::Files,
        ccur: 0,
        ctop: 0,
        msg: String::new(),
        rows: 24,
        cols: 80,
        lview: 21,
        tabf: (2, 8),
        tabc: (12, 18),
        click_row: String::new(),
        click_at: None,
    };

    let mut cur_target = String::from("\u{0}unset");
    let mut need_scan = true;
    let mut idle: u64 = 0;

    loop {
        // Scanning costs ~100 ms of git, more than the keyboard repeat
        // interval: it runs on the idle tick and after the keys that change
        // the repo, never per keypress.
        if need_scan {
            let next_target = target.lock().unwrap().clone();
            if next_target != cur_target {
                cur_target = next_target;
                let mut it = cur_target.splitn(2, '\t');
                app.ws_ref = it.next().unwrap_or("").to_string();
                app.repo = it.next().unwrap_or("").to_string();
                app.fold_s = false;
                app.fold_u = false;
                app.cur = 0;
                app.top = 0;
                app.msg.clear();
                app.tab = Tab::Files;
                app.ccur = 0;
                app.ctop = 0;
                app.click_row.clear();
            }
            let (r, c) = read_size();
            app.rows = r;
            app.cols = c;

            if app.repo.is_empty() || !git_ok(&app.repo, &["rev-parse", "--git-dir"]) {
                let mut stdout = std::io::stdout().lock();
                let _ = stdout
                    .write_all(format!("\x1b[2J\x1b[1;1H  {C_DIM}Waiting for a git worktree{RS}").as_bytes());
                let _ = stdout.flush();
                drop(stdout);
                match event::poll(Duration::from_secs(1)) {
                    Ok(true) => {
                        if let Ok(Event::Key(k)) = event::read() {
                            if matches!(k.code, KeyCode::Char('q') | KeyCode::Char('Q')) {
                                return Ok(());
                            }
                        }
                    }
                    Ok(false) => {
                        if !tty_in {
                            return Ok(());
                        }
                        *target.lock().unwrap() = selected_target(&cmux_bin, &start_dir);
                    }
                    Err(_) => {
                        if !tty_in {
                            return Ok(());
                        }
                    }
                }
                continue;
            }

            app.scan();
            app.scan_commits();
            need_scan = false;
        }
        app.build_rows(); // cheap, and folding changes the rows
        app.layout();
        app.clamp();
        app.render();

        let has_event = match event::poll(Duration::from_secs(1)) {
            Ok(v) => v,
            Err(_) => {
                if !tty_in {
                    return Ok(());
                }
                false
            }
        };
        if !has_event {
            if !tty_in {
                return Ok(());
            }
            idle += 1;
            need_scan = true; // idle tick
            // The event stream is the fast path; this is the safety net if it dies.
            if idle % 10 == 0 {
                *target.lock().unwrap() = selected_target(&cmux_bin, &start_dir);
            }
            continue;
        }

        let ev = match event::read() {
            Ok(ev) => ev,
            Err(_) => {
                if !tty_in {
                    return Ok(());
                }
                continue;
            }
        };

        match ev {
            Event::Resize(_, _) => {
                need_scan = true;
                continue;
            }
            Event::Mouse(m) => {
                app.msg.clear();
                match m.kind {
                    MouseEventKind::ScrollUp => {
                        app.mv(-1);
                        app.mv(-1);
                        app.mv(-1);
                    }
                    MouseEventKind::ScrollDown => {
                        app.mv(1);
                        app.mv(1);
                        app.mv(1);
                    }
                    MouseEventKind::Down(MouseButton::Left) => {
                        app.handle_click(m.column as usize + 1, m.row as usize + 1);
                    }
                    _ => {}
                }
            }
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                app.msg.clear();
                if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c') {
                    return Ok(());
                }
                match k.code {
                    KeyCode::Up | KeyCode::Char('k') => app.mv(-1),
                    KeyCode::Down | KeyCode::Char('j') => app.mv(1),
                    KeyCode::Enter => {
                        if app.tab == Tab::Commits {
                            if !app.commits.is_empty() {
                                let i = app.ccur;
                                app.open_commit_diff(i);
                            }
                        } else if !app.rows_list.is_empty() {
                            let row = app.rows_list[app.cur].clone();
                            if row.kind == RowKind::Head {
                                app.fold_at(row.sec);
                            } else {
                                app.open_diff(row.sec, &row.path, row.code);
                            }
                        }
                    }
                    KeyCode::Char('o') | KeyCode::Char('O') => {
                        if app.tab == Tab::Commits && !app.commits.is_empty() {
                            let i = app.ccur;
                            app.open_commit_url(i);
                        }
                    }
                    KeyCode::Char('e') | KeyCode::Char('E') => {
                        if app.tab == Tab::Files && !app.rows_list.is_empty() {
                            let row = app.rows_list[app.cur].clone();
                            if row.kind == RowKind::File {
                                app.open_in_ide(&row.path);
                            }
                        }
                    }
                    KeyCode::Left => app.tab = Tab::Files,
                    KeyCode::Right => app.tab = Tab::Commits,
                    KeyCode::Tab => {
                        app.tab = if app.tab == Tab::Files { Tab::Commits } else { Tab::Files }
                    }
                    KeyCode::Char(' ') => {
                        if app.tab == Tab::Files && !app.rows_list.is_empty() {
                            let row = app.rows_list[app.cur].clone();
                            if row.kind == RowKind::File {
                                app.toggle_stage(row.sec, &row.path);
                                need_scan = true;
                            }
                        }
                    }
                    KeyCode::Char('x') | KeyCode::Char('X') => {
                        if app.tab == Tab::Files && !app.rows_list.is_empty() {
                            let row = app.rows_list[app.cur].clone();
                            if row.kind == RowKind::File {
                                app.discard(row.sec, &row.path, row.code);
                                need_scan = true;
                            }
                        }
                    }
                    KeyCode::Char('g') => {
                        if app.tab == Tab::Files {
                            app.cur = 0;
                        } else {
                            app.ccur = 0;
                        }
                    }
                    KeyCode::Char('G') => {
                        if app.tab == Tab::Files {
                            app.cur = app.rows_list.len().saturating_sub(1);
                        } else {
                            app.ccur = app.commits.len().saturating_sub(1);
                        }
                    }
                    KeyCode::Char('r') | KeyCode::Char('R') => {
                        app.msg = "reloaded".to_string();
                        need_scan = true;
                    }
                    KeyCode::Char('q') | KeyCode::Char('Q') | KeyCode::Esc => return Ok(()),
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
