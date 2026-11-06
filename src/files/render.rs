use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;

struct Queue<K> {
    waiting: VecDeque<K>,
    working: Option<K>,
    closed: bool,
}

struct Shared<K> {
    queue: Mutex<Queue<K>>,
    ready: Condvar,
}

pub struct Renderer<K, T> {
    shared: Arc<Shared<K>>,
    done: Receiver<(K, T)>,
}

impl<K, T> Renderer<K, T>
where
    K: Clone + PartialEq + Send + 'static,
    T: Send + 'static,
{
    pub fn spawn(
        name: &str,
        ctx: egui::Context,
        render: impl Fn(&K) -> T + Send + 'static,
    ) -> Self {
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue {
                waiting: VecDeque::new(),
                working: None,
                closed: false,
            }),
            ready: Condvar::new(),
        });
        let (send, done) = mpsc::channel();
        let worker = Arc::clone(&shared);
        thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                while let Some(key) = worker.next() {
                    let output = render(&key);
                    let sent = send.send((key, output));
                    worker.lock().working = None;
                    if sent.is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            })
            .expect("failed to spawn a render worker");
        Self { shared, done }
    }

    pub fn want(&self, keys: impl IntoIterator<Item = K>) {
        let mut queue = self.shared.lock();
        let working = queue.working.clone();
        queue.waiting = keys
            .into_iter()
            .filter(|key| working.as_ref() != Some(key))
            .collect();
        self.shared.ready.notify_one();
    }

    pub fn poll(&self) -> Vec<(K, T)> {
        self.done.try_iter().collect()
    }
}

impl<K: Clone> Shared<K> {
    fn lock(&self) -> std::sync::MutexGuard<'_, Queue<K>> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn next(&self) -> Option<K> {
        let mut queue = self.lock();
        loop {
            if queue.closed {
                return None;
            }
            if let Some(key) = queue.waiting.pop_front() {
                queue.working = Some(key.clone());
                return Some(key);
            }
            queue = self
                .ready
                .wait(queue)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl<K, T> Drop for Renderer<K, T> {
    fn drop(&mut self) {
        let mut queue = self
            .shared
            .queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        queue.closed = true;
        queue.waiting.clear();
        self.shared.ready.notify_one();
    }
}

#[cfg(test)]
mod tests;
