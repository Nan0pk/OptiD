//! Decides, part by part: should it be asleep, was it, and what held it awake?
//!
//! A part is only called a loss when the kernel gives evidence for it. Where the
//! evidence is missing, the answer is "check" or "unknown".

use crate::sample::{Form, PciDevice, Sample, Sleep, UsbDevice};

/// Asleep for at least this share of the check counts as asleep.
const ASLEEP: f64 = 80.0;
/// The CPU must be this idle before light chip sleep means anything.
const IDLE_ENOUGH: f64 = 80.0;
/// Below this share, a chip or core is not really using its deepest sleep.
const BARELY: f64 = 10.0;
const HALF: f64 = 50.0;
/// More switched-off links than this are reported as one line.
const FEW_LINKS: usize = 3;

const OTHER_PCI: &str = "pci:held";

const NVIDIA: u32 = 0x10de;
const AMD: u32 = 0x1002;
const INTEL: u32 = 0x8086;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// It should have been asleep: nothing shows it in use, or a setting stops
    /// it sleeping between uses.
    Losing,
    /// Awake, but something may need it, or the evidence is incomplete.
    Check,
    /// Awake because it is in use.
    InUse,
    /// Asleep, or set up to sleep.
    Fine,
    /// This machine does not say.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Part {
    /// Stays the same across restarts, so two checks can be compared.
    pub id: String,
    pub name: String,
    pub verdict: Verdict,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asleep_percent: Option<f64>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub why: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub held_by: Vec<String>,
}

impl Part {
    fn new(id: impl Into<String>, name: impl Into<String>, verdict: Verdict) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            verdict,
            state: String::new(),
            asleep_percent: None,
            why: String::new(),
            held_by: Vec::new(),
        }
    }

    fn state(mut self, state: impl Into<String>) -> Self {
        self.state = state.into();
        self
    }

    fn why(mut self, why: impl Into<String>) -> Self {
        self.why = why.into();
        self
    }

    fn share(mut self, share: Option<f64>) -> Self {
        self.asleep_percent = share.map(|share| (share * 10.0).round() / 10.0);
        self
    }

    fn held_by(mut self, held_by: impl IntoIterator<Item = String>) -> Self {
        self.held_by.extend(held_by);
        self
    }
}

/// Share of the check that a CPU was busy, over all CPUs.
pub fn busy_percent(start: &Sample, end: &Sample) -> Option<f64> {
    let (before, after) = (start.cpu.as_ref()?, end.cpu.as_ref()?);
    let total = after.total.checked_sub(before.total).filter(|t| *t > 0)?;
    let busy = after.busy.checked_sub(before.busy)?;
    (busy <= total).then_some(busy as f64 * 100.0 / total as f64)
}

pub fn judge(start: &Sample, end: &Sample, seconds: f64) -> Vec<Part> {
    // The host decides how a guest's hardware sleeps.
    if matches!(end.machine.form, Form::VirtualMachine | Form::Container) {
        return Vec::new();
    }
    let idle = busy_percent(start, end).map(|busy| 100.0 - busy);
    let mut parts = Vec::new();
    parts.extend(graphics(start, end));
    parts.extend(hidden_graphics(end));
    parts.extend(network(start, end));
    parts.extend(sound(start, end));
    parts.extend(disks(end));
    parts.extend(usb(start, end));
    parts.extend(other_pci(start, end));
    parts.extend(screens(end));
    parts.extend(fans(end));
    parts.extend(suspend(end));
    parts.extend(cores(start, end, idle, seconds));
    let levels = chip_levels(start, end, seconds);
    let deep = share_of(start.chip_deep_us, end.chip_deep_us, seconds * 1e6)
        .or(levels.last().map(|(_, share)| *share));
    parts.extend(links(start, end, idle, deep));
    let chip = chip(start, end, idle, deep, &levels, &parts);
    parts.push(chip);
    parts.sort_by_key(|part| part.verdict);
    parts
}

fn share_of(before: Option<u64>, after: Option<u64>, whole: f64) -> Option<f64> {
    let slept = after?.checked_sub(before?)?;
    Some((slept as f64 * 100.0 / whole).min(100.0))
}

