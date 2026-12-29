//! One read-only view of a machine, live or recorded.
//!
//! Every check reads the kernel through [`Tree`]. A live tree opens files and
//! remembers what it saw. A recorded tree answers from memory, so a machine can
//! be replayed on another one without its hardware.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::io::{ErrorKind, Read as _};
use std::path::{Path, PathBuf};

const EACCES: i32 = 13;
const ENOTDIR: i32 = 20;

/// What came back from one kernel file. The cases are kept apart because "this
/// machine has no such sensor" and "you may not read it" need different advice,
/// and neither is ever a zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reading {
    Value(String),
    /// The kernel does not offer this file here.
    Missing,
    /// It exists, but this user may not open it.
    Denied,
    /// It exists and opened, but the driver refused or the read failed.
    Failed(String),
}

impl Reading {
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Value(value) => Some(value),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Reading {
    fn from(error: std::io::Error) -> Self {
        match (error.kind(), error.raw_os_error()) {
            (ErrorKind::NotFound, _) | (_, Some(ENOTDIR)) => Self::Missing,
            // Only EACCES means "ask an administrator". A driver that answers
            // EPERM, as amdgpu does for a sleeping card, is refusing instead.
            (_, Some(EACCES)) => Self::Denied,
            (_, Some(code)) => Self::Failed(format!("errno {code}")),
            (kind, None) => Self::Failed(kind.to_string()),
        }
    }
}

/// Everything read at one moment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Moment {
    pub(crate) files: BTreeMap<String, Reading>,
    pub(crate) folders: BTreeMap<String, Vec<String>>,
    pub(crate) links: BTreeMap<String, String>,
}

impl Moment {
    /// Add a file, and list it in every folder above it.
    pub fn file(&mut self, path: &str, value: &str) -> &mut Self {
        self.reading(path, Reading::Value(value.to_owned()))
    }

    pub fn reading(&mut self, path: &str, reading: Reading) -> &mut Self {
        self.files.insert(path.to_owned(), reading);
        self.list_in_parents(path);
        self
    }

    pub fn link(&mut self, path: &str, target: &str) -> &mut Self {
        self.links.insert(path.to_owned(), target.to_owned());
        self.list_in_parents(path);
        self
    }

    fn list_in_parents(&mut self, path: &str) {
        let mut path = path;
        while let Some((parent, name)) = path.rsplit_once('/') {
            if parent.is_empty() {
                break;
            }
            let entries = self.folders.entry(parent.to_owned()).or_default();
            if let Err(index) = entries.binary_search_by(|entry| entry.as_str().cmp(name)) {
                entries.insert(index, name.to_owned());
            }
            path = parent;
        }
    }
}

enum Source {
    Live(PathBuf),
    Recorded(Moment),
}

/// A read-only view of a machine. It has no way to write.
pub struct Tree {
    source: Source,
    seen: RefCell<Moment>,
}

impl Tree {
    /// Read the running system. `root` is `/` except when a copied tree is read.
    pub fn live(root: impl Into<PathBuf>) -> Self {
        Self::new(Source::Live(root.into()))
    }

    pub fn recorded(moment: Moment) -> Self {
        Self::new(Source::Recorded(moment))
    }

    fn new(source: Source) -> Self {
        Self {
            source,
            seen: RefCell::new(Moment::default()),
        }
    }

    pub fn is_live(&self) -> bool {
        matches!(self.source, Source::Live(_))
    }

    /// Everything read so far, ready to be recorded.
    pub fn into_moment(self) -> Moment {
        self.seen.into_inner()
    }

    pub fn read(&self, path: &str) -> Reading {
        self.read_with(path, read_text)
    }

    /// `/dev/cpu_dma_latency` answers with four raw bytes, not text. Opening it
    /// read-only adds only the kernel's harmless default request.
    pub fn read_raw_i32(&self, path: &str) -> Reading {
        self.read_with(path, |file| {
            let mut bytes = [0_u8; 4];
            match fs::File::open(file).and_then(|mut open| open.read_exact(&mut bytes)) {
                Ok(()) => Reading::Value(i32::from_ne_bytes(bytes).to_string()),
                Err(error) => error.into(),
            }
        })
    }

    fn read_with(&self, path: &str, read: impl FnOnce(&Path) -> Reading) -> Reading {
        let reading = match &self.source {
            Source::Live(root) => read(&inside(root, path)),
            Source::Recorded(moment) => moment.files.get(path).cloned().unwrap_or(Reading::Missing),
        };
        if reading != Reading::Missing {
            let mut seen = self.seen.borrow_mut();
            seen.files.insert(path.to_owned(), reading.clone());
        }
        reading
    }

