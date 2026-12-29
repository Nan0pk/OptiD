use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use optid_losses::memory::{default_path, Remembered};
use optid_losses::parts::Verdict;
use optid_losses::{examine, open_recording, watch};

const HELP: &str = "\
Usage: optid-losses [options]

Finds parts of this Linux machine that should be asleep and are not.
It only reads. It changes no setting and sends nothing anywhere.

  --seconds N     How long to watch (default 30, from 2 to 3600)
  --all           Also list parts that are in use, asleep or not reported
  --json          Print the result for programs to read
  --remember      Save this as the last good state, to compare with later
  --record FILE   Also save the readings, to replay on another machine
  --replay FILE   Judge a saved recording instead of this machine
  --version       Print the version

For a fair check, close what you can and leave the machine alone.
Unplug a laptop to measure its whole power use.";

struct Options {
    seconds: f64,
    all: bool,
    json: bool,
    remember: bool,
    record: Option<PathBuf>,
    replay: Option<PathBuf>,
}

fn parse(mut arguments: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let mut options = Options {
        seconds: 30.0,
        all: false,
        json: false,
        remember: false,
        record: None,
        replay: None,
    };
    let mut chose_seconds = false;
    while let Some(argument) = arguments.next() {
        let mut value = |what: &str| {
            arguments
                .next()
                .filter(|value| !value.is_empty())
                .ok_or(format!("{argument} needs {what}"))
        };
        match argument.as_str() {
            "--seconds" => {
                chose_seconds = true;
                options.seconds = value("a number")?
                    .parse::<u32>()
                    .ok()
                    .filter(|seconds| (2..=3600).contains(seconds))
                    .map(f64::from)
                    .ok_or("--seconds needs a whole number from 2 to 3600")?;
            }
            "--record" => options.record = Some(value("a file name")?.into()),
            "--replay" => options.replay = Some(value("a file name")?.into()),
            "--all" => options.all = true,
            "--json" => options.json = true,
            "--remember" => options.remember = true,
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(None);
            }
            "--version" => {
                println!("optid-losses {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            other => return Err(format!("unknown option {other} (try --help)")),
        }
    }
    if options.replay.is_some() && (options.remember || options.record.is_some() || chose_seconds) {
        return Err(
            "--replay judges a finished recording, so it takes only --all and --json".into(),
        );
    }
    Ok(Some(options))
}

fn run(options: &Options) -> Result<(), String> {
    if let Some(file) = &options.replay {
        let (report, _) = examine(&open_recording(file)?, None);
        return print(&report, options);
    }
    if !Path::new("/proc/stat").exists() || !Path::new("/sys/devices").exists() {
        return Err("this needs Linux with /proc and /sys available".to_owned());
    }
    // Claim the file first. Nobody should wait and then lose the result.
    let mut record = options
        .record
        .as_ref()
        .map(|path| {
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .map_err(|error| format!("cannot create {}: {error}", path.display()))
        })
        .transpose()?;
    eprintln!(
        "Watching for {:.0} seconds. Leave the machine alone until it finishes.",
        options.seconds
    );
    let (recording, programs) = watch(Path::new("/"), options.seconds);
    if let Some(file) = &mut record {
        file.write_all(recording.to_text().as_bytes())
            .map_err(|error| format!("cannot write the recording: {error}"))?;
    }
    let (mut report, sample) = examine(&recording, Some(&programs));
    let now = Remembered::new(&sample, &report.parts);
    let memory = default_path();
    if options.remember {
        let path = memory.ok_or("cannot tell where to save: set HOME")?;
        now.save(&path)?;
        eprintln!("Saved as the last good state in {}", path.display());
        if report.parts.iter().any(|p| p.verdict == Verdict::Losing) {
            eprintln!(
                "Parts that should have been asleep are not remembered as good. \
                 Save again once they sleep."
            );
        }
    } else if let Some(path) = memory {
        // A damaged file must not hide the check itself.
        match Remembered::load(&path) {
            Ok(Some(saved)) => {
                report.since_last_good = saved.compare(&now, &report.parts);
                if report.since_last_good.is_none() {
                    eprintln!("The saved good state is from another machine, so it was ignored.");
                }
            }
            Ok(None) => {}
            Err(why) => eprintln!("Ignoring the saved good state: {why}"),
        }
    }
    print(&report, options)
}

fn print(report: &optid_losses::report::Report, options: &Options) -> Result<(), String> {
    let text = if options.json {
        serde_json::to_string_pretty(report).map_err(|error| error.to_string())? + "\n"
    } else {
        report.to_text(options.all)
    };
    // Piping into `head` closes the pipe early. That is not a failure.
    match std::io::stdout().write_all(text.as_bytes()) {
        Err(error) if error.kind() != std::io::ErrorKind::BrokenPipe => Err(error.to_string()),
        _ => Ok(()),
    }
}

fn main() -> ExitCode {
    let options = match parse(std::env::args().skip(1)) {
        Ok(Some(options)) => options,
        Ok(None) => return ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("optid-losses: {why}");
            return ExitCode::from(2);
        }
    };
    match run(&options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("optid-losses: {why}");
            ExitCode::FAILURE
        }
    }
}