/// Share of the check a device spent asleep. Absent when the kernel does not
/// keep count for it.
fn asleep_share(before: &Sleep, after: &Sleep) -> Option<f64> {
    let awake = after.awake_ms?.checked_sub(before.awake_ms?)?;
    let asleep = after.asleep_ms?.checked_sub(before.asleep_ms?)?;
    let total = awake.saturating_add(asleep);
    if total == 0 {
        return None;
    }
    Some(asleep as f64 * 100.0 / total as f64)
}

/// A device the kernel keeps no count for is taken to be awake.
fn mostly_awake(share: Option<f64>) -> bool {
    share.map_or(true, |share| share < ASLEEP)
}

fn time_awake(share: Option<f64>) -> String {
    match share {
        Some(share) if share >= 99.5 => "asleep the whole time".to_owned(),
        Some(share) if share >= HALF => format!("asleep {share:.0}% of the time"),
        Some(share) if share >= 0.5 => format!("awake {:.0}% of the time", 100.0 - share),
        Some(_) => "awake the whole time".to_owned(),
        None => "sleep time unknown".to_owned(),
    }
}

fn not_allowed(sleep: &Sleep) -> Option<String> {
    if sleep.status.as_deref() == Some("unsupported") {
        return Some("its driver does not let it sleep".to_owned());
    }
    (sleep.control.as_deref() == Some("on"))
        .then(|| "Linux is not allowed to put it to sleep (power/control is 'on')".to_owned())
}

fn earlier<'a>(start: &'a Sample, device: &PciDevice) -> Option<&'a PciDevice> {
    start.pci.iter().find(|was| was.address == device.address)
}

fn pci_share(start: &Sample, device: &PciDevice) -> Option<f64> {
    asleep_share(&earlier(start, device)?.sleep, &device.sleep)
}

fn maker(vendor: u32) -> &'static str {
    match vendor {
        NVIDIA => "NVIDIA ",
        AMD | 0x1022 => "AMD ",
        INTEL => "Intel ",
        0x10ec => "Realtek ",
        0x14e4 => "Broadcom ",
        0x168c | 0x17cb => "Qualcomm ",
        0x14c3 => "MediaTek ",
        0x144d => "Samsung ",
        0x1c5c => "SK hynix ",
        0x15b7 => "SanDisk ",
        0x1344 => "Micron ",
        0x106b => "Apple ",
        _ => "",
    }
}

fn kind(device: &PciDevice) -> &'static str {
    match device.class >> 8 {
        _ if device.is_separate_card() => "graphics card",
        _ if device.is_graphics() => "built-in graphics",
        _ if device.is_wifi() => "Wi-Fi",
        0x0200 => "Ethernet",
        0x0108 => "SSD",
        0x0106 => "SATA controller",
        0x0401 | 0x0403 => "sound",
        0x0480 => "camera or image processor",
        0x0c03 => "USB controller",
        0x0805 | 0xff00 => "card reader",
        0x0c05 => "SMBus",
        0x0604 => "PCIe port",
        0x1180 => "sensor hub",
        _ => "device",
    }
}

fn describe(device: &PciDevice) -> String {
    format!(
        "{}{} ({})",
        maker(device.vendor),
        kind(device),
        device.address
    )
}

// ---------------------------------------------------------------- devices

