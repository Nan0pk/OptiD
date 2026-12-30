//! Pretend machines of every kind, each checked against what is true of it.

mod support;

use optid_losses::memory::Remembered;
use optid_losses::parts::Verdict;
use optid_losses::recording::Recording;
use optid_losses::report::Report;
use optid_losses::sample::{Answer, Form};
use optid_losses::total::NoTotal;
use optid_losses::tree::Reading;
use support::{losing, part, with, Machine, PCI};

const CARD: &str = "0000:01:00.0";
const CARD_SOUND: &str = "0000:01:00.1";
const PORT: &str = "0000:00:01.0";

#[test]
fn two_d3cold_snapshots_do_not_measure_the_time_asleep() {
    let mut laptop = healthy_laptop("7.3.11");
    laptop.pci_sleeps(CARD, "auto", 10);
    let report = laptop.report();
    let card = part(&report, "pci:0000:01:00.0");
    assert_eq!(card.asleep_percent, Some(10.0));
    assert_eq!(card.verdict, Verdict::Check);
    assert!(card.state.contains("D3cold"));

    laptop.reading(
        &format!("{PCI}/{CARD}/power/runtime_active_time"),
        &Reading::Denied,
    );
    let report = laptop.report();
    let card = part(&report, "pci:0000:01:00.0");
    assert_eq!(card.asleep_percent, None);
    assert_eq!(card.verdict, Verdict::Check);
}

#[test]
fn one_dark_connector_cannot_clear_an_unreadable_second_one() {
    let mut laptop = wasteful_laptop("7.3.11");
    let dpms = "/sys/class/drm/card0-DP-1/dpms";
    laptop
        .output("card0", CARD, "DP-1", true)
        .reading(dpms, &Reading::Denied);
    let report = laptop.report();
    let card = part(&report, "pci:0000:01:00.0");
    assert_eq!(card.verdict, Verdict::Check);
    assert!(!card.why.contains("no screen is lit"));
    laptop.counter(dpms, "unknown", "Off");
    assert_eq!(
        part(&laptop.report(), "pci:0000:01:00.0").verdict,
        Verdict::Check
    );
    laptop.counter(dpms, "On", "Off");
    assert_eq!(
        part(&laptop.report(), "pci:0000:01:00.0").verdict,
        Verdict::InUse
    );
}

#[test]
fn missing_sleep_counters_do_not_mean_a_card_was_awake() {
    let (_, previous) = remember(&healthy_laptop("7.3.10"));
    let mut laptop = wasteful_laptop("7.3.11");
    laptop.reading(
        &format!("{PCI}/{CARD}/power/runtime_suspended_time"),
        &Reading::Denied,
    );
    let (report, now) = remember(&laptop);
    let card = part(&report, "pci:0000:01:00.0");
    assert_eq!(card.verdict, Verdict::Check);
    assert_eq!(card.asleep_percent, None);
    assert!(!card.state.contains("awake the whole time"));
    let comparison = previous.compare(&now, &report.parts).unwrap();
    assert!(comparison.stopped.iter().all(|p| p.id != card.id));
}

#[test]
fn a_chip_loss_needs_both_idle_cpu_time_and_dark_screens() {
    let mut machine = Machine::new("7.3.11");
    machine.chip_deep(0.0);
    assert_eq!(part(&machine.report(), "cpu:chip").verdict, Verdict::Check);
    machine.output("card0", CARD, "DP-1", false);
    assert_eq!(part(&machine.report(), "cpu:chip").verdict, Verdict::Losing);
    machine.reading("fact:cpu-times", &Reading::Denied);
    let report = machine.report();
    let chip = part(&report, "cpu:chip");
    assert_eq!(chip.verdict, Verdict::Check);
    assert!(!chip.why.contains("cores were idle"));
}

#[test]
fn programmable_usb_power_counts_as_plugged_in_at_either_endpoint() {
    let mut laptop = Machine::new("7.3.11");
    laptop
        .battery("BAT0", 10.0)
        .file("/sys/class/power_supply/USB/type", "USB_PD");
    for (start, end) in [("2", "2"), ("0", "2"), ("2", "0")] {
        laptop.counter("/sys/class/power_supply/USB/online", start, end);
        let power = laptop.report().power;
        assert_eq!(power.total, None);
        assert_eq!(power.no_total_because, Some(NoTotal::PluggedIn));
    }
}

#[test]
fn acpi_meters_can_cover_the_same_rail() {
    let mut machine = Machine::new("7.3.11");
    for id in 0..2 {
        let meter = format!("/sys/class/hwmon/hwmon{id}");
        machine
            .file(&format!("{meter}/name"), "power_meter")
            .link(&format!("{meter}/measures/same"), "../../../same")
            .file(&format!("{meter}/power1_average"), "50000000")
            .poll(&format!("{meter}/power1_average"), "50000000");
    }
    assert_eq!(machine.report().power.total, None);
}

#[test]
fn an_instantaneous_gpu_sample_is_never_subtracted_from_window_power() {
    let mut laptop = wasteful_laptop("7.3.11");
    let sensor = "/sys/class/hwmon/hwmon3";
    laptop
        .file(&format!("{sensor}/name"), "nouveau")
        .link(&format!("{sensor}/device"), &format!("../../../{CARD}"))
        .file(&format!("{sensor}/power1_input"), "50000000");
    let power = laptop.report().power;
    assert!(power.total.unwrap().watts < 50.0);
    assert_eq!(power.parts[0].watts, 50.0);
    assert_eq!(power.unexplained_watts, None);
}

