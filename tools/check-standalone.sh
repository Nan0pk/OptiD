#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
./optid-run bundle
archive=OptiD-linux-$(uname -m)
(cd dist; sha256sum -c "$archive.tar.gz.sha256")
tar -C "$work" -xzf "dist/$archive.tar.gz"
out=$(bash tools/stage-system.sh)
test ! -e "$out/usr/share/dbus-1/system-services"
test ! -e "$out/usr/lib/sysctl.d"
test ! -e "$out/usr/lib/systemd/system/multi-user.target.wants"
test -x "$out/usr/libexec/optid-recover"
test -f "$out/usr/lib/optid/contracts.toml"
test -f "$out/usr/lib/systemd/system/optid-apply.service"
! grep -Eq -- '--apply|^Conflicts=' "$out/usr/lib/systemd/system/optid.service" || exit 1
test "$(cat "$out/usr/lib/systemd/system/optid-apply.service")" = "$(cat packaging/systemd/optid-apply.service)"
repo=$PWD
cd "$work"
export HOME="$work/home with spaces" XDG_DATA_HOME="$work/user data"
run="$work/$archive/optid-run"
"$run" observe --samples 2 > observe.txt
grep -q 'observability.runtime=' observe.txt
"$run" losses --seconds 2 --record machine.txt --json > losses.json
"$run" losses --replay machine.txt --json > replay.json
test ! -e "$HOME/.local/state"
"$run" preview --json > status.json
"$run" simulate > sim.json
"$run" report "$repo/benchmarks/results/2026-06-14" > report.md
grep -q "Summary Table" report.md
"$run" contracts > contracts.txt
test -s contracts.txt
"$run" pair-plan > pairs.json
python3 - <<'PY'
import json
from pathlib import Path
def load(path):
    return json.loads(Path(path).read_text())
status = load("status.json")
assert status["boot"]["apply_armed"] is False and status["boot"]["allowlist_gate_enabled"]
assert status["boot"]["policy_load_state"] == "ok"
assert status["pipeline_stage"] == "complete"
losses, replay = load("losses.json"), load("replay.json")
assert losses["schema_version"] == 1
assert all(losses[key] == replay[key] for key in ("machine", "seconds", "power", "sensors"))
sim = load("sim.json")
assert sim["matrix_passed"] and sim["test_only"] and sim["host_write_attempts"] == 0
assert sim["reproduction_fixture"]["reproduced"]
assert len(load("pairs.json")["order"]) == 6
print("Verified isolated preview and", len(sim["scenario_results"]), "simulated scenarios")
PY
for invalid in 'preview --apply' 'losses --apply' 'apply' 'monitor --no-allowlist' 'simulate --apply'; do
    if "$run" $invalid >/dev/null 2>&1; then echo "Unexpected success for $invalid"; exit 1; fi
done
# monitor keeps the live dry-run loop running until stopped; a TERM at the
# timeout is its clean shutdown and prints each cycle's status on the way.
timeout 30 "$run" monitor > monitor.txt || test $? -eq 124
grep -q '^workload_class=' monitor.txt
"$run" install
installed=$HOME/.local/bin/optid-run
"$installed" preview > status.txt
grep -q '^workload_class=' status.txt
if "$run" install 2>/dev/null; then exit 1; fi
touch "$XDG_DATA_HOME/optid/keep-me"
"$installed" uninstall
test -f "$XDG_DATA_HOME/optid/keep-me"
test ! -L "$installed"
test ! -e "$XDG_DATA_HOME/optid/bin/optid"