fn graphics(start: &Sample, end: &Sample) -> Vec<Part> {
    let mut parts = Vec::new();
    for card in end.pci.iter().filter(|device| device.is_graphics()) {
        // Server management chips and emulated cards have nothing to save.
        if !matches!(card.vendor, NVIDIA | AMD | INTEL) {
            continue;
        }
        let part = |verdict| Part::new(format!("pci:{}", card.address), describe(card), verdict);
        let share = pci_share(start, card);
        let lights = |sample: &Sample| {
            let mut lit = sample.screens.iter().filter(|screen| {
                screen.lit == Some(true) && screen.device.as_ref() == Some(&card.address)
            });
            lit.next().map(|screen| screen.name.clone())
        };
        if let Some(screen) = lights(end).or_else(|| lights(start)) {
            parts.push(
                part(Verdict::InUse)
                    .state("awake")
                    .share(share)
                    .why(format!("it drives the screen on {screen}")),
            );
            continue;
        }
        let off = |device: &PciDevice| device.power_state.as_deref() == Some("D3cold");
        let asleep = share.is_some_and(|share| share >= ASLEEP);
        // PCI power_state is a snapshot. Only the runtime counters measure time.
        if off(card) && earlier(start, card).is_some_and(off) {
            let verdict = if asleep {
                Verdict::Fine
            } else {
                Verdict::Check
            };
            parts.push(
                part(verdict)
                    .state(format!("D3cold at both checks, {}", time_awake(share)))
                    .share(share),
            );
            continue;
        }
        if asleep && (off(card) || !card.is_separate_card()) {
            parts.push(part(Verdict::Fine).state(time_awake(share)).share(share));
            continue;
        }
        if asleep {
            let state = card.power_state.as_deref().unwrap_or("unknown state");
            parts.push(
                part(Verdict::Check)
                    .state(format!("asleep, but still has power ({state})"))
                    .share(share)
                    .why("only D3cold cuts its power")
                    .held_by(port_held(end, card))
                    .held_by(functions_held(start, end, card)),
            );
            continue;
        }
        let mut held_by: Vec<String> = card
            .nvidia_power_off
            .iter()
            .filter(|status| !status.starts_with("Enabled"))
            .map(|status| format!("NVIDIA's driver says switching off is '{status}'"))
            .collect();
        if card.driver.is_none() {
            held_by.push("no driver is loaded for it".to_owned());
        }
        held_by.extend(not_allowed(&card.sleep));
        held_by.extend(functions_held(start, end, card));
        let has_no_outputs = card.class >> 8 == 0x0302;
        let dark = |sample: &Sample| sample.outputs_dark(Some(&card.address));
        let (verdict, why) = if share.is_none() {
            (
                Verdict::Check,
                "Linux did not report enough sleep time counters",
            )
        } else if !card.is_separate_card() {
            (Verdict::Check, "the built-in graphics may still be in use")
        } else if has_no_outputs {
            (Verdict::Losing, "it has no screen outputs of its own")
        } else if dark(start) && dark(end) {
            (Verdict::Losing, "its screens were off at both checks")
        } else if end
            .screens
            .iter()
            .any(|s| s.device.as_ref() == Some(&card.address))
        {
            (
                Verdict::Check,
                "Linux did not report the state of every output at both checks",
            )
        } else {
            (
                Verdict::Check,
                "Linux does not list its outputs, so a screen could be using it",
            )
        };
        parts.push(
            part(verdict)
                .state(time_awake(share))
                .share(share)
                .why(why)
                .held_by(held_by),
        );
    }
    parts
}

fn hidden_graphics(end: &Sample) -> Option<Part> {
    let visible = end.pci.iter().any(PciDevice::is_separate_card);
    (end.graphics_hidden && !visible).then(|| {
        Part::new("graphics:hidden", "Separate graphics card", Verdict::Check)
            .state("switched off by the laptop's own setting, so Linux cannot see it")
            .why("nothing here shows whether it still has power")
    })
}

/// All functions of a card share one power switch, so one of them can keep the
/// whole card on.
fn functions_held(start: &Sample, end: &Sample, card: &PciDevice) -> Vec<String> {
    end.pci
        .iter()
        .filter(|other| other.is_same_card(card))
        .filter(|other| other.sleep.control.as_deref() == Some("on"))
        .filter(|other| mostly_awake(pci_share(start, other)))
        .map(|other| {
            format!(
                "its {} function ({}) is not allowed to sleep",
                kind(other),
                other.address
            )
        })
        .collect()
}

fn port_held(end: &Sample, card: &PciDevice) -> Option<String> {
    let address = card.port.as_ref()?;
    let port = end.pci.iter().find(|port| port.address == *address)?;
    (port.sleep.control.as_deref() == Some("on"))
        .then(|| format!("the PCIe port above it ({address}) is not allowed to sleep"))
}

