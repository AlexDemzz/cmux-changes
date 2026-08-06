#!/usr/bin/env python3
"""Layout and tab switching on the tracked repo."""
import os, sys
from harness import Dock, reset_log, cmux_log

REPOS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "repos")

reset_log()
d = Dock(os.path.join(REPOS, "tracked"), 26, 80)
print(d.snap("start: Changes tab, 2 behind / 3 ahead"))
d.send("\x1b[C")                                    # right
print(d.snap("right -> Commits"))
d.send("\x1b[C")                                    # right again, positional
print(d.snap("right again -> still Commits"))
d.send("\x1b[D")                                    # left
print(d.snap("left -> Changes"))
d.send("\x1b[D")
print(d.snap("left again -> still Changes"))
d.send("\t")
print(d.snap("tab -> Commits"))
d.send("\t")
print(d.snap("tab -> Changes"))
d.close()
print("cmux calls:", cmux_log())
