#!/usr/bin/env sh
set -eu

ROOT=$(git rev-parse --show-toplevel)
cd "$ROOT"

if ! command -v cargo >/dev/null 2>&1; then
  echo "[pre-push] ERROR: cargo is not available in PATH." >&2
  exit 1
fi

echo "[pre-push] Checking Rust formatting..."
cargo fmt --all -- --check

echo "[pre-push] Running workspace Clippy..."
cargo clippy --locked --workspace --exclude uefi-loader --exclude zero-kernel -- -D warnings

echo "[pre-push] Running UEFI loader Clippy..."
cargo clippy --locked -p uefi-loader --target x86_64-unknown-uefi -- -D warnings

echo "[pre-push] Running kernel Clippy (base)..."
cargo clippy --locked -p zero-kernel --target x86_64-unknown-none -- -D warnings

echo "[pre-push] Running kernel Clippy (test-panic)..."
cargo clippy --locked -p zero-kernel --target x86_64-unknown-none --features "qemu-debug-exit,test-panic" -- -D warnings

echo "[pre-push] Running kernel Clippy (pe-loader-test)..."
cargo clippy --locked -p zero-kernel --target x86_64-unknown-none --features "qemu-debug-exit,pe-loader-test" -- -D warnings

echo "[pre-push] Running kernel Clippy (qemu-debug-exit + desktop)..."
cargo clippy --locked -p zero-kernel --target x86_64-unknown-none --features "qemu-debug-exit,desktop" -- -D warnings

echo "[pre-push] Running kernel Clippy (desktop)..."
cargo clippy --locked -p zero-kernel --target x86_64-unknown-none --features desktop -- -D warnings

echo "[pre-push] PASS: formatting and all CI-equivalent Clippy checks passed."
