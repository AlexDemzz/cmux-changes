#!/usr/bin/env python3
"""Every width down to the 24-column floor, on all four repo states."""
import os
from harness import Dock, reset_log

REPOS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "repos")
WIDTHS = [80, 67, 66, 53, 52, 45, 44, 30, 24]
STATES = ["tracked", "clean", "noup", "empty"]

reset_log()
fails = 0

for state in STATES:
    for w in WIDTHS:
        d = Dock(os.path.join(REPOS, state), 14, w)
        d.send("\x1b[C", 0.45)                  # look at the Commits tab too
        over_c = list(d.screen.overflow)
        top_c = ["".join(d.screen.ch[r]).rstrip() for r in range(3)]
        help_c = "".join(d.screen.ch[13]).rstrip()
        d.send("\x1b[D", 0.45)
        over = list(d.screen.overflow)
        top = ["".join(d.screen.ch[r]).rstrip() for r in range(3)]
        help_f = "".join(d.screen.ch[13]).rstrip()
        d.close()

        bad = ""
        if over:
            bad = "  <<< DEBORDE %s" % over[:3]
            fails += 1
        print("--- %s @ %d%s" % (state, w, bad))
        for l in top:
            print("   |%s|" % l)
        print("   help |%s| (%d)" % (help_f, len(help_f)))
        print("   cmts |%s|" % top_c[1])
        print("   help |%s| (%d)" % (help_c, len(help_c)))

print("\noverflow failures:", fails)
