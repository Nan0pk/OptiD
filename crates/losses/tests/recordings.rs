//! Replays saved checks and compares each with its known right answer.
//! `recordings/README.md` explains how to add a machine.

use std::path::Path;

use optid_losses::{examine, open_recording};

#[test]
fn every_recording_gets_its_expected_answer() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/recordings");
    let mut checked = 0;
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if !path.extension().is_some_and(|kind| kind == "txt") {
            continue;
        }
        let name = path.display();
        let expected = std::fs::read_to_string(path.with_extension("expected"))
            .unwrap_or_else(|error| panic!("{name} has no expected answer: {error}"));
        let recording = open_recording(&path).unwrap();
        let answer = examine(&recording, None).0.to_text(true);
        assert_eq!(answer, expected, "{name}");
        // Saving it again must not lose or change anything.
        assert_eq!(
            recording.to_text(),
            std::fs::read_to_string(&path).unwrap(),
            "{name}"
        );
        checked += 1;
    }
    assert!(checked >= 3, "only {checked} recordings were found");
}
