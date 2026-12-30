//! Watts: the whole machine first, then whatever parts have a real counter.

use crate::recording::Poll;
use crate::sample::{Sample, SUPPLIES};
use crate::tree::{Reading, Tree};

/// How often the battery and supply are read while waiting.
pub const POLL_SECONDS: f64 = 1.0;

const HWMON: &str = "/sys/class/hwmon";
const JOULES_PER_MICRO_HOUR: f64 = 3600.0 / 1e6;
/// No running computer draws less, so a smaller figure is a broken sensor.
const LEAST_WATTS: f64 = 0.1;
/// Used when the gauge moved too rarely to be timed.
pub const OWN_FIGURE: &str = "the battery's own power figure, which may be smoothed";

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Watts {
    pub what: String,
    pub watts: f64,
    /// The most this reading can be wrong by, when that can be worked out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_watts: Option<f64>,
    pub source: String,
}

/// Why there is no whole-machine figure. It is never reported as zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoTotal {
    PluggedIn,
    BatteryDidNotMove,
    NoSensor,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Power {
    pub total: Option<Watts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub no_total_because: Option<NoTotal>,
    pub parts: Vec<Watts>,
    /// Total minus the parts: screen, RAM, SSD, Wi-Fi, fans, conversion losses.
    pub unexplained_watts: Option<f64>,
}

/// The files worth reading every second. Batteries move in coarse steps, so
/// the moment of each step is what makes a short measurement usable.
pub fn paths_to_poll(tree: &Tree, start: &Sample) -> Vec<String> {
    let mut paths = Vec::new();
    for battery in start.batteries() {
        for file in [
            "energy_now",
            "charge_now",
            "voltage_now",
            "power_now",
            "current_now",
        ] {
            paths.push(format!("{SUPPLIES}/{}/{file}", battery.name));
        }
    }
    for entry in tree.list(HWMON) {
        let folder = format!("{HWMON}/{entry}");
        let chip = tree.text(&format!("{folder}/name")).unwrap_or_default();
        for file in tree.list(&folder) {
            let label = file
                .strip_prefix("power")
                .and_then(|rest| rest.split_once('_'))
                .and_then(|(number, _)| tree.text(&format!("{folder}/power{number}_label")));
            if whole_machine_sensor(&chip, &file, label.as_deref()).is_some() {
                paths.push(format!("{folder}/{file}"));
            }
        }
    }
    paths.retain(|path| matches!(tree.read(path), Reading::Value(_)));
    paths
}

/// Sensors known to cover everything the machine draws.
fn whole_machine_sensor(chip: &str, file: &str, label: Option<&str>) -> Option<&'static str> {
    match (chip, file, label) {
        ("macsmc_hwmon", _, Some("Total System Power")) if file.ends_with("_input") => {
            Some("Apple's power controller")
        }
        ("corsairpsu", _, Some("power total")) if file.ends_with("_input") => {
            Some("the power supply")
        }
        ("power_meter", "power1_average", _) => Some("the machine's power meter"),
        _ => None,
    }
}

pub fn measure(tree: &Tree, start: &Sample, end: &Sample, polls: &[Poll], seconds: f64) -> Power {
    let sensor = whole_machine(tree, polls);
    let plugged_in = start.on_outside_power() || end.on_outside_power();
    let has_battery = end.batteries().next().is_some();
    let (total, no_total_because) = if let Some(total) = sensor {
        (Some(total), None)
    } else if !has_battery {
        (None, Some(NoTotal::NoSensor))
    } else if plugged_in {
        // While charging, a battery reports how fast it fills.
        (None, Some(NoTotal::PluggedIn))
    } else {
        let total = batteries(end, polls, seconds);
        let because = total.is_none().then_some(NoTotal::BatteryDidNotMove);
        (total, because)
    };
    let parts = parts(start, end, seconds);
    let explained: f64 = parts.iter().map(|part| part.watts).sum();
    Power {
        unexplained_watts: total
            .as_ref()
            .filter(|_| !parts.is_empty())
            .map(|total| total.watts - explained),
        total,
        no_total_because,
        parts,
    }
}

fn series<'a>(polls: &'a [Poll], path: &'a str) -> impl Iterator<Item = (f64, f64)> + 'a {
    polls
        .iter()
        .filter(move |poll| poll.path == path)
        .filter_map(|poll| Some((poll.second, poll.value.parse::<f64>().ok()?)))
}

