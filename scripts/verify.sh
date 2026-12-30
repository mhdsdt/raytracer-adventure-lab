#!/usr/bin/env bash
set -euo pipefail

echo "==> Checking formatting (rustfmt)"
cargo fmt --all -- --check

echo "==> Running Clippy with strict workspace lints"
cargo clippy --all-targets -- -D warnings

if [[ "$(uname -s)" == "Darwin" ]] && xcrun -sdk macosx -f metal >/dev/null 2>&1; then
    echo "==> Validating Metal 3.1 shader (metal -Wall -Werror)"
    xcrun -sdk macosx metal -std=metal3.1 -Wall -Werror -c assets/shaders/pathtracer.metal -o /dev/null
fi

echo "==> Running unit, guardrail, and GPU parity tests"
cargo test

echo "==> All quality checks passed"
