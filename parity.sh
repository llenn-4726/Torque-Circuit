#!/usr/bin/env bash
# Checks that the Rust and C# ports still play by the same rules (see PARITY.md).
#   ./parity.sh           build, tests of both ports, rules report, network probes
#   ./parity.sh --quick   build and rules report only
# Needs cargo and the .NET 10 SDK (dotnet on PATH, or in ~/.dotnet).
set -euo pipefail
cd "$(dirname "$0")"
quick=0
[[ "${1:-}" == "--quick" ]] && quick=1
if ! command -v dotnet >/dev/null && [[ -x "$HOME/.dotnet/dotnet" ]]; then
    export DOTNET_ROOT="$HOME/.dotnet" PATH="$HOME/.dotnet:$PATH"
fi
export DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1
# the tests write a profile: keep the player's own save out of it
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export XDG_DATA_HOME="$work/data"
fail=0
step() { printf '\n== %s\n' "$1"; }

step "build"
(cd rust && cargo build --release --quiet)
(cd csharp && dotnet build -c Release --nologo -v quiet >/dev/null)
cs=csharp/build/bin/Release/net10.0/torque-circuit
[[ -x "$cs" ]] || cs="dotnet $cs.dll"

if [[ $quick == 0 ]]; then
    step "tests"
    (cd rust && cargo test --release --quiet 2>&1 | grep -E "^test result") || fail=1
    $cs --selftest > "$work/selftest.txt" || { grep -E "FAIL" "$work/selftest.txt"; fail=1; }
    tail -n 1 "$work/selftest.txt"
fi

step "rules (exact)"
(cd rust && cargo test --release --quiet parity_report -- --ignored --nocapture 2>/dev/null) | grep '^PARITY' > "$work/rust.txt" || true
$cs --parity > "$work/cs.txt"
if diff <(grep '^PARITY ' "$work/rust.txt") <(grep '^PARITY ' "$work/cs.txt") > "$work/diff.txt"; then
    echo "same $(grep -c '^PARITY ' "$work/rust.txt") lines"
else
    echo "DIFFERENT (< Rust, > C#):"
    cat "$work/diff.txt"
    fail=1
fi

step "AI laps (tolerance 0.3 s)"
paste -d'|' <(grep '^PARITYLAP' "$work/rust.txt") <(grep '^PARITYLAP' "$work/cs.txt") | awk -F'|' '
    { n = split($1, a, " "); split($2, b, " "); key = $1; sub(/ [^ ]*$/, "", key)
      d = a[n] - b[n]; if (d < 0) d = -d; if (d > max) max = d
      if (d > 0.3) { print "  " key ": Rust " a[n] " s, C# " b[n] " s"; bad++ } }
    END { printf "%d laps, largest gap %.2f s\n", NR, max; exit bad > 0 }' || fail=1

if [[ $quick == 0 ]]; then
    step "network: Rust host, C# client"
    (cd rust && TORQUE_PROBE=host:47930 cargo test --release --quiet probe -- --ignored > "$work/p1.txt" 2>&1) &
    sleep 2
    $cs --net-test join 127.0.0.1:47930 | tail -n 1 || fail=1
    wait $! || { echo "Rust host probe failed"; fail=1; }
    step "network: C# host, Rust client"
    $cs --net-test host 47931 > "$work/p2.txt" &
    sleep 1.5
    (cd rust && TORQUE_PROBE=join:127.0.0.1:47931 cargo test --release --quiet probe -- --ignored 2>&1 | grep -E "^test result") || fail=1
    wait $! || { echo "C# host probe failed"; fail=1; }
    tail -n 1 "$work/p2.txt"
fi

echo
if [[ $fail == 0 ]]; then echo "PARITY OK"; else echo "PARITY BROKEN"; exit 1; fi