#[test]
fn a_long_counter_window_needs_enough_readings_to_resolve_wraps() {
    let mut machine = Machine::new("7.3.11");
    let zone = "/sys/class/powercap/intel-rapl:0";
    let path = format!("{zone}/energy_uj");
    // 65 W * 2400 s = 156000 J, more than two full counter ranges.
    machine
        .file(&format!("{zone}/name"), "package-0")
        .file(&format!("{zone}/max_energy_range_uj"), "65536000000")
        .counter(&path, "0", "24928000000");
    let mut recording = machine.recording();
    recording.seconds = 2400.0;
    let tree = optid_losses::tree::Tree::recorded(recording.start.clone());
    let start = optid_losses::sample::Sample::collect(&tree, optid_losses::sample::When::Start);
    assert!(optid_losses::total::paths_to_poll(&tree, &start, 30.0).is_empty());
    assert_eq!(
        optid_losses::total::paths_to_poll(&tree, &start, recording.seconds),
        std::slice::from_ref(&path)
    );
    let report = |r: &Recording| optid_losses::examine(r, None).0;
    assert!(report(&recording).power.parts.is_empty());
    for second in (10_u32..2400).step_by(10) {
        recording.polls.push(optid_losses::recording::Poll {
            second: f64::from(second),
            path: path.clone(),
            value: (u64::from(second * 65 % 65536) * 1_000_000).to_string(),
        });
    }
    let power = report(&recording).power;
    assert!((power.parts[0].watts - 65.0).abs() < 1e-6);
    recording
        .polls
        .retain(|poll| !(300.0..400.0).contains(&poll.second));
    assert!(report(&recording).power.parts.is_empty());
}

#[test]
fn only_compatible_component_totals_give_a_remainder() {
    let mut machine = Machine::new("7.3.11");
    let zone = "/sys/class/powercap/intel-rapl:0";
    machine
        .battery("BAT0", 10.0)
        .file(&format!("{zone}/name"), "package-0")
        .file(&format!("{zone}/max_energy_range_uj"), "262000000000")
        .counter(&format!("{zone}/energy_uj"), "0", "180000000");
    let power = machine.report().power;
    assert!((power.unexplained_watts.unwrap() - 7.0).abs() < 1.0);
    machine.counter(&format!("{zone}/energy_uj"), "0", "900000000");
    let report = machine.report();
    assert_eq!(report.power.unexplained_watts, None);
    assert!(report.to_text(false).contains("No remainder calculated"));
}

/// An Intel laptop with a second, NVIDIA graphics card and nothing wrong.
fn healthy_laptop(kernel: &str) -> Machine {
    let mut laptop = Machine::new(kernel);
    laptop
        .model("HP", "HP Example Laptop 16", 10)
        .file("/sys/class/dmi/id/bios_version", "F.10")
        .charger("ACAD", false)
        .battery("BAT0", 9.0)
        .cores("C10", 92)
        .chip_deep(41.0)
        .file(
            "/sys/module/pcie_aspm/parameters/policy",
            "[default] performance powersave powersupersave",
        )
        .pci("0000:00:02.0", None, "0x030000", "0x8086", "i915")
        .pci_sleeps("0000:00:02.0", "auto", 0)
        .output("card1", "0000:00:02.0", "eDP-1", true)
        .file("/sys/class/backlight/intel_backlight/brightness", "120")
        .file("/sys/class/backlight/intel_backlight/max_brightness", "400")
        .file("/proc/acpi/button/lid/LID0/state", "state:      open")
        .pci(PORT, None, "0x060400", "0x8086", "pcieport")
        .pci_sleeps(PORT, "auto", 100)
        .pci(CARD, Some(PORT), "0x030000", "0x10de", "nvidia")
        .file(&format!("{PCI}/{CARD}/power_state"), "D3cold")
        .file("/sys/module/nvidia/version", "620.70.06")
        .pci_sleeps(CARD, "auto", 100)
        .output("card0", CARD, "HDMI-A-1", false)
        .pci(
            "0000:03:00.0",
            Some("0000:00:1c.0"),
            "0x020000",
            "0x10ec",
            "r8169",
        )
        .pci_sleeps("0000:03:00.0", "auto", 100)
        .file(&format!("{PCI}/0000:03:00.0/link/l1_aspm"), "1")
        .file(&format!("{PCI}/0000:03:00.0/net/enp3s0/flags"), "0x1003")
        .file(&format!("{PCI}/0000:03:00.0/net/enp3s0/carrier"), "0")
        .file("/sys/class/nvme/nvme0/transport", "pcie")
        .file(
            "/sys/class/nvme/nvme0/power/pm_qos_latency_tolerance_us",
            "100000",
        )
        .counter("/sys/class/sound/hwC0D0/power_on_acct", "500", "500")
        .counter("/sys/class/sound/hwC0D0/power_off_acct", "900", "60900")
        .file("/sys/class/sound/hwC0D0/vendor_name", "Realtek")
        .file("/sys/class/sound/hwC0D0/chip_name", "ALC245")
        .file("/proc/asound/card0/pcm0p/sub0/status", "closed")
        .file("/sys/module/snd_hda_intel/parameters/power_save", "10");
    laptop
}

