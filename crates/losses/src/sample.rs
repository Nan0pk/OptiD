//! What one machine reported at one moment, in plain types.
//!
//! Nothing here opens a file that can wake sleeping hardware while the check
//! runs. PCI `config` and `current_link_*` files, SSD temperature and GPU idle
//! counters are left alone. A graphics card's own power reading is taken once, at
//! the end, and only if the card is already awake. Root-only debug files that
//! name what blocks sleep come last of all.

use std::collections::BTreeMap;

use crate::tree::{Reading, Tree};

const PCI: &str = "/sys/bus/pci/devices";
const USB: &str = "/sys/bus/usb/devices";
const DRM: &str = "/sys/class/drm";
const CPUS: &str = "/sys/devices/system/cpu";
const LATENCY_DEVICE: &str = "/dev/cpu_dma_latency";
/// What `/dev/cpu_dma_latency` holds when nobody limits CPU sleep.
const NO_LATENCY_LIMIT_US: i64 = 2_000_000_000;

/// Whether each kind of sensor answered. Names match
/// `docs/research/0027-linux-power-sensors.toml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    NotHere,
    Failed,
    NeedsRoot,
    Read,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    Laptop,
    Desktop,
    Server,
    Board,
    VirtualMachine,
    Container,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Machine {
    pub model: Option<String>,
    pub form: Form,
    pub kernel: Option<String>,
    pub arch: Option<String>,
    pub firmware: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Supply {
    pub name: String,
    pub is_battery: bool,
    /// For a charger: whether it is delivering power.
    pub online: bool,
    pub discharging: bool,
}

#[derive(Clone, Debug)]
pub struct EnergyCounter {
    pub zone: String,
    pub name: String,
    pub joules: f64,
    pub wraps_at_joules: f64,
}

#[derive(Clone, Debug)]
pub struct PowerSensor {
    pub chip: String,
    pub label: String,
    pub watts: f64,
    /// The PCI device it belongs to, if any.
    pub device: Option<String>,
    /// True when the chip measures a processor with built-in graphics.
    pub whole_processor: bool,
}

#[derive(Clone, Debug, Default)]
pub struct CpuTimes {
    pub busy: u64,
    pub total: u64,
}

/// Idle time added up over every CPU.
#[derive(Clone, Debug, Default)]
pub struct CpuIdle {
    pub cpus: u32,
    pub asleep_us: u64,
    pub deepest_us: u64,
    pub entries: u64,
    pub deepest_name: Option<String>,
    /// How long the slowest CPU needs to wake from its deepest state.
    pub deepest_latency_us: Option<i64>,
    /// CPUs whose deepest state is switched off.
    pub deepest_off_on: u32,
    /// It was off from the start, so the BIOS or a kernel option did that.
    pub deepest_off_at_boot: bool,
}

#[derive(Clone, Debug)]
pub struct NetPort {
    pub name: String,
    pub up: bool,
    pub linked: bool,
    pub wireless: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Sleep {
    pub status: Option<String>,
    pub control: Option<String>,
    pub awake_ms: Option<u64>,
    pub asleep_ms: Option<u64>,
}

#[derive(Clone, Debug, Default)]
pub struct PciDevice {
    pub address: String,
    pub class: u32,
    pub vendor: u32,
    pub driver: Option<String>,
    pub driver_version: Option<String>,
    pub power_state: Option<String>,
    pub sleep: Sleep,
    /// `Some(false)`: the link could use L1 sleep, and it is switched off.
    /// Functions of one card share a link, so only the first one says.
    pub link_sleep: Option<bool>,
    pub ports: Vec<NetPort>,
    /// What NVIDIA's own driver says about switching the card off.
    pub nvidia_power_off: Option<String>,
    /// The PCIe port above it, if any.
    pub port: Option<String>,
    /// Graphics that share a chip with the CPU.
    pub shares_cpu_chip: bool,
}

#[derive(Clone, Debug)]
pub struct UsbDevice {
    pub name: String,
    pub sleep: Sleep,
    /// Keyboards, mice and hubs are left alone.
    pub input_or_hub: bool,
    pub label: String,
}

#[derive(Clone, Debug)]
pub struct Screen {
    pub name: String,
    pub device: Option<String>,
    /// None when the connector is present but its state is unreadable.
    pub lit: Option<bool>,
    pub built_in: bool,
}

#[derive(Clone, Debug)]
pub struct SoundChip {
    pub name: String,
    pub label: String,
    pub on_ms: u64,
    pub off_ms: u64,
    pub playing: bool,
}

#[derive(Clone, Debug, Default)]
pub struct LatencyLimit {
    /// Longest wake-up delay allowed for every CPU, in microseconds.
    pub all_cpus_us: Option<i64>,
    pub limited_cpus: u32,
}

#[derive(Clone, Debug)]
pub struct SataLink {
    pub host: String,
    pub policy: String,
    /// Absent on kernels too old to say.
    pub can_sleep: Option<bool>,
}

#[derive(Clone, Debug)]
pub struct Suspend {
    pub successes: u64,
    pub last_hardware_sleep_us: u64,
    /// Whether a driver here counts hardware sleep. Without one, zero means
    /// nothing.
    pub counted: bool,
    pub shallow_method: bool,
}

/// One full reading of the machine.
#[derive(Clone, Debug)]
pub struct Sample {
    pub answers: BTreeMap<&'static str, Answer>,
    pub machine: Machine,
    pub supplies: Vec<Supply>,
    pub counters: Vec<EnergyCounter>,
    pub sensors: Vec<PowerSensor>,
    pub cpu: Option<CpuTimes>,
    pub idle: CpuIdle,
    pub chip_deep_us: Option<u64>,
    pub platform_deep_us: Option<u64>,
    /// Microseconds the whole chip spent in each of its sleep levels, lightest
    /// first. Intel only, and only for root.
    pub chip_levels: Vec<(String, u64)>,
    pub latency: LatencyLimit,
    pub pci: Vec<PciDevice>,
    /// The laptop's own setting hides its separate graphics card from Linux.
    pub graphics_hidden: bool,
    /// Turns a minute of each fan in the case.
    pub fans: Vec<u64>,
    pub usb: Vec<UsbDevice>,
    pub screens: Vec<Screen>,
    pub brightness_percent: Option<u64>,
    pub lid_closed: Option<bool>,
    pub sata_links: Vec<SataLink>,
    /// Each SSD, with the longest wake-up delay it is allowed. The kernel hides
    /// that limit while it is not using the SSD's own sleep.
    pub ssds: Vec<(String, Option<String>)>,
    /// The kernel option that turns SSD sleep off for every SSD.
    pub ssd_sleep_option_off: bool,
    pub sound: Vec<SoundChip>,
    pub sound_delay: Option<String>,
    pub link_policy: Option<String>,
    pub interrupts: BTreeMap<String, u64>,
    pub suspend: Option<Suspend>,
}

/// Which end of the measuring window this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Start,
    End,
}

struct Reader<'a> {
    tree: &'a Tree,
    answers: BTreeMap<&'static str, Answer>,
}

