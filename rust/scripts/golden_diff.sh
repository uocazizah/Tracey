#!/bin/bash
# Compare -S assembly output and stderr of the C and Rust traceyc binaries
# on every tests/case_*.trc case.
#
# Usage: rust/scripts/golden_diff.sh [c_traceyc] [rust_traceyc]
#   c_traceyc    defaults to build/traceyc
#   rust_traceyc defaults to rust/target/debug/traceyc
#
# Exits 0 when every case matches (or when the C binary is unavailable and
# the comparison is skipped), 1 when any difference is found.

set -u

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
C_TRACYC="${1:-$ROOT/build/traceyc}"
R_TRACYC="${2:-$ROOT/rust/target/debug/traceyc}"

if [ ! -x "$C_TRACYC" ]; then
    echo "[golden] skipped: C traceyc not found: $C_TRACYC"
    exit 0
fi
if [ ! -x "$R_TRACYC" ]; then
    echo "error: Rust traceyc not found: $R_TRACYC" >&2
    exit 1
fi

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

pass=0
fail=0
total=0

for trc in "$ROOT"/tests/case_*.trc; do
    [ -e "$trc" ] || continue
    total=$((total + 1))
    name=$(basename "$trc" .trc)
    compile_flags=$(grep -E '^// compile_flags:' "$trc" | head -n 1 | sed 's|^// compile_flags:[[:space:]]*||')

    rm -f "$TMP/c.s" "$TMP/r.s"
    # shellcheck disable=SC2086
    "$C_TRACYC" $compile_flags -S "$trc" -o "$TMP/c.s" 2>"$TMP/c.err"
    c_rc=$?
    # shellcheck disable=SC2086
    "$R_TRACYC" $compile_flags -S "$trc" -o "$TMP/r.s" 2>"$TMP/r.err"
    r_rc=$?

    ok=1
    if [ "$c_rc" -ne "$r_rc" ]; then
        echo "DIFF: $name (exit code C=$c_rc Rust=$r_rc)"
        ok=0
    fi
    if [ -f "$TMP/c.s" ] || [ -f "$TMP/r.s" ]; then
        if ! diff -u "$TMP/c.s" "$TMP/r.s" > "$TMP/s.diff" 2>&1; then
            echo "DIFF: $name (assembly output differs)"
            head -n 40 "$TMP/s.diff" | sed 's/^/      /'
            ok=0
        fi
    fi
    if ! diff -u "$TMP/c.err" "$TMP/r.err" > "$TMP/e.diff" 2>&1; then
        echo "DIFF: $name (stderr differs)"
        head -n 40 "$TMP/e.diff" | sed 's/^/      /'
        ok=0
    fi

    if [ "$ok" -eq 1 ]; then
        pass=$((pass + 1))
    else
        fail=$((fail + 1))
    fi
done

echo "Golden diff: $pass passed, $fail failed, $total total"
[ "$fail" -eq 0 ]