/// The same laptop after an update stopped several parts sleeping.
fn wasteful_laptop(kernel: &str) -> Machine {
    let mut laptop = healthy_laptop(kernel);
    laptop
        .battery("BAT0", 24.8)
        .chip_deep(0.4)
        .file(&format!("{PCI}/{CARD}/power_state"), "D0")
        .file("/sys/module/nvidia/version", "620.85.02")
        .pci_sleeps(CARD, "on", 0)
        .file(
            &format!("/proc/driver/nvidia/gpus/{CARD}/power"),
            "Runtime D3 status:          Disabled by default\nVideo Memory:               Active",
        )
        .pci(
            CARD_SOUND,
            Some(PORT),
            "0x040300",
            "0x10de",
            "snd_hda_intel",
        )
        .pci_sleeps(CARD_SOUND, "on", 0)
        .pci_sleeps("0000:03:00.0", "on", 0)
        .file(&format!("{PCI}/0000:03:00.0/link/l1_aspm"), "0")
        .counter("/sys/class/sound/hwC0D0/power_on_acct", "500", "60500")
        .counter("/sys/class/sound/hwC0D0/power_off_acct", "900", "900")
        .file("/sys/module/snd_hda_intel/parameters/power_save", "0");
    laptop
}

#[test]
fn a_healthy_laptop_has_nothing_to_report() {
    let report = healthy_laptop("7.2.15").report();
    assert_eq!(report.machine.form, Form::Laptop);
    assert_eq!(
        report.machine.model.as_deref(),
        Some("HP Example Laptop 16")
    );
    assert_eq!(losing(&report), [""; 0], "{:#?}", report.parts);
    assert_eq!(
        with(&report, Verdict::Check),
        [""; 0],
        "{:#?}",
        report.parts
    );
    assert_eq!(part(&report, "pci:0000:01:00.0").verdict, Verdict::Fine);
    assert_eq!(part(&report, "pci:0000:00:02.0").verdict, Verdict::InUse);
    let total = report.power.total.expect("unplugged, so there is a total");
    let error = total
        .error_watts
        .expect("a gauge that steps gives an error");
    assert!(
        (total.watts - 9.0).abs() <= error && error < 1.0,
        "{total:?}"
    );
}

#[test]
fn a_wasteful_laptop_gets_each_loss_and_its_cause() {
    let report = wasteful_laptop("7.3.1").report();
    let mut found = losing(&report);
    found.sort_unstable();
    assert_eq!(
        found,
        [
            "link:0000:03:00.0",
            "pci:0000:01:00.0",
            "pci:0000:03:00.0",
            "sound:hwC0D0"
        ]
    );
    let causes = |id: &str| part(&report, id).held_by.join("; ");
    assert!(causes("pci:0000:01:00.0").contains("Disabled by default"));
    assert!(causes("pci:0000:01:00.0").contains("power/control is 'on'"));
    assert!(causes("pci:0000:01:00.0").contains("sound function (0000:01:00.1)"));
    assert!(causes("sound:hwC0D0").contains("power_save is 0"));
    assert!(causes("link:0000:03:00.0").contains("BIOS or its driver"));
    let total = report.power.total.as_ref().unwrap();
    assert!(
        (total.watts - 24.8).abs() <= total.error_watts.unwrap(),
        "{total:?}"
    );
    // A lit screen can also stop deep chip sleep, so this stays a suspicion.
    let chip = part(&report, "cpu:chip");
    assert_eq!(chip.verdict, Verdict::Check);
    assert!(chip
        .held_by
        .iter()
        .any(|by| by.contains("possibly NVIDIA graphics card")));

    let text = report.to_text(false);
    assert!(text.contains("SHOULD BE ASLEEP"), "{text}");
    assert!(text.contains("No cable is connected"), "{text}");
}

#[test]
fn a_port_that_is_switched_off_is_not_called_unplugged() {
    let mut laptop = wasteful_laptop("7.3.1");
    let port = format!("{PCI}/0000:03:00.0/net/enp3s0");
    laptop.file(&format!("{port}/flags"), "0x1002").reading(
        &format!("{port}/carrier"),
        &Reading::Failed("errno 22".to_owned()),
    );
    let report = laptop.report();
    let port = part(&report, "pci:0000:03:00.0");
    assert_eq!(port.verdict, Verdict::Losing);
    assert_eq!(port.why, "it is switched off");
}

#[test]
fn a_link_is_listed_once_and_only_while_its_device_is_awake() {
    let mut laptop = wasteful_laptop("7.3.1");
    for function in [CARD, CARD_SOUND] {
        laptop.file(&format!("{PCI}/{function}/link/l1_aspm"), "0");
    }
    let links = |laptop: &Machine| {
        let report = laptop.report();
        let ids = losing(&report);
        ids.iter()
            .filter(|id| id.starts_with("link:0000:01:00"))
            .count()
    };
    assert_eq!(links(&laptop), 1);
    laptop.pci_sleeps(CARD, "auto", 100);
    assert_eq!(links(&laptop), 0);
}

