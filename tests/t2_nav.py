#!/usr/bin/env python3
"""Scrolling, clamping, Enter-to-fold, and per-tab cursor memory."""
import os
from harness import Dock, reset_log, cmux_log

REPOS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "repos")


def rows(d, *idx):
    """Print only the rows we assert on, plus any row carrying a selection."""
    s = d.screen
    for r in idx:
        line = "".join(s.ch[r - 1]).rstrip()
        sel = " <SEL>" if all(s.bg[r - 1][c] for c in range(0, 40)) else ""
        print("%2d|%s|%s" % (r, line, sel))


def selrow(d):
    s = d.screen
    for r in range(s.rows):
        if all(s.bg[r][c] for c in range(0, 40)):
            return r + 1, "".join(s.ch[r]).rstrip()
    return None, None


reset_log()
d = Dock(os.path.join(REPOS, "tracked"), 26, 80)

print("-- start --");                 print(selrow(d))
d.send("\x1b[B" * 5, 0.6)
print("-- 5 x down --");              print(selrow(d))
d.send("\x1b[A" * 20, 0.8)
print("-- 20 x up (clamp top) --");   print(selrow(d))
d.send("G", 0.6)
print("-- G (last row) --");          print(selrow(d))
rows(d, 1, 2, 24, 25, 26)
d.send("\x1b[B" * 3, 0.5)
print("-- 3 x down past end --");     print(selrow(d))
d.send("g", 0.5)
print("-- g (first row) --");         print(selrow(d))

print("\n-- Enter on the Staged header: fold --")
d.send("\r", 0.6)
rows(d, 1, 2, 3, 4, 5, 6)
print("-- Enter again: unfold --")
d.send("\r", 0.6)
rows(d, 3, 4, 5)

print("\n-- cursor memory: move to row 8 in Changes, visit Commits, come back --")
d.send("\x1b[B" * 5, 0.6)
print("Changes:", selrow(d))
d.send("\x1b[C", 0.5)
d.send("\x1b[B" * 4, 0.6)
print("Commits:", selrow(d))
d.send("\x1b[D", 0.5)
print("back to Changes:", selrow(d))
d.send("\x1b[C", 0.5)
print("back to Commits:", selrow(d))

print("\n-- wheel down x3 in Commits, then G --")
d.wheel(False, 0.5)
print("after wheel:", selrow(d))
d.send("G", 0.6)
print("G:", selrow(d))
rows(d, 24, 25, 26)

d.close()
print("cmux calls:", cmux_log())
