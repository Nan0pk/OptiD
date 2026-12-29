use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::types::EnergyInfo;
use crate::utils::{battery_folders, get_sysfs_root, says};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnergySource {
    Battery(PathBuf),
    Rapl(PathBuf),
}

#[derive(Debug, Clone)]
pub struct EnergySample {
    pub time: Instant,
    /// The counter's total. Coulombs instead of joules when `volts` is set.
    pub joules: f64,
    /// Set only for a battery that counts charge.
    pub volts: Option<f64>,
    pub on_ac: Option<bool>,
}

impl EnergySource {
    /// Pick what to measure. `RUSHBENCH_ENERGY_SOURCE` decides if it is set to
    /// `battery` or `rapl`.
    pub fn detect() -> Result<Self, String> {
        if let Ok(mocked_type) = env::var("RUSHBENCH_MOCK_ENERGY_SOURCE") {
            match mocked_type.as_str() {
                "battery" => return Ok(EnergySource::Battery(PathBuf::from("/mock/battery"))),
                "rapl" => return Ok(EnergySource::Rapl(PathBuf::from("/mock/rapl"))),
                _ => return Err("no_energy_counter".to_string()),
            }
        }

        let rapl = get_sysfs_root().join("sys/class/powercap/intel-rapl:0/energy_uj");
        let readable_rapl = fs::read_to_string(&rapl)
            .is_ok()
            .then(|| EnergySource::Rapl(rapl.clone()));
        match env::var("RUSHBENCH_ENERGY_SOURCE").as_deref() {
            Ok("battery") => return Self::battery().ok_or("battery_not_available".to_string()),
            Ok("rapl") => return readable_rapl.ok_or("rapl_not_available".to_string()),
            Ok("auto") | Err(_) => {}
            Ok(other) => return Err(format!("unknown RUSHBENCH_ENERGY_SOURCE: {other}")),
        }

        // Unplugged, the battery covers the whole machine and RAPL only the CPU
        // chip. Plugged in, the battery shows how fast it charges.
        let found = if read_on_ac() == Some(false) {
            Self::battery().or(readable_rapl)
        } else {
            readable_rapl.or_else(Self::battery)
        };
        found
            // An unreadable RAPL still explains itself when it is sampled.
            .or_else(|| rapl.exists().then_some(EnergySource::Rapl(rapl)))
            .ok_or("no_energy_counter".to_string())
    }

    /// The machine's battery, whether it counts energy or charge.
    fn battery() -> Option<Self> {
        let mut folders = battery_folders();
        // With two batteries, only the one in use moves.
        folders.sort_by_key(|folder| !says(folder, "status", "Discharging"));
        folders
            .iter()
            .flat_map(|folder| ["energy_now", "charge_now"].map(|file| folder.join(file)))
            .find(|path| path.exists())
            .map(EnergySource::Battery)
    }

    pub fn sample(&self) -> io::Result<EnergySample> {
        let time = Instant::now();
        let on_ac = read_on_ac();

        if let Ok(mocked_joules) = env::var("RUSHBENCH_MOCK_ENERGY_JOULES") {
            let joules: f64 = mocked_joules.parse().unwrap_or(0.0);
            return Ok(EnergySample {
                time,
                joules,
                volts: None,
                on_ac,
            });
        }

        let (joules, volts) = match self {
            EnergySource::Battery(path) => {
                // Millionths of a watt-hour, or of an amp-hour.
                let total = read_number(path)? * 0.0036;
                let volts = path
                    .ends_with("charge_now")
                    .then(|| read_number(&path.with_file_name("voltage_now")))
                    .transpose()?;
                (total, volts.map(|microvolts| microvolts * 1e-6))
            }
            EnergySource::Rapl(path) => (read_number(path)? * 1e-6, None),
        };
        Ok(EnergySample {
            time,
            joules,
            volts,
            on_ac,
        })
    }
}

fn read_number(path: &Path) -> io::Result<f64> {
    let number: u64 = fs::read_to_string(path)?
        .trim()
        .parse()
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(number as f64)
}

