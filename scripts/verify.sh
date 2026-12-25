#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

echo "==> [1/4] Rust workspace unit tests"
cargo test --workspace

echo "==> [2/4] Rust desktop build"
cargo build --workspace

echo "==> [3/4] Desktop frontend typecheck, unit tests & production build"
npm --prefix apps/desktop test
npm --prefix apps/desktop run build

echo "==> [4/4] Android Kotlin unit tests (optional when JDK + Gradle are installed)"
if command -v gradle >/dev/null 2>&1 && command -v java >/dev/null 2>&1; then
  (cd apps/android && gradle testDebugUnitTest)
else
  echo "SKIP: JDK/Gradle not detected in PATH; run 'cd apps/android && gradle testDebugUnitTest' on a machine with JDK 17+"
fi

echo "==> All verification checks completed"