#[test]
fn a_graphics_card_hidden_by_the_laptops_own_setting_is_mentioned() {
    let hp = "/sys/devices/platform/hp-wmi/gpu_mux_mode";
    let asus = "/sys/class/firmware-attributes/asus-armoury/attributes/dgpu_disable/current_value";
    let old_asus = "/sys/devices/platform/asus-nb-wmi/dgpu_disable";
    let mentioned =
        |machine: &Machine| with(&machine.report(), Verdict::Check).contains(&"graphics:hidden");
    for (file, hidden, shown) in [(hp, "3", "0"), (asus, "1", "0"), (old_asus, "1", "0")] {
        let mut laptop = Machine::new("7.3.11");
        laptop.pci("0000:00:02.0", None, "0x030000", "0x8086", "i915");
        assert!(!mentioned(&laptop));
        assert!(!mentioned(laptop.file(file, shown)));
        assert!(mentioned(laptop.file(file, hidden)));
        // A card that Linux can see is judged by itself.
        laptop.pci(CARD, Some(PORT), "0x030000", "0x10de", "nvidia");
        assert!(!mentioned(&laptop));
    }
}

#[test]
fn fans_are_reported_but_a_graphics_card_is_not_asked() {
    let mut laptop = healthy_laptop("7.3.11");
    let case = "/sys/class/hwmon/hwmon4";
    laptop
        .file(&format!("{case}/name"), "hp")
        .file(&format!("{case}/fan1_input"), "0")
        .file(&format!("{case}/fan2_input"), "0")
        .link(
            "/sys/class/hwmon/hwmon7/device",
            &format!("../../../{CARD}"),
        )
        .file("/sys/class/hwmon/hwmon7/fan1_input", "4100");
    assert_eq!(part(&laptop.report(), "fans").state, "stopped");
    laptop.file(&format!("{case}/fan2_input"), "2700");
    assert!(part(&laptop.report(), "fans").state.ends_with("2700 RPM"));
}

#[test]
fn root_gets_the_sleep_levels_the_chip_did_reach() {
    let levels = |c2: u64, c8: u64, c10: u64| {
        format!("Package C2 : {c2}\nPackage C3 : 0\nPackage C8 : {c8}\nPackage C10 : {c10}")
    };
    let file = "/sys/kernel/debug/pmc_core/package_cstate_show";
    let mut laptop = healthy_laptop("7.3.11");
    // Over 60 seconds: 25 s in C2, 14 s in C8 and none in C10.
    laptop.chip_deep(0.0).counter(
        file,
        &levels(1_000, 5_000, 70_000),
        &levels(25_001_000, 14_005_000, 70_000),
    );
    let chip = part(&laptop.report(), "cpu:chip").clone();
    assert_eq!(chip.verdict, Verdict::Check);
    assert!(
        chip.held_by[0].contains("C2 42%, C8 23% "),
        "{:?}",
        chip.held_by
    );
    // A machine without the public counter is judged by its deepest level.
    let mut desktop = Machine::new("7.3.11");
    desktop.counter(file, &levels(0, 0, 0), &levels(0, 0, 45_000_000));
    let report = desktop.report();
    assert_eq!(part(&report, "cpu:chip").asleep_percent, Some(75.0));
}

#[test]
fn power_that_is_not_split_is_never_shown_as_a_clean_result() {
    let mut laptop = healthy_laptop("7.3.11");
    laptop
        .file("/sys/class/powercap/intel-rapl:0/name", "package-0")
        .reading(
            "/sys/class/powercap/intel-rapl:0/energy_uj",
            &Reading::Denied,
        )
        .reading("/sys/kernel/debug/pmc_core/ltr_show", &Reading::Denied);
    let report = laptop.report();
    let text = report.to_text(false);
    assert!(text.contains("CPU chip"), "{text}");
    assert!(text.contains("Run this with sudo to split the total"));
    assert!(text.contains("does not mean the power use is normal"));
    // The debug folder is closed whatever is in it, so nothing is claimed.
    assert!(!report.sensors.contains_key("intel-latency-requests"));
}

#[test]
fn it_says_when_other_programs_could_not_be_checked() {
    let recording = wasteful_laptop("7.3.1").recording();
    let programs = optid_losses::Programs::default();
    let (report, _) = optid_losses::examine(&recording, Some(&programs));
    let card = part(&report, "pci:0000:01:00.0").held_by.join("; ");
    let (_, some_hidden) = optid_losses::programs::with_open(|_| false);
    assert!(
        card.contains("open in:") || card.contains("without root") == some_hidden,
        "{card}"
    );
}

/// What `--remember` saves for this machine.
fn remember(machine: &Machine) -> (Report, Remembered) {
    let (report, sample) = optid_losses::examine(&machine.recording(), None);
    let saved = Remembered::new(&sample, &report.parts);
    (report, saved)
}

#[test]
fn an_update_that_stops_parts_sleeping_is_named_with_what_changed() {
    let (_, good) = remember(&healthy_laptop("7.2.15"));
    let (mut report, now) = remember(&wasteful_laptop("7.3.1"));
    let since = good.compare(&now, &report.parts).expect("the same machine");
    let mut stopped: Vec<&str> = since.stopped.iter().map(|part| part.id.as_str()).collect();
    stopped.sort_unstable();
    assert_eq!(
        stopped,
        [
            "cpu:chip",
            "link:0000:03:00.0",
            "pci:0000:01:00.0",
            "pci:0000:03:00.0",
            "sound:hwC0D0"
        ]
    );
    assert_eq!(
        since.changed,
        ["kernel 7.2.15 → 7.3.1", "nvidia 620.70.06 → 620.85.02"]
    );
    report.since_last_good = Some(since);
    let text = report.to_text(false);
    assert!(text.contains("USED TO SLEEP, AND STOPPED"), "{text}");
    assert!(text.contains("before: D3cold at both checks"), "{text}");
}

