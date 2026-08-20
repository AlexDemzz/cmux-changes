#!/usr/bin/env bash
# Launcher in the cmux-home style: rebuild when the source changed, then hand
# over to the binary. The Dock control and the PATH symlink both point here, so
# a plain `git pull` is a complete update — the rebuild happens on the next
# launch. A build failure (or a missing cargo) falls back to the last good
# binary rather than taking the panel down.
set -euo pipefail

# Usually reached through the ~/.local/bin symlink; walk it back to the checkout.
self="${BASH_SOURCE[0]}"
while [ -L "$self" ]; do
  link="$(readlink "$self")"
  case "$link" in
    /*) self="$link" ;;
    *) self="$(dirname "$self")/$link" ;;
  esac
done
repo_root="$(cd "$(dirname "$self")/.." && pwd)"
bin="$repo_root/target/release/cmux-changes"

# --target-dir pins the binary where this script and the CLI expect it, even
# when the user's cargo config or CARGO_TARGET_DIR says otherwise.
if command -v cargo >/dev/null 2>&1; then
  cargo build --quiet --release --manifest-path "$repo_root/Cargo.toml" \
    --target-dir "$repo_root/target" \
    || echo "cmux-changes: build failed - running the previous binary" >&2
elif [ ! -x "$bin" ]; then
  echo "cmux-changes: cargo is required - install Rust from https://rustup.rs" >&2
  exit 127
fi

[ -x "$bin" ] || { echo "cmux-changes: no binary at $bin" >&2; exit 1; }
exec "$bin" "$@"
