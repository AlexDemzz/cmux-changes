#!/bin/bash
# Test shim: tests/harness.py runs its target via `bash <script>`, so this
# hands it the Rust binary. Usage: python3 tests/tN_*.py rust/run-wrapper.sh
exec "$(cd "$(dirname "$0")" && pwd)/target/release/cmux-changes" run
