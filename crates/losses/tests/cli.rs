//! Runs the real program on whatever machine the tests are on.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A folder of its own for each test, removed afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("optid-losses-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn run(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_optid-losses"))
            .args(arguments)
            .current_dir(&self.0)
            .env("XDG_STATE_HOME", self.0.join("state"))
            .output()
            .unwrap()
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn json(output: &Output) -> serde_json::Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn it_answers_on_this_machine_whatever_it_is() {
    let folder = Folder::new("live");
    let report = json(&folder.run(&["--seconds", "2", "--json"]));
    assert_eq!(report["schema_version"], 1);
    assert!(report["seconds"].as_f64().unwrap() >= 2.0);
    assert!(report["machine"]["kernel"].is_string());
    assert!(!report["sensors"].as_object().unwrap().is_empty());
    // A check that saves nothing leaves nothing behind.
    assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 0);

    let text = folder.run(&["--seconds", "2", "--all"]);
    assert!(text.status.success());
    assert!(String::from_utf8_lossy(&text.stdout).contains("watched for 2 seconds"));
}

#[test]
fn a_recording_judged_elsewhere_gives_the_same_answer() {
    let folder = Folder::new("record");
    let live = json(&folder.run(&["--seconds", "2", "--json", "--record", "here.txt"]));
    let replayed = json(&folder.run(&["--replay", "here.txt", "--json"]));
    for part in ["machine", "seconds", "power", "sensors", "cpu_busy_percent"] {
        assert_eq!(live[part], replayed[part], "{part}");
    }
    let ids = |report: &serde_json::Value| -> Vec<String> {
        let mut ids: Vec<String> = report["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|part| part["id"].to_string())
            .collect();
        ids.sort();
        ids
    };
    assert_eq!(ids(&live), ids(&replayed));

    // It never overwrites, and it says so before the wait.
    let before = std::fs::read(folder.file("here.txt")).unwrap();
    let again = folder.run(&["--seconds", "3600", "--record", "here.txt"]);
    assert_eq!(again.status.code(), Some(1));
    assert_eq!(std::fs::read(folder.file("here.txt")).unwrap(), before);
}

#[test]
fn a_battery_gives_the_same_watts_live_and_replayed() {
    // A copied tree with a draining battery, so this runs on any machine.
    let folder = Folder::new("battery");
    let battery = folder.file("sys/class/power_supply/BAT0");
    std::fs::create_dir_all(&battery).unwrap();
    for (name, value) in [("type", "Battery"), ("status", "Discharging")] {
        std::fs::write(battery.join(name), value).unwrap();
    }
    let started = std::time::Instant::now();
    let drain = || {
        // 72 W uses 20 mWh a second. The gauge counts in steps of 10 mWh.
        let steps = (started.elapsed().as_secs_f64() * 2.0) as u64;
        let left = 40_000_000 - steps * 10_000;
        let partial = folder.file("next");
        std::fs::write(&partial, left.to_string()).unwrap();
        std::fs::rename(partial, battery.join("energy_now")).unwrap();
    };
    drain();
    let (recording, _) = std::thread::scope(|scope| {
        scope.spawn(|| {
            while started.elapsed().as_secs() < 10 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                drain();
            }
        });
        optid_losses::watch(&folder.0, 9.0)
    });
    let live = optid_losses::examine(&recording, None).0.power;
    let text = recording.to_text();
    let replayed = optid_losses::recording::Recording::from_text(&text).unwrap();
    assert_eq!(optid_losses::examine(&replayed, None).0.power, live);
    let total = live.total.expect("a moving gauge gives a total");
    let error = total.error_watts.expect("timed from the gauge");
    assert!((total.watts - 72.0).abs() <= error, "{total:?}");
}

#[test]
fn a_good_state_is_saved_once_asked_and_then_compared() {
    let folder = Folder::new("remember");
    let first = folder.run(&["--seconds", "2", "--remember"]);
    assert!(first.status.success());
    let saved = folder.file("state/optid/losses.json");
    assert!(saved.is_file());
    let next = json(&folder.run(&["--seconds", "2", "--json"]));
    assert!(next["since_last_good"]["stopped"].is_array(), "{next}");

    // A damaged file is reported, and the check still answers.
    std::fs::write(&saved, "{ half a file").unwrap();
    let after = folder.run(&["--seconds", "2", "--json"]);
    assert!(String::from_utf8_lossy(&after.stderr).contains("damaged"));
    assert!(json(&after).get("since_last_good").is_none());
}

#[test]
fn wrong_use_is_explained_without_a_wait() {
    let folder = Folder::new("usage");
    for (arguments, reason) in [
        (&["--apply"][..], "unknown option"),
        (&["--seconds"], "needs a number"),
        (&["--seconds", "1"], "from 2 to 3600"),
        (&["--seconds", "-5"], "from 2 to 3600"),
        (&["--record"], "needs a file name"),
        (
            &["--replay", "x", "--remember"],
            "takes only --all and --json",
        ),
    ] {
        let output = folder.run(arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains(reason), "{arguments:?}: {error}");
        assert!(output.stdout.is_empty());
    }
    let missing = folder.run(&["--replay", "nowhere.txt"]);
    assert_eq!(missing.status.code(), Some(1));
    for ask in ["--help", "--version"] {
        assert!(folder.run(&[ask]).status.success());
    }
}

#[test]
fn the_program_has_no_code_that_changes_a_setting() {
    // Writing is limited to the two files a user can ask for by name.
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in std::fs::read_dir(source).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let code = text.split("#[cfg(test)]").next().unwrap();
        let name = path.file_name().unwrap().to_str().unwrap();
        for call in [
            "fs::write",
            "File::create",
            "OpenOptions",
            "Command::new",
            "TcpStream",
        ] {
            let allowed = matches!(
                (name, call),
                ("memory.rs", "File::create") | ("main.rs", "OpenOptions")
            );
            assert!(allowed || !code.contains(call), "{name} uses {call}");
        }
    }
}
