//! `optid-losses`: finds parts of a Linux machine that should be asleep and are
//! not.
//!
//! Linux has no sensor for lost power. This follows the four steps in
//! `docs/research/0027-linux-power-loss-accounting.md`: the total, the split,
//! how long each part slept, and what held it awake. It only reads.

pub mod memory;
pub mod parts;
pub mod programs;
pub mod recording;
pub mod report;
pub mod sample;
pub mod total;
pub mod tree;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use parts::Verdict;
use programs::CpuUse;
use recording::{Poll, Recording};
use report::{Busy, Report};
use sample::{Sample, When};
use total::POLL_SECONDS;
use tree::{Reading, Tree};

/// What was found out about running programs. Never part of a recording.
#[derive(Default)]
pub struct Programs {
    before: CpuUse,
    after: CpuUse,
}

/// Seconds since `started`, to the millisecond that a recording keeps. A replay
/// then works from exactly the same numbers as the live check.
fn elapsed(started: Instant) -> f64 {
    (started.elapsed().as_secs_f64() * 1000.0).round() / 1000.0
}

/// Watch the machine under `root` for a while.
pub fn watch(root: &Path, seconds: f64) -> (Recording, Programs) {
    // The first look warms up caches and may briefly wake the CPU, so it is
    // thrown away and given a moment to settle.
    let first = Tree::live(root);
    let glance = Sample::collect(&first, When::Start);
    let to_poll = total::paths_to_poll(&first, &glance, seconds);
    sleep(Duration::from_millis(500));

    let before = programs::cpu_use();
    let tree = Tree::live(root);
    let started = Instant::now();
    let _ = Sample::collect(&tree, When::Start);
    let start = tree.into_moment();

    let mut polls = Vec::new();
    let mut turn = 0_u32;
    loop {
        let due = f64::from(turn) * POLL_SECONDS;
        let left = seconds.min(due) - started.elapsed().as_secs_f64();
        if left > 0.0 {
            sleep(Duration::from_secs_f64(left));
        }
        if due > seconds {
            break;
        }
        let reader = Tree::live(root);
        for path in &to_poll {
            let second = elapsed(started);
            if let Reading::Value(value) = reader.read(path) {
                polls.push(Poll {
                    second,
                    path: path.clone(),
                    value,
                });
            }
        }
        if to_poll.is_empty() {
            // Nothing to poll: sleep through, and leave the machine alone.
            let rest = seconds - started.elapsed().as_secs_f64();
            sleep(Duration::from_secs_f64(rest.max(0.0)));
            break;
        }
        turn += 1;
    }

    let seconds = elapsed(started);
    let tree = Tree::live(root);
    let _ = Sample::collect(&tree, When::End);
    let after = programs::cpu_use();
    let recording = Recording {
        seconds,
        start,
        end: tree.into_moment(),
        polls,
    };
    (recording, Programs { before, after })
}

/// Judge a recording. `programs` is given only for the machine it came from.
/// The two samples are returned so that a good state can be remembered.
pub fn examine(recording: &Recording, programs: Option<&Programs>) -> (Report, Sample) {
    let seconds = recording.seconds;
    let start = Sample::collect(&Tree::recorded(recording.start.clone()), When::Start);
    let end_tree = Tree::recorded(recording.end.clone());
    let end = Sample::collect(&end_tree, When::End);
    let mut parts = parts::judge(&start, &end, seconds);
    if programs.is_some() {
        name_programs(&mut parts, &end);
        parts.sort_by_key(|part| part.verdict);
    }
    let busiest = programs
        .map(|programs| programs::busiest(&programs.before, &programs.after, seconds))
        .unwrap_or_default();
    let mut sensors: BTreeMap<_, _> = start.answers.clone();
    for (name, answer) in &end.answers {
        let kept = sensors.entry(name).or_insert(*answer);
        *kept = (*kept).max(*answer);
    }
    let report = Report {
        schema_version: report::SCHEMA_VERSION,
        machine: end.machine.clone(),
        seconds: (seconds * 10.0).round() / 10.0,
        cpu_busy_percent: parts::busy_percent(&start, &end)
            .map(|busy| (busy * 10.0).round() / 10.0),
        busiest_programs: busiest
            .into_iter()
            .map(|(program, percent)| Busy {
                program,
                percent_of_one_cpu: percent.round(),
            })
            .collect(),
        power: total::measure(&end_tree, &start, &end, &recording.polls, seconds),
        parts,
        since_last_good: None,
        sensors,
    };
    (report, end)
}

const HIDDEN: &str = "other users' programs cannot be seen without root";

/// Add the names of programs that hold a graphics card or limit CPU sleep.
fn name_programs(parts: &mut [parts::Part], end: &Sample) {
    let cards: Vec<_> = end.pci.iter().filter(|card| card.is_graphics()).collect();
    let nvidia = |card: &sample::PciDevice| card.vendor == 0x10de;
    let one_nvidia = cards.iter().filter(|card| nvidia(card)).count() == 1;
    for part in parts.iter_mut() {
        if part.verdict > Verdict::Check {
            continue;
        }
        if let Some(card) = cards
            .iter()
            .find(|card| part.id == format!("pci:{}", card.address))
        {
            let files = programs::card_files(&card.address, nvidia(card), one_nvidia);
            let (holders, some_hidden) =
                programs::with_open(|target| files.iter().any(|file| file == target));
            if !holders.is_empty() {
                // Something may really be using it, so this is not proof.
                part.verdict = Verdict::Check;
                part.held_by
                    .insert(0, format!("open in: {}", holders.join(", ")));
            } else if some_hidden {
                part.verdict = Verdict::Check;
                part.held_by.push(HIDDEN.to_owned());
            }
        }
        if part.id == "cpu:cores" && end.latency.all_cpus_us.is_some() {
            let (holders, some_hidden) =
                programs::with_open(|target| target == "/dev/cpu_dma_latency");
            if !holders.is_empty() {
                part.held_by
                    .push(format!("limited by: {}", holders.join(", ")));
            } else if some_hidden {
                part.held_by.push(HIDDEN.to_owned());
            }
        }
    }
}

/// Read a recording made with `--record`.
pub fn open_recording(path: &Path) -> Result<Recording, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    Recording::from_text(&text).map_err(|why| format!("{}: {why}", path.display()))
}
