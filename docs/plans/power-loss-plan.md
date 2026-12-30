# Plan: turn the power-loss findings into OptiD

Status: proposal. Merging this file accepts the order below, not any claim of a
saving. Date: 2026-12-29.

Source: [0027 — How Linux can find where power is lost](../research/0027-linux-power-loss-accounting.md),
merged in Nan0pk/OptiD#4. That merge added knowledge, not behaviour. This plan
turns it into code in small steps, inside packages OptiD already has.

## The idea

**See, prove, fix, in that order.**

- **See** which parts should be asleep and are not, on any Linux machine.
- **Prove** what each one costs, in watts.
- **Fix** it, one kind of device at a time.

Two rules tie the steps together. OptiD changes a part only when the loss check
lists it. If the part still does not sleep afterwards, OptiD puts the old
setting back.

## The steps

| Step | What OptiD gains | Package | State |
|---|---|---|---|
| 1 | A check that names lost power on any Linux machine | I1 | First pull request |
| 2 | Four wrong readings put right | O1, benchmark tool | Next two pull requests |
| 3 | Answers confirmed on real machines | I1 | Needs machines |
| 4 | The cause named for certain, as root | I1 | After 3 |
| 5 | Watts for each loss | R1 | After 2 and 3 |
| 6 | Losses shown by the daemon, with a warning after a bad update | I1 | After 3 |
| 7 | Losses fixed | D1, then D4 and D2 | After 5, and each package's own gates |
| 8 | OptiD's own wake-ups removed | E1 | Before any claim of an idle saving |

### 1. See it

`./optid-run losses` watches the machine, then lists each part that should have
been asleep and what kept it awake. It gives the whole machine's watts where a
sensor exists, takes away what the CPU and graphics card account for, and prints
the rest as not measured. `--remember` saves a good state. Later checks then name
anything that stopped sleeping, and which kernel, firmware or driver changed.

It reads 35 of the 47 sensors in the [list](../research/0027-linux-power-sensors.toml).
No rule uses eight of those yet: they only go into recordings. `optid-observe`
reads 7. The check lives in [its own crate](../../crates/losses/), with no link to
the daemon and no code that changes a setting.

**Done when** an independent reviewer has checked it and it is merged.

### 2. Trust the readings

Section 5 of the paper found four problems. They are fixed in two groups:

- **Benchmark tool.** Find a battery by its type, not its name. Accept batteries
  that count charge. When unplugged, measure the battery, not only the CPU chip.
- **CPU wake-up limit.** `optid-observe` opens a file that no kernel checked
  provides, and the daemon reads the right one as text. Both should read four raw
  bytes from `/dev/cpu_dma_latency`. This reopens O1, because that part of it
  never worked.

**Done when** pretend Apple, Snapdragon, Chromebook and charge-counting machines
all give a battery figure, and a real limit is reported with its true value.

### 3. Check it on real machines

The rules come from reading the kernel, and real firmware can differ. Collect
[recordings](../../crates/losses/tests/recordings/README.md), each with an answer
its owner agrees with: an Intel laptop, an AMD laptop, a laptop with an NVIDIA
card, an Arm laptop, a desktop and a server.

The first physical run was on 30 December 2026: an HP Victus 16-r0xxx, Linux
7.3.11, as an ordinary user. By its battery's own figure it drew 22.1 W while
idle. Each part the check listed matched the machine's records, but it blamed
nothing and read like a clean result. That run is why the check now says when
power is not split, mentions a graphics card hidden by the laptop's own setting,
asks for a longer run when the battery gauge is slow, and shows root how deeply
the chip slept.

**Done when** each kind has one, and nothing listed as `SHOULD BE ASLEEP` turned
out to be in use. That is the one mistake this check must not make.

### 4. Name the cause for certain

Without root, the check can only say what is probably holding the chip awake. The
chip itself often knows. Run as root, the check already saves Intel's latency
table and blocker lists, AMD's list of busy blocks, Arm's power domains and the
firmware's power switches in the recording. Compare those from several machines,
then write the rules that name the holder.

