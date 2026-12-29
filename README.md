# OptiD

**See what your Linux PC is doing and what OptiD would change.** OptiD is an
experimental optimization daemon for Linux. It uses workload, power, pressure
and thermal signals to choose a policy and explain each proposed action.

OptiD started as the policy engine of [Rush Linux](https://github.com/Nan0pk/Rush-linux).
It now builds and runs independently on an existing Linux installation.
No Rush image, reboot or administrator account is needed for the commands below.

## Try it

[Download and preview without Rust](docs/USAGE.md#choose-how-to-start) on
x86-64 Linux with curl (no GitHub account needed) or the GitHub CLI.

To build from source, use Linux with Bash, Git, a current [stable Rust toolchain](https://rustup.rs/)
and a C linker. The first run downloads locked dependencies and builds locally.

```bash
git clone --depth 1 https://github.com/Nan0pk/OptiD.git &&
cd OptiD &&
./optid-run preview
```

Look for **workload_class** and **workload_reason**, then read **actions**.
For example, a balanced decision might propose giving your interactive apps
more CPU time while a background job runs. The proposals are a dry run.
`apply_armed=false` confirms that writes are off, even if a domain's configured
mode says `actuate`. Missing sensors appear as unavailable.

**Already have the Linux bundle?** Extract it and run `./optid-run preview`
inside the extracted folder. No compiler is needed. [CI builds](https://github.com/Nan0pk/OptiD/actions/workflows/standalone.yml)
are development snapshots. [Bundle and installation guide](docs/USAGE.md).

## What you can run

| Goal | From the project or bundle directory |
| --- | --- |
| Find parts that should be asleep and are not | `./optid-run losses` |
| Read two device samples a second apart | `./optid-run observe --samples 2` |
| Save one decision for analysis | `./optid-run preview --json > decision.json` |
| Watch successive previews until Ctrl+C | `./optid-run monitor` |
| Exercise faults and recovery on simulated devices | `./optid-run simulate > simulation.json` |
| Inspect control limits | `./optid-run contracts` |
| Plan six paired benchmark runs | `./optid-run pair-plan` |
| Install for your account | `./optid-run install` |
| Remove that installation | `~/.local/bin/optid-run uninstall` |

The launcher leaves existing power managers running and uploads nothing.
A preview cannot predict a battery or speed improvement. The underlying
daemon supports privileged control and recovery for supervised lab testing.
Automatic hardware tuning remains experimental.

## Explore the project

- [User and packager guide](docs/USAGE.md) · [Development checks](AGENTS.md)
- [Why OptiD split from Rush](docs/ORIGINS.md) · [Research and engineering decisions](docs/RESEARCH.md)
- [Current work](docs/plans/current-work.md) · [Package status and outstanding evidence](docs/plans/optid-package-status.toml)
- [Where power is lost, and the plan for it](docs/plans/power-loss-plan.md)
- [Daemon](crates/optid/) · [Control client](crates/optctl/) · [Loss check](crates/losses/) · [Benchmark tool](crates/rushbench/)

[Apache 2.0](LICENSE) · [Original contributors](AUTHORS)
