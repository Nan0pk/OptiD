# 0027 — How Linux can find where power is lost

Status: research proposal. Documentation and data only. This paper changes no
package status, authorizes no hardware write, and claims no saving for OptiD.
The build steps are in [the power-loss plan](../plans/power-loss-plan.md).

Date: 2026-12-29. Baseline: OptiD `main` at `70ca032d`. Kernel source read at
[`ec4bfec84a86`](https://github.com/torvalds/linux/tree/ec4bfec84a86f7dc056c3d44d7bf27e394e2c2d7),
28 December 2026, after v7.4.

Companion data: [0027-linux-power-sensors.toml](0027-linux-power-sensors.toml).
It lists 47 kernel interfaces, what each covers, who may read it, and whether
reading it can wake hardware.

Claims carry one of four labels. MEASURED means a physical meter or hardware
counter. ESTIMATED means a model. REPORTED means someone else's statement.
INFERRED means reasoning, mostly from kernel source.

## Question

How does Linux, on any hardware, work out where power is lost? What should OptiD
read, report and fix first as a result?

## Answer

Linux has no sensor for lost power. It has to be worked out from four kinds of
reading, in this order:

1. **Total.** Power leaving the battery or supply.
2. **Split.** Energy counters inside the CPU and GPU, plus rail sensors on some boards.
3. **Sleep.** How long each part spent in its low-power state.
4. **Cause.** What kept a part awake.

Whatever is left is unexplained and must be reported that way.

Sleep carries most of the information. In the kernel tree, about 960 driver
files turn on runtime power management, but only about 130 can report watts or
joules. Half of those are for server supplies and board regulators (INFERRED,
from a scan of the source). On almost any machine, Linux knows far more about
what is awake than about what it costs.

So the useful question for OptiD is not "how many watts does this part draw?" It
is "which part should be asleep and isn't, and what is holding it?" Watts come
last, from switching one thing off and measuring the total.

## 1. What each kind of machine can report

| Machine | Total | Split | Sleep | Names the cause | Per app |
|---|---|---|---|---|---|
| Intel laptop | Battery; `psys` on some | Chip, cores, built-in graphics (root) | Package states, platform residency | Latency table; block list from Lunar Lake; timed blockers on Nova Lake (7.2) | None |
| AMD laptop | Battery; firmware's system power on recent APUs | Socket, each core, graphics, NPU, without root | Core states; last suspend block by block | Mask of busy blocks | None |
| Snapdragon X laptop | Battery | None found | Power-domain states, per-block counters | Supplies, clocks and bus votes | None |
| Apple silicon | System, AC input and 3.8 V rail (6.19) | None found | Power-domain states; core idle driver still outside mainline | None found | None |
| Chromebook | Battery | Named rails where the controller offers them (after 7.4) | As its chip | As its chip | None |
| Desktop | Smart supply or wall meter only | CPU chip, graphics card | Package states | As Intel or AMD | None |
| Server | ACPI meter, supplies, board regulators | CPU chip, RAM, sockets | Package states | As its chip | Core energy per task group on recent Intel (7.0) |
| Arm board or phone | Battery on phones; rail chips where fitted | Rails, or a model | Power-domain states | Supplies, clocks and bus votes | Modelled only |

All rows are INFERRED from kernel source; the companion file gives the path for
each. Phoronix also REPORTED finding
[no power readings on Snapdragon X under Linux](https://www.phoronix.com/review/ubuntu-2604-snapdragon-x-elite/3)
in 2026.

Ordinary PCs report no watts for the screen, RAM, SSD, Wi-Fi or conversion
losses. Those can only be priced by an on/off test.

Three of these are new or little used:

- **AMD publishes watts per block without root.** The
  [`gpu_metrics`](https://github.com/torvalds/linux/blob/ec4bfec84a86f7dc056c3d44d7bf27e394e2c2d7/drivers/gpu/drm/amd/include/kgd_pp_interface.h#L1710)
  file has fields for the socket, every core, graphics, the NPU, a discrete GPU
  and the whole system. No independent check of its accuracy was found.
- **Nova Lake times its own blockers.** The
  [driver](https://github.com/torvalds/linux/blob/ec4bfec84a86f7dc056c3d44d7bf27e394e2c2d7/drivers/platform/x86/intel/pmc/nvl.c#L1443)
  exposes how long the display, graphics, NPU, camera and others each kept the
  chip awake.
- **Intel servers can meter a group of tasks.**
  [`core_energy`](https://github.com/torvalds/linux/blob/ec4bfec84a86f7dc056c3d44d7bf27e394e2c2d7/Documentation/filesystems/resctrl.rst)
  arrived in 7.0. It leaves out caches, memory and devices.

## 2. Where measured machines lost power

These come from different machines and different meters. Read the order, not the
exact watts, and do not average them.

| What was wrong | Cost | Machine | How it was found | Label |
|---|---|---|---|---|
| Unused graphics card and its port never switched off | About 10 W | [Toshiba L70-B, i7-4710HQ](https://forum.proxmox.com/threads/proxmox-ve-9-on-toshiba-haswell-laptop-20-w-%E2%86%92-4%E2%80%935-w-idle-report.186322/), kernel 7.0.14, Sept 2026 | Wall meter, `power_state` | MEASURED by its owner |
| The same, after a kernel update stopped NVIDIA's power-off | 6–8 W | [ThinkPad T1g Gen 8, RTX 5070](https://discussion.fedoraproject.org/t/kernel-7-3-x-keeps-dedicated-gpu-in-d0-state/209176), kernel 7.3, fixed by a driver update in Dec 2026 | `power_state` read D0, not D3cold | REPORTED |
| Built-in screen lit but unused | 4–5 W | Same Toshiba | Wall meter | MEASURED by its owner |
| SATA link sleep lost to a kernel regression | About 4 W | [Raptor Lake i5 desktop](https://phoronix.com/news/linux-6.19-ata-power-management), kernels after 6.14, fixed in 6.19 | User report to the maintainers | REPORTED |
| Chip never reached its deepest state, screen off | About 2 W of 2.5 W | [Snapdragon X1](https://lkml.iu.edu/hypermail/linux/kernel/2602.2/07307.html), against Windows, Feb 2026 | Domain `idle_states`: 0 ms in the deepest | REPORTED by a developer |
| Brightness at 100% instead of 40% | 1.8 W | [MacBook Air 2013](https://jamieede.com/posts/macbook-air-battery-performance-linux/), kernel 6.17, Aug 2026 | Battery | MEASURED by its owner |
| Apps and a 120 Hz screen kept the chip awake | 1.1 W of 1.7 W chip power | [HP OmniBook X Flip 16](https://github.com/testyfishy/hp-omnibook-flip16-power-tuning), kernel 7.0, Sept 2026 | RAPL, package states | MEASURED by its owner |
| A power-management processor had no driver | About 0.5 W, 20% of idle | [MacBook Pro 14, M1 Pro](https://asahilinux.org/2026/04/progress-report-7-0/), April 2026 | Driver work | REPORTED by Asahi Linux |
| Power profile on balanced, not power-saver | 0.2–0.5 W | [Framework 13, Ryzen 5 7640U](https://github.com/tlvince/framework-laptop-13-amd-7640u), kernels 6.6.8 and 6.9.0 | Battery | MEASURED by its owner |
| PPD's balanced profile, not TLP's power saver | 0.7 W | Same Framework, kernel 6.6.8 | Battery | MEASURED by its owner |
| `powertop --auto-tune` not applied | Under 0.2 W, or below noise | Same Framework; same MacBook Air | Battery | MEASURED by their owners |

Four patterns stand out:

- **Parts that never sleep cost more than settings do.** The four largest
  entries are a device, a screen or a link that stayed on. Profile and
  auto-tune changes sit at the bottom. The best case against this is TLP, whose
  full set of changes saved 0.7 W on one healthy laptop.
- **One awake part can hold the whole chip awake.** On the Toshiba, the chip's
  deepest state went from 0% to 49% of the time with Ethernet down. It reached
  69% with Ethernet up, once its PCIe link could sleep.
- **CPU counters miss most of an idle laptop.** At about 9 W at the wall, that
  Toshiba's CPU chip and RAM counters added up to 3.4 W. The other 5.6 W was
  invisible to them.
- **Losses arrive with updates.** The SATA and NVIDIA cases worked before. A
  machine cannot notice that unless something remembers how it used to behave.

On servers, the parts of the chip outside the cores take about
[41% of its power at idle and 17% under CPU load](https://lwn.net/Articles/1078696/)
(REPORTED in a talk at OSPM 2026).

## 3. Why Linux starts out losing power

The kernel's defaults are cautious, because some hardware breaks when it sleeps:

- **PCI devices start out forbidden to sleep.** The core calls
  [`pm_runtime_forbid`](https://github.com/torvalds/linux/blob/ec4bfec84a86f7dc056c3d44d7bf27e394e2c2d7/drivers/pci/pci.c#L3432)
  on each one. A driver or user space has to allow it (INFERRED).
- **USB devices do too, apart from hubs.** The
  [kernel's own guide](https://github.com/torvalds/linux/blob/ec4bfec84a86f7dc056c3d44d7bf27e394e2c2d7/Documentation/driver-api/usb/power-management.rst)
  says so (REPORTED).
- **PCIe links on a PC follow the BIOS** unless someone picks another policy.
  Machines described by device tree, mostly Arm,
  [start with link sleep on](https://github.com/torvalds/linux/blob/ec4bfec84a86f7dc056c3d44d7bf27e394e2c2d7/drivers/pci/pcie/aspm.c#L885-L891)
  (INFERRED).

This supports OptiD's allowlist. It also means looking has to come before
changing, on every machine.

Idle CPU savings can also disappear. On power-limited machines, energy saved by
idle cores [lets busy cores run faster](https://lwn.net/Articles/1077759/)
instead of lasting longer (REPORTED, Rafael Wysocki at OSPM 2026).

## 4. What existing tools already do, and miss

The source of 23 tools was searched for these interfaces, including PowerTOP,
turbostat, TLP, tuned, Kepler, Scaphandre and nvtop (INFERRED from the search).

**The closest match is
[amd-debug-tools](https://github.com/kernelorg-mirror/linux_kernel_git_superm1_amd-debug-tools/blob/f0b24b09df56dcb0242e58a587683cbada12aa8a/docs/platform-support.md)**
(MIT licence, read at its 30 November 2026 commit). Despite the name, it now
checks AMD and Intel laptops and NVIDIA's driver. It can log every suspend to a
database, knows 48 named causes of trouble, and warns when a suspend was under
90% real hardware sleep. On machines with one type of rail chip it also
[records watts per rail](https://github.com/kernelorg-mirror/linux_kernel_git_superm1_amd-debug-tools/blob/f0b24b09df56dcb0242e58a587683cbada12aa8a/docs/amd-power.md).

OptiD should reuse it for suspend, not rebuild it. It does not cover:

- **Normal idle and light use.** Its sleep checks run around a suspend.
- **Arm machines.**
- **Getting worse over time.** It keeps past suspends but never compares them.

Across all 23 tools:

- **None** reads Arm power domains, Qualcomm's sleep counters, Apple's power
  sensors, ACPI power switches or Nova Lake's blocker timers.
- **AMD's per-block watts** appear only in nvtop and CodeCarbon.
- **Blocker lists** are read only by S0ixSelftestTool and amd-debug-tools.
- **Time each device spent asleep** appears only in PowerTOP.
- **None was found** that reports a part which used to sleep and stopped.

Tools that read RAPL are not independent of each other. Agreement between them
confirms nothing.

## 5. What OptiD reads today

`optid-observe` reads at least part of 7 of the 47 interfaces: CPU idle states,
runtime power management, link policies, screen brightness and wakeup sources.
That covers much of step 3 and little of step 4. The gaps are:

- **No energy.** Only `rushbench` reads energy, and each run uses either the
  battery or the CPU chip, never both.
- **No proof that a GPU is off.** It reads `runtime_status` but not PCI
  `power_state`. Only D3cold means the supply was cut.
- **No cause.** It cannot say which block, device or program holds the chip awake.
- **No memory.** It cannot tell that something used to sleep and stopped.

### Problems found in current code

This paper changes no code; each of these needs its own fix.

| Where | What happens | Fix |
|---|---|---|
| `runtime_observability.rs`, `collect_pm_qos` | Opens `/sys/kernel/debug/pm_qos/cpu_latency_constraints`. No kernel checked provides it, so CPU latency requests always read as unsupported or denied | Open `/dev/cpu_dma_latency` read-only and read four raw bytes |
| `energy.rs`, battery search | Accepts only names starting `BAT` with an `energy_now` file. That misses Apple, Snapdragon X, Arm Chromebooks with `sbs-` batteries, and PCs that report charge | Match `type` = `Battery`, skip `scope` = `Device`, and accept `charge_now` |
| `energy.rs`, choice of source | Prefers RAPL whenever it can read it, which normally means as root. A laptop run then measures the CPU chip, not the machine, unless `RUSHBENCH_ENERGY_SOURCE=battery` is set | Prefer the battery when unplugged |
| `actuator.rs`, `read_cpu_latency` | Outside sealed mode, reads the latency device as text. The kernel returns four raw bytes, so read-back never matches | Read the bytes as an integer |

How each was checked:

- **First.** Reproduced on a Linux 6.18.44 virtual machine. With a real 50 µs
  request held open, the kernel reported 50. `optid-observe`, run as root with
  debugfs mounted, reported `status=unsupported`. A test in the same file calls
  the path "real kernel ABI", but none of 12 kernels from 3.19 to the baseline
  has it. Versions 4.0 to 5.6 had a `pm_qos` debug folder whose CPU file was
  called `cpu_dma_latency`. That folder is gone from 5.7 on.
- **Second.** Reproduced with fake battery folders. Only `BAT0` with
  `energy_now` was found. The Apple, Snapdragon, `sbs-` and `charge_now` cases
  all ended in `no_energy_counter`.
- **Third.** Read from the code. It is deliberate, and the override exists, but
  the default gives the wrong total on a laptop (INFERRED).
- **Fourth.** Reproduced on the same virtual machine with a small Rust program
  making the same call. Requests of 50 and 1000 both failed to match.

## 6. Proposal: a loss ledger

A read-only report with one row per part. Each row says whether the part should
be asleep now, how much of the time it was, what is holding it, and what it is
proven to cost. The cost stays blank until an on/off test fills it.

1. **Measure the total first, and refuse while charging.** Battery power then
   shows the charging rate. One owner read an "idle" 24.7 W that way. A desktop
   without a meter has no total: say so, and report only sleep and blockers.
2. **Report a missing sensor as `unsupported`, never as zero.** O1 already does.
3. **Read counters at the start and end of a window only.** Skip every entry
   marked `wakes = "yes"` in between.
4. **Name the holder** from the platform's blocker sensor, or say it is unknown.
5. **Take watts only from on/off pairs on the total.** Use no built-in
   constants. Android ships
   [deliberately wrong defaults](https://github.com/aosp-mirror/platform_frameworks_base/blob/1cdfff555f4a21f71ccc978290e2e212e2f8b168/core/res/res/xml/power_profile.xml#L22-L29)
   so that makers have to measure.
6. **Print the unexplained remainder** with its error range.
7. **Remember the last good ledger,** with kernel, driver and firmware versions.
   Report any part that used to sleep and stopped.

Item 7 is the part no tool was found doing. On the first boot of the new kernel
it should have named the NVIDIA card, whose `power_state` changed. The SATA loss
should have shown only as less deep chip sleep, without the cause (INFERRED).

30 of the 47 interfaces can be read without root on some hardware. That should
be the default tier, which keeps the independent user path unprivileged. Debug
files, raw counters and traces belong in a separate, explicit root command.

**How long to measure.** Take a gauge with 10 mWh steps that updates every
2 seconds. One 4-minute window can be wrong by up to 0.23 W at 10 W, and by
0.36 W at 25 W. Proving a 0.5 W difference takes about eight pairs of 5-minute
windows if the machine repeats to 0.3 W (ESTIMATED, by simulation).
`rushbench pair-plan` already prints a balanced order, but no benchmark run
follows it automatically.

## 7. What this means for the packages

This is a proposal. The [ledger](../plans/optid-package-status.toml) is unchanged.

| Package | What the evidence says | Proposal |
|---|---|---|
| New read-only package after O1 | No tool covers normal idle across vendors, or reports what stopped sleeping | Build first. Reuse amd-debug-tools for suspend |
| D4, discrete GPU | The largest losses found, 6–10 W. [0011](0011-dgpu-runtime-pm-and-mux.md) already called it the highest-leverage idle action | Ship its observe half early: flag a GPU in D0 with no users. The completion plan allows observation before writes |
| D1, runtime power management | One awake device can hold the chip awake | Keep. Rank devices by whether they block chip sleep, not by their own watts |
| E1, event reactor | OptiD itself wakes every 2 seconds by default | Finish before claiming any idle saving |
| D2, storage | The large SATA loss was a regression, not a missing setting | Check that link sleep works; add no new tuning |
| D3, X1, X2, display | Screens cost 2–5 W, but people notice brightness | Limit to unused screens and refresh rate when nothing moves |
| EPP and platform profile | 0.2–0.5 W at idle on a healthy laptop | Keep, but stop treating it as the main saving |
| T1–T3, thermal and power limits | They act under load | No idle claim |
| R1, telemetry | On an idle server read ten times a second, [raw registers added 1.64 W and powercap 1.44 W](https://arxiv.org/abs/2401.15985). perf and eBPF added nothing measurable (MEASURED, 2024) | Fix the four problems in section 5 first. Use perf, or powercap at window ends only. Drop the raw-register design; eBPF gains nothing over perf |

## 8. Corrections to earlier papers

Dated notes are added in place in each of these:

- **[0004](0004-telemetry-fidelity-rca-and-architecture.md)** says RAPL wraps
  about every 60 seconds at 65 W. With the 15.3 µJ unit it assumes, that is
  about 17 minutes. perf also extends the counter inside the kernel.
- **[0011](0011-dgpu-runtime-pm-and-mux.md)** checks NVIDIA idle power with
  RAPL's `gpu` domain. That domain is
  [the built-in graphics](https://github.com/torvalds/linux/blob/ec4bfec84a86f7dc056c3d44d7bf27e394e2c2d7/arch/x86/events/rapl.c#L34),
  so it says nothing about the NVIDIA card. Use `power_state` plus an on/off
  pair on total power.
- **[0018](0018-telemetry-runtime-state-observability.md)** says sysfs reads have
  no wake side effect. That holds for CPU idle counters.
  [PCI config and link-speed files](https://github.com/torvalds/linux/blob/ec4bfec84a86f7dc056c3d44d7bf27e394e2c2d7/drivers/pci/pci.c#L3066-L3086)
  and [SSD temperature](https://github.com/torvalds/linux/blob/ec4bfec84a86f7dc056c3d44d7bf27e394e2c2d7/drivers/nvme/host/hwmon.c#L62-L66)
  do reach the hardware. Its CPU latency path is the wrong one from section 5.

This paper narrows gap G3 in [0026](0026-research-corpus-recheck.md) (sleep and
suspend quality) by naming a tool to reuse. It does not close it.

## 9. Limits and open questions

- **Nothing was measured on hardware for this paper.** Every cost above is one
  report from one machine. No typical share per part can be drawn from them.
- **Sensor paths were matched to the kernel code that creates them,** not read on
  real machines. A given laptop's firmware may leave some out.
- **AMD's system power and Intel's `psys` are unproven on most laptops.** One
  study matched `psys` to a wall meter on three. Test: compare each with the
  battery through a load change.
- **The driver counts come from a pattern search,** so they are rounded.
- **Seen only as search extracts, so not relied on:** threads on the NVIDIA and
  Arch forums, and Ubuntu bug 2042385, where a Realtek Ethernet chip held a
  Raptor Lake laptop at a shallow state.
- **Not found:** any per-app power tool checked against an external meter on a
  laptop.
