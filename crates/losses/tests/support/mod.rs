//! Builds pretend machines out of the files the kernel would show.
//!
//! These are hand-made, not captured. Every file name was matched to the kernel
//! line that creates it (see `docs/research/0027-linux-power-sensors.toml`), but
//! only a run on the real machine proves the values.

use optid_losses::parts::{Part, Verdict};
use optid_losses::recording::{Poll, Recording};
use optid_losses::report::Report;
use optid_losses::tree::Reading;

pub const PCI: &str = "/sys/bus/pci/devices";

pub struct Machine {
    recording: Recording,
}

impl Machine {
    pub fn new(kernel: &str) -> Self {
        let mut machine = Self {
            recording: Recording {
                seconds: 60.0,
                ..Recording::default()
            },
        };
        machine
            .file("/proc/sys/kernel/osrelease", kernel)
            .cpu_busy(3.0);
        machine
    }

    pub fn file(&mut self, path: &str, value: &str) -> &mut Self {
        self.counter(path, value, value)
    }

    /// A file whose value moves during the check.
    pub fn counter(&mut self, path: &str, start: &str, end: &str) -> &mut Self {
        self.recording.start.file(path, start);
        self.recording.end.file(path, end);
        self
    }

    pub fn reading(&mut self, path: &str, reading: &Reading) -> &mut Self {
        self.recording.start.reading(path, reading.clone());
        self.recording.end.reading(path, reading.clone());
        self
    }

    pub fn link(&mut self, path: &str, target: &str) -> &mut Self {
        self.recording.start.link(path, target);
        self.recording.end.link(path, target);
        self
    }

    pub fn model(&mut self, vendor: &str, product: &str, chassis: u32) -> &mut Self {
        self.file("/sys/class/dmi/id/sys_vendor", vendor)
            .file("/sys/class/dmi/id/product_name", product)
            .file("/sys/class/dmi/id/chassis_type", &chassis.to_string())
    }

    pub fn cpu_busy(&mut self, percent: f64) -> &mut Self {
        let busy = (percent * 100.0) as u64;
        self.counter(
            "fact:cpu-times",
            " 1000 0 1000 90000 0 0 0 0 0 0",
            &format!(
                " {} 0 1000 {} 0 0 0 0 0 0",
                1000 + busy,
                90000 + 10000 - busy
            ),
        )
    }

    /// Eight CPUs that spend their idle time in light and deepest sleep.
    pub fn cores(&mut self, deepest: &str, deep_percent: u64) -> &mut Self {
        for cpu in 0..8 {
            let folder = format!("/sys/devices/system/cpu/cpu{cpu}");
            let idle = 50_000_000;
            let deep = idle * deep_percent / 100;
            for (state, name, latency, slept) in [
                (0, "POLL", "0", 0),
                (1, "C1", "1", idle - deep),
                (2, deepest, "600", deep),
            ] {
                let state = format!("{folder}/cpuidle/state{state}");
                self.file(&format!("{state}/name"), name)
                    .file(&format!("{state}/latency"), latency)
                    .file(&format!("{state}/disable"), "0")
                    .counter(
                        &format!("{state}/usage"),
                        "500",
                        &(500 + slept / 9000).to_string(),
                    )
                    .counter(
                        &format!("{state}/time"),
                        "7000",
                        &(7000 + slept).to_string(),
                    );
            }
            self.file(&format!("{folder}/power/pm_qos_resume_latency_us"), "0");
        }
        self
    }

    /// Intel's count of deep sleep for the whole chip, readable by anyone.
    pub fn chip_deep(&mut self, percent: f64) -> &mut Self {
        let slept = (percent * 600_000.0) as u64;
        self.counter(
            "/sys/devices/system/cpu/cpuidle/low_power_idle_cpu_residency_us",
            "123456",
            &(123_456 + slept).to_string(),
        )
    }

