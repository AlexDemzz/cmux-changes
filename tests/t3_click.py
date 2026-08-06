#!/usr/bin/env python3
"""One click focuses, two open. Nothing else may open a diff."""
import os
from harness import Dock, reset_log, cmux_log

REPOS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "repos")


def selrow(d):
    s = d.screen
    for r in range(s.rows):
        if all(s.bg[r][c] for c in range(0, 40)):
            return r + 1, "".join(s.ch[r]).rstrip()[:44]
    return None, None


def helpbar(d):
    return "".join(d.screen.ch[d.screen.rows - 1]).rstrip()[:60]


def check(label, expected_opens, before):
    now = cmux_log()
    opened = [c for c in now[len(before):] if c.startswith("diff ")]
    verdict = "OK  " if len(opened) == expected_opens else "FAIL"
    print("%s %-42s opens=%d (attendu %d)" % (verdict, label, len(opened), expected_opens))
    for o in opened:
        print("       -> %s" % o[:78])
    return now


reset_log()
d = Dock(os.path.join(REPOS, "tracked"), 26, 80)
log = cmux_log()

# Row 5 is a file (row 3 = Staged header, row 4 = first file).
print("depart:", selrow(d))

d.click(20, 5, 0.5)
print("apres 1 clic:", selrow(d), "|", helpbar(d))
log = check("1 clic sur un fichier", 0, log)

d.click(20, 5, 0.12)
d.click(20, 5, 0.6)
log = check("2 clics a ~140 ms", 1, log)
print("       help:", helpbar(d))

d.click(20, 7, 1.6)
d.click(20, 7, 0.6)
log = check("2 clics a ~1.6 s (trop lent)", 0, log)

d.click(20, 8, 0.12)
d.click(20, 9, 0.6)
log = check("2 clics rapides sur 2 lignes", 0, log)

d.click(20, 10, 0.12)
d.click(20, 10, 0.12)
d.click(20, 10, 0.6)
log = check("3 clics rapides (pas de 2e ouverture)", 1, log)

# The regression the change is about: a row already selected by the keyboard.
d.send("g", 0.4)
d.send("\x1b[B" * 3, 0.6)
r, txt = selrow(d)
print("\nligne deja selectionnee au clavier:", r, txt)
d.click(20, r, 0.6)
log = check("1 clic sur la ligne deja selectionnee", 0, log)

print("\n-- header: 1 clic plie --")
d.click(20, 3, 0.6)
print("   ", "".join(d.screen.ch[2]).rstrip()[:40])
d.click(20, 3, 0.6)
print("   ", "".join(d.screen.ch[2]).rstrip()[:40])
log = check("2 clics lents sur un header", 0, log)

print("\n-- onglets: 1 clic --")
d.click(20, 2, 0.6)
print("    clic col 20 (Commits):", "ul", [c + 1 for c in range(80) if d.screen.ul[1][c]])
d.click(5, 2, 0.6)
print("    clic col 5  (Changes):", "ul", [c + 1 for c in range(80) if d.screen.ul[1][c]])
d.click(13, 2, 0.6)
print("    clic col 13 (entre-deux):", "ul", [c + 1 for c in range(80) if d.screen.ul[1][c]])
log = check("clics sur la barre d'onglets", 0, log)

print("\n-- double-clic sur un commit --")
d.click(5, 2, 0.4)
d.send("\x1b[C", 0.5)
d.click(20, 6, 0.12)
d.click(20, 6, 0.7)
log = check("2 clics rapides sur un commit", 1, log)
print("       help:", helpbar(d))

d.close()
