use std::sync::Arc;
use std::sync::mpsc;

use std::path::PathBuf;

use super::{Event, Finished, Worker, crashed, work};
use crate::files::operation::{Error, Operation, Report, State};
use crate::files::ops;
use crate::worker::{Message, Outbox, Stop, Throttle};

fn stopped() -> (
    Stop,
    Outbox<Event, Finished>,
    mpsc::Receiver<Message<Event, Finished>>,
) {
    let stop = Stop::default();
    stop.request();
    let (outbox, received) = Outbox::channel(Arc::new(|| {}));
    (stop, outbox, received)
}

fn worker<'a>(
    stop: &'a Stop,
    outbox: &'a Outbox<Event, Finished>,
) -> (Worker<'a>, mpsc::Sender<Option<String>>) {
    let (answers, asked) = mpsc::channel();
    let worker = Worker {
        outbox,
        asked,
        stop,
        throttle: Throttle::default(),
    };
    (worker, answers)
}

fn states(received: &mpsc::Receiver<Message<Event, Finished>>) -> Vec<State> {
    received
        .try_iter()
        .filter_map(|message| match message {
            Message::Progress(Event::Item(_, state)) => Some(state),
            Message::Progress(Event::Bytes { .. }) => None,
            _ => panic!("only items and bytes were reported"),
        })
        .collect()
}

#[test]
fn stop_never_rewrites_what_an_item_reported() {
    let (stop, outbox, received) = stopped();
    let (mut worker, _answers) = worker(&stop, &outbox);
    worker.item(0, State::Failed("No space left on device".to_owned()));
    worker.item(1, State::Done);
    assert_eq!(
        states(&received),
        [
            State::Failed("No space left on device".to_owned()),
            State::Done
        ]
    );
}

#[test]
fn a_stopped_worker_honours_it_with_the_stop_marker() {
    let (stop, outbox, _received) = stopped();
    let (mut worker, _answers) = worker(&stop, &outbox);
    let err = worker.bytes(1, 2).unwrap_err();
    assert!(ops::is_cancelled(&err));
    assert!(worker.stopped());
    assert_eq!(worker.password(0, false), None);
}

#[test]
fn the_worker_passes_an_operations_failure_through() {
    let tmp = tempfile::tempdir().unwrap();
    let stop = Stop::default();
    let (outbox, received) = Outbox::channel(Arc::new(|| {}));
    let (mut worker, _answers) = worker(&stop, &outbox);
    let operation = Operation::Compress {
        items: vec![tmp.path().join("missing")],
        to: tmp.path().join("missing.zip"),
    };
    let result = work(&operation, &mut worker);
    let states = states(&received);
    let [State::Working, State::Failed(reported)] = states.as_slice() else {
        panic!("unexpected states: {states:?}");
    };
    let Err(Error::Compress { source, .. }) = &result else {
        panic!("{result:?}");
    };
    assert_eq!(reported, &source.to_string());
}

#[test]
fn a_crashed_operation_names_what_it_was_working_on() {
    let operation = Operation::Delete(vec![PathBuf::from("/home/deck/photos")]);
    let result = crashed(&operation)();
    let Err(err @ Error::Crashed { .. }) = &result else {
        panic!("{result:?}");
    };
    assert_eq!(
        err.to_string(),
        "Something went wrong inside Filepad while working on photos, so it stopped and may have left a partial copy"
    );
}
