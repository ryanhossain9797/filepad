use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use super::*;

fn gated() -> (Renderer<u32, u32>, Receiver<u32>, Sender<()>) {
    let (started, starts) = mpsc::channel();
    let (gate, opened) = mpsc::channel::<()>();
    let opened = Mutex::new(opened);
    let renderer = Renderer::spawn("test-render", egui::Context::default(), move |key: &u32| {
        started.send(*key).unwrap();
        opened.lock().unwrap().recv().unwrap();
        key * 10
    });
    (renderer, starts, gate)
}

fn results(renderer: &Renderer<u32, u32>, count: usize) -> Vec<(u32, u32)> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut done = Vec::new();
    while done.len() < count {
        assert!(Instant::now() < deadline, "only got {done:?}");
        done.extend(renderer.poll());
        thread::sleep(Duration::from_millis(5));
    }
    done
}

#[test]
fn requests_superseded_while_queued_are_dropped() {
    let (renderer, starts, gate) = gated();
    renderer.want([1]);
    assert_eq!(starts.recv().unwrap(), 1);
    renderer.want([2, 3]);
    renderer.want([4, 1]);
    gate.send(()).unwrap();
    assert_eq!(starts.recv().unwrap(), 4);
    gate.send(()).unwrap();
    assert_eq!(results(&renderer, 2), [(1, 10), (4, 40)]);
    assert!(starts.recv_timeout(Duration::from_millis(100)).is_err());
}

#[test]
fn work_is_done_in_the_order_wanted() {
    let (renderer, starts, gate) = gated();
    renderer.want([7, 8, 9]);
    for key in [7, 8, 9] {
        assert_eq!(starts.recv().unwrap(), key);
        gate.send(()).unwrap();
    }
    assert_eq!(results(&renderer, 3), [(7, 70), (8, 80), (9, 90)]);
}
