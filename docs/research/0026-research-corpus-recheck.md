# 0026 — Research corpus recheck: provenance repairs, gap register, and conclusion check

Status: research recheck record. Documentation-level work only. This paper changes
no package status, authorizes no hardware write, and issues no release or
performance claim. Where it states code facts it names the file; where it states
history it names the archived PR.

Date: 2026-12-15. Baseline: OptiD `main` at `fd00e63` (post-split checkout).

## Question

After repairing the 25-paper corpus, does it still support OptiD's foundational
conclusions, and what research is missing before the planned packages can stand
on research-grade footing?

## 1. What was repaired (2026-12-15)

All corrections required by [0021 §5](0021-integrated-optid-research-disposition.md)
were applied to the named documents as dated banners and inline notes; in
addition:

| Defect | Repair |
|---|---|
| Dangling `Code:` pointers (0004, 0008, 0011–0017) | Each pointer now states shipped, partial, intended, quarantined, or Rush-side reality. |
| Stale `Status: WIP` on dispositioned papers (0001, 0004–0005, 0007–0019) | Correction banners name the governing disposition (0021/0022/0023/0025). |
| Undated founding trio (0001–0003) | Provenance recovered from the Rush PR archive: 0001 landed in PR #50 (2026-06-13), 0002 and 0003 in PR #51 (2026-06-13). Authorship is not recorded in the documents themselves. |
| Unsourced power-share numbers (0001) | Marked retired in place, per 0025. |
| `scx_lavd`-by-default assumption (0014) | Corrected in place: ADR 0015 is unratified; ledger `sched_ext = spec_blocked`. |
| Universal SATA default (0008 Decision C) | Corrected in place: unknown-deny governs; no universal depth default without wake-path evidence. |
| Unvalidated controller gains (0012 Decision A) | Corrected in place: target is temperature/headroom, not measured power (INT-006). |
| Audit findings without outcomes (0020) | Outcome note added: #1, #3, #16 remediated; #4, #5, #10, #11, #12 open. |
| Stale `docmap.toml` machine-check claim ([research/README.md](README.md)) | Corrected: that registry was Rush-era and is not part of this workspace. |

## 2. Provenance table (established from `docs/history/` archive)

| Paper | Landed | Archived PR |
|---|---|---|
| 0001 | 2026-06-13 | Rush #50 |
| 0002, 0003 | 2026-06-13 | Rush #51 |
| 0004 | 2026-06-17 | Rush #106 |
| 0005 | 2026-06-18 | Rush #108 |
| 0011, 0012, 0017 | 2026-06-18 | Rush #121, #122, #127 |
| 0006–0010, 0013–0016, 0018 | 2026-06-19 | Rush #134 |
| 0019 | 2026-06-19 | Rush #155 |
| 0020 | 2026-07-01 | Rush #235 |
| 0021 | 2026-07-27 | Rush #361 |
| 0022 | 2026-08-02 (updated 2026-09-04) | Rush #383 |
| 0023 | 2026-08-02 (updated 2026-08-03) | Rush #384 |
| 0024 | 2026-08-29 (updated 2026-08-30) | Rush #434 |
| 0025 | 2026-09-05 | Rush #456 |

## 3. Gap register

Eight gaps are missing from the corpus as dedicated research. Each entry
incorporates what the repository already establishes, states what is missing,
and gives a provisional conclusion. A provisional conclusion is research
guidance only; it grants no package authority.

### G1 — Event reactor design (package E1)

**Established.** PSI supports descriptor-scoped poll/epoll threshold triggers
(0022: "a stable event source, not another polling loop"); the current main loop
terminates through 100 ms sleeps and the foreground subscriber is event-less
(0025); the completion plan names PSI, config, context, power, timer, and
hotplug sources for E1.

**Missing.** Source-priority and coalescing semantics, starvation bounds when
sources fire together, re-arm behavior after a decision cycle, and a reactor
test methodology (how to prove "no permanent two-second scan" deterministically).

**Provisional.** A bounded multi-source reactor with per-source rate limits and
a documented priority order; prove it first in the I2 deterministic lane before
hardware. No existing conclusion depends on it: E1 is `planned`, and the safety
lanes deliberately do not require it.

### G2 — Resource-pull measurement methodology (package O2)

**Established.** Resource pull is the primary demand signal (0005, INT-007);
cgroup v2 exposes usage and per-cgroup pressure files; 0025 rules out
interpretations that PSI alone reveals intent.

**Missing.** The pull computation itself: windowing and decay, ranking across
cgroups, attribution when only system-wide PSI exists, and the boundary between
pull (demand) and class (policy dimension).

**Provisional.** Pull = measured usage and stall deltas over a declared window
per discovered cgroup v2 scope; unknown or unattributable demand stays
unranked rather than imputed. O2 is `planned`; nothing completed rests on it.

### G3 — Sleep and suspend quality (evaluation axis, no package)

**Established.** Wakeup-source observability shipped in O1 (0018);
runtime-PM/system-suspend interaction is specified (0009 §1.7); 0025 lists
battery/suspend behavior among the evaluation axes.

