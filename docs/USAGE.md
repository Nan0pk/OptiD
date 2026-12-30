# OptiD on an existing Linux system

## Choose how to start

**From source.** Use Bash, GNU coreutils, a C linker and stable Rust with Cargo.
The locked zbus dependency needs Rust 1.87 or later. Run
`./optid-run preview` from the checkout. Cargo fetches the locked crates on
the first build. Repeated runs reuse the build cache. No Rush checkout,
D-Bus service or systemd installation is required for a preview.

**Without Rust.** On x86-64 Linux, download the latest successful main build,
check it and run a preview. Two equivalent ways: **A** needs no GitHub account
at all; **B** uses the GitHub CLI. You can also select the
**OptiD-linux-x86_64** artifact on the
[builds page](https://github.com/Nan0pk/OptiD/actions/workflows/standalone.yml).

**A — no GitHub account** (curl and python3 only):

```bash
api=https://api.github.com/repos/Nan0pk/OptiD
run=$(curl -fsSL "$api/actions/workflows/standalone.yml/runs?branch=main&event=push&status=success&per_page=1" |
    python3 -c 'import json,sys; r=json.load(sys.stdin)["workflow_runs"]; print(r[0]["id"] if r else "")')
art=$(curl -fsSL "$api/actions/runs/$run/artifacts" |
    python3 -c 'import json,sys; a=[x for x in json.load(sys.stdin)["artifacts"] if x["name"]=="OptiD-linux-x86_64" and not x["expired"]]; print(a[0]["id"] if a else "")')
test -n "$run" -a -n "$art" || { echo "no successful main build available yet; build from source instead"; exit 1; }
dest=$(mktemp -d "$PWD/optid-build.XXXXXXXX") &&
cd "$dest" &&
curl -fsSL -o OptiD-linux-x86_64.zip "$api/actions/artifacts/$art/zip" &&
python3 -m zipfile -e OptiD-linux-x86_64.zip . &&
sha256sum -c OptiD-linux-x86_64.tar.gz.sha256 &&
tar -xzf OptiD-linux-x86_64.tar.gz &&
./OptiD-linux-x86_64/optid-run preview
```

**B — GitHub CLI** (requires working `gh` credentials):

```bash
run=$(gh api "repos/Nan0pk/OptiD/actions/workflows/standalone.yml/runs?branch=main&event=push&status=success&per_page=1" --jq '.workflow_runs[0].id // empty') &&
test -n "$run" &&
dest=$(mktemp -d "$PWD/optid-build.XXXXXXXX") &&
gh run download "$run" -R Nan0pk/OptiD -n OptiD-linux-x86_64 -D "$dest" &&
cd "$dest" &&
sha256sum -c OptiD-linux-x86_64.tar.gz.sha256 &&
tar -xzf OptiD-linux-x86_64.tar.gz &&
./OptiD-linux-x86_64/optid-run preview
```

**If `gh` fails with `HTTP 401: Bad credentials`** (or "you are not logged into
any GitHub hosts"): the token your machine has stored for `gh` is expired,
revoked, or stale in `GH_TOKEN`. Either run `gh auth login` (or
`gh auth refresh -h github.com`) and retry **B**, or use **A**, which sends no
credentials and works on a public repository without an account.

The checksum detects corruption. Verify the repository, workflow, branch and
commit independently before trusting a development build. The Linux x86-64
bundle targets glibc. On other architectures build locally. To prepare a bundle
for another compatible host, run `./optid-run bundle` in a source checkout and
take the archive and its checksum from `dist/`. No Rust installation or network
is needed to run the extracted programs.

## Understand what you see

- `./optid-run observe --samples 3 --interval-seconds 2` reads kernel counters.
  The first sample establishes a baseline. Later samples can show active and
  suspended time. Unsupported readings are common in containers and VMs.
- `./optid-run preview` runs the real policy once in a private temporary directory.
  It asks the local client to print status. A one-cycle result starts from the
  initial workload class. Read `workload_reason`, the thermal reasons and the
  proposed actions together.
- `./optid-run monitor` keeps the loop alive, so the dwell timers can distinguish
  a sustained load from a short spike. Run your usual workload, then Ctrl+C.
  Temporary logs grow during the session and are cleaned up on normal exit.
- `./optid-run preview --json` emits structured status on stdout.
  Inspect `boot.apply_armed` and `boot.allowlist_gate_enabled`. The former is
  false and the latter true. The scope of a proposal can still say `actuate`.
- `./optid-run contracts` lists the controls and their limits. A listed control
  alone does not establish that a machine supports it.

Preview and monitor use a private state directory and an unavailable private
bus address for both daemon and client. Neither can request the host's power
profile bus name or activate a system service through the normal system bus.
The wrapper never passes an apply option. No need to stop TLP, TuneD or
power-profiles-daemon. Avoid running these commands with sudo.

## Find parts that should be asleep

```bash
./optid-run losses
```

This watches the machine for 30 seconds. Then it lists the parts that should have
been asleep and were not, and what kept each one awake. It only reads. It needs
no root, changes no setting and sends nothing anywhere. For a fair check, close
what you can and leave the machine alone until it finishes.

| Heading | What it means |
| --- | --- |
| POWER | Watts for the whole machine when its supply or battery can measure it. Unplug a laptop first. If the battery moves too slowly to time, add `--seconds 240`. |
| SHOULD BE ASLEEP | Nothing shows this part in use, or a setting stops it sleeping between uses. Start here. |
| WORTH CHECKING | It was awake, but something may need it or Linux does not say enough. |
| USED TO SLEEP, AND STOPPED | It slept when you saved a good state, and does not now. |

`--all` adds the parts that were in use, asleep or not reported. `--json` prints
the same answer for programs.

The sleep percentage comes from runtime counters. A card can be in D3cold at
both checks and still wake in between. An unreadable screen or counter can
leave the card under WORTH CHECKING.

An ACPI power meter can cover only part of the machine. The check skips
unconfirmed totals and leaves out the remainder if a component was sampled
only at the end or the components exceed the total. The battery error estimate
includes the time between successful reads around each measured step.

For longer checks, OptiD takes intermediate CPU and RAM energy readings
when the counter could wrap under a 2,000 W per-zone sampling limit. This
limit is an assumption for detecting ambiguous gaps. If a recording has too
few readings to resolve wraps, the check omits that power figure.

**If the power is high and no part is blamed,** run the program itself with
`sudo`: `bin/optid-losses` in a bundle, `target/release/optid-losses` in a
checkout. On most Intel and AMD machines that adds the CPU chip's watts, so you
can tell whether the power goes into the chip or somewhere else. On Intel it also
shows how deeply the chip slept. It still changes nothing.

**Catch a bad update.** Run `./optid-run losses --remember` once the machine
behaves well. After an update, run `./optid-run losses` again. It names each part
that stopped sleeping, and any change of kernel, firmware or driver. The saved
state is `~/.local/state/optid/losses.json`. Delete it to forget.

The list shows evidence, not a saving. How much a part costs is only known after
[measuring with it on and off](plans/power-loss-plan.md#5-price-it).

### Test it on any machine

The check is one file that needs nothing installed. Each
[build](https://github.com/Nan0pk/OptiD/actions/workflows/standalone.yml) has one
for Intel and AMD (`optid-losses-x86_64`) and one for 64-bit Arm
(`optid-losses-aarch64`). GitHub asks you to sign in to download it there. Copy
it to the machine and run it:

```bash
chmod +x optid-losses-x86_64
./optid-losses-x86_64
```

To build it yourself, on the kind of processor it is for:

```bash
rustup target add "$(uname -m)-unknown-linux-musl"
cargo build --release --locked -p optid-losses --target "$(uname -m)-unknown-linux-musl"
```

To judge a machine without sitting at it, record there and replay anywhere:

```bash
./optid-losses-x86_64 --seconds 60 --record machine.txt
./optid-run losses --replay machine.txt --all
```

The recording is plain text. It holds the computer's model and firmware version,
the kernel version, its devices and drivers, and their counters. Made with `sudo`,
it also holds the chip's own tables of what blocks its sleep. It leaves out
network hardware addresses, serial numbers, user names and program names. Read it
before you share it. A recording with a known answer can become
[a permanent test](../crates/losses/tests/recordings/README.md).

A virtual machine or container cannot see how its host's hardware sleeps, so the
check says so there and lists no parts.

## Keep or remove the tools

Run `./optid-run install` as your normal user. This creates
`~/.local/bin/optid-run` and a private copy in `$XDG_DATA_HOME/optid`
(default `~/.local/share/optid`). It refuses to replace an existing installation.
Try `~/.local/bin/optid-run observe` from anywhere. You can then remove the
source checkout or extracted archive. For upgrades, uninstall first and run
install from the new copy.

```bash
~/.local/bin/optid-run uninstall
```

Removal checks hashes and preserves unrelated files. If you edited an installed
file, back up the changes and restore the original before running removal again.
No service, startup file, package manager or profile is modified.

## Reproduce a decision or compare runs

```bash
./optid-run simulate > simulation.json
./optid-run pair-plan --pairs 6 --seed 42 > order.json
./optid-run report benchmarks/results/2026-06-14 > example-report.md
```

The report example uses the source checkout's historical data. From an installed
copy, pass your own results directory. The simulator uses the checked-in matrix
and its required safety marker. Check `matrix_passed`, `host_write_attempts`
and each scenario's events. The test feature is built only for the simulation
executable in the bundle. It is absent from the normal daemon build.

For a physical study define A and B first. For example, A is the existing
distribution policy and B is a separately validated supervised test setup.
Keep the kernel, power source, workload and initial thermals comparable.
Follow the generated AB/BA order. Keep failed probes and missing counters in
the report. The planner never starts workloads or changes policy. The underlying
`rushbench run` and `matrix` commands are lab tools that can request pins and
require energy counters, workload dependencies and a configured daemon.
Read [the workload design](strategy/mixed-load-workload.md) before interpreting
latency, energy and throughput together.

For a local thermal observation from a full source checkout with Python 3.11+,
choose a new output path outside the repository.

```bash
python3 tools/collect-t1-thermal-proof.py --output "$HOME/optid-thermal-sample" --skip-command-checks
```

The collector marks this incomplete. It cannot approve a threshold or promote
hardware. For independent verification, read the [thermal protocol](plans/t1-thermal-cold-verification.md)
and [evidence boundary](ORIGINS.md). Review reports before sharing them. They
can reveal hardware or workload details.

## Distribution packaging and privileged controls

`bash tools/stage-system.sh` prints a new directory under `dist/` with a staged
`usr/` hierarchy. It builds locked default-feature binaries, the policy and
contracts, D-Bus interface description, service units, license and credits.
It neither installs onto the running host nor enables any service. Use a
distribution package manager for a real deployment. Never point a privileged
service at a user's writable installation.

| Component | Standalone behavior |
| --- | --- |
| `optid.service` | Manually started dry-run service with a dynamic user, private state at `/run/optid-preview`, no service conflicts or host D-Bus ownership. It requires CPU pressure support. |
| `optid-apply.service` | Experimental, disabled by default. Requires the recovery unit. It declares conflicts with TLP, TuneD and power-profiles-daemon. Starting it can stop those services. |
| `optid-recover.service` | Performs independent transaction recovery. Preserve its ordering, state and watchdog contract. Recovery can write hardware state. |
| `optctl` | Uses the existing `io.rushlinux.Optid` API first. For a file-only preview, set the bus address as below. |
| Rush packaging inputs | The inherited recipe, mkosi unit fixtures, udev draft, boot assessment and D-Bus activation file are historical integration material. Do not install them alongside the standalone package. |

For a staged package installed on a test host, inspect an already running
preview without contacting another daemon.

```bash
DBUS_SYSTEM_BUS_ADDRESS=unix:path=/run/optid-preview/no-system-bus \
  optctl --state-dir /run/optid-preview status --json
```

A supervised apply deployment needs a reviewed system-bus policy, exclusive
control over the selected settings, compatible systemd sandbox paths, working
recovery, valid hardware evidence and an independent safety review. The packaged
policy keeps capability sealing in observation mode. The apply unit requests
changes, and its policy gates can suppress some or all actions. Do not assume
that every write is blocked just because sealing is in observation mode.
No auto-activation file or broad D-Bus authorization is installed. Keep
`/var/lib/optid` intact through recovery. Read the [safety architecture](architecture/optid-d2-amendment.md)
and the [rollback design](architecture/optid-s3d-recovery-watchdog.md).