fn network(start: &Sample, end: &Sample) -> Vec<Part> {
    let mut parts = Vec::new();
    for device in end.pci.iter().filter(|device| !device.ports.is_empty()) {
        let wifi = device.is_wifi();
        if !wifi && !device.is_ethernet() {
            continue;
        }
        let part =
            |verdict| Part::new(format!("pci:{}", device.address), describe(device), verdict);
        let share = pci_share(start, device);
        let used = device
            .ports
            .iter()
            .any(|port| port.linked || (wifi && port.up));
        if used {
            parts.push(
                part(Verdict::InUse)
                    .state(time_awake(share))
                    .share(share)
                    .why(if wifi {
                        "it is on"
                    } else {
                        "a cable is connected"
                    }),
            );
        } else if share.is_some_and(|share| share >= ASLEEP) {
            parts.push(part(Verdict::Fine).state(time_awake(share)).share(share));
        } else {
            parts.push(
                part(if wifi || share.is_none() {
                    Verdict::Check
                } else {
                    Verdict::Losing
                })
                .state(time_awake(share))
                .share(share)
                .why(if !device.ports.iter().any(|port| port.up) {
                    "it is switched off"
                } else {
                    "no cable is connected"
                })
                .held_by(not_allowed(&device.sleep)),
            );
        }
    }
    parts
}

fn sound(start: &Sample, end: &Sample) -> Vec<Part> {
    let mut parts = Vec::new();
    for chip in &end.sound {
        let Some(before) = start.sound.iter().find(|before| before.name == chip.name) else {
            continue;
        };
        let asleep = asleep_share(
            &Sleep {
                awake_ms: Some(before.on_ms),
                asleep_ms: Some(before.off_ms),
                ..Sleep::default()
            },
            &Sleep {
                awake_ms: Some(chip.on_ms),
                asleep_ms: Some(chip.off_ms),
                ..Sleep::default()
            },
        );
        let name = if chip.label.is_empty() {
            format!("Sound chip ({})", chip.name)
        } else {
            format!("Sound chip ({})", chip.label)
        };
        let part = |verdict| {
            Part::new(format!("sound:{}", chip.name), name.clone(), verdict)
                .state(time_awake(asleep))
                .share(asleep)
        };
        parts.push(if chip.playing || before.playing {
            part(Verdict::InUse).why("sound was playing or recording")
        } else if asleep.is_none() {
            part(Verdict::Check)
        } else if asleep.is_some_and(|share| share >= ASLEEP) {
            part(Verdict::Fine)
        } else {
            let off = end.sound_delay.as_deref() == Some("0");
            part(Verdict::Losing)
                .why("nothing was playing")
                .held_by(off.then(|| "sound power saving is off (power_save is 0)".to_owned()))
        });
    }
    parts
}

fn disks(end: &Sample) -> Vec<Part> {
    let mut parts = Vec::new();
    for link in &end.sata_links {
        let host = &link.host;
        let part =
            |verdict| Part::new(format!("sata:{host}"), format!("Disk link {host}"), verdict);
        parts.push(match link.policy.as_str() {
            _ if link.can_sleep == Some(false) => part(Verdict::Unknown)
                .state("cannot sleep")
                .why("the disk or its controller does not support it"),
            "max_performance" if link.can_sleep == Some(true) => part(Verdict::Losing)
                .state("never sleeps")
                .why("it could sleep between requests")
                .held_by(["its policy is 'max_performance'".to_owned()]),
            "max_performance" => part(Verdict::Check)
                .state("never sleeps")
                .why("this kernel does not say whether it could")
                .held_by(["its policy is 'max_performance'".to_owned()]),
            "keep_firmware_settings" => part(Verdict::Unknown)
                .state("left to the BIOS")
                .why("Linux does not say what the BIOS chose"),
            other => part(Verdict::Fine)
                .state("allowed to sleep")
                .why(format!("policy '{other}'; Linux does not count how often")),
        });
    }
    for (disk, limit) in &end.ssds {
        let part = |verdict| Part::new(format!("ssd:{disk}"), format!("SSD {disk}"), verdict);
        parts.push(match limit.as_deref() {
            Some("0") => part(Verdict::Losing)
                .state("not allowed to sleep")
                .why("it could sleep between requests")
                .held_by(["its allowed wake-up delay is 0".to_owned()]),
            Some(_) => part(Verdict::Fine)
                .state("allowed to sleep")
                .why("it decides by itself; Linux does not count how often"),
            None => part(Verdict::Check)
                .state("its own sleep is not in use")
                .why("either it has none, or Linux switched it off")
                .held_by(end.ssd_sleep_option_off.then(|| {
                    "the kernel option nvme_core.default_ps_max_latency_us is 0".to_owned()
                })),
        });
    }
    parts
}

