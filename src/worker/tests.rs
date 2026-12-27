use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use super::{Job, Message, Throttle, Wake};

fn quiet() -> Wake {
    Arc::new(|| {})
}

fn finish<P, R>(job: &Job<P, R>) -> (Vec<P>, Vec<R>) {
    let started = Instant::now();
    let (mut progress, mut finished) = (Vec::new(), Vec::new());
    while finished.is_empty() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the job never finished"
        );
        for message in job.poll() {
            match message {
                Message::Progress(p) => progress.push(p),
                Message::Finished(r) => finished.push(r),
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(20));
    for message in job.poll() {
        match message {
            Message::Progress(p) => progress.push(p),
            Message::Finished(r) => finished.push(r),
        }
    }
    (progress, finished)
}

#[test]
fn a_job_delivers_its_progress_then_one_result_and_wakes_for_each() {
    let wakes = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&wakes);
    let job: Job<u32, Result<&str, &str>> = Job::spawn(
        "test-job",
        Arc::new(move || {
            counted.fetch_add(1, Ordering::Relaxed);
        }),
        |outbox, _| {
            outbox.send(1);
            outbox.send(2);
            Ok("done")
        },
        || Err("crashed"),
    );
    let (progress, finished) = finish(&job);
    assert_eq!(progress, [1, 2]);
    assert_eq!(finished, [Ok("done")]);
    let started = Instant::now();
    while wakes.load(Ordering::Relaxed) < 3 {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the last wake never came"
        );
        std::thread::yield_now();
    }
    assert_eq!(wakes.load(Ordering::Relaxed), 3);
}

#[test]
fn a_failure_is_the_one_result() {
    let job: Job<(), Result<(), &str>> = Job::spawn(
        "test-job",
        quiet(),
        |_, _| Err("disk full"),
        || Err("crashed"),
    );
    assert_eq!(finish(&job).1, [Err("disk full")]);
}

#[test]
fn a_panic_finishes_once_with_the_crash_result() {
    let job: Job<u32, Result<(), &str>> = Job::spawn(
        "test-job",
        quiet(),
        |outbox, _| {
            outbox.send(7);
            panic!("deliberate panic in a test job");
        },
        || Err("crashed"),
    );
    let (progress, finished) = finish(&job);
    assert_eq!(progress, [7]);
    assert_eq!(finished, [Err("crashed")]);
}

#[test]
fn the_work_sees_a_stop_request_and_decides_the_result_itself() {
    let (go, wait) = mpsc::channel::<()>();
    let job: Job<(), Result<&str, &str>> = Job::spawn(
        "test-job",
        quiet(),
        move |_, stop| {
            wait.recv().unwrap();
            if stop.requested() {
                Err("stopped")
            } else {
                Ok("finished")
            }
        },
        || Err("crashed"),
    );
    job.stop();
    go.send(()).unwrap();
    assert_eq!(finish(&job).1, [Err("stopped")]);
}

#[test]
fn a_late_stop_keeps_the_real_result() {
    let (go, wait) = mpsc::channel::<()>();
    let job: Job<(), Result<&str, &str>> = Job::spawn(
        "test-job",
        quiet(),
        move |_, _| {
            wait.recv().unwrap();
            Ok("finished")
        },
        || Err("crashed"),
    );
    job.stop();
    go.send(()).unwrap();
    assert_eq!(finish(&job).1, [Ok("finished")]);
}

#[test]
fn the_throttle_lets_the_first_through_then_waits() {
    let mut throttle = Throttle::default();
    assert!(throttle.due());
    assert!(!throttle.due());
    throttle.last = Instant::now().checked_sub(Duration::from_millis(150));
    assert!(throttle.due());
}