impl Reader<'_> {
    fn read(&mut self, sensor: &'static str, path: &str) -> Reading {
        let reading = self.tree.read(path);
        self.note(sensor, &reading);
        reading
    }

    /// Several files can feed one sensor, so the best answer is kept.
    fn note(&mut self, sensor: &'static str, reading: &Reading) {
        let answer = match reading {
            Reading::Value(_) => Answer::Read,
            Reading::Denied => Answer::NeedsRoot,
            Reading::Failed(_) => Answer::Failed,
            Reading::Missing => Answer::NotHere,
        };
        let kept = self.answers.entry(sensor).or_insert(answer);
        *kept = (*kept).max(answer);
    }

    fn text(&mut self, sensor: &'static str, path: &str) -> Option<String> {
        self.read(sensor, path).text().map(str::to_owned)
    }

    fn number(&mut self, sensor: &'static str, path: &str) -> Option<u64> {
        self.read(sensor, path).text()?.parse().ok()
    }

    /// The debug folder is closed to everyone but root. A refusal there does not
    /// even say that the file exists, so it is not reported as locked.
    fn debug_text(&mut self, sensor: &'static str, file: &str) -> Option<String> {
        let reading = self.tree.read(&format!("/sys/kernel/debug/{file}"));
        if reading != Reading::Denied {
            self.note(sensor, &reading);
        }
        reading.text().map(str::to_owned)
    }
}

impl Sample {
    pub fn collect(tree: &Tree, when: When) -> Self {
        let mut reader = Reader {
            tree,
            answers: BTreeMap::new(),
        };
        let supplies = supplies(&mut reader);
        let has_battery = supplies.iter().any(|supply| supply.is_battery);
        let machine = machine(tree, has_battery);
        let (chip_deep_us, platform_deep_us) = chip_sleep(&mut reader);
        let (sound, sound_delay) = sound(&mut reader);
        let mut sample = Self {
            machine,
            supplies,
            counters: energy_counters(&mut reader),
            sensors: Vec::new(),
            cpu: cpu_times(tree),
            idle: cpu_idle(&mut reader),
            chip_deep_us,
            platform_deep_us,
            chip_levels: chip_levels(&mut reader),
            latency: latency_limit(&mut reader),
            pci: pci_devices(&mut reader),
            graphics_hidden: false,
            fans: Vec::new(),
            usb: usb_devices(&mut reader),
            screens: screens(&mut reader),
            brightness_percent: brightness(&mut reader),
            lid_closed: lid_closed(tree),
            sata_links: sata_links(&mut reader),
            ssds: ssds(&mut reader),
            ssd_sleep_option_off: tree
                .number("/sys/module/nvme_core/parameters/default_ps_max_latency_us")
                == Some(0),
            sound,
            sound_delay,
            link_policy: link_policy(&mut reader),
            interrupts: interrupts(&mut reader),
            suspend: suspend(&mut reader),
            answers: BTreeMap::new(),
        };
        if when == When::End {
            sample.sensors = power_sensors(&mut reader, &sample.pci);
            sample.graphics_hidden = graphics_hidden(tree);
            sample.fans = fans(tree);
            record_blockers(&mut reader);
        }
        sample.answers = reader.answers;
        sample
    }

    pub fn on_outside_power(&self) -> bool {
        self.supplies
            .iter()
            .any(|supply| !supply.is_battery && supply.online)
    }

    pub fn batteries(&self) -> impl Iterator<Item = &Supply> {
        self.supplies.iter().filter(|supply| supply.is_battery)
    }

    /// A missing connector list cannot establish that the display is off.
    /// An unmapped output could belong to any card.
    pub(crate) fn outputs_dark(&self, card: Option<&str>) -> bool {
        let mut found = false;
        for screen in &self.screens {
            let device = screen.device.as_deref();
            if card.is_some() && device.is_some() && device != card {
                continue;
            }
            if screen.lit != Some(false) {
                return false;
            }
            found |= card.is_none() || device == card;
        }
        found
    }
}