    pub fn pci(
        &mut self,
        address: &str,
        port: Option<&str>,
        class: &str,
        vendor: &str,
        driver: &str,
    ) -> &mut Self {
        let folder = format!("{PCI}/{address}");
        let above = port.map_or_else(String::new, |port| format!("{port}/"));
        self.link(
            &folder,
            &format!("../../../devices/pci0000:00/{above}{address}"),
        )
        .file(&format!("{folder}/class"), class)
        .file(&format!("{folder}/vendor"), vendor)
        .file(&format!("{folder}/power_state"), "D0")
        .link(
            &format!("{folder}/driver"),
            &format!("../../../bus/pci/drivers/{driver}"),
        )
    }

    /// How a device may sleep, and how much of the check it did.
    pub fn sleeps(&mut self, folder: &str, control: &str, percent: u64) -> &mut Self {
        let status = if percent >= 50 { "suspended" } else { "active" };
        self.file(&format!("{folder}/power/control"), control)
            .file(&format!("{folder}/power/runtime_status"), status)
            .counter(
                &format!("{folder}/power/runtime_active_time"),
                "1000",
                &(1000 + 600 * (100 - percent)).to_string(),
            )
            .counter(
                &format!("{folder}/power/runtime_suspended_time"),
                "2000",
                &(2000 + 600 * percent).to_string(),
            )
    }

    pub fn pci_sleeps(&mut self, address: &str, control: &str, percent: u64) -> &mut Self {
        self.sleeps(&format!("{PCI}/{address}"), control, percent)
    }

    pub fn output(&mut self, card: &str, address: &str, output: &str, lit: bool) -> &mut Self {
        let folder = format!("/sys/class/drm/{card}-{output}");
        self.link(
            &format!("/sys/class/drm/{card}/device"),
            &format!("../../../{address}"),
        )
        .file(
            &format!("{folder}/enabled"),
            if lit { "enabled" } else { "disabled" },
        )
        .file(&format!("{folder}/dpms"), if lit { "On" } else { "Off" })
    }

    pub fn charger(&mut self, name: &str, plugged_in: bool) -> &mut Self {
        let folder = format!("/sys/class/power_supply/{name}");
        self.file(&format!("{folder}/type"), "Mains").file(
            &format!("{folder}/online"),
            if plugged_in { "1" } else { "0" },
        )
    }

    /// A battery being drained at a steady rate, counted in 10 mWh steps.
    pub fn battery(&mut self, name: &str, watts: f64) -> &mut Self {
        let folder = format!("/sys/class/power_supply/{name}");
        let energy = |second: f64| {
            let used = watts * second / 0.0036;
            (((40_000_000.0 - used) / 10_000.0).floor() * 10_000.0).to_string()
        };
        self.polls(&format!("{folder}/energy_now"), energy);
        self.file(&format!("{folder}/type"), "Battery")
            .file(&format!("{folder}/status"), "Discharging")
            .counter(&format!("{folder}/energy_now"), &energy(0.0), &energy(60.0))
    }

    pub fn poll(&mut self, path: &str, value: &str) -> &mut Self {
        self.polls(path, |_| value.to_owned())
    }

    /// One reading a second. A later call for the same file replaces it.
    fn polls(&mut self, path: &str, value: impl Fn(f64) -> String) -> &mut Self {
        self.recording.polls.retain(|poll| poll.path != path);
        for second in (0..=60).map(f64::from) {
            self.recording.polls.push(Poll {
                second,
                path: path.to_owned(),
                value: value(second),
            });
        }
        self
    }

    pub fn recording(&self) -> Recording {
        self.recording.clone()
    }

    /// Judge it the way `--replay` does: through the text format.
    pub fn report(&self) -> Report {
        let text = self.recording.to_text();
        let read_back = Recording::from_text(&text).expect("the recording reads back");
        optid_losses::examine(&read_back, None).0
    }
}

pub fn part<'a>(report: &'a Report, id: &str) -> &'a Part {
    report
        .parts
        .iter()
        .find(|part| part.id == id)
        .unwrap_or_else(|| panic!("no part {id} in {:#?}", report.parts))
}

pub fn losing(report: &Report) -> Vec<&str> {
    with(report, Verdict::Losing)
}

pub fn with(report: &Report, verdict: Verdict) -> Vec<&str> {
    report
        .parts
        .iter()
        .filter(|part| part.verdict == verdict)
        .map(|part| part.id.as_str())
        .collect()
}
