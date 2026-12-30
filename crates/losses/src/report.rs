//! The finished answer, as text for people and JSON for programs.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::memory::Comparison;
use crate::parts::{Part, Verdict};
use crate::sample::{Answer, Form, Machine};
use crate::total::{NoTotal, Power, OWN_FIGURE};

pub const SCHEMA_VERSION: u32 = 1;
/// Above this, the machine was working rather than idling.
const BUSY: f64 = 20.0;
/// Seconds that let most battery gauges move often enough, and still end before a
/// desktop blanks its screen after five minutes.
const LONG: f64 = 240.0;

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Report {
    pub schema_version: u32,
    pub machine: Machine,
    pub seconds: f64,
    pub cpu_busy_percent: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub busiest_programs: Vec<Busy>,
    pub power: Power,
    pub parts: Vec<Part>,
    /// Present once a good state has been saved with `--remember`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since_last_good: Option<Comparison>,
    /// Which kinds of sensor answered. Names match
    /// `docs/research/0027-linux-power-sensors.toml`.
    pub sensors: BTreeMap<&'static str, Answer>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Busy {
    pub program: String,
    /// 100 means one CPU used fully.
    pub percent_of_one_cpu: f64,
}

impl Report {
    pub fn to_text(&self, everything: bool) -> String {
        let mut out = String::new();
        self.write_heading(&mut out);
        self.write_power(&mut out);
        if let Some(since) = &self.since_last_good {
            write_comparison(&mut out, since);
        }
        self.write_parts(&mut out, everything);
        self.write_gaps(&mut out, everything);
        out
    }

    fn write_heading(&self, out: &mut String) {
        let machine = &self.machine;
        let _ = write!(
            out,
            "{}, Linux {}, watched for {:.0} seconds",
            machine.model.as_deref().unwrap_or("This machine"),
            machine.kernel.as_deref().unwrap_or("(version unknown)"),
            self.seconds
        );
        if let Some(busy) = self.cpu_busy_percent {
            let _ = write!(out, ", CPU {busy:.0}% busy");
        }
        out.push('\n');
        let note = match machine.form {
            Form::VirtualMachine => Some(
                "This is a virtual machine. Its host controls the hardware, \
                 so run this on the host to find losses.",
            ),
            Form::Container => Some("This is a container. Run this outside it to find losses."),
            _ => None,
        };
        if let Some(note) = note {
            let _ = writeln!(out, "{note}");
        }
        if self.cpu_busy_percent.is_some_and(|busy| busy > BUSY) {
            let _ = writeln!(
                out,
                "The machine was working, so this is not an idle check. \
                 Close what you can and run it again."
            );
        }
        if !self.busiest_programs.is_empty() {
            let programs: Vec<String> = self
                .busiest_programs
                .iter()
                .map(|busy| format!("{} {:.0}%", busy.program, busy.percent_of_one_cpu))
                .collect();
            let _ = writeln!(
                out,
                "Busiest programs (100% is one CPU): {}",
                programs.join(", ")
            );
        }
    }

    fn write_power(&self, out: &mut String) {
        if matches!(self.machine.form, Form::VirtualMachine | Form::Container) {
            return;
        }
        out.push_str("\nPOWER\n");
        match (&self.power.total, self.power.no_total_because) {
            (Some(total), _) => {
                let error = total
                    .error_watts
                    .map_or_else(String::new, |error| format!(" ± {error:.1}"));
                let _ = writeln!(
                    out,
                    "  {:<28}{:.1}{error} W, from {}",
                    total.what, total.watts, total.source
                );
                if total.source == OWN_FIGURE && self.seconds < LONG {
                    out.push_str("    - for a counted figure, add --seconds 240\n");
                }
            }
            (None, Some(NoTotal::PluggedIn)) => {
                out.push_str("  Whole machine: unknown while plugged in. Unplug and run again.\n")
            }
            (None, Some(NoTotal::BatteryDidNotMove)) => out.push_str(
                "  Whole machine: the battery gauge did not move enough. Try --seconds 240.\n",
            ),
            (None, _) => {
                out.push_str(
                    "  No confirmed whole-machine reading. A wall meter can measure it.\n",
                );
            }
        }
        if self.sensors.get("rapl-package") == Some(&Answer::NeedsRoot) {
            let _ = writeln!(
                out,
                "  {:<28}needs root. Run this with sudo to split the total",
                "CPU chip"
            );
        }
        for part in &self.power.parts {
            let _ = writeln!(
                out,
                "  {:<28}{:.1} W, from {}",
                part.what, part.watts, part.source
            );
        }
        if let Some(watts) = self.power.unexplained_watts {
            let _ = writeln!(
                out,
                "  {:<28}{watts:.1} W: screen, RAM, SSD, Wi-Fi, fans, conversion losses \
                 and anything Linux cannot see",
                "Not measured separately"
            );
        } else if self.power.total.is_some() && !self.power.parts.is_empty() {
            out.push_str(
                "  No remainder calculated. The readings cover different times or disagree.\n",
            );
        }
    }