// ---------------------------------------------------------------- the machine

fn machine(tree: &Tree, has_battery: bool) -> Machine {
    let dmi = |name: &str| {
        tree.text(&format!("/sys/class/dmi/id/{name}"))
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty() && !text.contains("O.E.M."))
    };
    let (vendor, product) = (dmi("sys_vendor"), dmi("product_name"));
    let board = tree.text("/sys/firmware/devicetree/base/model");
    let kernel = tree.text("/proc/sys/kernel/osrelease");
    let model = match (&vendor, &product) {
        // "HP" + "HP Laptop 14" should not become "HP HP Laptop 14".
        (Some(vendor), Some(product)) if !product.starts_with(vendor.as_str()) => {
            Some(format!("{vendor} {product}"))
        }
        (_, Some(product)) => Some(product.clone()),
        _ => board.clone(),
    };
    let form = if in_container(tree) {
        Form::Container
    } else if in_virtual_machine(
        tree,
        vendor.as_deref(),
        product.as_deref(),
        kernel.as_deref(),
    ) {
        Form::VirtualMachine
    } else {
        // SMBIOS chassis types.
        match dmi("chassis_type").and_then(|kind| kind.parse::<u32>().ok()) {
            Some(8..=11 | 14 | 30..=32) => Form::Laptop,
            Some(3..=7 | 13 | 15 | 16 | 24 | 34..=36) => Form::Desktop,
            Some(17 | 23 | 25 | 28 | 29) => Form::Server,
            _ if has_battery => Form::Laptop,
            _ if board.is_some() => Form::Board,
            _ => Form::Unknown,
        }
    };
    let arch = tree.fact("arch", "/proc/version", |_| {
        Some(std::env::consts::ARCH.to_owned())
    });
    Machine {
        model,
        form,
        kernel,
        arch,
        firmware: dmi("bios_version"),
    }
}

fn in_container(tree: &Tree) -> bool {
    [
        "/.dockerenv",
        "/run/.containerenv",
        "/run/systemd/container",
    ]
    .iter()
    .any(|path| tree.read(path) != Reading::Missing)
}

fn in_virtual_machine(
    tree: &Tree,
    vendor: Option<&str>,
    product: Option<&str>,
    kernel: Option<&str>,
) -> bool {
    const HOSTS: [&str; 9] = [
        "qemu",
        "vmware",
        "innotek",
        "xen",
        "amazon ec2",
        "google compute engine",
        "virtual machine",
        "kvm",
        "parallels",
    ];
    let named = |text: Option<&str>| {
        text.is_some_and(|text| {
            let text = text.to_lowercase();
            HOSTS.iter().any(|host| text.contains(host))
        })
    };
    let flagged = tree.fact("hypervisor", "/proc/cpuinfo", |text| {
        text.lines()
            .find(|line| line.starts_with("flags"))?
            .split_whitespace()
            .any(|flag| flag == "hypervisor")
            .then(|| "yes".to_owned())
    });
    named(vendor)
        || named(product)
        || kernel.is_some_and(|kernel| kernel.to_lowercase().contains("microsoft"))
        || flagged.is_some()
}

// ---------------------------------------------------------------- total power

pub(crate) const SUPPLIES: &str = "/sys/class/power_supply";

fn supplies(reader: &mut Reader) -> Vec<Supply> {
    let mut found = Vec::new();
    for name in reader.tree.list(SUPPLIES) {
        let folder = format!("{SUPPLIES}/{name}");
        let Some(kind) = reader.tree.text(&format!("{folder}/type")) else {
            continue;
        };
        // A wireless mouse has a battery too. It says so through its scope.
        if reader.tree.text(&format!("{folder}/scope")).as_deref() == Some("Device") {
            continue;
        }
        let is_battery = kind == "Battery";
        if is_battery {
            let energy = reader.read("battery-energy", &format!("{folder}/energy_now"));
            if energy == Reading::Missing {
                reader.read("battery-energy", &format!("{folder}/charge_now"));
                reader.tree.read(&format!("{folder}/voltage_now"));
            }
            let power = reader.read("battery-power", &format!("{folder}/power_now"));
            if power == Reading::Missing {
                reader.read("battery-power", &format!("{folder}/current_now"));
            }
        }
        let status = is_battery
            .then(|| reader.tree.text(&format!("{folder}/status")))
            .flatten();
        found.push(Supply {
            is_battery,
            // The power supply ABI defines both fixed and programmable online states.
            online: !is_battery
                && matches!(reader.tree.number(&format!("{folder}/online")), Some(1 | 2)),
            discharging: status.as_deref() == Some("Discharging"),
            name,
        });
    }
    if !found.iter().any(|supply| supply.is_battery) {
        reader.note("battery-energy", &Reading::Missing);
        reader.note("battery-power", &Reading::Missing);
    }
    found
}

fn energy_counters(reader: &mut Reader) -> Vec<EnergyCounter> {
    const ROOT: &str = "/sys/class/powercap";
    let mut found = Vec::new();
    reader.note("rapl-package", &Reading::Missing);
    for zone in reader.tree.list(ROOT) {
        // `intel-rapl-mmio` repeats the package. AMD uses the same names.
        if !zone.starts_with("intel-rapl:") {
            continue;
        }
        let folder = format!("{ROOT}/{zone}");
        let Some(name) = reader.tree.text(&format!("{folder}/name")) else {
            continue;
        };
        let sensor = match name.as_str() {
            "psys" => "rapl-psys",
            _ if name.starts_with("package") => "rapl-package",
            _ => "rapl-parts",
        };
        let energy = reader.number(sensor, &format!("{folder}/energy_uj"));
        let range = reader.tree.number(&format!("{folder}/max_energy_range_uj"));
        if let (Some(energy), Some(range)) = (energy, range) {
            found.push(EnergyCounter {
                zone,
                name,
                joules: energy as f64 / 1e6,
                wraps_at_joules: range as f64 / 1e6,
            });
        }
    }
    found
}