fn usb(start: &Sample, end: &Sample) -> Option<Part> {
    let held: Vec<&UsbDevice> = end
        .usb
        .iter()
        .filter(|device| !device.input_or_hub)
        .filter(|device| device.sleep.control.as_deref() == Some("on"))
        .filter(|device| {
            let before = start.usb.iter().find(|before| before.name == device.name);
            let share = before.and_then(|before| asleep_share(&before.sleep, &device.sleep));
            mostly_awake(share)
        })
        .collect();
    group(
        "usb:held",
        "USB devices",
        held.iter()
            .map(|device| format!("{} ({})", device.label, device.name))
            .collect(),
    )
}

fn other_pci(start: &Sample, end: &Sample) -> Option<Part> {
    let held = end
        .pci
        .iter()
        .filter(|device| device.driver.is_some() && device.ports.is_empty())
        .filter(|device| !device.is_graphics() && device.class >> 16 != 0x06)
        // Functions of a graphics card are named with the card.
        .filter(|device| {
            !end.pci
                .iter()
                .any(|card| card.is_graphics() && card.is_same_card(device))
        })
        // An SSD sleeps through its own controller, not this way.
        .filter(|device| device.class >> 8 != 0x0108)
        .filter(|device| device.sleep.control.as_deref() == Some("on"))
        .filter(|device| mostly_awake(pci_share(start, device)))
        .map(describe)
        .collect();
    group(OTHER_PCI, "Other PCI devices", held)
}

fn group(id: &str, name: &str, held: Vec<String>) -> Option<Part> {
    let count = held.len();
    (count > 0).then(|| {
        Part::new(id, name, Verdict::Check)
            .state(format!("{count} awake and not allowed to sleep"))
            .why("Linux keeps these awake until a driver or setting allows sleep")
            .held_by(held)
    })
}

fn screens(end: &Sample) -> Vec<Part> {
    end.screens
        .iter()
        .filter(|screen| screen.lit == Some(true))
        .map(|screen| {
            let id = format!("screen:{}", screen.name);
            let name = if screen.built_in {
                format!("Built-in screen ({})", screen.name)
            } else {
                format!("Screen ({})", screen.name)
            };
            let state = match end.brightness_percent.filter(|_| screen.built_in) {
                Some(percent) => format!("lit, brightness {percent}%"),
                None => "lit".to_owned(),
            };
            if screen.built_in && end.lid_closed == Some(true) {
                Part::new(id, name, Verdict::Losing)
                    .state(state)
                    .why("the lid is closed")
            } else {
                Part::new(id, name, Verdict::InUse).state(state)
            }
        })
        .collect()
}

fn fans(end: &Sample) -> Option<Part> {
    let fastest = *end.fans.iter().max()?;
    let part = |verdict| Part::new("fans", "Fans", verdict);
    Some(if fastest == 0 {
        part(Verdict::Fine).state("stopped")
    } else {
        part(Verdict::InUse).state(format!("spinning, the fastest at {fastest} RPM"))
    })
}

fn suspend(end: &Sample) -> Option<Part> {
    let stats = end.suspend.as_ref().filter(|stats| stats.successes > 0)?;
    let part = |verdict| Part::new("suspend", "Last suspend", verdict);
    Some(if stats.last_hardware_sleep_us > 0 {
        part(Verdict::Fine).state("reached real hardware sleep")
    } else if stats.shallow_method && stats.counted {
        part(Verdict::Losing)
            .state("never reached real hardware sleep")
            .why("the hardware counted no deep sleep during the last suspend")
    } else {
        part(Verdict::Unknown).state("Linux does not count its real sleep here")
    })
}