fn average(values: impl Iterator<Item = f64>) -> Option<f64> {
    let (count, sum) = values.fold((0_u32, 0.0), |(count, sum), value| (count + 1, sum + value));
    (count > 0).then(|| sum / f64::from(count))
}

fn whole_machine(tree: &Tree, polls: &[Poll]) -> Option<Watts> {
    let mut paths: Vec<&str> = polls
        .iter()
        .map(|poll| poll.path.as_str())
        .filter(|path| path.starts_with(HWMON))
        .collect();
    paths.sort_unstable();
    paths.dedup();
    let (mut watts, mut source) = (0.0, None);
    for path in paths {
        let (folder, file) = path.rsplit_once('/')?;
        let chip = tree.text(&format!("{folder}/name"))?;
        let channel = file.split('_').next()?;
        let label = tree.text(&format!("{folder}/{channel}_label"));
        if let Some(name) = whole_machine_sensor(&chip, file, label.as_deref()) {
            watts += average(series(polls, path).map(|(_, value)| value))? / 1e6;
            source = Some(name);
        }
    }
    source.map(|source| Watts {
        what: "Whole machine".to_owned(),
        watts,
        error_watts: None,
        source: source.to_owned(),
    })
}

fn batteries(end: &Sample, polls: &[Poll], seconds: f64) -> Option<Watts> {
    let mut watts = 0.0;
    let mut error = Some(0.0);
    let mut counted = 0;
    for battery in end.batteries().filter(|battery| battery.discharging) {
        let file = |name: &str| format!("{SUPPLIES}/{}/{name}", battery.name);
        let volts = average(series(polls, &file("voltage_now")).map(|(_, value)| value / 1e6));
        let gauge = by_steps(polls, &file("energy_now"), 1.0, seconds)
            .or_else(|| by_steps(polls, &file("charge_now"), volts?, seconds));
        if let Some((measured, wrong_by)) = gauge {
            watts += measured;
            error = error.map(|error| error + wrong_by);
        } else {
            // Too few steps to time. Fall back on the battery's own figure,
            // whose smoothing is unknown.
            let own = average(series(polls, &file("power_now")).map(|(_, value)| value.abs()))
                .map(|microwatts| microwatts / 1e6)
                .or_else(|| {
                    let amps =
                        average(series(polls, &file("current_now")).map(|(_, value)| value.abs()))?;
                    Some(amps / 1e6 * volts?)
                })
                .filter(|watts| *watts >= LEAST_WATTS)?;
            watts += own;
            error = None;
        }
        counted += 1;
    }
    (counted > 0).then(|| Watts {
        what: "Whole machine".to_owned(),
        watts,
        source: if error.is_some() {
            "the battery's energy counter"
        } else {
            OWN_FIGURE
        }
        .to_owned(),
        error_watts: error,
    })
}

/// Power from the first step the gauge took to the last one, and the most that
/// can be wrong: one gauge step, plus one poll at each end being late.
fn by_steps(polls: &[Poll], path: &str, volts: f64, seconds: f64) -> Option<(f64, f64)> {
    let mut steps: Vec<(f64, f64)> = Vec::new();
    let mut last = None;
    for (second, value) in series(polls, path) {
        if last.is_some_and(|last| last != value) {
            steps.push((second, value));
        }
        last = Some(value);
    }
    let ((first_at, first), (last_at, latest)) = (*steps.first()?, *steps.last()?);
    let span = last_at - first_at;
    if steps.len() < 3 || span < 0.4 * seconds {
        return None;
    }
    // Some gauges update only now and then, and jump several units at once. The
    // unit they count in is what every jump is a multiple of.
    let unit = steps
        .windows(2)
        .map(|pair| (pair[0].1 - pair[1].1).abs() as u64)
        .fold(0, common_factor);
    let joules = |micro_hours: f64| micro_hours * JOULES_PER_MICRO_HOUR * volts;
    let watts = joules(first - latest) / span;
    let error = (joules(unit as f64) + watts * POLL_SECONDS) / span;
    (watts > 0.0).then_some((watts, error))
}

fn common_factor(left: u64, right: u64) -> u64 {
    if right == 0 {
        left
    } else {
        common_factor(right, left % right)
    }
}

