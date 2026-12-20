#!/usr/bin/env bash
set -euo pipefail

echo "=== AsrX Fast Local Build Script ==="

export CARGO_INCREMENTAL="1"
export CARGO_BUILD_JOBS="$(nproc 2>/dev/null || sysctl -n hw.ncpu 2>/dev/null || echo 4)"
export CARGO_TERM_COLOR="always"

RELEASE_MODE="${1:-}"

if [ "$RELEASE_MODE" = "--release" ]; then
    echo "Building in Fast Release profile..."
    cargo build --release --package torrserver-app --bin AsrX
else
    echo "Building in Fast Development profile (incremental)..."
    cargo build --package torrserver-app --bin AsrX
fi

echo "=== Build Completed Successfully ==="
