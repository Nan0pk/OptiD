# OptiD came from Rush Linux

On **15 December 2026**, OptiD became an independent project in
[Nan0pk/OptiD](https://github.com/Nan0pk/OptiD). Its job is to explain and
safely coordinate runtime policy on Linux. Rush can integrate that engine
with its kernel, system image and distribution defaults. Other Linux users
can inspect real device state, preview decisions and run simulations without
booting Rush. The owner requested the split so those users could participate
and the engine could be tested separately from the OS.

## How the design developed

| Period | Evidence and decision |
| --- | --- |
| 25 May 2026 | [Adaptive Linux began with optid and optctl](https://github.com/Nan0pk/OptiD/tree/dd06f13da5e1996c80f677d6e642fcce435c5bfe). The original [systemd description](https://github.com/Nan0pk/OptiD/blob/dd06f13da5e1996c80f677d6e642fcce435c5bfe/packaging/systemd/optid.service) called it an optimization daemon. [Dry-run became the default](https://github.com/Nan0pk/OptiD/commit/149cd015716af0065351a8e4a2ec492e74e4e18a) the same day. |
| May–June | [One policy owner](decisions/0004-adaptive-optid.md) avoids competing writers. [The D-Bus decision](decisions/0007-project-and-dbus-naming.md) settled the Rush name. The optimization research broadened to workload classification, measurement quality and per-device safety. |
| July | The [completion plan](../OPTID-COMPLETION-PLAN.md) separated implementation from verification. The [22 July amendment](architecture/optid-d2-amendment.md) superseded the permanent broker proposal. |
| August | Persistent transactions, recovery and watchdog ordering, sealed capabilities and circuit breakers became explicit engineering work. [A startup crash](inbox/2026-08-22-optid-startup-crash/) and [fault simulation](../release/evidence/optid-simulated-evidence/) show why recovery matters. |
| September onward | [Field repairs](inbox/2026-09-06-runtime-observability-field-repair.md), [thermal observations](../release/evidence/t1-thermal-proof/) and [runtime power management](../crates/optid/src/actuators/runtime_pm.rs) made unsupported hardware and incomplete evidence explicit. [Rush issue 507](https://github.com/Nan0pk/Rush-linux/issues/507) tracks the physical thermal check. |
| December | The [split commit](https://github.com/Nan0pk/OptiD/commit/29e4145d9c0dadc28b27b84d51b7855a47e9a862) joins the new repository's [initial commit](https://github.com/Nan0pk/OptiD/commit/68af34c4af63be3629ed5152153701c9d45b85bf) through its first parent and Rush through its second parent. |

## What was preserved

The source is [Nan0pk/Rush-linux at 5d73a3a](https://github.com/Nan0pk/Rush-linux/tree/5d73a3a9277a74694d3162b406aa662076b32adc).
All 1,630 commits reachable from that tip are actual Git ancestors. They
retain authors, dates, merge structure, object IDs and original trees, including
deleted files and OS work. That makes old proof receipts resolvable. A path
filter would have rewritten those IDs. Use a shallow clone for everyday use
or a normal full clone for provenance.

A separate [archive branch](https://github.com/Nan0pk/OptiD/tree/archive/rush-2026-12-15)
preserves the 275 additional commits reachable at the split through other
public branches, tags and pull request heads. Its synthetic archive commit
keeps the histories reachable. It has no role in selecting accepted code.
The [reference map](rush-refs.tsv) records 9 branch heads, 5 tags and 468
PR heads. Rush tags remain historical names and do not mark OptiD releases.
See [discussion records](history/) for searchable issue, PR and comment text.

From a full clone, replay the original research or inspect an abandoned proposal.

```bash
src=5d73a3a9277a74694d3162b406aa662076b32adc
git merge-base --is-ancestor "$src" HEAD
git log --follow -- crates/optid/src/main.rs
git show "$src:docs/SPEC-northstar.md"
git log "$src" --all-match --grep='thermal' -i --oneline
git fetch origin archive/rush-2026-12-15
git show "$(awk '$2=="refs/pull/435/head" {print $1}' docs/rush-refs.tsv)" --stat
git rev-list --count $(cut -f1 docs/rush-refs.tsv)
```

The last command counts 1,905 distinct source commits. The entire original
tree is [browsable inside OptiD](https://github.com/Nan0pk/OptiD/tree/5d73a3a9277a74694d3162b406aa662076b32adc),
including the original [agent rules](https://github.com/Nan0pk/OptiD/blob/5d73a3a9277a74694d3162b406aa662076b32adc/AGENTS.md),
OS-only documents and supporting scripts. Use that tree for historical links
to files absent in today's checkout. Unqualified PR, issue, action run and
release numbers in imported material belong to Nan0pk/Rush-linux. Old agent
instructions, build commands and release claims refer to their own date.

## What changes here

- This repository owns the standalone workspace, launcher and package staging.
  The split keeps the Rust daemon, client, Rushbench and policy data byte-for-byte
  from the baseline. The workspace drops TestOS and the OS collector, retains
  the locked dependencies and keeps the original 1.78 source baseline. The
  locked zbus graph requires a build toolchain of at least 1.87.
  The inherited 0.7.0-beta.4 version identifies the code baseline. No standalone
  release or performance certification was issued by this import.
- The process names and `io.rushlinux.Optid1` API remain compatible. The
  system service, proof mirrors and recipe inherited from Rush are retained
  where the tests and receipts expect them. The [standalone packager](../tools/stage-system.sh)
  deliberately excludes D-Bus auto-activation, boot assessment and network tuning.
- Rush's checkout is unchanged. It still builds its original copy. A future
  downstream switch should pin a tested OptiD release and verify Rush image
  and rollback behavior before dropping that copy. There is no two-way sync.

## Evidence boundary

Use the [live ledger](plans/optid-package-status.toml) and
[current work](plans/current-work.md) for development. Older selectors,
including the opening of the completion plan, describe previous states.
The 13 inherited verification receipts remain historical evidence.
The split grants no new approval for physical actuation.

```sh
python3 tools/validate-current-work.py
python3 tools/validate-optid-packages.py --base 5d73a3a9277a74694d3162b406aa662076b32adc
```

The second command checks the migration delta. For subsequent changes use the
actual PR base. The stricter audit, `python3 tools/validate-optid-packages.py`
without a base, flagged the same 11 packages on both sides at the split
(F1–F4, D0, S2D–S5D, C1 and I2). Their proof paths changed after the
original receipts. [ADR 0029](decisions/0029-impact-based-cold-verification-freshness.md)
explains independent impact review and conditions for re-verification.
The unscoped audit remains a blocking check in the thermal proof collector.
Do not treat a passing migration check as renewed hardware or safety evidence.
