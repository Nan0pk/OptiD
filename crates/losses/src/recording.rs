//! Save one check as text, and read it back on another machine.
//!
//! The format extends the one `tools/capture-o1-sysfs.sh` already writes:
//!
//! ```text
//! # comment
//! F<TAB>path<TAB>value      a file
//! U<TAB>path                a file this user may not read
//! E<TAB>path<TAB>error      a file that refused or failed
//! D<TAB>folder<TAB>name     one name in a folder
//! L<TAB>path<TAB>target     a symbolic link
//! M<TAB>path                gone by the end
//! P<TAB>second<TAB>path<TAB>value   one reading taken during the wait
//! ```
//!
//! `@end` starts the second moment, which lists only what changed. Network
//! hardware addresses are replaced, because device names can contain them.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::tree::{Moment, Reading};

const FIRST_LINE: &str = "# optid-losses recording 1";

/// One reading taken while waiting.
#[derive(Clone, Debug, PartialEq)]
pub struct Poll {
    pub second: f64,
    pub path: String,
    pub value: String,
}

/// Everything one check needs, so it can be judged again anywhere.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recording {
    pub seconds: f64,
    pub start: Moment,
    pub end: Moment,
    pub polls: Vec<Poll>,
}

impl Recording {
    pub fn to_text(&self) -> String {
        let mut out = format!("{FIRST_LINE}\n# seconds: {:.3}\n@start\n", self.seconds);
        write_moment(&mut out, &self.start, None);
        for poll in &self.polls {
            let _ = writeln!(
                out,
                "P\t{:.3}\t{}\t{}",
                poll.second,
                poll.path,
                escape(&poll.value)
            );
        }
        out.push_str("@end\n");
        write_moment(&mut out, &self.end, Some(&self.start));
        Scrubber::default().scrub(&out)
    }

    pub fn from_text(text: &str) -> Result<Self, String> {
        let mut lines = text.lines().enumerate();
        if lines.next().map(|(_, line)| line) != Some(FIRST_LINE) {
            return Err(format!(
                "not a recording: the first line must be '{FIRST_LINE}'"
            ));
        }
        let mut recording = Self::default();
        let mut in_end = false;
        let mut end_folders: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (index, line) in lines {
            let fail = |why: &str| format!("line {}: {why}", index + 1);
            if let Some(seconds) = line.strip_prefix("# seconds: ") {
                recording.seconds = seconds
                    .parse()
                    .ok()
                    .filter(|seconds: &f64| seconds.is_finite() && *seconds > 0.0)
                    .ok_or_else(|| fail("the length must be a positive number of seconds"))?;
                continue;
            }
            match line {
                "" | "@start" => continue,
                "@end" => {
                    recording.end = recording.start.clone();
                    in_end = true;
                    continue;
                }
                _ if line.starts_with('#') => continue,
                _ => {}
            }
            let moment = if in_end {
                &mut recording.end
            } else {
                &mut recording.start
            };
            let fields: Vec<&str> = line.split('\t').collect();
            match fields[..] {
                ["F", path, value] => {
                    moment
                        .files
                        .insert(path.to_owned(), Reading::Value(unescape(value)));
                }
                ["U", path] => {
                    moment.files.insert(path.to_owned(), Reading::Denied);
                }
                ["E", path, error] => {
                    moment
                        .files
                        .insert(path.to_owned(), Reading::Failed(unescape(error)));
                }
                ["M", path] => {
                    moment.files.remove(path);
                    moment.links.remove(path);
                    moment.folders.remove(path);
                }
                ["L", path, target] => {
                    moment.links.insert(path.to_owned(), target.to_owned());
                }
                ["D", folder, name] if in_end => {
                    let names = end_folders.entry(folder.to_owned()).or_default();
                    names.push(name.to_owned());
                }
                ["D", folder, name] => {
                    let names = moment.folders.entry(folder.to_owned()).or_default();
                    names.push(name.to_owned());
                }
                ["P", second, path, value] => recording.polls.push(Poll {
                    second: second
                        .parse()
                        .map_err(|_| fail("the time of a reading must be a number"))?,
                    path: path.to_owned(),
                    value: unescape(value),
                }),
                _ => return Err(fail("not a line this version understands")),
            }
        }
        if !in_end || recording.seconds <= 0.0 {
            return Err("the recording is cut short: it needs a length and an '@end'".to_owned());
        }
        recording.end.folders.extend(end_folders);
        Ok(recording)
    }
}

fn write_moment(out: &mut String, moment: &Moment, before: Option<&Moment>) {
    let unchanged = |path: &str, reading: &Reading| {
        before.is_some_and(|before| before.files.get(path) == Some(reading))
    };
    for (path, reading) in &moment.files {
        if unchanged(path, reading) {
            continue;
        }
        let _ = match reading {
            Reading::Value(value) => writeln!(out, "F\t{path}\t{}", escape(value)),
            Reading::Denied => writeln!(out, "U\t{path}"),
            Reading::Failed(error) => writeln!(out, "E\t{path}\t{}", escape(error)),
            Reading::Missing => Ok(()),
        };
    }
    for (path, target) in &moment.links {
        if before.is_some_and(|before| before.links.get(path) == Some(target)) {
            continue;
        }
        let _ = writeln!(out, "L\t{path}\t{target}");
    }
    for (folder, names) in &moment.folders {
        if before.is_some_and(|before| before.folders.get(folder) == Some(names)) {
            continue;
        }
        for name in names {
            let _ = writeln!(out, "D\t{folder}\t{name}");
        }
    }
    if let Some(before) = before {
        let gone = |path: &&String| {
            !moment.files.contains_key(*path)
                && !moment.links.contains_key(*path)
                && !moment.folders.contains_key(*path)
        };
        let all = before
            .files
            .keys()
            .chain(before.links.keys())
            .chain(before.folders.keys());
        for path in all.filter(gone) {
            let _ = writeln!(out, "M\t{path}");
        }
    }
}

