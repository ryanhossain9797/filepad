use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;

use super::{Event, Worker};
use crate::files::operation::{Report, State};
use crate::files::ops;

fn stopped_worker() -> (Worker, mpsc::Receiver<Event>) {
    let (events, received) = mpsc::channel();
    let (_answers, asked) = mpsc::channel();
    let worker = Worker {
        events,
        asked,
        cancel: Arc::new(AtomicBool::new(true)),
        ctx: egui::Context::default(),
        last: None,
    };
    (worker, received)
}

#[test]
fn stop_never_rewrites_what_an_item_reported() {
    let (mut worker, received) = stopped_worker();
    worker.item(0, State::Failed("No space left on device".to_owned()));
    worker.item(1, State::Done);
    let states: Vec<State> = received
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
    let (mut worker, _) = stopped_worker();
    let err = worker.bytes(1, 2).unwrap_err();
    assert!(ops::is_cancelled(&err));
    assert!(worker.stopped());
    assert_eq!(worker.password(0, false), None);
}