#[test]
fn nothing_is_claimed_to_have_stopped_when_nothing_changed() {
    let (_, good) = remember(&healthy_laptop("7.2.15"));
    let (report, now) = remember(&healthy_laptop("7.3.1"));
    let since = good.compare(&now, &report.parts).unwrap();
    assert!(since.stopped.is_empty(), "{since:?}");

    // A part that was already awake did not stop sleeping.
    let (_, bad) = remember(&wasteful_laptop("7.2.15"));
    let (report, now) = remember(&wasteful_laptop("7.3.1"));
    let since = bad.compare(&now, &report.parts).unwrap();
    assert!(since.stopped.is_empty(), "{since:?}");

    let mut other = healthy_laptop("7.2.15");
    other.model("LENOVO", "ThinkPad Example", 10);
    assert!(remember(&other).1.compare(&now, &report.parts).is_none());
}

#[test]
fn a_busy_laptop_is_not_blamed_for_light_sleep() {
    let mut laptop = healthy_laptop("7.2.15");
    laptop.cpu_busy(65.0).cores("C10", 20).chip_deep(0.0);
    let report = laptop.report();
    assert_eq!(part(&report, "cpu:chip").verdict, Verdict::InUse);
    assert_eq!(part(&report, "cpu:cores").verdict, Verdict::InUse);
    assert!(report.to_text(false).contains("not an idle check"));
}

#[test]
fn a_program_that_forbids_deep_cpu_sleep_is_found() {
    let mut laptop = healthy_laptop("7.2.15");
    laptop.file("/dev/cpu_dma_latency", "50").cores("C10", 0);
    let cores = laptop.report();
    let cores = part(&cores, "cpu:cores");
    assert_eq!(cores.verdict, Verdict::Losing);
    assert!(cores.held_by[0].contains("only 50 µs"), "{cores:?}");
    // The kernel's own default is not a limit, and one that still allows the
    // deepest state stops nothing.
    for harmless in ["2000000000", "600"] {
        let mut laptop = healthy_laptop("7.2.15");
        laptop.file("/dev/cpu_dma_latency", harmless);
        assert_eq!(part(&laptop.report(), "cpu:cores").verdict, Verdict::Fine);
    }
}

#[test]
fn a_deep_state_that_is_off_is_traced_to_who_turned_it_off() {
    let mut laptop = healthy_laptop("7.2.15");
    laptop.cores("C10", 0);
    let state = "/sys/devices/system/cpu/cpu3/cpuidle/state2";
    laptop
        .file(&format!("{state}/disable"), "1")
        .file(&format!("{state}/default_status"), "enabled");
    let cause = |laptop: &Machine| part(&laptop.report(), "cpu:cores").held_by[0].clone();
    assert_eq!(
        cause(&laptop),
        "C10 is switched off on 1 of 8 CPUs by a program or setting"
    );
    laptop.file(&format!("{state}/default_status"), "disabled");
    assert!(cause(&laptop).ends_with("by the BIOS or a kernel option"));
}

#[test]
fn a_closed_lid_with_a_lit_screen_is_a_loss() {
    let mut laptop = healthy_laptop("7.2.15");
    laptop.file("/proc/acpi/button/lid/LID0/state", "state:      closed");
    assert_eq!(losing(&laptop.report()), ["screen:eDP-1"]);
}

#[test]
fn a_card_that_sleeps_but_keeps_its_power_is_worth_checking() {
    let mut laptop = healthy_laptop("7.2.15");
    laptop
        .file(&format!("{PCI}/{CARD}/power_state"), "D3hot")
        .pci_sleeps(PORT, "on", 0);
    let report = laptop.report();
    let card = part(&report, "pci:0000:01:00.0");
    assert_eq!(card.verdict, Verdict::Check);
    assert!(card.state.contains("D3hot"), "{card:?}");
    assert!(card.held_by[0].contains(PORT), "{card:?}");
}

#[test]
fn amd_built_in_graphics_behind_an_internal_port_is_not_a_spare_card() {
    let graphics = "0000:c1:00.0";
    let mut laptop = Machine::new("7.0.4");
    laptop
        .model("Framework", "Laptop 13", 10)
        .charger("ACAD", false)
        .battery("BAT1", 6.0)
        .cores("C3", 88)
        .pci(
            graphics,
            Some("0000:00:08.1"),
            "0x038000",
            "0x1002",
            "amdgpu",
        )
        .pci_sleeps(graphics, "auto", 0)
        .file(&format!("{PCI}/{graphics}/hwmon/hwmon4/in1_input"), "700")
        .file("/sys/class/hwmon/hwmon4/name", "amdgpu")
        .file("/sys/class/hwmon/hwmon4/in1_input", "700")
        .file("/sys/class/hwmon/hwmon4/power1_average", "3120000")
        .link(
            "/sys/class/hwmon/hwmon4/device",
            &format!("../../../{graphics}"),
        )
        .output("card1", graphics, "eDP-1", false);
    let report = laptop.report();
    let part = part(&report, &format!("pci:{graphics}"));
    assert!(part.name.starts_with("AMD built-in graphics"), "{part:?}");
    assert_eq!(
        part.verdict,
        Verdict::Check,
        "a dark screen is not proof of a loss"
    );
    let chip = &report.power.parts[0];
    assert_eq!(chip.what, "CPU chip with graphics");
    assert!((chip.watts - 3.12).abs() < 1e-9);
    // The graphics chip is only sampled at the end of the battery window.
    assert_eq!(report.power.unexplained_watts, None);
}

