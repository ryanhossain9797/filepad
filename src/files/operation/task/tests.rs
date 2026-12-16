use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;

use super::{Event, Worker, work};
use crate::files::operation::{Error, Operation, Report, State};
use crate::files::ops;
use crate::update::Release;

struct Stopped {
    worker: Worker,
    events: mpsc::Receiver<Event>,
    _answers: mpsc::Sender<Option<String>>,
}

fn stopped() -> Stopped {
    let (events, received) = mpsc::channel();
    let (answers, asked) = mpsc::channel();
    let worker = Worker {
        events,
        asked,
        cancel: Arc::new(AtomicBool::new(true)),
        ctx: egui::Context::default(),
        last: None,
    };
    Stopped {
        worker,
        events: received,
        _answers: answers,
    }
}

#[test]
fn stop_never_rewrites_what_an_item_reported() {
    let mut stopped = stopped();
    stopped
        .worker
        .item(0, State::Failed("No space left on device".to_owned()));
    stopped.worker.item(1, State::Done);
    let states: Vec<State> = stopped
        .events
        .try_iter()
        .map(|event| match event {
            Event::Item(_, state) => state,
            _ => panic!("only items were reported"),
        })
        .collect();
    assert_eq!(
        states,
        [
            State::Failed("No space left on device".to_owned()),
            State::Done
        ]
    );
}

#[test]
fn a_stopped_worker_honours_it_with_the_stop_marker() {
    let mut stopped = stopped();
    let err = stopped.worker.bytes(1, 2).unwrap_err();
    assert!(ops::is_cancelled(&err));
    assert!(stopped.worker.stopped());
    assert_eq!(stopped.worker.password(0, false), None);
}

#[test]
fn a_failure_finishes_as_a_failure_even_with_stop_pressed() {
    let mut stopped = stopped();
    let operation = Operation::Update {
        release: Release {
            version: "9.9.9".to_owned(),
            appimage: None,
            sums: None,
            signature: None,
            highlights: Vec::new(),
        },
        target: PathBuf::from("Filepad.AppImage"),
    };
    work(&operation, &mut stopped.worker);
    let events: Vec<Event> = stopped.events.try_iter().collect();
    let why = "this release has no AppImage for this computer";
    let [
        Event::Item(0, State::Working),
        Event::Item(0, State::Failed(reported)),
        Event::Finished(Err(Error::Update(finished))),
    ] = events.as_slice()
    else {
        panic!("unexpected events");
    };
    assert_eq!((reported.as_str(), finished.as_str()), (why, why));
}