fn power_sensors(reader: &mut Reader, pci: &[PciDevice]) -> Vec<PowerSensor> {
    const ROOT: &str = "/sys/class/hwmon";
    let mut found = Vec::new();
    for entry in reader.tree.list(ROOT) {
        let folder = format!("{ROOT}/{entry}");
        let files = reader.tree.list(&folder);
        let mut channels: BTreeMap<&str, &str> = BTreeMap::new();
        for file in &files {
            let channel = file
                .strip_suffix("_average")
                .or(file.strip_suffix("_input"));
            if let Some(channel) = channel.filter(|channel| is_numbered(channel, "power")) {
                // An average is steadier than an instant.
                if file.ends_with("_average") || !channels.contains_key(channel) {
                    channels.insert(channel, file);
                }
            }
        }
        if channels.is_empty() {
            continue;
        }
        let Some(chip) = reader.tree.text(&format!("{folder}/name")) else {
            continue;
        };
        let device = reader
            .tree
            .link(&format!("{folder}/device"))
            .and_then(|target| last_part(&target).map(str::to_owned))
            .filter(|device| is_pci_address(device));
        let card = device
            .as_ref()
            .and_then(|address| pci.iter().find(|device| device.address == *address));
        // Asking a sleeping card would wake it on some kernels.
        if card.is_some_and(|card| card.sleep.status.as_deref() == Some("suspended")) {
            continue;
        }
        let sensor = match chip.as_str() {
            "macsmc_hwmon" => "apple-smc-power",
            "power_meter" => "acpi-power-meter",
            "acpi_fan" => "acpi-fan-power",
            "amd_hsmp_hwmon" => "amd-hsmp",
            "scmi_sensors" => "scmi-power",
            _ if card.is_some_and(PciDevice::is_graphics) => "gpu-hwmon",
            _ if chip.starts_with("ina") => "rail-monitors",
            _ => "psu-and-pmbus",
        };
        for (channel, file) in channels {
            let Some(microwatts) = reader.number(sensor, &format!("{folder}/{file}")) else {
                continue;
            };
            found.push(PowerSensor {
                label: reader
                    .tree
                    .text(&format!("{folder}/{channel}_label"))
                    .unwrap_or_else(|| channel.to_owned()),
                watts: microwatts as f64 / 1e6,
                device: device.clone(),
                // The kernel offers this voltage only when CPU and graphics
                // share one chip, and then the reading covers both.
                whole_processor: chip == "amdgpu" && files.iter().any(|file| file == "in1_input"),
                chip: chip.clone(),
            });
        }
    }
    found
}

/// Fans on a graphics card are left out, because asking could wake the card.
fn fans(tree: &Tree) -> Vec<u64> {
    const ROOT: &str = "/sys/class/hwmon";
    let mut found = Vec::new();
    for entry in tree.list(ROOT) {
        let folder = format!("{ROOT}/{entry}");
        let device = tree.link(&format!("{folder}/device")).unwrap_or_default();
        if last_part(&device).is_some_and(is_pci_address) {
            continue;
        }
        found.extend(
            tree.list(&folder)
                .iter()
                .filter(|file| {
                    file.strip_suffix("_input")
                        .is_some_and(|channel| is_numbered(channel, "fan"))
                })
                .filter_map(|file| tree.number(&format!("{folder}/{file}"))),
        );
    }
    found
}

// ---------------------------------------------------------------- the CPU

fn cpu_times(tree: &Tree) -> Option<CpuTimes> {
    let line = tree.fact("cpu-times", "/proc/stat", |text| {
        text.lines().next()?.strip_prefix("cpu ").map(str::to_owned)
    })?;
    let fields: Vec<u64> = line
        .split_whitespace()
        .take(8)
        .map_while(|field| field.parse().ok())
        .collect();
    let total = add_up(fields.iter().copied());
    // Fields 4 and 5 are idle and waiting for a disk.
    let idle = add_up(fields.iter().skip(3).take(2).copied());
    (fields.len() >= 5).then_some(CpuTimes {
        busy: total - idle,
        total,
    })
}

fn cpu_idle(reader: &mut Reader) -> CpuIdle {
    let mut idle = CpuIdle::default();
    reader.note("cpuidle", &Reading::Missing);
    for cpu in cpu_names(reader.tree) {
        let folder = format!("{CPUS}/{cpu}/cpuidle");
        let mut states: Vec<(u32, String)> = reader
            .tree
            .list(&folder)
            .into_iter()
            .filter_map(|name| Some((name.strip_prefix("state")?.parse().ok()?, name)))
            .collect();
        states.sort_unstable();
        let Some(deepest) = states.last().map(|(number, _)| *number).filter(|n| *n > 0) else {
            continue;
        };
        idle.cpus += 1;
        for (number, state) in states {
            let state = format!("{folder}/{state}");
            let time = reader
                .number("cpuidle", &format!("{state}/time"))
                .unwrap_or(0);
            idle.asleep_us = idle.asleep_us.saturating_add(time);
            let entries = reader.number("cpuidle", &format!("{state}/usage"));
            idle.entries = idle.entries.saturating_add(entries.unwrap_or(0));
            if number == deepest {
                idle.deepest_us = idle.deepest_us.saturating_add(time);
                idle.deepest_name = reader.tree.text(&format!("{state}/name"));
                let latency = reader.tree.number(&format!("{state}/latency"));
                idle.deepest_latency_us = idle
                    .deepest_latency_us
                    .max(latency.and_then(|latency| latency.try_into().ok()));
                if reader.tree.number(&format!("{state}/disable")) == Some(1) {
                    idle.deepest_off_on += 1;
                    let default = reader.tree.text(&format!("{state}/default_status"));
                    idle.deepest_off_at_boot |= default.as_deref() == Some("disabled");
                }
            }
        }
    }
    idle
}

