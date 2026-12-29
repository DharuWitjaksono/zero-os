#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
SOURCE="${ROOT_DIR}/crates/zero-pe/fixtures/stage8c_hello.rs"
PINNED="${ROOT_DIR}/crates/zero-pe/fixtures/stage8c_hello.exe"
OUTPUT_DIR="${ROOT_DIR}/target/stage8c-fixture"
OUTPUT="${OUTPUT_DIR}/stage8c_hello.exe"

EXPECTED_RUSTC_RELEASE="1.101.0"
EXPECTED_RUSTC_COMMIT="4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25"
EXPECTED_RUSTC_DATE="2026-12-22"
EXPECTED_SIZE="2560"
# Canonical host for the checked-in binary: CI ubuntu-24.04 (cross-compiling x86_64-pc-windows-msvc)
EXPECTED_SHA256="53259f6740e2bc6165370df8bc879c480e5afd8731e564761467d5559190cef7"

mkdir -p "${OUTPUT_DIR}"

RUSTC_RELEASE="$(rustc --version | cut -d" " -f2)"
RUSTC_COMMIT="$(rustc -vV | grep "^commit-hash:" | cut -d ":" -f2 | tr -d " ")"
RUSTC_DATE="$(rustc -vV | grep "^commit-date:" | cut -d ":" -f2 | tr -d " ")"
if [[ "${RUSTC_RELEASE}" != "${EXPECTED_RUSTC_RELEASE}" || "${RUSTC_COMMIT}" != "${EXPECTED_RUSTC_COMMIT}" || "${RUSTC_DATE}" != "${EXPECTED_RUSTC_DATE}" ]]; then
    echo "ERROR: Stage 8c-1 fixture requires rustc ${EXPECTED_RUSTC_RELEASE} (${EXPECTED_RUSTC_COMMIT}, ${EXPECTED_RUSTC_DATE})"
    echo "Found rustc ${RUSTC_RELEASE} (${RUSTC_COMMIT}, ${RUSTC_DATE})"
    exit 1
fi

TARGET_LIBDIR="$(rustc --print target-libdir --target x86_64-pc-windows-msvc)"
if [[ ! -d "${TARGET_LIBDIR}" ]]; then
    echo "ERROR: x86_64-pc-windows-msvc standard library is not installed"
    exit 1
fi

HOST_TRIPLE="$(rustc -vV | sed -n 's/^host: //p')"
SYSROOT="$(rustc --print sysroot)"
RUST_LLD="${SYSROOT}/lib/rustlib/${HOST_TRIPLE}/bin/rust-lld"
if [[ ! -x "${RUST_LLD}" ]]; then
    echo "ERROR: rust-lld not found at ${RUST_LLD}"
    exit 1
fi

rustc \
    --edition 2021 \
    --crate-type bin \
    --target x86_64-pc-windows-msvc \
    -C opt-level=2 \
    -C panic=abort \
    -C "linker=${RUST_LLD}" \
    -C link-arg=/SUBSYSTEM:CONSOLE \
    -C link-arg=/ENTRY:mainCRTStartup \
    -C link-arg=/NODEFAULTLIB \
    -C link-arg=/BASE:0x8000000000 \
    -C link-arg=/FIXED:NO \
    -C link-arg=/DYNAMICBASE \
    -C link-arg=/DEBUG:NONE \
    -C link-arg=/TIMESTAMP:0 \
    "${SOURCE}" \
    -o "${OUTPUT}"

ACTUAL_SIZE="$(wc -c < "${OUTPUT}" | tr -d '[:space:]')"
ACTUAL_SHA256="$(sha256sum "${OUTPUT}" | awk '{print $1}')"

echo "Stage 8c-1 fixture build:"
echo "  rustc: $(rustc --version)"
echo "  rustc commit: ${RUSTC_COMMIT}"
echo "  rustc commit date: ${RUSTC_DATE}"
echo "  rust-lld: $("${RUST_LLD}" -flavor link --version | head -n 1)"
echo "  target: x86_64-pc-windows-msvc"
echo "  size: ${ACTUAL_SIZE}"
echo "  sha256: ${ACTUAL_SHA256}"

if [[ "${ACTUAL_SIZE}" != "${EXPECTED_SIZE}" || "${ACTUAL_SHA256}" != "${EXPECTED_SHA256}" ]]; then
    echo "ERROR: compiler output does not match the checked-in fixture"
    echo "Expected size=${EXPECTED_SIZE} sha256=${EXPECTED_SHA256}"
    exit 1
fi

if ! cmp -s "${OUTPUT}" "${PINNED}"; then
    echo "ERROR: byte-for-byte comparison against the pinned fixture failed"
    exit 1
fi

echo "STAGE8C_FIXTURE: reproducible=true provenance=rustc-1.101.0 target=x86_64-pc-windows-msvc ok"
