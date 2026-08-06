#!/usr/bin/env python3
"""Stage, discard, and what happens when the list empties out. Mutates repos/noup."""
import os, subprocess
from harness import Dock, reset_log, cmux_log

HERE = os.path.dirname(os.path.abspath(__file__))
REPOS = os.path.join(HERE, "repos")


def show(d, n=8):
    for r in range(n):
        print("%2d|%s|" % (r + 1, "".join(d.screen.ch[r]).rstrip()))
    print("   help |%s|" % "".join(d.screen.ch[d.screen.rows - 1]).rstrip())


def narrow_title():
    for w in (24, 26, 30):
        d = Dock(os.path.join(REPOS, "empty"), 8, w)
        print("empty @ %d |%s|" % (w, "".join(d.screen.ch[0]).rstrip()))
        d.close()


reset_log()
print("-- ligne de titre etroite (gap avant l'etat) --")
narrow_title()

print("\n-- stage / discard sur noup --")
d = Dock(os.path.join(REPOS, "noup"), 12, 60)
show(d, 6)

d.send("\x1b[B", 0.4)                                  # onto base1.txt
d.send(" ", 0.8)                                       # stage it
print("\napres espace (stage):")
show(d, 8)

d.send(" ", 0.8)                                       # and back
print("\napres espace (unstage):")
show(d, 6)

print("\n-- discard les deux fichiers, la liste se vide --")
d.send("\x1b[B", 0.4)
d.send("x", 0.5)
d.send("y", 1.0)
print("apres 1er discard:")
show(d, 6)
d.send("\x1b[B", 0.4)
d.send("x", 0.5)
d.send("y", 1.2)
print("\napres 2e discard (liste vide, l'onglet ne doit PAS bouger):")
show(d, 6)

print("\n-- e (cursor) et o (github) hors de leur onglet ne font rien --")
before = len(cmux_log())
d.send("o", 0.5)
d.send("e", 0.5)
print("appels cmux ajoutes:", cmux_log()[before:])
d.close()

subprocess.run(["git", "-C", os.path.join(REPOS, "noup"), "checkout", "--", "."],
               capture_output=True)
