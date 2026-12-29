# Research Index

Research records possibilities and evidence; it does not override an accepted
decision, the Northstar, or an active package plan. Read only the papers needed
for the question at hand.

## Current integrated disposition

For the full OS objective and the source-build question, start with
[0025 — OS goals and source-build reassessment](0025-os-goals-and-source-build-reassessment.md).
It is a candidate investigation with proposed experiments, not a new hardware
authorization or a replacement for the current Optid package selector.

Read [0021 — Integrated optid research disposition](0021-integrated-optid-research-disposition.md)
before using the broad WIP papers as implementation guidance. It records the
newer validated disposition of the staged optid research mission and identifies
which older research and proposed ADRs still require amendment. For platform
primitive implementation questions, also read
[0022 — Platform primitive disposition](0022-platform-primitives-disposition.md).
The executable repository-change sequence is
[`docs/plans/optid-research-integration-plan.md`](../plans/optid-research-integration-plan.md).

The synthesis is research, not an accepted decision: the Northstar, accepted ADRs,
current completion plan, current-work selector, and package ledger remain authoritative.

- [0001 — Apple power stack analysis](0001-apple-power-stack-analysis.md) — *idea inventory; superseded as guidance (0022, 0025)*
- [0002 — Rush Linux architecture review](0002-rush-linux-architecture-review.md) — *historical review; test gaps absorbed into the completion plan*
- [0003 — Unified power orchestrator](0003-unified-power-orchestrator-paper.md) — *framing essay; theses adopted as architecture*
- [0004 — Telemetry fidelity](0004-telemetry-fidelity-rca-and-architecture.md) — *RCA retained; zero-cost claims corrected (0021 §5); prototype quarantined (R1)*
- [0005 — Focus versus resource pull](0005-focus-vs-resource-pull.md) — *conclusion stands; detector/global-class details corrected (0021 §5)*
- [0006 — Hardware allowlist design](0006-hw-allowlist-db-design.md) — *implemented (allowlist.toml + build.rs); schema extended for C1/D1*
- [0007 — Display power](0007-display-panel-backlight-psr-vrr-dpms.md) — *corrected (0021 §5); partial (D3 planned)*
- [0008 — NVMe, PCIe, and SATA power](0008-nvme-apst-pcie-aspm-sata-alpm.md) — *corrected (0021 §5); APST implemented; domains separated*
- [0009 — Runtime PM autosuspend](0009-runtime-pm-autosuspend-policy.md) — *corrected design implemented (runtime_pm.rs); D1 evidence open*
- [0010 — PPD and GameMode compatibility](0010-ppd-gamemode-dbus-shim.md) — *shims exist but are not production-compatible (0021)*
- [0011 — dGPU runtime PM and MUX](0011-dgpu-runtime-pm-and-mux.md) — *corrected (0021 §5); D4 planned, no code*
- [0012 — DTPM powercap outer loop](0012-dtpm-powercap-outer-loop.md) — *design superseded (INT-006); T2 planned, no code*
- [0013 — Thermal and fan coupling](0013-thermal-fan-budget-coupling.md) — *corrections implemented (thermal.rs, ADR 0026); T1 hardware-gated*
- [0014 — `sched_ext` selection](0014-sched-ext-selector-per-workload-class.md) — *rejected/spec-blocked (0021, 0022; ADR 0015 unratified)*
- [0015 — zram and MGLRU](0015-zram-mglru-tuning-per-ram-tier.md) — *deferred to zram-generator; D5 planned*
- [0016 — mkosi snapshot pinning](0016-mkosi-ala-snapshot-pinning.md) — *corrected (0021 §5); release-engineering scope, outside OptiD*
- [0017 — UKI signing and Secure Boot](0017-uki-signing-secure-boot-enrollment.md) — *corrected (0021 §5); release-engineering scope, outside OptiD*
- [0018 — Runtime-state telemetry](0018-telemetry-runtime-state-observability.md) — *corrections implemented; O1 reopened for its CPU latency reading*
- [0019 — GPU scaling and ambient light](0019-gpu-upscaling-resolution-scaling-als.md) — *superseded by 0023; camera ALS rejected*
- [0020 — Third-pass technical-debt audit](0020-third-pass-tech-debt-audit.md) — *audit-of-audits; outcomes recorded 2026-12-15*
- [0021 — Integrated optid research disposition](0021-integrated-optid-research-disposition.md) — *governing disposition map*
- [0022 — Platform primitive disposition](0022-platform-primitives-disposition.md) — *governing; hardware-measured 2026-09-04*
- [0023 — Render scaling and ambient-light feasibility](0023-render-scaling-als-feasibility.md) — *governing disposition (R3)*
- [0024 — Non-bare-metal optid validation method](0024-non-bare-metal-optid-validation-method.md) — *governing evidence-class methodology (I2 basis)*
- [0025 — OS goals and source-build reassessment](0025-os-goals-and-source-build-reassessment.md) — *governing primary-source recheck*
- [0026 — Research corpus recheck and gap register](0026-research-corpus-recheck.md) — *2026-12-15 repairs, gaps G1–G8, conclusion check*
- [0027 — How Linux can find where power is lost](0027-linux-power-loss-accounting.md) — *proposal; all hardware types; corrects 0004, 0011 and 0018; [sensor list](0027-linux-power-sensors.toml); built through [this plan](../plans/power-loss-plan.md)*

New numbered papers must be linked here with their disposition. The Rush-era
`docmap.toml` registry and its machine checks are historical and are not part of
this workspace; the index is maintained by hand and checked in review.