fn cpu_names(tree: &Tree) -> Vec<String> {
    let mut names = tree.list(CPUS);
    names.retain(|name| is_numbered(name, "cpu"));
    names
}

fn chip_sleep(reader: &mut Reader) -> (Option<u64>, Option<u64>) {
    let folder = format!("{CPUS}/cpuidle");
    let mut counter =
        |name: &str| reader.number("lpit-residency", &format!("{folder}/low_power_idle_{name}"));
    (counter("cpu_residency_us"), counter("system_residency_us"))
}

fn chip_levels(reader: &mut Reader) -> Vec<(String, u64)> {
    // "Package C10 : 123456"
    reader
        .debug_text("intel-package-states", "pmc_core/package_cstate_show")
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (level, time) = line.split_once(':')?;
            let level = level.trim().strip_prefix("Package ")?;
            Some((level.to_owned(), time.trim().parse().ok()?))
        })
        .collect()
}

/// What the hardware itself knows about who keeps it awake. No rule reads these
/// yet. They go into the recording, so that the answer can be worked out from it
/// until enough machines have been compared (step 4 of the power-loss plan).
fn record_blockers(reader: &mut Reader) {
    for (sensor, file) in [
        ("intel-latency-requests", "pmc_core/ltr_show"),
        (
            "intel-package-blockers",
            "pmc_core/pkgc_blocker_residency_show",
        ),
        ("intel-package-blockers", "pmc_core/pkgc_ltr_blocker_show"),
        ("intel-sleep-blockers", "pmc_core/s0ix_blocker"),
        ("amd-idle-mask", "amd_pmc/amd_pmc_idlemask"),
        ("amd-s0i3", "amd_pmc/s0ix_stats"),
        ("genpd-idle", "pm_genpd/pm_genpd_summary"),
        // These two wake the graphics, so they are the very last.
        ("panel-self-refresh", "dri/0/i915_edp_psr_status"),
        ("panel-self-refresh", "dri/0/i915_dmc_info"),
    ] {
        reader.debug_text(sensor, file);
    }
    const SWITCHES: &str = "/sys/bus/acpi/devices";
    reader.note("acpi-power-switch", &Reading::Missing);
    for switch in reader.tree.list(SWITCHES) {
        if switch.starts_with("LNXPOWER:") {
            let folder = format!("{SWITCHES}/{switch}");
            reader.read("acpi-power-switch", &format!("{folder}/resource_in_use"));
            reader.tree.read(&format!("{folder}/path"));
        }
    }
}

fn latency_limit(reader: &mut Reader) -> LatencyLimit {
    let device = reader.tree.read_raw_i32(LATENCY_DEVICE);
    reader.note("cpu-latency-requests", &device);
    let mut limit = LatencyLimit {
        all_cpus_us: device
            .text()
            .and_then(|text| text.parse().ok())
            .filter(|limit| *limit < NO_LATENCY_LIMIT_US),
        limited_cpus: 0,
    };
    for cpu in cpu_names(reader.tree) {
        let path = format!("{CPUS}/{cpu}/power/pm_qos_resume_latency_us");
        // "0" means no limit. "n/a" means no delay is allowed at all.
        let value = reader.text("cpu-latency-requests", &path);
        limit.limited_cpus += u32::from(value.is_some_and(|value| value != "0"));
    }
    limit
}

fn interrupts(reader: &mut Reader) -> BTreeMap<String, u64> {
    let mut counts = BTreeMap::new();
    let Some(text) = reader.text("interrupts", "/proc/interrupts") else {
        return counts;
    };
    let mut lines = text.lines();
    let cpus = lines
        .next()
        .map_or(0, |header| header.split_whitespace().count());
    for line in lines {
        let mut words = line.split_whitespace();
        let Some(id) = words.next().map(|id| id.trim_end_matches(':')) else {
            continue;
        };
        let rest: Vec<&str> = words.collect();
        let numbers = rest
            .iter()
            .take(cpus)
            .map_while(|word| word.parse::<u64>().ok())
            .collect::<Vec<_>>();
        let names = &rest[numbers.len()..];
        let name = if id.parse::<u32>().is_ok() {
            // "IR-PCI-MSI 1048576-edge nvme0q1": the user is named last.
            names
                .last()
                .map_or_else(String::new, |name| base_name(name))
        } else {
            names.join(" ")
        };
        if !name.is_empty() {
            let count = counts.entry(name).or_insert(0_u64);
            *count = add_up(numbers.into_iter().chain([*count]));
        }
    }
    counts
}

/// `iwlwifi:queue_3` and `nvme0q7` become `iwlwifi` and `nvme0`.
fn base_name(name: &str) -> String {
    let name = name.split(':').next().unwrap_or(name);
    match name.rsplit_once('q') {
        Some((base, queue)) if !base.is_empty() && is_number(queue) => base.to_owned(),
        _ => name.to_owned(),
    }
}

