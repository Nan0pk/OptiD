//! Programs behind a loss: who used the CPU, and who holds a device open.
//!
//! Live only, and never recorded. Without root, only your own programs show up.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// CPU time used so far by each running program.
pub type CpuUse = BTreeMap<u32, (String, u64)>;

pub fn cpu_use() -> CpuUse {
    process_ids()
        .filter_map(|id| {
            let stat = fs::read_to_string(format!("/proc/{id}/stat")).ok()?;
            Some((id, parse_stat(&stat)?))
        })
        .collect()
}

/// The name sits in brackets and may itself contain spaces and brackets.
fn parse_stat(stat: &str) -> Option<(String, u64)> {
    let name = stat.get(stat.find('(')? + 1..stat.rfind(')')?)?;
    let after: Vec<&str> = stat
        .get(stat.rfind(')')? + 1..)?
        .split_whitespace()
        .collect();
    // Fields 14 and 15 of the line: time in programs and in the kernel.
    let ticks = after.get(11)?.parse::<u64>().ok()? + after.get(12)?.parse::<u64>().ok()?;
    Some((name.to_owned(), ticks))
}

/// The busiest programs, as a share of one CPU. `/proc` counts in hundredths of
/// a second on every architecture Linux supports.
pub fn busiest(before: &CpuUse, after: &CpuUse, seconds: f64) -> Vec<(String, f64)> {
    let own = std::process::id();
    let mut used: BTreeMap<&str, u64> = BTreeMap::new();
    for (id, (name, ticks)) in after.iter().filter(|(id, _)| **id != own) {
        let earlier = before.get(id).map_or(0, |(_, ticks)| *ticks);
        *used.entry(name).or_insert(0) += ticks.saturating_sub(earlier);
    }
    let mut busiest: Vec<(String, f64)> = used
        .into_iter()
        .map(|(name, ticks)| (name.to_owned(), ticks as f64 / seconds))
        .filter(|(_, percent)| *percent >= 1.0)
        .collect();
    busiest.sort_by(|left, right| right.1.total_cmp(&left.1));
    busiest.truncate(3);
    busiest
}

/// Names of programs that have any of these device files open, and whether some
/// programs could not be looked at.
pub fn with_open(is_wanted: impl Fn(&str) -> bool) -> (Vec<String>, bool) {
    let mut names = BTreeSet::new();
    let mut some_hidden = false;
    for id in process_ids().filter(|id| *id != std::process::id()) {
        let files = match fs::read_dir(format!("/proc/{id}/fd")) {
            Ok(files) => files,
            Err(error) => {
                some_hidden |= error.kind() == std::io::ErrorKind::PermissionDenied;
                continue;
            }
        };
        let holds_one = files
            .flatten()
            .filter_map(|file| fs::read_link(file.path()).ok())
            .any(|target| is_wanted(&target.to_string_lossy()));
        if holds_one {
            if let Ok(name) = fs::read_to_string(format!("/proc/{id}/comm")) {
                names.insert(name.trim_end().to_owned());
            }
        }
    }
    (names.into_iter().collect(), some_hidden)
}

/// The `/dev` files that belong to one graphics card.
pub fn card_files(address: &str, is_nvidia: bool, only_nvidia: bool) -> Vec<String> {
    let mut files: Vec<String> = fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.contains('-'))
        .filter(|name| {
            fs::read_link(format!("/sys/class/drm/{name}/device"))
                .is_ok_and(|target| target.file_name().is_some_and(|name| name == address))
        })
        .map(|name| format!("/dev/dri/{name}"))
        .collect();
    // NVIDIA's own files are numbered, not named after the card.
    if is_nvidia && only_nvidia && Path::new("/dev/nvidia0").exists() {
        files.push("/dev/nvidia0".to_owned());
    }
    files
}

fn process_ids() -> impl Iterator<Item = u32> {
    fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_name_with_brackets_and_spaces_is_read_whole() {
        let line = "42 (web (tab) 1) S 1 42 42 0 -1 4194304 9 0 0 0 150 25 0 0 20 0 1 0 5 0 0";
        assert_eq!(parse_stat(line), Some(("web (tab) 1".to_owned(), 175)));
        assert_eq!(parse_stat("broken"), None);
    }

    #[test]
    fn programs_with_one_name_are_added_together() {
        let entry = |name: &str, ticks| (name.to_owned(), ticks);
        let before = CpuUse::from([(1, entry("web", 100)), (2, entry("web", 0))]);
        let after = CpuUse::from([
            (1, entry("web", 400)),
            (2, entry("web", 200)),
            (3, entry("new", 50)),
            (4, entry("quiet", 1)),
        ]);
        assert_eq!(
            busiest(&before, &after, 10.0),
            [("web".to_owned(), 50.0), ("new".to_owned(), 5.0)]
        );
    }

    #[test]
    fn this_program_can_see_who_holds_a_file() {
        let path = std::env::temp_dir().join(format!("optid-losses-{}", std::process::id()));
        let _held = fs::File::create(&path).unwrap();
        // It leaves itself out on purpose.
        let (holders, _) = with_open(|target| Path::new(target) == path);
        fs::remove_file(&path).unwrap();
        assert!(holders.is_empty(), "{holders:?}");
    }
}