/// Above this average draw, a battery-counter window is a reporting step rather
/// than a measurement. Overridable with `RUSHBENCH_MAX_PLAUSIBLE_WATTS` for
/// hardware that genuinely draws more.
pub fn implausible_power_ceiling_w() -> f64 {
    env::var("RUSHBENCH_MAX_PLAUSIBLE_WATTS")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|v: &f64| *v > 0.0)
        .unwrap_or(150.0)
}

pub fn calculate_window(
    source: &EnergySource,
    start: &EnergySample,
    end: &EnergySample,
) -> Result<EnergyInfo, String> {
    if start.on_ac != end.on_ac {
        return Err("ac_switch_mid_window".to_string());
    }
    let elapsed = end.time.duration_since(start.time).as_secs_f64();
    if elapsed <= 0.0 {
        return Err("zero_duration_window".to_string());
    }

    let mut delta_joules = match source {
        EnergySource::Battery(_) => {
            if end.joules > start.joules {
                return Err("counter_wrap".to_string());
            }
            start.joules - end.joules
        }
        EnergySource::Rapl(_) => {
            if end.joules < start.joules {
                return Err("counter_wrap".to_string());
            }
            end.joules - start.joules
        }
    };
    // The voltage drifts while the battery drains. Multiplying each total by its
    // own voltage would turn that drift into energy, so only the change counts.
    if let (Some(first), Some(last)) = (start.volts, end.volts) {
        delta_joules *= (first + last) / 2.0;
    }

    // A battery charge counter pinned at full reports no change at all, then
    // dumps the accumulated discharge into whichever later window it lands in.
    // On the HP Victus laptop slot a run started at 100% read 0.00 W for two
    // consecutive 60 s windows and then 188.40 W for the third — a figure the
    // machine cannot physically draw. Both are artifacts, and both must be
    // refused rather than averaged into a result.
    if matches!(source, EnergySource::Battery(_)) && start.on_ac != Some(true) {
        if delta_joules == 0.0 {
            return Err("battery_counter_did_not_move".to_string());
        }
        let implied_watts = delta_joules / elapsed;
        if implied_watts > implausible_power_ceiling_w() {
            return Err(format!(
                "counter_step_artifact: {implied_watts:.0} W exceeds the {:.0} W ceiling",
                implausible_power_ceiling_w()
            ));
        }
    }

    let avg_watts = delta_joules / elapsed;

    let counter_name = match source {
        EnergySource::Battery(path) => {
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            let parent = path
                .parent()
                .and_then(|p| p.file_name())
                .unwrap_or_default()
                .to_string_lossy();
            format!("{}/{}", parent, file)
        }
        EnergySource::Rapl(path) => {
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            let parent = path
                .parent()
                .and_then(|p| p.file_name())
                .unwrap_or_default()
                .to_string_lossy();
            format!("{}/{}", parent, file)
        }
    };

    Ok(EnergyInfo {
        window_joules: (delta_joules * 100.0).round() / 100.0,
        avg_watts: (avg_watts * 100.0).round() / 100.0,
        counter: counter_name,
    })
}

pub fn read_on_ac() -> Option<bool> {
    if let Ok(ac) = env::var("RUSHBENCH_MOCK_ON_AC") {
        if ac == "null" {
            return None;
        }
        return Some(ac == "true");
    }

    let sysfs_root = get_sysfs_root();
    let entries = fs::read_dir(sysfs_root.join("sys/class/power_supply")).ok()?;
    let mut saw_mains = false;
    let mut any_mains_online = false;

    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let kind = fs::read_to_string(path.join("type")).unwrap_or_default();
        if matches!(kind.trim(), "Mains" | "USB" | "USB_C" | "USB_PD") {
            saw_mains = true;
            if let Ok(online) = fs::read_to_string(path.join("online")) {
                if online.trim() == "1" {
                    any_mains_online = true;
                }
            }
        }
    }

    if saw_mains {
        Some(any_mains_online)
    } else {
        (!battery_folders().is_empty()).then_some(false)
    }
}