// ---------------------------------------------------------------- devices

fn sleep_of(reader: &mut Reader, folder: &str) -> Sleep {
    let times = "device-runtime-pm";
    Sleep {
        status: reader.text(times, &format!("{folder}/power/runtime_status")),
        awake_ms: reader.number(times, &format!("{folder}/power/runtime_active_time")),
        asleep_ms: reader.number(times, &format!("{folder}/power/runtime_suspended_time")),
        control: reader.text("runtime-pm-permission", &format!("{folder}/power/control")),
    }
}

impl PciDevice {
    pub fn is_graphics(&self) -> bool {
        self.class >> 16 == 0x03
    }

    /// A card of its own, which can lose its power without losing the CPU.
    pub fn is_separate_card(&self) -> bool {
        self.is_graphics() && self.port.is_some() && !self.shares_cpu_chip
    }

    /// Other functions of the same card, such as its sound output.
    pub fn is_same_card(&self, other: &Self) -> bool {
        let card = |address: &str| address.rsplit_once('.').map(|(card, _)| card.to_owned());
        self.address != other.address && card(&self.address) == card(&other.address)
    }

    pub fn is_ethernet(&self) -> bool {
        self.class >> 8 == 0x0200 && !self.ports.iter().any(|port| port.wireless)
    }

    pub fn is_wifi(&self) -> bool {
        self.class >> 8 == 0x0280 || self.ports.iter().any(|port| port.wireless)
    }
}

fn pci_devices(reader: &mut Reader) -> Vec<PciDevice> {
    reader.note("pci-power-state", &Reading::Missing);
    reader.note("pcie-link-sleep", &Reading::Missing);
    let mut found = Vec::new();
    for address in reader.tree.list(PCI) {
        let folder = format!("{PCI}/{address}");
        let hex = |reader: &Reader, name: &str| {
            let text = reader.tree.text(&format!("{folder}/{name}"))?;
            u32::from_str_radix(text.trim_start_matches("0x"), 16).ok()
        };
        let Some(class) = hex(reader, "class") else {
            continue;
        };
        let vendor = hex(reader, "vendor").unwrap_or(0);
        let driver = reader
            .tree
            .link(&format!("{folder}/driver"))
            .and_then(|target| last_part(&target).map(str::to_owned));
        let driver_version = driver
            .as_ref()
            .and_then(|driver| reader.tree.text(&format!("/sys/module/{driver}/version")));
        let nvidia = format!("/proc/driver/nvidia/gpus/{address}/power");
        let nvidia_power_off = (vendor == NVIDIA && class >> 16 == 0x03)
            .then(|| reader.tree.text(&nvidia))
            .flatten()
            .and_then(|text| {
                let line = text.lines().find(|line| line.starts_with("Runtime D3"))?;
                Some(line.split_once(':')?.1.trim().to_owned())
            });
        // The folder is a link into the device tree. Its second-last part is
        // the port above it, when there is one.
        let port = reader.tree.link(&folder).and_then(|target| {
            let parent = target.rsplit('/').nth(1)?;
            is_pci_address(parent).then(|| parent.to_owned())
        });
        let shares_link = found
            .iter()
            .any(|other: &PciDevice| port.is_some() && other.port == port);
        let link_sleep = (!shares_link)
            .then(|| reader.number("pcie-link-sleep", &format!("{folder}/link/l1_aspm")))
            .flatten()
            .map(|on| on == 1);
        // AMD puts its built-in graphics behind an internal port. Only chips
        // that include the CPU offer this voltage reading.
        let monitors = format!("{folder}/hwmon");
        let shares_cpu_chip = vendor == AMD
            && class >> 16 == 0x03
            && reader.tree.list(&monitors).iter().any(|monitor| {
                let files = reader.tree.list(&format!("{monitors}/{monitor}"));
                files.iter().any(|file| file == "in1_input")
            });
        found.push(PciDevice {
            class,
            vendor,
            driver,
            driver_version,
            power_state: reader.text("pci-power-state", &format!("{folder}/power_state")),
            sleep: sleep_of(reader, &folder),
            link_sleep,
            ports: net_ports(reader.tree, &folder),
            nvidia_power_off,
            port,
            shares_cpu_chip,
            address,
        });
    }
    found
}

const NVIDIA: u32 = 0x10de;
const AMD: u32 = 0x1002;

fn graphics_hidden(tree: &Tree) -> bool {
    // HP: 3 is "built-in graphics only". ASUS: 1 is "disabled", and its first
    // file replaces the second, which newer kernels complain about.
    [
        ("/sys/devices/platform/hp-wmi/gpu_mux_mode", "3"),
        (
            "/sys/class/firmware-attributes/asus-armoury/attributes/dgpu_disable/current_value",
            "1",
        ),
        ("/sys/devices/platform/asus-nb-wmi/dgpu_disable", "1"),
    ]
    .into_iter()
    .find_map(|(path, hidden)| Some(tree.text(path)? == hidden))
    .unwrap_or(false)
}

fn net_ports(tree: &Tree, device: &str) -> Vec<NetPort> {
    let folder = format!("{device}/net");
    tree.list(&folder)
        .into_iter()
        .map(|name| {
            let port = format!("{folder}/{name}");
            let flags = tree
                .text(&format!("{port}/flags"))
                .and_then(|flags| u32::from_str_radix(flags.trim_start_matches("0x"), 16).ok());
            NetPort {
                up: flags.is_some_and(|flags| flags & 1 == 1),
                // A port that is down answers this with an error, not "0".
                linked: tree.number(&format!("{port}/carrier")) == Some(1),
                wireless: tree.link(&format!("{port}/phy80211")).is_some(),
                name,
            }
        })
        .collect()
}