// ---------------------------------------------------------------- the CPU

fn cores(start: &Sample, end: &Sample, idle: Option<f64>, seconds: f64) -> Option<Part> {
    let (before, after) = (&start.idle, &end.idle);
    if after.cpus == 0 {
        return Some(
            Part::new("cpu:cores", "CPU cores", Verdict::Unknown)
                .state("this machine does not report core sleep"),
        );
    }
    let name = after.deepest_name.as_deref().unwrap_or("the deepest state");
    let asleep = after.asleep_us.checked_sub(before.asleep_us)? as f64;
    let deepest = after.deepest_us.checked_sub(before.deepest_us)? as f64;
    let share = if asleep > 0.0 {
        Some(deepest * 100.0 / asleep)
    } else {
        None
    };
    let part = |verdict| Part::new("cpu:cores", "CPU cores", verdict).share(share);
    let shown = share.unwrap_or(0.0);
    let state = format!("{shown:.0}% of their idle time in {name}");
    if after.deepest_off_on > 0 {
        let by = if after.deepest_off_at_boot {
            "by the BIOS or a kernel option"
        } else {
            "by a program or setting"
        };
        return Some(part(Verdict::Losing).state(state).held_by([format!(
            "{name} is switched off on {} of {} CPUs {by}",
            after.deepest_off_on, after.cpus
        )]));
    }
    if idle.is_some_and(|idle| idle < IDLE_ENOUGH) {
        return Some(part(Verdict::InUse).state(state).why("the CPU was busy"));
    }
    // A limit longer than the deepest state needs to wake up stops nothing.
    let limit = end.latency.all_cpus_us.filter(|limit| {
        after
            .deepest_latency_us
            .map_or(shown < HALF, |latency| *limit < latency)
    });
    if let Some(limit) = limit {
        return Some(
            part(Verdict::Losing)
                .state(state)
                .held_by([format!("a program allows CPUs only {limit} µs to wake up")]),
        );
    }
    if end.latency.limited_cpus > 0 {
        return Some(part(Verdict::Check).state(state).held_by([format!(
            "{} CPUs have a wake-up time limit",
            end.latency.limited_cpus
        )]));
    }
    if shown >= HALF {
        return Some(part(Verdict::Fine).state(state));
    }
    let wakes = after.entries.checked_sub(before.entries)? as f64 / seconds;
    Some(
        part(Verdict::Check)
            .state(state)
            .why("they were mostly idle, but slept lightly")
            .held_by(
                std::iter::once(format!("{wakes:.0} wake-ups a second"))
                    .chain(busiest_interrupts(start, end, seconds)),
            ),
    )
}

fn busiest_interrupts(start: &Sample, end: &Sample, seconds: f64) -> Vec<String> {
    let mut rates: Vec<(f64, &str)> = end
        .interrupts
        .iter()
        .filter_map(|(name, after)| {
            let before = start.interrupts.get(name).copied().unwrap_or(0);
            Some((after.checked_sub(before)? as f64 / seconds, name.as_str()))
        })
        .filter(|(rate, _)| *rate >= 1.0)
        .collect();
    rates.sort_by(|left, right| right.0.total_cmp(&left.0));
    rates
        .into_iter()
        .take(3)
        .map(|(rate, name)| format!("{name}: {rate:.0} interrupts a second"))
        .collect()
}

