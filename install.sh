#!/bin/bash
# Two ways in, detected automatically:
#   git clone ... && cd ... && ./install.sh   uses that checkout, clones nothing
#   curl -fsSL .../install.sh | bash          clones into $CMUX_CHANGES_DIR
# It symlinks the CLI, then offers to register the control in your dock.json.

set -eu

REPO_URL=https://github.com/AlexDemzz/cmux-changes.git
BIN=$HOME/.local/bin
DOCK_JSON=$HOME/.config/cmux/dock.json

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

snippet() {
  cat <<EOF

Add this control to $DOCK_JSON:

    {
      "id": "changes",
      "title": "Changes",
      "command": "$root/dock-changes.sh",
      "height": 500
    }
EOF
}

# Merging JSON by hand in bash is how you corrupt someone's whole Dock. python3
# parses it or refuses; either way the original is backed up first.
register() {
  mkdir -p "${DOCK_JSON%/*}"
  [ ! -f "$DOCK_JSON" ] || cp "$DOCK_JSON" "$DOCK_JSON.$(date +%Y%m%d-%H%M%S).bak"
  if python3 - "$DOCK_JSON" "$root/dock-changes.sh" <<'PY'
import json, sys

path, command = sys.argv[1], sys.argv[2]
try:
    with open(path) as f:
        config = json.load(f)
except FileNotFoundError:
    config = {}
except ValueError:
    sys.exit("%s is not valid JSON - leaving it alone" % path)

if not isinstance(config, dict):
    sys.exit("%s is not a JSON object - leaving it alone" % path)

controls = config.setdefault("controls", [])
if not isinstance(controls, list):
    sys.exit('"controls" in %s is not a list - leaving it alone' % path)

for existing in controls:
    if isinstance(existing, dict) and str(existing.get("command", "")).endswith("dock-changes.sh"):
        existing["command"] = command     # already there: repoint it, keep their id and title
        break
else:
    controls.append({"id": "changes", "title": "Changes", "command": command, "height": 500})

with open(path, "w") as f:
    json.dump(config, f, indent=2)
    f.write("\n")
PY
  then
    echo "registered the Changes control in $DOCK_JSON"
  else
    snippet
  fi
}

# stdin is the curl pipe when run as `curl | bash`, so the prompt reads the tty.
if ! command -v python3 >/dev/null 2>&1 || ! { exec 3</dev/tty; } 2>/dev/null; then
  snippet
else
  printf '\nAdd the Changes control to %s now? [y/N] ' "$DOCK_JSON"
  read -r reply <&3 || reply=n
  exec 3<&-
  case $reply in
    y|Y|yes) register ;;
    *) snippet ;;
  esac
fi

echo
echo 'Reload the cmux Dock config to pick it up.'
echo '`cmux-changes editor` shows which editor the e key will open.'