fn usb_devices(reader: &mut Reader) -> Vec<UsbDevice> {
    let mut found = Vec::new();
    let names = reader.tree.list(USB);
    for name in names.iter().filter(|name| !name.contains(':')) {
        let folder = format!("{USB}/{name}");
        let class = |path: String| reader.tree.text(&path);
        let device_class = class(format!("{folder}/bDeviceClass"));
        let interfaces: Vec<String> = names
            .iter()
            .filter(|other| {
                other
                    .strip_prefix(name.as_str())
                    .is_some_and(|rest| rest.starts_with(':'))
            })
            .filter_map(|other| class(format!("{USB}/{other}/bInterfaceClass")))
            .collect();
        let has = |wanted: &str| {
            device_class.as_deref() == Some(wanted) || interfaces.iter().any(|kind| kind == wanted)
        };
        let label = [
            ("0e", "camera"),
            ("e0", "Bluetooth or other radio"),
            ("08", "storage"),
            ("01", "sound device"),
            ("07", "printer"),
            ("0b", "card reader"),
        ]
        .into_iter()
        .find(|(kind, _)| has(kind))
        .map_or("device", |(_, label)| label)
        .to_owned();
        found.push(UsbDevice {
            input_or_hub: has("03") || has("09"),
            sleep: sleep_of(reader, &folder),
            label,
            name: name.clone(),
        });
    }
    found
}

fn screens(reader: &mut Reader) -> Vec<Screen> {
    let mut found = Vec::new();
    reader.note("screen-state", &Reading::Missing);
    for entry in reader.tree.list(DRM) {
        let Some((card, output)) = entry.split_once('-') else {
            continue;
        };
        if !is_numbered(card, "card") || output.starts_with("Writeback") {
            continue;
        }
        let device = reader
            .tree
            .link(&format!("{DRM}/{card}/device"))
            .and_then(|target| last_part(&target).map(str::to_owned));
        let folder = format!("{DRM}/{entry}");
        let enabled = reader.text("screen-state", &format!("{folder}/enabled"));
        let power = reader.text("screen-state", &format!("{folder}/dpms"));
        found.push(Screen {
            lit: match (enabled.as_deref(), power.as_deref()) {
                (Some("enabled"), Some("On")) => Some(true),
                (Some("disabled"), _) | (Some("enabled"), Some("Off" | "Standby" | "Suspend")) => {
                    Some(false)
                }
                _ => None,
            },
            built_in: ["eDP", "LVDS", "DSI"]
                .iter()
                .any(|kind| output.starts_with(kind)),
            name: output.to_owned(),
            device,
        });
    }
    found
}

fn brightness(reader: &mut Reader) -> Option<u64> {
    const ROOT: &str = "/sys/class/backlight";
    // `actual_brightness` can ask the hardware, so the set value is used.
    reader.tree.list(ROOT).iter().find_map(|panel| {
        let now = reader.tree.number(&format!("{ROOT}/{panel}/brightness"))?;
        let most = reader
            .tree
            .number(&format!("{ROOT}/{panel}/max_brightness"))
            .filter(|most| *most > 0)?;
        Some(now.saturating_mul(100) / most)
    })
}

fn lid_closed(tree: &Tree) -> Option<bool> {
    const ROOT: &str = "/proc/acpi/button/lid";
    tree.list(ROOT)
        .iter()
        .find_map(|lid| tree.text(&format!("{ROOT}/{lid}/state")))
        .map(|state| state.ends_with("closed"))
}

fn sata_links(reader: &mut Reader) -> Vec<SataLink> {
    const ROOT: &str = "/sys/class/scsi_host";
    reader.note("sata-link-sleep", &Reading::Missing);
    let mut found = Vec::new();
    for host in reader.tree.list(ROOT) {
        // A port with no disk is off whatever its policy says.
        let has_disk = reader
            .tree
            .list(&format!("{ROOT}/{host}/device"))
            .iter()
            .any(|name| name.starts_with("target"));
        let path = format!("{ROOT}/{host}/link_power_management_policy");
        if let Some(policy) = reader.text("sata-link-sleep", &path).filter(|_| has_disk) {
            let supported = format!("{ROOT}/{host}/link_power_management_supported");
            found.push(SataLink {
                can_sleep: reader.tree.number(&supported).map(|can| can == 1),
                host,
                policy,
            });
        }
    }
    found
}

fn ssds(reader: &mut Reader) -> Vec<(String, Option<String>)> {
    const ROOT: &str = "/sys/class/nvme";
    reader.note("nvme-sleep-limit", &Reading::Missing);
    let mut found = Vec::new();
    for disk in reader.tree.list(ROOT) {
        // A disk reached over a network sleeps in another machine.
        let connection = reader.tree.text(&format!("{ROOT}/{disk}/transport"));
        if connection.as_deref() != Some("pcie") {
            continue;
        }
        let path = format!("{ROOT}/{disk}/power/pm_qos_latency_tolerance_us");
        let limit = reader.text("nvme-sleep-limit", &path);
        found.push((disk, limit));
    }
    found
}

