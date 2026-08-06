#!/bin/bash
# Two ways in, detected automatically:
#   git clone ... && cd ... && ./install.sh   uses that checkout, clones nothing
#   curl -fsSL .../install.sh | bash          clones into $CMUX_CHANGES_DIR
# Either way it only symlinks the CLI; it never edits your dock.json.

set -eu

REPO_URL=https://github.com/AlexDemzz/cmux-dock-changes.git
BIN=$HOME/.local/bin

# Piped into bash, BASH_SOURCE[0] is not a file on disk. That is the whole test.
src=${BASH_SOURCE[0]:-}
if [ -f "$src" ]; then
  root=$(cd "${src%/*}" 2>/dev/null && pwd) || root=$PWD
else
  root=${CMUX_CHANGES_DIR:-$HOME/.local/share/cmux-dock-changes}
  if [ -d "$root/.git" ]; then
    echo "updating $root"
    git -C "$root" pull --ff-only
  else
    echo "cloning into $root"
    mkdir -p "${root%/*}"
    git clone "$REPO_URL" "$root"
  fi
fi

[ -f "$root/dock-changes.sh" ] || { echo "install.sh: no dock-changes.sh in $root" >&2; exit 1; }
chmod +x "$root/dock-changes.sh" "$root/cmux-changes"

mkdir -p "$BIN"
ln -sf "$root/cmux-changes" "$BIN/cmux-changes"
echo "linked $BIN/cmux-changes -> $root/cmux-changes"

case ":$PATH:" in
  *:"$BIN":*) ;;
  *) echo "warning: $BIN is not on your PATH" ;;
esac

cat <<EOF

Add this control to ~/.config/cmux/dock.json:

    {
      "id": "changes",
      "title": "Changes",
      "command": "$root/dock-changes.sh",
      "height": 500
    }

then reload the cmux Dock config. \`cmux-changes editor\` shows which editor
the e key will open.
EOF
