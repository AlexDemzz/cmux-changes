#!/bin/bash
# Builds the throwaway repos the dock panel is exercised against.
set -eu
root=$1
rm -rf "$root"; mkdir -p "$root"

q() { git -C "$1" -c user.name='Alexandre Joly' -c user.email=a@x.io "${@:2}" >/dev/null 2>&1; }

commits() {                                # $1 repo, $2 count, $3 author, $4 tag
  local i
  for i in $(seq "$2"); do
    echo "$4 $i" > "$1/$4$i.txt"
    q "$1" add -A
    git -C "$1" -c user.name="$3" -c user.email=x@x.io commit -q -m "$4 commit $i" >/dev/null 2>&1
  done
}

# ---- 1. tracked: 2 behind, 3 ahead, 40 dirty files ---------------------------
git init -q -b main --bare "$root/origin.git"
git clone -q "$root/origin.git" "$root/tracked" 2>/dev/null
q "$root/tracked" symbolic-ref HEAD refs/heads/main
commits "$root/tracked" 15 'Alexandre Joly' base
q "$root/tracked" push -u origin main

git clone -q "$root/origin.git" "$root/other" 2>/dev/null
commits "$root/other" 2 'Marie Curie' remote
q "$root/other" push origin main

q "$root/tracked" fetch origin                          # behind = 2
commits "$root/tracked" 3 'Alexandre Joly' local        # ahead = 3

r=$root/tracked
mkdir -p "$r/src/components" "$r/a/very/deeply/nested/directory/that/keeps/going/for/a/while"
i=0
while [ $i -lt 14 ]; do echo "staged $i" > "$r/src/staged$i.ts"; i=$((i+1)); done
q "$r" add -A
i=0
while [ $i -lt 14 ]; do echo "mod $i" >> "$r/src/staged$i.ts"; i=$((i+1)); done
i=0
while [ $i -lt 10 ]; do echo "new $i" > "$r/src/components/untracked$i.tsx"; i=$((i+1)); done
echo x > "$r/a/very/deeply/nested/directory/that/keeps/going/for/a/while/deep.ts"
echo x > "$r/src/a-file-name-that-is-really-much-too-long-to-fit-in-the-dock-panel.tsx"
rm "$r/base1.txt"                                       # a deletion, for the strike-through

# ---- 2. up to date, clean ----------------------------------------------------
git init -q -b main --bare "$root/origin2.git"
git clone -q "$root/origin2.git" "$root/clean" 2>/dev/null
q "$root/clean" symbolic-ref HEAD refs/heads/main
commits "$root/clean" 4 'Alexandre Joly' base
q "$root/clean" push -u origin main

# ---- 3. no upstream, 5 commits, 2 dirty files --------------------------------
git init -q -b main "$root/noup"
commits "$root/noup" 5 'Alexandre Joly' base
echo dirty >> "$root/noup/base1.txt"
echo new > "$root/noup/fresh.md"

# ---- 4. empty: initialised, no commit at all ---------------------------------
git init -q -b main "$root/empty"

for d in tracked clean noup empty; do
  printf '%-8s ' "$d"
  printf '%s commits, ' "$(git -C "$root/$d" log --oneline 2>/dev/null | wc -l | tr -d ' ')"
  printf '%s dirty, ' "$(git -C "$root/$d" status --porcelain 2>/dev/null | wc -l | tr -d ' ')"
  printf 'upstream=%s\n' "$(git -C "$root/$d" rev-list --left-right --count '@{upstream}...HEAD' 2>/dev/null | tr '\t' '/' || true)"
done