fn escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut letters = value.chars();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            out.push(letter);
            continue;
        }
        match letters.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// Replaces network hardware addresses. The same address always gets the same
/// stand-in, so paths still match each other.
#[derive(Default)]
struct Scrubber {
    known: BTreeMap<String, String>,
}

impl Scrubber {
    fn scrub(&mut self, text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = String::with_capacity(text.len());
        let mut copied = 0;
        let mut at = 0;
        while at < bytes.len() {
            let Some(end) = address_end(bytes, at) else {
                at += 1;
                continue;
            };
            let digits: String = text[at..end]
                .chars()
                .filter(char::is_ascii_hexdigit)
                .map(|digit| digit.to_ascii_lowercase())
                .collect();
            let next = self.known.len() + 1;
            let stand_in = self
                .known
                .entry(digits)
                .or_insert_with(|| format!("hw{next}"));
            out.push_str(&text[copied..at]);
            out.push_str(stand_in);
            at = end;
            copied = end;
        }
        out.push_str(&text[copied..]);
        out
    }
}

/// If a hardware address starts here, where it ends. Matches six pairs joined
/// by one kind of separator, and twelve digits after `enx` or `wlx`.
fn address_end(bytes: &[u8], at: usize) -> Option<usize> {
    let is_hex = |index: usize| bytes.get(index).is_some_and(u8::is_ascii_hexdigit);
    let starts_fresh = at == 0 || !bytes[at - 1].is_ascii_alphanumeric();
    let run = |from: usize| (from..).take_while(|index| is_hex(*index)).count();
    if at >= 3 && matches!(&bytes[at - 3..at], b"enx" | b"wlx") && run(at) == 12 {
        return Some(at + 12);
    }
    if !starts_fresh || run(at) != 2 {
        return None;
    }
    let separator = *bytes.get(at + 2)?;
    if !matches!(separator, b':' | b'-' | b'_') {
        return None;
    }
    let mut end = at + 2;
    for _ in 0..5 {
        if bytes.get(end) != Some(&separator) || run(end + 1) != 2 {
            return None;
        }
        end += 3;
    }
    // A longer run, such as an eight-part identifier, is something else.
    (bytes.get(end) != Some(&separator)).then_some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> Recording {
        let mut start = Moment::default();
        start.file("/sys/a/time", "10");
        start.file("/sys/a/name", "tab\there\nand \\ slash");
        start.reading("/sys/a/locked", Reading::Denied);
        start.reading("/sys/a/refused", Reading::Failed("errno 1".to_owned()));
        start.link("/sys/a/driver", "../../drivers/x");
        start.file("/sys/gone/value", "1");
        let mut end = start.clone();
        end.file("/sys/a/time", "25");
        end.files.remove("/sys/gone/value");
        end.folders.remove("/sys/gone");
        end.folders.insert("/sys".to_owned(), vec!["a".to_owned()]);
        Recording {
            seconds: 15.0,
            start,
            end,
            polls: vec![Poll {
                second: 1.5,
                path: "/sys/a/energy".to_owned(),
                value: "99".to_owned(),
            }],
        }
    }

    #[test]
    fn a_recording_survives_a_round_trip() {
        let recording = example();
        let text = recording.to_text();
        assert_eq!(Recording::from_text(&text).unwrap(), recording);
        let end = text.split("@end\n").nth(1).unwrap();
        assert!(!end.contains("/sys/a/name"), "unchanged lines are repeated");
    }

    #[test]
    fn hardware_addresses_never_reach_the_file() {
        let mut start = Moment::default();
        start.file("/sys/class/net/enx0a1b2c3d4e5f/carrier", "1");
        start.file("/sys/x/hid-AA:BB:CC:dd:ee:01-battery/type", "Battery");
        start.file("/sys/x/other", "aa-bb-cc-dd-ee-01 and 0a:1b:2c:3d:4e:5f");
        start.file("/sys/bus/pci/devices/0000:01:00.0/class", "0x030000");
        let recording = Recording {
            seconds: 1.0,
            end: start.clone(),
            start,
            polls: Vec::new(),
        };
        let text = recording.to_text();
        let lower = text.to_lowercase().replace([':', '-', '_'], "");
        assert!(!lower.contains("0a1b2c3d4e5f"), "{text}");
        assert!(!lower.contains("aabbccddee01"), "{text}");
        assert!(text.contains("/sys/bus/pci/devices/0000:01:00.0/class"));
        // One address keeps one stand-in, in every spelling.
        assert!(
            text.contains("F\t/sys/class/net/enxhw1/carrier\t1"),
            "{text}"
        );
        assert!(text.contains("hw2 and hw1"), "{text}");
        Recording::from_text(&text).unwrap();
    }

    #[test]
    fn damaged_recordings_are_refused_with_a_reason() {
        let good = example().to_text();
        for (damage, reason) in [
            (good.replace(FIRST_LINE, "# something else"), "first line"),
            (good.replace("@end\n", ""), "cut short"),
            (good.replace("# seconds: 15.000\n", ""), "cut short"),
            (good.replace("15.000", "-3"), "positive number"),
            (
                good.replace("F\t/sys/a/time", "Z\t/sys/a/time"),
                "understands",
            ),
        ] {
            let error = Recording::from_text(&damage).unwrap_err();
            assert!(
                error.contains(reason),
                "{error:?} should mention {reason:?}"
            );
        }
    }
}