fn parts(start: &Sample, end: &Sample, seconds: f64) -> Vec<Watts> {
    let counted = |wanted: fn(&str) -> bool| {
        let mut watts = None;
        for after in end.counters.iter().filter(|counter| wanted(&counter.name)) {
            let before = start
                .counters
                .iter()
                .find(|before| before.zone == after.zone)?;
            let mut joules = after.joules - before.joules;
            if joules < 0.0 {
                joules += after.wraps_at_joules;
            }
            watts = Some(watts.unwrap_or(0.0) + joules / seconds);
        }
        // A running processor always uses energy, so no change means the
        // counter is stuck, not that the power is zero.
        watts.filter(|watts| *watts > 0.0)
    };
    let source = "the processor's energy counter".to_owned();
    let mut parts = Vec::new();
    let chip = counted(|name| name.starts_with("package"));
    if let Some(watts) = chip {
        parts.push(Watts {
            what: "CPU chip".to_owned(),
            watts,
            error_watts: None,
            source: source.clone(),
        });
    }
    if let Some(watts) = counted(|name| name == "dram") {
        parts.push(Watts {
            what: "RAM".to_owned(),
            watts,
            error_watts: None,
            source,
        });
    }
    for sensor in &end.sensors {
        let is_card = sensor
            .device
            .as_ref()
            .and_then(|address| end.pci.iter().find(|device| device.address == *address))
            .is_some_and(crate::sample::PciDevice::is_graphics);
        // On a combined chip this reading already includes the CPU.
        let repeats_chip = sensor.whole_processor && chip.is_some();
        if is_card && !repeats_chip {
            parts.push(Watts {
                what: if sensor.whole_processor {
                    "CPU chip with graphics".to_owned()
                } else {
                    "Graphics card".to_owned()
                },
                watts: sensor.watts,
                error_watts: None,
                source: "the graphics driver, at the end of the check".to_owned(),
            });
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn polls(path: &str, values: &[(f64, f64)]) -> Vec<Poll> {
        values
            .iter()
            .map(|(second, value)| Poll {
                second: *second,
                path: path.to_owned(),
                value: value.to_string(),
            })
            .collect()
    }

    /// A gauge that counts in 10 mWh steps, read once a second.
    fn gauge(watts: f64, seconds: u32, refresh: u32) -> Vec<Poll> {
        let readings: Vec<(f64, f64)> = (0..=seconds)
            .map(|second| {
                let seen_at = f64::from(second - second % refresh);
                let used = watts * seen_at / JOULES_PER_MICRO_HOUR;
                let step = 10_000.0;
                (
                    f64::from(second),
                    ((40_000_000.0 - used) / step).floor() * step,
                )
            })
            .collect();
        polls("e", &readings)
    }

    #[test]
    fn the_stated_error_covers_the_real_error() {
        for watts in [3.0, 5.5, 9.1, 12.0, 24.8, 61.3] {
            for refresh in [1, 2, 5, 20, 45] {
                for seconds in [30, 60, 300] {
                    let polls = gauge(watts, seconds, refresh);
                    let Some((measured, error)) = by_steps(&polls, "e", 1.0, f64::from(seconds))
                    else {
                        // It is only refused when the gauge moved too rarely.
                        let energy_steps = watts * f64::from(seconds) / 36.0;
                        let updates = f64::from(seconds / refresh);
                        assert!(energy_steps.min(updates) < 5.0, "{watts} W {seconds} s");
                        continue;
                    };
                    assert!(
                        (measured - watts).abs() <= error,
                        "{watts} W over {seconds} s, refresh {refresh}: got {measured} ± {error}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_five_minute_check_resolves_a_tenth_of_a_watt_or_so() {
        let (_, error) = by_steps(&gauge(10.0, 300, 2), "e", 1.0, 300.0).unwrap();
        assert!(error < 0.2, "{error}");
    }

    #[test]
    fn a_battery_that_counts_charge_is_converted_with_its_voltage() {
        // 1 A at 12 V for 100 seconds is 27,778 µAh, or 12 W.
        let readings: Vec<(f64, f64)> = (0..=100)
            .map(|second| (f64::from(second), 3_000_000.0 - f64::from(second) * 277.8))
            .collect();
        let (watts, _) = by_steps(&polls("c", &readings), "c", 12.0, 100.0).unwrap();
        assert!((watts - 12.0).abs() < 0.05, "{watts}");
    }

    #[test]
    fn a_filling_or_frozen_battery_gives_no_figure() {
        let filling: Vec<(f64, f64)> = (0..60).map(|s| (f64::from(s), f64::from(s))).collect();
        assert_eq!(by_steps(&polls("e", &filling), "e", 1.0, 60.0), None);
        let frozen: Vec<(f64, f64)> = (0..60).map(|s| (f64::from(s), 5.0)).collect();
        assert_eq!(by_steps(&polls("e", &frozen), "e", 1.0, 60.0), None);
    }
}
