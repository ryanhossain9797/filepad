use std::path::PathBuf;

use rstest::rstest;

use super::{Control, Mover, Outcome, Phase, fraction};
use crate::embedded::NameApp;
use crate::files::operation::{Operation, State};

#[rstest]
#[case::bytes_part_way((300, 1000), vec![State::Working], 0.3)]
#[case::failed_part_way((300, 1000), vec![State::Failed("disk full".into())], 0.3)]
#[case::skipped_with_bytes_left((300, 1000), vec![State::Done, State::Skipped("why".into())], 0.3)]
#[case::all_done_before_the_last_bytes_arrive((940, 1000), vec![State::Done, State::As("a (2)".into())], 1.0)]
#[case::items_only((0, 0), vec![State::Done, State::Failed("no".into()), State::Waiting, State::Working], 0.5)]
#[case::nothing_yet((0, 0), vec![State::Waiting], 0.0)]
fn the_ring_follows_bytes_then_items_and_is_full_only_when_everything_succeeded(
    #[case] bytes: (u64, u64),
    #[case] states: Vec<State>,
    #[case] expected: f32,
) {
    assert!((fraction(bytes, states.iter()) - expected).abs() < 1e-6);
}

fn mover(phase: Phase) -> Mover {
    let mut mover = Mover::start(
        Operation::Delete(Vec::new()),
        &egui::Context::default(),
        std::sync::Arc::new(|| {}),
    );
    mover.phase = phase;
    mover
}

fn asking() -> Phase {
    Phase::Asking(NameApp::password(PathBuf::from("/a/secret.zip"), false))
}

#[test]
fn back_asks_keeps_going_skips_waits_or_closes_by_phase() {
    let mut running = mover(Phase::Running);
    assert_eq!(running.back(), Outcome::Focus);
    assert!(matches!(running.phase, Phase::Confirming));
    assert_eq!(running.back(), Outcome::Focus);
    assert!(matches!(running.phase, Phase::Running));

    let mut asked = mover(asking());
    assert_eq!(asked.back(), Outcome::Focus);
    assert!(matches!(asked.phase, Phase::Running));

    let mut stopping = mover(Phase::Stopping);
    assert_eq!(stopping.back(), Outcome::Focus);
    assert!(matches!(stopping.phase, Phase::Stopping));

    let mut ended = mover(Phase::Ended("Couldn't copy".into()));
    assert_eq!(ended.back(), Outcome::Close);
}

#[test]
fn each_control_keeps_its_own_meaning() {
    let mut mover = mover(Phase::Running);
    assert_eq!(mover.controls(), [Control::Cancel]);
    assert_eq!(mover.run(Control::Cancel), Outcome::Focus);
    assert_eq!(mover.controls(), [Control::KeepGoing, Control::Stop]);
    assert_eq!(mover.run(Control::KeepGoing), Outcome::Focus);
    assert!(matches!(mover.phase, Phase::Running));
    mover.run(Control::Cancel);
    assert_eq!(mover.run(Control::Stop), Outcome::Stay);
    assert!(matches!(mover.phase, Phase::Stopping));
    assert_eq!(mover.controls(), []);

    mover.phase = asking();
    assert_eq!(mover.run(Control::Reveal), Outcome::Stay);
    assert_eq!(
        mover.controls(),
        [
            Control::Extract,
            Control::Conceal,
            Control::Skip,
            Control::Keyboard
        ]
    );
    assert_eq!(mover.run(Control::Conceal), Outcome::Stay);
    assert_eq!(mover.controls()[1], Control::Reveal);
    assert_eq!(mover.run(Control::Keyboard), Outcome::Keyboard);
    assert!(mover.is_asking());
    assert_eq!(mover.run(Control::Extract), Outcome::Stay);
    assert!(matches!(mover.phase, Phase::Running));

    mover.phase = asking();
    assert_eq!(mover.run(Control::Skip), Outcome::Focus);
    assert!(matches!(mover.phase, Phase::Running));

    mover.phase = Phase::Ended("Cancelled copying".into());
    assert_eq!(mover.controls(), [Control::Close]);
    assert_eq!(mover.run(Control::Close), Outcome::Close);
}