    pub fn text(&self, path: &str) -> Option<String> {
        self.read(path).text().map(str::to_owned)
    }

    pub fn number(&self, path: &str) -> Option<u64> {
        self.read(path).text()?.parse().ok()
    }

    /// Names in a folder, sorted. An unreadable or missing folder is empty.
    pub fn list(&self, folder: &str) -> Vec<String> {
        let names = match &self.source {
            Source::Live(root) => list_folder(&inside(root, folder)),
            Source::Recorded(moment) => moment.folders.get(folder).cloned().unwrap_or_default(),
        };
        if !names.is_empty() {
            let mut seen = self.seen.borrow_mut();
            seen.folders.insert(folder.to_owned(), names.clone());
        }
        names
    }

    /// Where a symbolic link points, as written.
    pub fn link(&self, path: &str) -> Option<String> {
        let target = match &self.source {
            Source::Live(root) => fs::read_link(inside(root, path))
                .ok()
                .map(|target| target.to_string_lossy().into_owned()),
            Source::Recorded(moment) => moment.links.get(path).cloned(),
        }?;
        let mut seen = self.seen.borrow_mut();
        seen.links.insert(path.to_owned(), target.clone());
        Some(target)
    }

    /// A short fact worked out from a file too long to record in full.
    pub fn fact(
        &self,
        name: &str,
        path: &str,
        work_out: impl FnOnce(&str) -> Option<String>,
    ) -> Option<String> {
        let key = format!("fact:{name}");
        let value = match &self.source {
            Source::Live(root) => read_text(&inside(root, path)).text().and_then(work_out),
            Source::Recorded(moment) => moment
                .files
                .get(&key)
                .and_then(|reading| reading.text().map(str::to_owned)),
        }?;
        let mut seen = self.seen.borrow_mut();
        seen.files.insert(key, Reading::Value(value.clone()));
        Some(value)
    }
}

fn inside(root: &Path, path: &str) -> PathBuf {
    root.join(path.trim_start_matches('/'))
}

fn read_text(path: &Path) -> Reading {
    match fs::read(path) {
        // Device-tree strings end in NUL; sysfs values end in a newline.
        Ok(bytes) => Reading::Value(
            String::from_utf8_lossy(&bytes)
                .trim_end_matches(['\0', '\n', '\r', ' ', '\t'])
                .to_owned(),
        ),
        Err(error) => error.into(),
    }
}

fn list_folder(path: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(path)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort_unstable();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_a_missing_file_and_a_locked_file_stay_apart() {
        let as_reading = |code| Reading::from(std::io::Error::from_raw_os_error(code));
        assert_eq!(as_reading(2), Reading::Missing);
        assert_eq!(as_reading(EACCES), Reading::Denied);
        assert_eq!(as_reading(1), Reading::Failed("errno 1".to_owned()));
        assert_eq!(as_reading(22), Reading::Failed("errno 22".to_owned()));
    }

    #[test]
    fn a_recorded_tree_repeats_exactly_what_a_live_tree_read() {
        let live = Tree::live("/");
        let stat = live.fact("first-word", "/proc/stat", |text| {
            text.split_whitespace().next().map(str::to_owned)
        });
        let names = live.list("/proc/self/task");
        let missing = live.read("/sys/no/such/file");

        let replay = Tree::recorded(live.into_moment());
        assert_eq!(stat.as_deref(), Some("cpu"));
        assert_eq!(replay.fact("first-word", "/proc/stat", |_| None), stat);
        assert_eq!(replay.list("/proc/self/task"), names);
        assert_eq!(missing, Reading::Missing);
        assert_eq!(replay.read("/sys/no/such/file"), missing);
    }

    #[test]
    fn added_files_can_be_found_by_walking_down() {
        let mut moment = Moment::default();
        moment.file("/sys/class/x/b/value", "2");
        moment.file("/sys/class/x/a/value", "1");
        moment.link("/sys/class/x/a/driver", "../../drivers/nice");
        let tree = Tree::recorded(moment);
        assert_eq!(tree.list("/sys/class/x"), ["a", "b"]);
        assert_eq!(tree.list("/sys/class/x/a"), ["driver", "value"]);
        assert_eq!(tree.number("/sys/class/x/b/value"), Some(2));
    }
}