fn links(start: &Sample, end: &Sample, idle: Option<f64>, deep: Option<f64>) -> Vec<Part> {
    let off: Vec<&PciDevice> = end
        .pci
        .iter()
        .filter(|device| device.link_sleep == Some(false))
        // The link of a sleeping device sleeps with it, whatever this says.
        .filter(|device| mostly_awake(pci_share(start, device)))
        .collect();
    let cause = match end.link_policy.as_deref() {
        Some("performance") => "the PCIe policy is 'performance'",
        Some("default") => "the BIOS or its driver left link sleep off",
        _ => "link sleep is switched off for this device",
    };
    let chip_stays_awake =
        idle.is_some_and(|idle| idle >= IDLE_ENOUGH) && deep.is_some_and(|deep| deep < BARELY);
    let verdict = if chip_stays_awake {
        Verdict::Losing
    } else {
        Verdict::Check
    };
    let why = "one link that never sleeps can keep the whole chip awake";
    if off.len() > FEW_LINKS {
        return vec![Part::new("link:many", "PCIe links", verdict)
            .state(format!("{} are not allowed to sleep", off.len()))
            .why(why)
            .held_by(
                std::iter::once(cause.to_owned()).chain(off.iter().map(|device| describe(device))),
            )];
    }
    off.iter()
        .map(|device| {
            Part::new(
                format!("link:{}", device.address),
                format!("PCIe link to {}", describe(device)),
                verdict,
            )
            .state("not allowed to sleep")
            .why(why)
            .held_by([cause.to_owned()])
        })
        .collect()
}

/// Share of the check that the chip spent in each sleep level.
fn chip_levels<'a>(start: &Sample, end: &'a Sample, seconds: f64) -> Vec<(&'a str, f64)> {
    let before = |level: &str| start.chip_levels.iter().find(|(name, _)| name == level);
    end.chip_levels
        .iter()
        .filter_map(|(level, after)| {
            let before = before(level).map(|(_, time)| *time);
            Some((
                level.as_str(),
                share_of(before, Some(*after), seconds * 1e6)?,
            ))
        })
        .collect()
}

fn levels_reached(levels: &[(&str, f64)]) -> Option<String> {
    let (deepest, _) = levels.last()?;
    let reached: Vec<String> = levels
        .iter()
        .filter(|(_, share)| *share >= 0.5)
        .map(|(level, share)| format!("{level} {share:.0}%"))
        .collect();
    Some(if reached.is_empty() {
        "it reached none of its sleep levels".to_owned()
    } else {
        let reached = reached.join(", ");
        format!("sleep levels reached: {reached} ({deepest} is the deepest)")
    })
}

fn chip(
    start: &Sample,
    end: &Sample,
    idle: Option<f64>,
    deep: Option<f64>,
    levels: &[(&str, f64)],
    parts: &[Part],
) -> Part {
    let part = |verdict| Part::new("cpu:chip", "Whole CPU chip", verdict).share(deep);
    let Some(share) = deep else {
        return part(Verdict::Unknown).state("Linux does not report its deep sleep here");
    };
    let state = format!("in deep sleep {share:.0}% of the time");
    if share >= BARELY {
        return part(Verdict::Fine).state(state);
    }
    if idle.is_some_and(|idle| idle < IDLE_ENOUGH) {
        return part(Verdict::InUse).state(state).why("the CPU was busy");
    }
    // Only the chip's own debug files can name the holder for certain, so
    // these are offered as suspects.
    let suspects = parts
        .iter()
        .filter(|part| part.verdict <= Verdict::Check && part.id != OTHER_PCI)
        .filter(|part| {
            let kind = part.id.split(':').next().unwrap_or_default();
            matches!(kind, "pci" | "link" | "cpu")
        })
        .take(3)
        .map(|part| format!("possibly {}", part.name));
    let (verdict, why) = if idle.is_none() {
        (Verdict::Check, "CPU activity could not be measured")
    } else if start.outputs_dark(None) && end.outputs_dark(None) {
        (
            Verdict::Losing,
            "the cores were idle and screens were off at both checks",
        )
    } else if start
        .screens
        .iter()
        .chain(&end.screens)
        .any(|screen| screen.lit == Some(true))
    {
        (
            Verdict::Check,
            "a lit screen can prevent deep sleep even when the cores are idle",
        )
    } else {
        (
            Verdict::Check,
            "the cores were idle but screen use is unknown",
        )
    };
    part(verdict)
        .state(state)
        .why(why)
        .held_by(levels_reached(levels))
        .held_by(suspects)
}
