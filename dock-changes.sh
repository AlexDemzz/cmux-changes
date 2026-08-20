#!/bin/bash
# Migration shim: dock.json entries from the bash era point here. The panel
# lives in the Rust binary now; `cmux-changes dock` repoints the control.
exec "$(cd "$(dirname "$0")" && pwd)/scripts/cmux-changes.sh" run