fn sound(reader: &mut Reader) -> (Vec<SoundChip>, Option<String>) {
    const ROOT: &str = "/sys/class/sound";
    reader.note("audio-codec-sleep", &Reading::Missing);
    let mut found = Vec::new();
    for name in reader.tree.list(ROOT) {
        let Some(card) = name
            .strip_prefix("hwC")
            .and_then(|rest| rest.split_once('D'))
            .map(|(card, _)| card)
            .filter(|card| is_number(card))
        else {
            continue;
        };
        let folder = format!("{ROOT}/{name}");
        let on = reader.number("audio-codec-sleep", &format!("{folder}/power_on_acct"));
        let off = reader.number("audio-codec-sleep", &format!("{folder}/power_off_acct"));
        let (Some(on_ms), Some(off_ms)) = (on, off) else {
            continue;
        };
        let words = |file: &str| reader.tree.text(&format!("{folder}/{file}"));
        found.push(SoundChip {
            label: [words("vendor_name"), words("chip_name")]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" "),
            playing: is_playing(reader.tree, card),
            on_ms,
            off_ms,
            name,
        });
    }
    let delay = (!found.is_empty())
        .then(|| {
            reader
                .tree
                .text("/sys/module/snd_hda_intel/parameters/power_save")
        })
        .flatten();
    (found, delay)
}

fn is_playing(tree: &Tree, card: &str) -> bool {
    let folder = format!("/proc/asound/card{card}");
    let streams = tree.list(&folder);
    streams
        .iter()
        .filter(|name| name.starts_with("pcm"))
        .any(|stream| {
            tree.list(&format!("{folder}/{stream}"))
                .iter()
                .filter(|name| name.starts_with("sub"))
                .filter_map(|sub| tree.text(&format!("{folder}/{stream}/{sub}/status")))
                .any(|status| !status.starts_with("closed"))
        })
}

fn link_policy(reader: &mut Reader) -> Option<String> {
    let text = reader.text("pcie-link-sleep", "/sys/module/pcie_aspm/parameters/policy")?;
    // "[default] performance powersave powersupersave"
    let chosen = text.split('[').nth(1)?.split(']').next()?;
    Some(chosen.to_owned())
}

fn suspend(reader: &mut Reader) -> Option<Suspend> {
    let folder = "/sys/power/suspend_stats";
    let last = reader.number("hw-sleep", &format!("{folder}/last_hw_sleep"))?;
    Some(Suspend {
        last_hardware_sleep_us: last,
        successes: reader.tree.number(&format!("{folder}/success"))?,
        counted: reader.tree.number(&format!("{folder}/max_hw_sleep")) > Some(0),
        shallow_method: reader
            .tree
            .text("/sys/power/mem_sleep")
            .is_some_and(|text| text.contains("[s2idle]")),
    })
}

// ---------------------------------------------------------------- names

/// Kernel counters are trusted, recordings are not.
fn add_up(numbers: impl Iterator<Item = u64>) -> u64 {
    numbers.fold(0, u64::saturating_add)
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn is_numbered(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix).is_some_and(is_number)
}

fn last_part(path: &str) -> Option<&str> {
    path.rsplit('/').find(|part| !part.is_empty())
}

/// `0000:01:00.0`
fn is_pci_address(name: &str) -> bool {
    let parts: Vec<&str> = name.split([':', '.']).collect();
    parts.len() == 4
        && parts[0].len() >= 4
        && parts[1].len() == 2
        && parts[2].len() == 2
        && parts
            .iter()
            .all(|part| part.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupt_rows_are_added_up_by_the_device_they_serve() {
        let mut moment = crate::tree::Moment::default();
        moment.file(
            "/proc/interrupts",
            "            CPU0       CPU1\n\
             \x20  1:          0          9  IR-IO-APIC    1-edge      i8042\n\
             \x20 130:         40          2  IR-PCI-MSIX-0000:01:00.0    1-edge      nvme0q1\n\
             \x20 131:          5          3  IR-PCI-MSIX-0000:01:00.0    2-edge      nvme0q2\n\
             \x20 140:          7          0  IR-PCI-MSIX-0000:00:14.3    1-edge      iwlwifi:queue_1\n\
             NMI:          1          1   Non-maskable interrupts\n\
             LOC:       1000       2000   Local timer interrupts\n\
             ERR:          0",
        );
        let tree = Tree::recorded(moment);
        let mut reader = Reader {
            tree: &tree,
            answers: BTreeMap::new(),
        };
        let counts = interrupts(&mut reader);
        assert_eq!(counts["nvme0"], 50);
        assert_eq!(counts["iwlwifi"], 7);
        assert_eq!(counts["i8042"], 9);
        assert_eq!(counts["Local timer interrupts"], 3000);
    }

    #[test]
    fn pci_addresses_are_recognised_and_other_folders_are_not() {
        assert!(is_pci_address("0000:01:00.0"));
        assert!(is_pci_address("10000:e1:00.0"));
        assert!(!is_pci_address("pci0000:00"));
        assert!(!is_pci_address("virtio3"));
        assert!(!is_pci_address("1-4.2"));
    }

    #[test]
    fn the_best_answer_for_a_sensor_wins() {
        let tree = Tree::recorded(crate::tree::Moment::default());
        let mut reader = Reader {
            tree: &tree,
            answers: BTreeMap::new(),
        };
        reader.note("x", &Reading::Denied);
        reader.note("x", &Reading::Missing);
        assert_eq!(reader.answers["x"], Answer::NeedsRoot);
        reader.note("x", &Reading::Value("1".to_owned()));
        reader.note("x", &Reading::Failed("errno 5".to_owned()));
        assert_eq!(reader.answers["x"], Answer::Read);
    }
}