#[test]
fn a_sleeping_card_is_never_asked_for_its_watts() {
    let mut laptop = healthy_laptop("7.2.15");
    let sensor = "/sys/class/hwmon/hwmon3";
    laptop
        .file(&format!("{sensor}/name"), "amdgpu")
        .file(&format!("{sensor}/power1_average"), "9000000")
        .link(&format!("{sensor}/device"), &format!("../../../{CARD}"));
    let report = laptop.report();
    assert!(report.power.parts.is_empty(), "{:?}", report.power.parts);
    assert_eq!(report.sensors.get("gpu-hwmon"), None);
}

#[test]
fn a_snapdragon_laptop_reports_what_it_has_and_invents_nothing() {
    let mut laptop = Machine::new("7.4.0");
    laptop
        .file(
            "/sys/firmware/devicetree/base/model",
            "Example Snapdragon X Laptop",
        )
        .battery("qcom-battmgr-bat", 7.5)
        .file("/sys/class/power_supply/qcom-battmgr-ac/type", "Mains")
        .file("/sys/class/power_supply/qcom-battmgr-ac/online", "0")
        .cores("cluster-sleep-0", 3);
    let report = laptop.report();
    assert_eq!(report.machine.form, Form::Laptop);
    assert!((report.power.total.as_ref().unwrap().watts - 7.5).abs() < 1.2);
    assert_eq!(part(&report, "cpu:cores").verdict, Verdict::Check);
    assert_eq!(part(&report, "cpu:chip").verdict, Verdict::Unknown);
    assert!(report.power.parts.is_empty());
    assert_eq!(report.power.unexplained_watts, None, "nothing to subtract");
    assert_eq!(report.sensors["rapl-package"], Answer::NotHere);
}

#[test]
fn an_apple_laptop_has_a_total_even_while_plugged_in() {
    let sensor = "/sys/class/hwmon/hwmon1";
    let mut laptop = Machine::new("7.4.0");
    laptop
        .file(
            "/sys/firmware/devicetree/base/model",
            "Apple MacBook Pro (14-inch, M1 Pro, 2021)",
        )
        .charger("macsmc-ac", true)
        .file("/sys/class/power_supply/macsmc-battery/type", "Battery")
        .file("/sys/class/power_supply/macsmc-battery/status", "Charging")
        .file(
            "/sys/class/power_supply/macsmc-battery/energy_now",
            "50000000",
        )
        .file(&format!("{sensor}/name"), "macsmc_hwmon")
        .file(&format!("{sensor}/power1_label"), "Total System Power")
        .file(&format!("{sensor}/power1_input"), "6400000")
        .file(&format!("{sensor}/power2_label"), "AC Input Power")
        .file(&format!("{sensor}/power2_input"), "61000000")
        .poll(&format!("{sensor}/power1_input"), "6400000");
    let report = laptop.report();
    let total = report.power.total.unwrap();
    assert!((total.watts - 6.4).abs() < 1e-9, "{total:?}");
    assert_eq!(total.source, "Apple's power controller");
}

#[test]
fn charging_watts_are_never_shown_as_power_use() {
    let mut laptop = healthy_laptop("7.2.15");
    laptop.charger("ACAD", true);
    let report = laptop.report();
    assert_eq!(report.power.total, None);
    assert_eq!(report.power.no_total_because, Some(NoTotal::PluggedIn));
    assert!(report.to_text(false).contains("unknown while plugged in"));
}

#[test]
fn a_mouse_battery_is_not_the_machines_battery() {
    let mut desktop = Machine::new("7.0.0");
    let mouse = "/sys/class/power_supply/hidpp_battery_0";
    desktop
        .model("ASUS", "Example Desktop", 3)
        .file(&format!("{mouse}/type"), "Battery")
        .file(&format!("{mouse}/scope"), "Device")
        .file(&format!("{mouse}/status"), "Discharging")
        .file(&format!("{mouse}/power_now"), "12000");
    let report = desktop.report();
    assert_eq!(report.power.total, None);
    assert_eq!(report.power.no_total_because, Some(NoTotal::NoSensor));
}

#[test]
fn a_desktop_keeps_its_only_card_and_loses_through_its_disk_link() {
    let mut desktop = Machine::new("6.18.2");
    desktop
        .model("ASUS", "Example Desktop", 3)
        .cores("C10", 90)
        .pci(PORT, None, "0x060400", "0x8086", "pcieport")
        .pci(CARD, Some(PORT), "0x030000", "0x1002", "amdgpu")
        .pci_sleeps(CARD, "auto", 0)
        .output("card0", CARD, "DP-1", true)
        .file(
            "/sys/class/scsi_host/host0/link_power_management_policy",
            "max_performance",
        )
        .file(
            "/sys/class/scsi_host/host0/link_power_management_supported",
            "1",
        )
        .file("/sys/class/scsi_host/host0/device/target0:0:0/uevent", "")
        .file(
            "/sys/class/scsi_host/host1/link_power_management_policy",
            "max_performance",
        )
        .file("/sys/class/hwmon/hwmon2/name", "corsairpsu")
        .file("/sys/class/hwmon/hwmon2/power1_label", "power total")
        .file("/sys/class/hwmon/hwmon2/power1_input", "48000000")
        .poll("/sys/class/hwmon/hwmon2/power1_input", "48000000");
    let report = desktop.report();
    assert_eq!(report.machine.form, Form::Desktop);
    assert_eq!(losing(&report), ["sata:host0"], "host1 has no disk");
    assert_eq!(part(&report, "pci:0000:01:00.0").verdict, Verdict::InUse);
    assert_eq!(report.power.total.unwrap().source, "the power supply");
}