    fn write_parts(&self, out: &mut String, everything: bool) {
        let sections = [
            (Verdict::Losing, "SHOULD BE ASLEEP", true),
            (Verdict::Check, "WORTH CHECKING", true),
            (Verdict::InUse, "AWAKE BECAUSE IT IS IN USE", everything),
            (Verdict::Fine, "ASLEEP OR ALLOWED TO SLEEP", everything),
            (Verdict::Unknown, "THIS MACHINE DOES NOT SAY", everything),
        ];
        for (verdict, title, shown) in sections {
            let parts: Vec<&Part> = self
                .parts
                .iter()
                .filter(|part| part.verdict == verdict)
                .collect();
            if !shown || parts.is_empty() {
                continue;
            }
            let _ = writeln!(out, "\n{title}");
            for part in parts {
                write_part(out, part, everything);
            }
        }
        let losing = self
            .parts
            .iter()
            .any(|part| part.verdict == Verdict::Losing);
        if !losing && !self.parts.is_empty() {
            out.push_str(
                "\nFound no part that should have been asleep. \
                 That alone does not mean the power use is normal.\n",
            );
        }
        let hidden = self
            .parts
            .iter()
            .filter(|part| part.verdict > Verdict::Check)
            .count();
        if !everything && hidden > 0 {
            let _ = writeln!(
                out,
                "\n{hidden} other parts were in use, asleep or not reported. Add --all to see them."
            );
        }
    }

    fn write_gaps(&self, out: &mut String, everything: bool) {
        let named = |wanted: Answer| -> Vec<&str> {
            self.sensors
                .iter()
                .filter(|(_, answer)| **answer == wanted)
                .map(|(name, _)| *name)
                .collect()
        };
        let locked = named(Answer::NeedsRoot);
        if !locked.is_empty() {
            let _ = writeln!(
                out,
                "\nNot read, because only root may: {}",
                locked.join(", ")
            );
        }
        if everything {
            let missing = named(Answer::NotHere);
            if !missing.is_empty() {
                let _ = writeln!(out, "Not offered by this machine: {}", missing.join(", "));
            }
        }
    }
}

fn write_part(out: &mut String, part: &Part, everything: bool) {
    let _ = write!(out, "  {}: {}", part.name, part.state);
    if !part.why.is_empty() {
        let _ = write!(out, ". {}", sentence(&part.why));
    }
    out.push('\n');
    // A long list of names helps only when it was asked for.
    let most = if everything { usize::MAX } else { 4 };
    for holder in part.held_by.iter().take(most) {
        let _ = writeln!(out, "    - {holder}");
    }
    let more = part.held_by.len().saturating_sub(most);
    if more > 0 {
        let _ = writeln!(out, "    - and {more} more (--all lists them)");
    }
}

fn write_comparison(out: &mut String, since: &Comparison) {
    if since.stopped.is_empty() {
        out.push_str("\nNo confirmed loss of sleep since the saved good state.\n");
        return;
    }
    out.push_str("\nUSED TO SLEEP, AND STOPPED\n");
    for part in &since.stopped {
        let _ = writeln!(
            out,
            "  {}: {} (before: {})",
            part.name, part.now, part.before
        );
    }
    if !since.changed.is_empty() {
        let _ = writeln!(out, "  Changed since then: {}", since.changed.join(", "));
    }
}

fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}
