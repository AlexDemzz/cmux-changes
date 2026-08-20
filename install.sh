#!/bin/bash
# Two ways in, detected automatically:
#   git clone ... && cd ... && ./install.sh   uses that checkout, clones nothing
#   curl -fsSL .../install.sh | bash          clones into $CMUX_CHANGES_DIR
# It builds the binary and puts the launcher on your PATH; `cmux-changes dock`
# does the dock.json part. Needs the Rust toolchain (cargo).

set -eu

REPO_URL=https://github.com/AlexDemzz/cmux-changes.git
BIN=$HOME/.local/bin

command -v cargo >/dev/null 2>&1 || {
  echo "install.sh: cargo is required - install Rust from https://rustup.rs" >&2
  exit 1
}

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

[ -f "$root/scripts/cmux-changes.sh" ] \
  || { echo "install.sh: no scripts/cmux-changes.sh in $root" >&2; exit 1; }
chmod +x "$root/scripts/cmux-changes.sh"

# Build now so the first Dock launch does not sit through a cold compile.
# --target-dir pins the binary where the launcher expects it.
cargo build --quiet --release --manifest-path "$root/Cargo.toml" \
  --target-dir "$root/target"

mkdir -p "$BIN"
ln -sf "$root/scripts/cmux-changes.sh" "$BIN/cmux-changes"
echo "linked $BIN/cmux-changes -> $root/scripts/cmux-changes.sh"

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