**Missing.** s2idle-versus-S3 selection policy, post-resume wake attribution,
and a drain-measurement method (instrumentation, duration, thermal settling).

**Provisional.** Observe-only until methods exist. This matches the standing
hardware bottleneck: the corpus must not predict suspend behavior it has not
measured. No conclusion changes; a future paper should own the method.

### G4 — Session-context security model (packages X1/X2)

**Established.** 0005's attribution contract (PID/cgroup validation, expiring
signals); the completion plan requires authenticated, per-seat, expiring
context; GameMode moves to the user bus with caller lifetime validation (0021).

**Missing.** A threat model for a compromised session-bus peer, the trust level
of sandbox/security-context metadata, and multi-seat semantics (0021 struck
global multi-seat focus but the replacement is unspecified).

**Provisional.** Treat focus/fullscreen/GameMode signals as untrusted hints
capable only of raising latency floors within existing contracts — never of
authorizing depth, writes, or class escalation beyond the policy table. X1/X2
are `planned`; until this paper exists, their design reviews must cite one.

### G5 — Latency measurement rig (C1 contract inputs)

**Established.** Unknown or stale latency denies sensitive writes (INT-005);
the allowlist carries `exit_latency_us` + `firmware_id` + `verified` fields that
only accept measured values; the completion plan requires measured wake latency
distinct from advertised state latency.

**Missing.** How to measure exit/wake latency physically (trace-based rigs,
stress-ng plus timer instrumentation, firmware counters), and an error model
for the measurement itself.

**Provisional.** Unknown-deny keeps safety correct while the rig is missing; the
gap blocks *promotion* of devices to verified depth states, not their
observation. C1 is `completed` on contract logic; its evidence pipeline needs
this before I3 promotions.

### G6 — Workload-class boundary provenance

**Established.** The Northstar defines per-class responsiveness floors;
`config/optid/policy.toml` carries threshold defaults; mixed-load-001 defines
campaign-level workloads.

**Missing.** An empirical basis for the classification thresholds (dwell timers,
load boundaries between `light`/`interactive`/`throughput`/`latency-critical`).
They are policy defaults, not measurements.

**Provisional.** Keep thresholds labeled as configurable policy defaults; no
safety or efficiency claim is attached to a class boundary, so this gap is
reporting hygiene rather than a correctness risk. A field-telemetry study (R1
salvage) is the natural home.

### G7 — Compatibility ABI freshness (shims, PPD/GameMode)

**Established.** 0010 transcribed the June-2026 PPD and GameMode interfaces;
0021 already records that upstream PPD moved (hold semantics) and the shims are
not production-compatible.

**Missing.** A current re-verification pass against upstream PPD and GameMode
sources, and a cadence for keeping compatibility ABIs fresh.

**Provisional.** Shims stay non-production (they are); the X2 package and a
separate PPD-compatibility change must each perform a fresh transcription
first. This gap is maintenance, and 0021's conclusion already accounts for it.

### G8 — `avg10` reporting tension (from 0004's own RCA)

**Established.** 0004 proved `avg10` flattens PSI signal; policy consumes
`avg10` values only as threshold triggers (`policy.rs` defaults); committed
benchmark reports still record `psi-*-avg10` as headline metrics.

**Missing.** A windowed/stall-based secondary metric (deltas of `total`, or
max-over-window) in the rushbench report schema.

**Provisional.** `avg10` remains acceptable as a coarse, labeled secondary
metric for paired campaigns, provided it is never the sole evidence for a
responsiveness claim (0021's benchmark disposition already demands paired,
exact-work comparisons). R1's parser extraction should add the windowed metric.
No conclusion changes.

## 4. Conclusion check — do the conclusions differ?

No material conclusion changes. Verified point by point:

1. **0001's power shares and Apple-controller claims** — retired by 0025 and now
   marked in place. Conclusions *did* change here, and the corpus records when:
   0025 (2026-09-05) is the change record. This recheck concurs.
2. **0012's measured-power tracking loop and 0014's sched_ext default** — were
   rejected at 0021 and remain rejected: the ledger agrees (`sched_ext =
   spec_blocked`, T2 `planned`), the code agrees (no powercap or sched modules),
   and ADR 0015 remains unratified.
3. **0021's dispositions, 0022's primitive gates, 0023's boundaries, 0024's
   evidence classes, 0025's reassessment** — none require amendment after the
   repairs. The corrections executed here were already *reflected* in code and
   ledger; what changed today is that the documents no longer lag the truth.
4. **Gaps G1–G8** sit entirely in planned-package, promotion-pipeline, or
   reporting territory. None of them touches a completed-package conclusion or a
   safety gate: every safety lane treats missing evidence as deny/observe, which
   is exactly what G3, G4, and G5 assume.
5. **Refinement, not change:** 0022's hardware measurements are single-platform
   (one laptop, Fedora 44, 2026-09-04). That caveat is already in the paper and
   is repeated here so no reader upgrades "measured once" to "generally true".

## 5. What this paper does not do

It does not advance a package, verify hardware, renew a receipt, accept a
decision, or predict a battery or performance result. G1–G8 remain open research
questions; provisional conclusions are proposals until an accepted package or
paper disposes of them.
