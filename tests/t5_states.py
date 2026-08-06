#!/usr/bin/env python3
"""The three upstream states the title line and the Commits badge have to cover."""
import os
from harness import Dock, reset_log

REPOS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "repos")

reset_log()
for state in ("clean", "noup", "empty"):
    d = Dock(os.path.join(REPOS, state), 12, 60)
    print("=== %s : onglet Changes ===" % state)
    for r in range(12):
        print("%2d|%s|" % (r + 1, "".join(d.screen.ch[r]).rstrip()))
    d.send("\x1b[C", 0.5)
    print("=== %s : onglet Commits ===" % state)
    for r in range(12):
        print("%2d|%s|" % (r + 1, "".join(d.screen.ch[r]).rstrip()))
    print("overflow:", d.screen.overflow)
    d.close()
    print()
