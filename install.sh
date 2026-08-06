#!/bin/bash
# Two ways in, detected automatically:
#   git clone ... && cd ... && ./install.sh   uses that checkout, clones nothing
#   curl -fsSL .../install.sh | bash          clones into $CMUX_CHANGES_DIR
# It only puts the CLI on your PATH; `cmux-changes dock` does the dock.json part.

set -eu

REPO_URL=https://github.com/AlexDemzz/cmux-changes.git
BIN=$HOME/.local/bin

# Piped into bash, BASH_SOURCE[0] is not a file on disk. That is the whole test.
src=${BASH_SOURCE[0]:-}
if [ -f "$src" ]; then
  root=$(cd "${src%/*}" 2>/dev/null && pwd) || root=$PWD
else
  root=${CMUX_CHANGES_DIR:-$HOME/.local/share/cmux-changes}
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

Now register the Dock control:

    cmux-changes dock

then reload the cmux Dock config. \`cmux-changes editor\` shows which editor
the e key will open.
EOF
