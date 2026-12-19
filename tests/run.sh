#!/bin/bash
# tests/run.sh - run the Tracey end-to-end test cases.
#
# For each case_XX.trc:
#   1. parse // expect_exit: N, // expect_stdout: S, // expect_stdin: S,
#      // expect_stderr: S and // compile_flags: F from the header comments
#   2. compile with traceyc to a temporary binary
#   3. run the binary (feeding expect_stdin when present), capturing stdout
#      and exit code
#   4. compare against the expectations and report PASS/FAIL
#
# expect_stderr is matched as a substring of the compiler's stderr output
# (the test directory prefix is stripped so cases stay portable). The special
# value <empty> asserts that the compiler produced no diagnostics at all.
#
# Usage: ./tests/run.sh [traceyc_path]
#   traceyc_path defaults to ./rust/target/release/traceyc
#
# On non-AArch64 hosts the compile/stderr checks still run, but executing the
# generated AArch64 binaries is skipped.

set -u

TRACYC="${1:-./rust/target/release/traceyc}"
TESTS_DIR="$(cd "$(dirname "$0")" && pwd)"

if [ ! -x "$TRACYC" ]; then
    echo "error: traceyc not found or not executable: $TRACYC" >&2
    exit 1
fi

HOST_ARCH="$(uname -m)"
RUN_BINARIES=1
case "$HOST_ARCH" in
    aarch64*|arm64*) ;;
    *) RUN_BINARIES=0 ;;
esac

pass=0
fail=0
total=0

for trc in "$TESTS_DIR"/case_*.trc; do
    [ -e "$trc" ] || continue
    total=$((total + 1))
    name=$(basename "$trc" .trc)

    # Parse expectations from the header comments.
    expect_exit=$(grep -E '^// expect_exit:' "$trc" | head -n 1 | sed 's|^// expect_exit:[[:space:]]*||')
    expect_stdout=$(grep -E '^// expect_stdout:' "$trc" | head -n 1 | sed 's|^// expect_stdout:[[:space:]]*||')
    expect_stdin=$(grep -E '^// expect_stdin:' "$trc" | head -n 1 | sed 's|^// expect_stdin:[[:space:]]*||')
    expect_stderr=$(grep -E '^// expect_stderr:' "$trc" | head -n 1 | sed 's|^// expect_stderr:[[:space:]]*||')
    compile_flags=$(grep -E '^// compile_flags:' "$trc" | head -n 1 | sed 's|^// compile_flags:[[:space:]]*||')
    expect_exit=${expect_exit:-0}

    bin="$TESTS_DIR/$name"
    errfile="$TESTS_DIR/$name.err"
    rm -f "$bin" "$errfile"

    # Compile.
    # shellcheck disable=SC2086
    timeout 15 "$TRACYC" $compile_flags "$trc" -o "$bin" 2>"$errfile"
    compile_rc=$?

    # Normalise the diagnostic path so expectations are portable.
    actual_stderr=""
    [ -s "$errfile" ] && actual_stderr=$(sed "s|$TESTS_DIR/||g" "$errfile")

    ok=1
    if [ -n "$expect_stderr" ]; then
        if [ "$expect_stderr" = "<empty>" ]; then
            if [ -n "$actual_stderr" ]; then
                echo "FAIL: $name  (expected no stderr, got:)"
                echo "$actual_stderr" | sed 's/^/      /'
                ok=0
            fi
        elif ! printf '%s' "$actual_stderr" | grep -qF -- "$expect_stderr"; then
            echo "FAIL: $name  (stderr missing expected text)"
            echo "      expected substring: '$expect_stderr'"
            echo "      actual stderr:"
            echo "$actual_stderr" | sed 's/^/      /'
            ok=0
        fi
    fi

    if [ "$compile_rc" -ne 0 ]; then
        # Compilation failed. This is only acceptable when stderr was
        # explicitly expected (diagnostic tests such as -Werror).
        if [ -z "$expect_stderr" ]; then
            echo "FAIL: $name  (compile error, rc $compile_rc)"
            sed 's/^/      /' "$errfile"
            fail=$((fail + 1))
            rm -f "$bin" "$errfile"
            continue
        fi
        if [ "$ok" -eq 1 ]; then
            echo "PASS: $name  (compile failed as expected, rc $compile_rc)"
            pass=$((pass + 1))
        else
            fail=$((fail + 1))
        fi
        rm -f "$bin" "$errfile"
        continue
    fi

    if [ "$ok" -eq 0 ]; then
        fail=$((fail + 1))
        rm -f "$bin" "$errfile"
        continue
    fi

    if [ "$RUN_BINARIES" -eq 0 ]; then
        echo "PASS: $name  (compiled; execution skipped on $HOST_ARCH)"
        pass=$((pass + 1))
        rm -f "$bin" "$errfile"
        continue
    fi

    # Run. Feed the expected stdin (with a trailing newline) when one is
    # declared; otherwise run with an immediately-closed stdin (EOF).
    if [ -n "$expect_stdin" ]; then
        out=$(printf '%s\n' "$expect_stdin" | "$bin" 2>/dev/null)
    else
        out=$("$bin" 2>/dev/null)
    fi
    rc=$?

    if [ "$rc" -ne "$expect_exit" ]; then
        echo "FAIL: $name  (exit code $rc, expected $expect_exit)"
        ok=0
    fi
    if [ -n "$expect_stdout" ] && [ "$out" != "$expect_stdout" ]; then
        echo "FAIL: $name  (stdout '$out', expected '$expect_stdout')"
        ok=0
    fi

    if [ "$ok" -eq 1 ]; then
        echo "PASS: $name  (exit $rc$( [ -n "$expect_stdout" ] && echo ", stdout '$out'"))"
        pass=$((pass + 1))
    else
        fail=$((fail + 1))
    fi

    rm -f "$bin" "$errfile"
done

echo "----------------------------------------"
echo "Results: $pass passed, $fail failed, $total total"

if [ "$fail" -gt 0 ]; then
    exit 1
fi
exit 0
