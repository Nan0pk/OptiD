//! The last good state: what slept, and with which kernel, firmware and drivers.
//!
//! Many losses arrive with an update. A part that slept before and stopped is
//! stronger evidence than any rule about what should sleep.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::parts::{Part, Verdict};
use crate::sample::Sample;

const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Remembered {
    pub version: u32,
    pub model: Option<String>,
    pub kernel: Option<String>,
    pub firmware: Option<String>,
    pub drivers: BTreeMap<String, String>,
    pub parts: BTreeMap<String, Slept>,
    /// Whether each PCIe link was allowed to sleep, by device address.
    pub links: BTreeMap<String, bool>,
    /// Many systems save less while plugged in, so this can explain a change.
    pub plugged_in: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slept {
    pub name: String,
    pub state: String,
    pub was_fine: bool,
}

/// A part that used to sleep and is awake now.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Stopped {
    pub id: String,
    pub name: String,
    pub before: String,
    pub now: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Comparison {
    pub stopped: Vec<Stopped>,
    /// What is different since then, such as `kernel 7.2.15 → 7.3.1`.
    pub changed: Vec<String>,
}

impl Remembered {
    pub fn new(sample: &Sample, parts: &[Part]) -> Self {
        Self {
            version: VERSION,
            model: sample.machine.model.clone(),
            kernel: sample.machine.kernel.clone(),
            firmware: sample.machine.firmware.clone(),
            drivers: sample
                .pci
                .iter()
                .filter_map(|device| Some((device.driver.clone()?, device.driver_version.clone()?)))
                .collect(),
            parts: parts
                .iter()
                .map(|part| {
                    let slept = Slept {
                        name: part.name.clone(),
                        state: part.state.clone(),
                        was_fine: part.verdict == Verdict::Fine,
                    };
                    (part.id.clone(), slept)
                })
                .collect(),
            links: sample
                .pci
                .iter()
                .filter_map(|device| Some((device.address.clone(), device.link_sleep?)))
                .collect(),
            plugged_in: sample.on_outside_power(),
        }
    }

    /// `None` when the saved state came from a different machine.
    pub fn compare(&self, now: &Self, parts: &[Part]) -> Option<Comparison> {
        if self.model != now.model {
            return None;
        }
        let mut stopped: Vec<Stopped> = parts
            .iter()
            // An unreadable counter alone cannot show that a part stopped sleeping.
            .filter(|part| {
                part.verdict == Verdict::Losing
                    || (part.verdict == Verdict::Check && part.asleep_percent.is_some())
            })
            .filter_map(|part| {
                let before = self.parts.get(&part.id).filter(|before| before.was_fine)?;
                Some(Stopped {
                    id: part.id.clone(),
                    name: part.name.clone(),
                    before: before.state.clone(),
                    now: part.state.clone(),
                })
            })
            .collect();
        // Links are only listed as parts while they are off, so they are
        // compared one by one here.
        stopped.extend(
            now.links
                .iter()
                .filter(|(address, may_sleep)| {
                    !**may_sleep && self.links.get(*address) == Some(&true)
                })
                .map(|(address, _)| {
                    let id = format!("link:{address}");
                    let listed = parts.iter().find(|part| part.id == id);
                    Stopped {
                        name: listed.map_or_else(
                            || format!("PCIe link to {address}"),
                            |part| part.name.clone(),
                        ),
                        id,
                        before: "allowed to sleep".to_owned(),
                        now: "not allowed to sleep".to_owned(),
                    }
                }),
        );
        let mut changed = Vec::new();
        if self.plugged_in != now.plugged_in {
            let power = |plugged_in| {
                if plugged_in {
                    "plugged in"
                } else {
                    "on battery"
                }
            };
            changed.push(format!(
                "{} → {}",
                power(self.plugged_in),
                power(now.plugged_in)
            ));
        }
        let mut note = |what: &str, before: Option<&String>, after: Option<&String>| {
            if let (Some(before), Some(after)) = (before, after) {
                if before != after {
                    changed.push(format!("{what} {before} → {after}"));
                }
            }
        };
        note("kernel", self.kernel.as_ref(), now.kernel.as_ref());
        note("firmware", self.firmware.as_ref(), now.firmware.as_ref());
        for (driver, version) in &now.drivers {
            note(driver, self.drivers.get(driver), Some(version));
        }
        Some(Comparison { stopped, changed })
    }

    pub fn load(path: &Path) -> Result<Option<Self>, String> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
        };
        let saved: Self = serde_json::from_str(&text)
            .map_err(|error| format!("{} is damaged: {error}", path.display()))?;
        if saved.version != VERSION {
            return Err(format!(
                "{} was written by a different version of this program",
                path.display()
            ));
        }
        Ok(Some(saved))
    }

    /// Replaces the file in one step, so a crash cannot leave half of it.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let fail = |error: std::io::Error| format!("cannot save {}: {error}", path.display());
        let folder = path.parent().ok_or("the save path has no folder")?;
        fs::create_dir_all(folder).map_err(fail)?;
        let text = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        let partial = path.with_extension(format!("new-{}", std::process::id()));
        let written = fs::File::create(&partial).and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.write_all(b"\n")?;
            file.sync_all()
        });
        written
            .and_then(|()| fs::rename(&partial, path))
            .map_err(|error| {
                let _ = fs::remove_file(&partial);
                fail(error)
            })
    }
}

/// `$XDG_STATE_HOME/optid/losses.json`, or the usual place under your home.
pub fn default_path() -> Option<PathBuf> {
    let absolute = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let state = absolute("XDG_STATE_HOME")
        .or_else(|| absolute("HOME").map(|home| home.join(".local/state")))?;
    Some(state.join("optid/losses.json"))
}
