# How OptiD's design developed

Start with the [split record](ORIGINS.md) and the
[research synthesis](research/0021-integrated-optid-research-disposition.md).
The synthesis assigns each proposal a disposition. For current implementation
status use the [package ledger](plans/optid-package-status.toml). The dated
[research integration plan](plans/optid-research-integration-plan.md) explains
the sequence proposed at the time. A proposal, an accepted decision and
measured hardware behavior carry different weight.

## Read by engineering question

| Question | Why it matters | Original material and implementation |
| --- | --- | --- |
| Who owns a setting? | Competing control loops can undo each other's work. | [One policy owner](decisions/0004-adaptive-optid.md), [power stack study](research/0001-apple-power-stack-analysis.md), [orchestrator design](research/0003-unified-power-orchestrator-paper.md), [conflict detection](../crates/optid/src/shim/conflict.rs) |
| Which work is important? | A focused window and a demanding workload can be different things. | [Focus vs resource pull](research/0005-focus-vs-resource-pull.md), [profile and gaming APIs](research/0010-ppd-gamemode-dbus-shim.md), [policy](../crates/optid/src/policy.rs), [latency contracts](../config/optid/contracts.toml) |
| Can we trust a reading? | Missing readings and real zero values must stay distinguishable. | [Telemetry analysis](research/0004-telemetry-fidelity-rca-and-architecture.md), [runtime observation](research/0018-telemetry-runtime-state-observability.md), [observer verification](inbox/2026-09-08-runtime-observability-cold-verification.md) |
| Where is power being lost? | Linux has no sensor for lost power. It has to be worked out from the total, the split, sleep time and blockers. | [Loss accounting](research/0027-linux-power-loss-accounting.md), [sensor list](research/0027-linux-power-sensors.toml), [plan](plans/power-loss-plan.md), [loss check](../crates/losses/), [energy sources](../crates/rushbench/src/energy.rs) |
| When may a device sleep? | An idle-looking device can still have users. | [Allowlist design](research/0006-hw-allowlist-db-design.md), [autosuspend](research/0009-runtime-pm-autosuspend-policy.md), [storage](research/0008-nvme-apst-pcie-aspm-sata-alpm.md), [device predicates](../crates/optid/src/actuators/runtime_pm.rs) |
| How should heat affect the budget? | A sensor reading alone cannot justify changing fan speeds or power limits. | [Thermal study](research/0013-thermal-fan-budget-coupling.md), [powercap](research/0012-dtpm-powercap-outer-loop.md), [ratified thresholds](decisions/0026-optid-t1-thermal-sensor-and-threshold-policy.md), [thermal model](../crates/optid/src/thermal.rs) |
| Which graphics decisions belong here? | Brightness, rendering demand and GPU power depend on different owners. | [Panel power](research/0007-display-panel-backlight-psr-vrr-dpms.md), [dGPU and MUX](research/0011-dgpu-runtime-pm-and-mux.md), [scaling and light sensors](research/0023-render-scaling-als-feasibility.md) |
| Which decisions stay with the OS? | A scheduler, memory manager or desktop can own policy that OptiD should leave alone. | [Platform boundaries](research/0022-platform-primitives-disposition.md), [scheduler study](research/0014-sched-ext-selector-per-workload-class.md), [memory tiers](research/0015-zram-mglru-tuning-per-ram-tier.md), [OS reassessment](research/0025-os-goals-and-source-build-reassessment.md) |

## Failure handling

1. [Capture a decision and its outcome](architecture/optid-f3-control-cycle-envelope.md) so an operator can distinguish a proposal from a write.
2. [Record the old and intended values](architecture/optid-s2d-persistent-transactions.md) before changing a control.
3. [Recover independently](architecture/optid-s3d-recovery-watchdog.md) when the daemon dies.
4. [Limit the set of writable targets](architecture/optid-s4d-sealed-capabilities.md) and [stop repeated failures](architecture/optid-s5d-circuit-breakers.md).
5. [Inject faults](research/0024-non-bare-metal-optid-validation-method.md) before making a hardware claim. Compare the [simulated evidence](../release/evidence/optid-simulated-evidence/) with the [physical test records](../release/evidence/host-bench/). Some records describe failed, skipped or incomplete tests.

## What remains open at the split

Thermal sensing needs independent physical verification. Runtime device power
management still needs verified per-device delays, completed integration checks
and hardware evidence. Storage, telemetry ownership, platform boundaries and
render-scaling research have parallel work available. Event-driven scheduling,
session context, additional display and GPU controls, and power limit promotion
remain gated by their dependencies. Check [current work](plans/current-work.md)
for changes since this snapshot. The [research gap register](research/0026-research-corpus-recheck.md)
(G1–G8: event reactor, resource pull, suspend quality, session-context security,
latency measurement, class provenance, compatibility-ABI freshness, `avg10`
reporting) records what research is still missing behind those packages, with
provisional conclusions and the conclusion check for the corpus.

All [25 research papers](research/), [29 numbered decisions](decisions/),
[6 safety and runtime design records](architecture/), [plans](plans/),
[original strategy](strategy/), [field findings](inbox/), [verification receipts](plans/optid-verification/)
and [public discussion archive](history/) are available locally. Use
`python3 tools/history.py "autosuspend"` to find the discussions that informed a change.
