# cmux-dock-changes

A [cmux](https://cmux.com) Dock control that shows the git changes of the selected
workspace, IDE-sidebar style. Diff, stage, discard and open a file in your editor
without leaving the Dock — and it follows you as you switch workspace.

```
 tracked  main                                                           2↓
 Changes 41   Commits 3↑
 ⌄ Staged Changes                                                       14
   staged0.ts  src                                                       A
   staged1.ts  src                                                       A
   staged10.ts  src                                                      A
   staged11.ts  src                                                      A
   staged12.ts  src                                                      A
   staged13.ts  src                                                      A
   staged2.ts  src                                                       A
   staged3.ts  src                                                       A
   staged4.ts  src                                                       A
   staged5.ts  src                                                       A
   staged6.ts  src                                                       A
   staged7.ts  src                                                       A
   staged8.ts  src                                                       A
   staged9.ts  src                                                       A

 ⌄ Changes                                                              27
   base1.txt                                                             D
   staged0.ts  src                                                       M
   staged1.ts  src                                                       M
   staged10.ts  src                                                      M
 ↑↓ move   ⏎ diff   e edit   ←→ tabs   ␣ stage   x discard   q quit
```

<sub>Real output, captured from the test harness (`tests/`) — that is how it is
tested, so that is what it looks like.</sub>

## Install

```bash
curl -fsSL https://raw.githubusercontent.com/AlexDemzz/cmux-dock-changes/main/install.sh | bash
```

Or from a clone, if you want to hack on it:

```bash
git clone https://github.com/AlexDemzz/cmux-dock-changes.git
cd cmux-dock-changes
./install.sh
```

Either way it symlinks `cmux-changes` into `~/.local/bin` and prints the control to
add to `~/.config/cmux/dock.json`. It does not edit that file for you:

```json
{
  "controls": [
    {
      "id": "changes",
      "title": "Changes",
      "command": "$HOME/.local/share/cmux-dock-changes/dock-changes.sh",
      "height": 500
    }
  ]
}
```

Then reload the cmux Dock config. Reloading replaces the whole Dock, so any other
control you have restarts too — there is no way to restart a single one.

## Usage

| key | does |
|---|---|
| `↑` `↓`, `k` `j` | move |
| `g` `G` | top, bottom |
| `⏎` | open the diff in cmux's diff viewer — or fold, on a section header |
| `e` | open the file in your IDE |
| `␣` | stage / unstage |
| `x` | discard |
| `←` `→` | Changes tab, Commits tab — positional, they do not toggle |
| `⇥` | alternate tabs |
| `o` | open the commit on GitHub (Commits tab) |
| `r` | reload |
| `q` | quit |

Mouse: one click selects, two clicks within 400 ms open, the wheel scrolls. One
click on a section header folds it, one click on a tab label switches tab. One
click never opens a file — headers are the deliberate exception, since folding is
instant and reversible.

The Commits tab lists `git log -n 100 HEAD`, with unpushed commits marked `↑`.
Each tab remembers its own cursor and scroll. Nothing ever switches tab for you.

## Configuration

`e` opens an editor, resolved in this order:

1. `$CMUX_DOCK_IDE`
2. `ide=` in `~/.config/cmux-changes/config`
3. the first of `cursor`, `code` found on `PATH`

```bash
cmux-changes editor          # show all three rungs and which one wins
cmux-changes editor code     # write ide=code
```

A Dock control also takes its own `env` map, if you would rather keep it in
`dock.json`:

```json
"env": { "CMUX_DOCK_IDE": "code" }
```

`$VISUAL` and `$EDITOR` are deliberately ignored. cmux starts a Dock control with
`$shell -lc` — a login but *non-interactive* shell, so zsh reads `.zshenv` and not
`.zshrc`, and those variables are usually empty there. Where they are set they
name a terminal editor, which has nowhere to render from a detached GUI launch.

Set `ICONS=0` at the top of `dock-changes.sh` to replace the Nerd Font glyphs
with a dot.

## Updating

```bash
cmux-changes update
```

`git pull --ff-only` in the checkout the control runs from, found by walking the
`~/.local/bin` symlink back. It refuses on a dirty tree rather than stashing
behind your back. Reload the Dock afterwards.

## How it works

- It follows workspace selection: `cmux workspace list --json` for the current
  worktree, then `cmux events --name workspace.selected` on a fifo. A 1 s idle
  tick re-runs `git status -uall` (~43 ms warm) as a safety net.
- Diffs are piped to `cmux diff`, always targeting the workspace explicitly. A
  Dock terminal exports its own surface, which lives in no workspace, and cmux
  would otherwise fail with *Source surface not found*.
- Rendering is plain absolute cursor moves and SGR — no curses. Every row is drawn
  to `cols - 1`, leaving one column of slack so nothing wraps and scrolls the
  frame.
- The help bar picks a variant from hand-measured width thresholds. **Change the
  length of a help string and you have to re-measure**, or it silently clips to
  `…`. `tests/t4_widths.py` is what catches that.
- The double-click clock is a `perl -MTime::HiRes` fork (~11 ms). macOS ships bash
  3.2, which has no `$EPOCHREALTIME` and no fractional `read -t`, and BSD `date`
  has no `%N`.

## Tests

A pty harness that drives the real script and asserts on the rendered screen —
`fake-cmux` logs every CLI call, so "did it open a diff" is measured, not assumed.

```bash
bash tests/mkrepos.sh "$PWD/tests/repos"   # 4 throwaway repos, ~1.6 MB, ~20 s
cd tests && python3 t3_click.py
```

| file | covers |
|---|---|
| `harness.py` | pty plus a minimal ANSI screen emulator; key and SGR-mouse injection |
| `t1_layout.py` | tab switching, underline position |
| `t2_nav.py` | scroll, clamp, `g`/`G`, fold, per-tab cursor memory |
| `t3_click.py` | 9 click assertions, single vs double, headers, tab labels |
| `t4_widths.py` | 9 widths × 4 repo states, asserts zero column overflow. ~2 min |
| `t5_states.py` | the three upstream states, empty states |
| `t6_actions.py` | stage, discard, list-goes-empty. Mutates `repos/noup`, restores it |

Pass a path as `argv[1]` to run any of them against a deployed copy instead of the
checkout.

## Requirements

- cmux
- bash 3.2 or newer — macOS' `/bin/bash` is enough
- git, perl
- python3, for the tests only
- a Nerd Font, for the file-type glyphs

## Uninstall

```bash
rm ~/.local/bin/cmux-changes
rm -rf ~/.local/share/cmux-dock-changes ~/.config/cmux-changes
```

Then drop the control from `~/.config/cmux/dock.json` and reload the Dock.

## License

MIT