#[test]
fn a_server_with_an_idle_card_adds_up_both_processors() {
    let mut server = Machine::new("6.12.40");
    server
        .model("Dell Inc.", "PowerEdge Example", 23)
        .cores("C6", 80)
        // The management chip draws a console nobody looks at.
        .pci(
            "0000:03:00.0",
            Some("0000:00:1c.4"),
            "0x030000",
            "0x102b",
            "mgag200",
        )
        .pci_sleeps("0000:03:00.0", "on", 0)
        .pci(
            "0000:41:00.0",
            Some("0000:40:01.0"),
            "0x030200",
            "0x10de",
            "nvidia",
        )
        .pci_sleeps("0000:41:00.0", "auto", 0)
        .file("/sys/class/hwmon/hwmon0/name", "power_meter")
        .file("/sys/class/hwmon/hwmon0/power1_average", "210000000")
        .poll("/sys/class/hwmon/hwmon0/power1_average", "210000000");
    for (zone, start, end) in [
        ("0", "100000000", "3100000000"),
        ("1", "261000000000", "1000000000"),
    ] {
        let folder = format!("/sys/class/powercap/intel-rapl:{zone}");
        server
            .file(&format!("{folder}/name"), &format!("package-{zone}"))
            .file(&format!("{folder}/max_energy_range_uj"), "262000000000")
            .counter(&format!("{folder}/energy_uj"), start, end);
    }
    let report = server.report();
    assert_eq!(report.machine.form, Form::Server);
    assert_eq!(losing(&report), ["pci:0000:41:00.0"]);
    assert!(part(&report, "pci:0000:41:00.0")
        .why
        .contains("no screen outputs"));
    // 3000 J, plus 2000 J from the counter that wrapped, over 60 seconds.
    let chip = &report.power.parts[0];
    assert!((chip.watts - 5000.0 / 60.0).abs() < 1e-6, "{chip:?}");
}

#[test]
fn a_disk_is_only_blamed_for_sleep_it_could_have() {
    let host = "/sys/class/scsi_host/host0";
    let disk = "/sys/class/nvme/nvme0";
    let mut machine = Machine::new("7.0.0");
    machine
        .file(&format!("{host}/device/target0:0:0/uevent"), "")
        .file(
            &format!("{host}/link_power_management_policy"),
            "max_performance",
        )
        .file(&format!("{disk}/transport"), "pcie");
    let verdict = |machine: &Machine, id: &str| part(&machine.report(), id).verdict;
    // An old kernel does not say whether the link could sleep.
    assert_eq!(verdict(&machine, "sata:host0"), Verdict::Check);
    machine.file(&format!("{host}/link_power_management_supported"), "0");
    assert_eq!(verdict(&machine, "sata:host0"), Verdict::Unknown);
    machine.file(&format!("{host}/link_power_management_supported"), "1");
    assert_eq!(verdict(&machine, "sata:host0"), Verdict::Losing);
    // The kernel removes the limit when it does not use the SSD's sleep.
    assert_eq!(verdict(&machine, "ssd:nvme0"), Verdict::Check);
    let option = "/sys/module/nvme_core/parameters/default_ps_max_latency_us";
    machine.file(option, "0");
    let report = machine.report();
    let cause = &part(&report, "ssd:nvme0").held_by[0];
    assert!(cause.contains("nvme_core.default_ps_max_latency_us"));
    machine.file(&format!("{disk}/power/pm_qos_latency_tolerance_us"), "0");
    assert_eq!(verdict(&machine, "ssd:nvme0"), Verdict::Losing);
    machine.file(&format!("{disk}/transport"), "tcp");
    assert!(machine
        .report()
        .parts
        .iter()
        .all(|part| part.id != "ssd:nvme0"));
}

#[test]
fn a_stuck_energy_counter_is_not_shown_as_zero_watts() {
    let folder = "/sys/class/powercap/intel-rapl:0";
    let mut machine = Machine::new("7.0.0");
    machine
        .file(&format!("{folder}/name"), "package-0")
        .file(&format!("{folder}/max_energy_range_uj"), "262143328850")
        .file(&format!("{folder}/energy_uj"), "240422366267");
    assert!(machine.report().power.parts.is_empty());
}

#[test]
fn guests_make_no_claims_about_hardware_they_do_not_control() {
    let mut guest = healthy_laptop("6.18.0");
    guest.model("QEMU", "Standard PC (Q35 + ICH9, 2009)", 1);
    let report = guest.report();
    assert_eq!(report.machine.form, Form::VirtualMachine);
    assert!(report.parts.is_empty());
    assert!(report.to_text(true).contains("run this on the host"));

    let mut container = healthy_laptop("6.18.0");
    container.file("/run/.containerenv", "");
    assert_eq!(container.report().machine.form, Form::Container);

    let mut windows = Machine::new("6.6.87.2-microsoft-standard-WSL2");
    windows.cores("C1", 0);
    assert_eq!(windows.report().machine.form, Form::VirtualMachine);
}