For suspend, send people to
[amd-debug-tools](https://github.com/kernelorg-mirror/linux_kernel_git_superm1_amd-debug-tools)
(MIT licence). It already does that job on AMD and Intel.

**Done when** a machine with a known holder, such as a device whose link may not
sleep, gets that device named.

### 5. Price it

The honest price of a loss is the whole machine's power with the part awake,
minus its power with the part asleep, repeated in a balanced order. You switch
the part and OptiD only measures, so this changes no setting either.
`rushbench pair-plan` already prints the order. The missing piece takes the
recordings and gives the difference with its range.

**Done when** recordings with a made-up difference give that difference back, and
one real machine gives a cost whose range does not include zero.

### 6. Show it in the daemon

Run the same check from the daemon while the machine is idle. Show losses in
`optctl status`, remember the last good state without being asked, and say when a
part stops sleeping. This touches files that completed packages were proven with,
so it needs the independent review in
[ADR 0029](../decisions/0029-impact-based-cold-verification-freshness.md).

**Done when** a pretend update that leaves the graphics card on makes
`optctl status` name the card and what changed.

### 7. Fix it

Start with the largest losses found, through packages that exist:

| Loss | Package | Cost on the machines in the paper |
|---|---|---|
| Graphics card that nothing uses | D4, after D1 | About 10 W measured by one owner, 6–8 W reported by another |
| Disk link that stopped sleeping | D2 | About 4 W, reported |
| Devices and links that keep the chip awake | D1 | Not priced one by one; step 5 does that |

Every existing gate stays: verified hardware only, a journal, read-back, undo and
circuit breakers. D1 should take devices in order of whether they keep the chip
awake, not of their own watts. D2 should first check that link sleep works, and
add no new tuning.

**Done when** the package meets its own acceptance tests, the loss check shows the
part asleep after the change, and step 5 shows the saving on that machine.

### 8. Stop being a loss

OptiD wakes every two seconds. E1 replaces that with waiting for events. Finish it
before claiming that OptiD saves anything at idle.

## What each finding becomes

| Finding in 0027 | What OptiD does with it |
|---|---|
| Linux has no sensor for lost power | Step 1 works it out from the total, the split, sleep time and causes |
| Parts that never sleep cost more than settings do | Step 7 starts with devices, not power profiles |
| One awake part can hold the whole chip awake | Step 1 lists suspects, step 4 names the holder |
| CPU counters miss most of an idle laptop | Step 1 starts from the battery and prints what is not measured. Step 2 fixes the benchmark tool |
| Losses arrive with updates | `--remember` now, automatic in step 6 |
| Linux is cautious because some hardware breaks when it sleeps | The allowlist stays |
| Reading a sensor can wake hardware | Step 1 never wakes a sleeping device to read it, and reads only power while it waits |

## Testing on any system

| Way | What it proves | What it cannot prove |
|---|---|---|
| Pretend machines: Intel, AMD, NVIDIA, Snapdragon, Apple, desktop, server, virtual | The rules | That real files look like that |
| Real Linux kernels on emulated computers | The file formats and the rules | Watts and real sleep |
| Automatic runs on Intel/AMD and Arm, in several distributions | That one file starts and answers on all of them | Anything about hardware: those machines are virtual |
| A recording from a real machine, replayed elsewhere | What that machine really reports | A saving |
| On/off pairs on a real machine | A saving on that machine | A saving on another one |

[The guide](../USAGE.md#find-parts-that-should-be-asleep) has the commands.

## What stays the same

- **The ledger keeps its 30 packages.** 0027 asked for a new one. I1 already owns
  diagnostics, so the work goes there.
- **T1 to T3 keep their plan.** They act under load, so they make no idle claim.
- **Power profiles stay.** They are no longer counted as the main idle saving.

## When to stop

- Do not start step 6 while real machines are still blamed wrongly.
- Drop our check if PowerTOP or amd-debug-tools comes to cover normal idle, Arm
  machines and parts that stopped sleeping. OptiD should then read their answer.
