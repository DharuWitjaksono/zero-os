#!/usr/bin/env sh
set -eu

FAIL=0
MODE="${1:-staged}"

if [ "$MODE" = "ci" ]; then
  DIFF_RANGE="${DIFF_BASE:-origin/main}...HEAD"
  FILES=$(git diff --name-only --diff-filter=ACMR "$DIFF_RANGE" 2>/dev/null || git show --name-only --pretty="" HEAD)
  ADDED=$(git diff -U0 "$DIFF_RANGE" 2>/dev/null || git show -U0 --pretty="" HEAD)
else
  FILES=$(git diff --cached --name-only --diff-filter=ACMR)
  ADDED=$(git diff --cached -U0)
fi

[ -z "$FILES" ] && exit 0

# 1. Blokir agent ngedit config linter / CI diam-diam
PROTECTED=$(printf '%s\n' "$FILES" | grep -E '(^|/)(clippy\.toml|\.clippy\.toml|deny\.toml|\.rustfmt\.toml|rustfmt\.toml)$|^\.github/workflows/.*\.(yml|yaml)$' || true) # AUDIT_OK: grep empty
if [ -n "$PROTECTED" ] && [ "${ALLOW_CONFIG_EDIT:-0}" != "1" ]; then
  echo "[BLOCKER] Edit config linter/CI terdeteksi tanpa izin:"
  printf '  - %s\n' $PROTECTED
  echo "  -> Kalau memang disengaja, commit dengan: ALLOW_CONFIG_EDIT=1 git commit ..."
  FAIL=1
fi

# Ambil hanya baris tambahan (abaikan header diff '+++ ')
NEW_LINES=$(printf '%s\n' "$ADDED" | grep -E '^\+[^+]' || true) # AUDIT_OK: grep empty

# 2. Blokir pembungkaman warning/clippy/unsafe di Rust (kecuali ada // AUDIT_OK: <alasan>)
BAD_ALLOW=$(printf '%s\n' "$NEW_LINES" | grep -E '#!?\[allow\((warnings|clippy::all|unsafe_code|dead_code)\)\]' | grep -v 'AUDIT_OK:' || true) # AUDIT_OK: grep empty
if [ -n "$BAD_ALLOW" ]; then
  echo "[BLOCKER] Atribut #[allow(...)] pembungkam ditemukan tanpa alasan AUDIT_OK:"
  printf '%s\n' "$BAD_ALLOW"
  echo "  -> Benerin root cause-nya, atau beri komentar // AUDIT_OK: <alasan> di baris yang sama."
  FAIL=1
fi

# 3. Blokir false-green or-true di CI/script (kecuali ada # AUDIT_OK:)
BAD_TRUE=$(printf '%s\n' "$NEW_LINES" | grep -E '(\|\|[[:space:]]*true\b|;[[:space:]]*true\b)' | grep -v 'AUDIT_OK:' || true) # AUDIT_OK: grep empty
if [ -n "$BAD_TRUE" ]; then
  echo "[BLOCKER] Pola false-green or-true ditemukan:"
  printf '%s\n' "$BAD_TRUE"
  FAIL=1
fi

# 4. Blokir bocor secret umum
BAD_SECRET=$(printf '%s\n' "$NEW_LINES" | grep -E '(ghp_[A-Za-z0-9]{20,}|AKIA[0-9A-Z]{16}|sk-[A-Za-z0-9]{20,})' || true) # AUDIT_OK: grep empty
if [ -n "$BAD_SECRET" ]; then
  echo "[BLOCKER] Pola secret/token terdeteksi di diff!"
  FAIL=1
fi

if [ "$FAIL" -ne 0 ]; then
  echo ""
  echo "[FAILED] Commit ditolak oleh anti-cheat-check."
  exit 1
fi

echo "[PASS] anti-cheat-check bersih."