#[test]
fn a_locked_down_machine_says_so_and_never_shows_zero() {
    let mut machine = Machine::new("7.1.0");
    for path in [
        "/dev/cpu_dma_latency",
        "/proc/interrupts",
        "/sys/class/powercap/intel-rapl:0/energy_uj",
        "/sys/bus/pci/devices/0000:00:02.0/power_state",
        "/sys/class/power_supply/BAT0/energy_now",
    ] {
        machine.reading(path, &Reading::Denied);
    }
    machine
        .file("/sys/class/powercap/intel-rapl:0/name", "package-0")
        .file("/sys/class/power_supply/BAT0/type", "Battery")
        .file("/sys/class/power_supply/BAT0/status", "Discharging")
        .file("/sys/bus/pci/devices/0000:00:02.0/class", "0x030000");
    let report = machine.report();
    assert_eq!(report.power.total, None);
    assert!(report.power.parts.is_empty());
    for sensor in [
        "rapl-package",
        "battery-energy",
        "interrupts",
        "pci-power-state",
    ] {
        assert_eq!(report.sensors[sensor], Answer::NeedsRoot, "{sensor}");
    }
    let text = report.to_text(false);
    assert!(text.contains("only root may: "), "{text}");
    assert!(text.contains("Run this with sudo"), "{text}");
    assert!(!text.contains("0.0 W"), "{text}");
}

#[test]
fn a_machine_that_reports_nothing_still_gets_an_answer() {
    let recording = Recording {
        seconds: 5.0,
        ..Recording::default()
    };
    let (report, _) = optid_losses::examine(&recording, None);
    assert_eq!(report.machine.form, Form::Unknown);
    assert_eq!(losing(&report), [""; 0]);
    assert_eq!(report.power.no_total_because, Some(NoTotal::NoSensor));
    assert!(report
        .sensors
        .values()
        .all(|answer| *answer == Answer::NotHere));
    assert!(!report.to_text(true).is_empty());
}

#[test]
fn suspend_that_never_really_slept_is_a_loss() {
    let mut laptop = healthy_laptop("7.2.15");
    laptop
        .file("/sys/power/mem_sleep", "[s2idle] deep")
        .file("/sys/power/suspend_stats/success", "3")
        .file("/sys/power/suspend_stats/last_hw_sleep", "0")
        .file("/sys/power/suspend_stats/max_hw_sleep", "0");
    // Without a driver that counts, zero is not evidence.
    assert_eq!(part(&laptop.report(), "suspend").verdict, Verdict::Unknown);
    laptop.file("/sys/power/suspend_stats/max_hw_sleep", "4294967295");
    assert_eq!(losing(&laptop.report()), ["suspend"]);
    laptop.file("/sys/power/suspend_stats/last_hw_sleep", "5000000");
    assert_eq!(part(&laptop.report(), "suspend").verdict, Verdict::Fine);
    // Never suspended since it started: nothing to say.
    laptop.file("/sys/power/suspend_stats/success", "0");
    assert!(laptop
        .report()
        .parts
        .iter()
        .all(|part| part.id != "suspend"));
}

#[test]
fn a_damaged_recording_is_refused_or_judged_but_never_crashes() {
    let good = wasteful_laptop("7.3.1").recording().to_text();
    let lines: Vec<&str> = good.lines().collect();
    let odd = [
        "",
        "-1",
        "18446744073709551615",
        "99999999999999999999",
        "NaN",
        "inf",
        "0x",
        "\\",
        "µ",
        "D3cold",
    ];
    // A small fixed sequence keeps this repeatable.
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % limit as u64) as usize
    };
    let mut judged = 0;
    for _ in 0..3000 {
        let mut damaged: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
        for _ in 0..=next(6) {
            let at = next(damaged.len());
            match next(4) {
                0 => drop(damaged.remove(at)),
                1 => {
                    let line = damaged[at].clone();
                    let (head, _) = line.rsplit_once('\t').unwrap_or((&line, ""));
                    damaged[at] = format!("{head}\t{}", odd[next(odd.len())]);
                }
                2 => {
                    let keep = next(damaged[at].chars().count() + 1);
                    damaged[at] = damaged[at].chars().take(keep).collect();
                }
                _ => damaged.swap(at, 0),
            }
        }
        if let Ok(recording) = Recording::from_text(&damaged.join("\n")) {
            let (report, _) = optid_losses::examine(&recording, None);
            let _ = report.to_text(true);
            serde_json::to_string(&report).unwrap();
            judged += 1;
        }
    }
    assert!(judged > 500, "only {judged} were still readable");
}

#[test]
fn every_sensor_name_is_in_the_published_list() {
    let list = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/research/0027-linux-power-sensors.toml"
    );
    let list = std::fs::read_to_string(list).unwrap();
    // The list also says which sensors OptiD reads, so that has to stay true.
    let known: Vec<&str> = list
        .split("[[sensor]]")
        .filter(|entry| entry.contains("\noptid = true"))
        .filter_map(|entry| entry.split("id = \"").nth(1)?.split('"').next())
        .collect();
    assert!(known.len() > 20);
    let mut used: Vec<&str> = healthy_laptop("7.2.15")
        .report()
        .sensors
        .into_keys()
        .collect();
    used.extend(
        include_str!("../src/sample.rs")
            .lines()
            .filter(|line| line.contains("=> \""))
            .filter_map(|line| line.split('"').rev().nth(1)),
    );
    for name in used {
        assert!(known.contains(&name), "{name} is not listed as read");
    }
}
