#!/usr/bin/env bash
# The gate: formatting, lints (warnings are errors), and the full test suite.
# Must pass before any work is called done.
# Copied from photoRx's (scripts/check.sh there), without the site check.
#
# Quiet by default: one line per step, and the full output only of a step
# that fails (it keeps an agent's context, and the terminal, short).
# VERBOSE=1 prints everything as it runs.
set -euo pipefail
cd "$(dirname "$0")/.."

# step NAME CMD...: run CMD, print "ok" or its captured output on failure.
step() {
    local name=$1
    shift
    if [ -n "${VERBOSE:-}" ]; then
        echo "==> $name"
        "$@"
        return
    fi
    printf '==> %s ... ' "$name"
    local out
    if out=$("$@" 2>&1); then
        echo ok
        LAST_OUT=$out
    else
        echo FAILED
        echo "$out"
        exit 1
    fi
}
LAST_OUT=

step "cargo fmt --check" cargo fmt --all --check
step "cargo clippy" cargo clippy --workspace --all-targets -- -D warnings
step "cargo test" cargo test --workspace
# The total of passed tests, summed over every test binary.
if [ -z "${VERBOSE:-}" ]; then
    echo "    $(echo "$LAST_OUT" | awk '/^test result:/ {n += $4} END {print n}') tests passed"
fi

# Dependencies with published security advisories (RustSec), when
# cargo-audit is installed (`sudo pacman -S cargo-audit`, or `cargo install
# cargo-audit`). A vulnerability fails the gate; warnings such as
# "unmaintained" or "yanked" are printed but do not. It fetches the
# advisory database, so it needs the network: a development check only,
# the app itself still makes no network calls.
if cargo audit --version >/dev/null 2>&1; then
    step "cargo audit" cargo audit
else
    echo "==> cargo audit: skipped (install it with \`sudo pacman -S cargo-audit\`)"
fi

# The web GUI is checked when its dependencies are installed (`just web`).
# A Rust-only checkout still passes the gate: the server then embeds a
# placeholder page instead of the GUI.
if [ -d web/node_modules ]; then
    step "web: svelte-check" bash -c 'cd web && npm run --silent check'
    step "web: unit tests" bash -c 'cd web && npm test --silent'
else
    echo "==> web: skipped (run \`just web\` to install and build the GUI)"
fi

echo "==> gate passed"
