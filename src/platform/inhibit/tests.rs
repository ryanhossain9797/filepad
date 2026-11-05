use super::*;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::RecvTimeoutError;

const WAIT: Duration = Duration::from_secs(5);

struct Bus(Child, String);

impl Bus {
    fn new() -> Self {
        let mut daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon is needed for the private portal integration test");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        Self(daemon, address.trim().into())
    }

    fn connect(&self) -> Connection {
        zbus::block_on(
            connection::Builder::address(self.1.as_str())
                .method_timeout(WAIT)
                .build(),
        )
        .unwrap()
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

const REQUEST: &str = "/org/freedesktop/portal/desktop/request/filepad/test";

struct Portal {
    requested: Sender<(String, u32, String)>,
    connection: Connection,
    response: Option<u32>,
}

#[zbus::interface(name = "org.freedesktop.portal.Inhibit")]
impl Portal {
    async fn inhibit(
        &self,
        window: String,
        flags: u32,
        options: HashMap<String, zbus::OwnedVariant>,
    ) -> OwnedObjectPath {
        let (_, reason) = options
            .into_iter()
            .find(|(key, _)| key == "reason")
            .unwrap();
        let reason = String::try_from(reason).unwrap();
        self.requested.send((window, flags, reason)).unwrap();
        if let Some(status) = self.response {
            for (path, status) in [
                ("/org/freedesktop/portal/desktop/request/unrelated", 0),
                (REQUEST, status),
            ] {
                self.connection
                    .emit_signal(
                        None::<&str>,
                        path,
                        "org.freedesktop.portal.Request",
                        "Response",
                        &(status, HashMap::<String, OwnedVariant>::new()),
                    )
                    .await
                    .unwrap();
            }
        }
        OwnedObjectPath::try_from(REQUEST).unwrap()
    }
}

struct Request(Sender<()>);

#[zbus::interface(name = "org.freedesktop.portal.Request")]
impl Request {
    fn close(&self) {
        let _ = self.0.send(());
    }
}

fn portal(
    bus: &Bus,
    response: Option<u32>,
) -> (Connection, Receiver<(String, u32, String)>, Receiver<()>) {
    let (requested, requests) = mpsc::channel();
    let (closed, closes) = mpsc::channel();
    let server = bus.connect();
    zbus::block_on(server.object_server().at(
        PATH,
        Portal {
            requested,
            connection: server.clone(),
            response,
        },
    ))
    .unwrap();
    zbus::block_on(server.object_server().at(REQUEST, Request(closed))).unwrap();
    zbus::block_on(server.request_name(DESTINATION)).unwrap();
    (server, requests, closes)
}

#[test]
fn portal_checks_an_early_response_and_releases_its_request() {
    let bus = Bus::new();
    let (_server, requests, closes) = portal(&bus, Some(0));
    let lease = Lease::portal(bus.connect(), Hold::Playback).unwrap();
    assert_eq!(
        requests.recv_timeout(WAIT).unwrap(),
        (String::new(), 12, REASON.into())
    );
    assert_eq!(closes.try_recv(), Err(mpsc::TryRecvError::Empty));
    drop(lease);
    closes.recv_timeout(WAIT).unwrap();
}

#[derive(Debug, PartialEq)]
enum ScreenEvent {
    Inhibit(String, String),
    UnInhibit(u32),
}

struct Screensaver {
    events: Sender<ScreenEvent>,
    cookie: u32,
}

#[zbus::interface(name = "org.freedesktop.ScreenSaver")]
impl Screensaver {
    fn inhibit(&self, app: String, reason: String) -> u32 {
        self.events.send(ScreenEvent::Inhibit(app, reason)).unwrap();
        self.cookie
    }

    fn un_inhibit(&self, cookie: u32) {
        self.events.send(ScreenEvent::UnInhibit(cookie)).unwrap();
    }
}

fn screensaver(bus: &Bus, path: &str, cookie: u32) -> (Connection, Receiver<ScreenEvent>) {
    let (events, observed) = mpsc::channel();
    let server = bus.connect();
    zbus::block_on(
        server
            .object_server()
            .at(path, Screensaver { events, cookie }),
    )
    .unwrap();
    zbus::block_on(server.request_name(SCREENSAVER)).unwrap();
    (server, observed)
}

#[test]
fn screensaver_supports_both_paths_and_zero_cookies() {
    for (path, cookie) in [("/org/freedesktop/ScreenSaver", 42), ("/ScreenSaver", 0)] {
        let bus = Bus::new();
        let (_server, events) = screensaver(&bus, path, cookie);
        let lease = Lease::screensaver(bus.connect()).unwrap();
        assert_eq!(
            events.recv_timeout(WAIT).unwrap(),
            ScreenEvent::Inhibit("Filepad".into(), REASON.into())
        );
        assert_eq!(events.try_recv(), Err(mpsc::TryRecvError::Empty));
        drop(lease);
        assert_eq!(
            events.recv_timeout(WAIT).unwrap(),
            ScreenEvent::UnInhibit(cookie)
        );
    }
}

#[test]
fn screensaver_stays_inhibited_when_portal_rejects_or_never_responds() {
    for response in [Some(2), None] {
        let bus = Bus::new();
        let (_portal, requests, closes) = portal(&bus, response);
        let (_screensaver, events) = screensaver(&bus, "/org/freedesktop/ScreenSaver", 7);
        let leases = acquire(Hold::Playback, || Ok(bus.connect())).unwrap();
        assert_eq!(leases.len(), 1);
        assert_eq!(requests.recv_timeout(WAIT).unwrap().1, 12);
        closes.recv_timeout(WAIT).unwrap();
        assert_eq!(
            events.recv_timeout(WAIT).unwrap(),
            ScreenEvent::Inhibit("Filepad".into(), REASON.into())
        );
        assert_eq!(events.try_recv(), Err(mpsc::TryRecvError::Empty));
        drop(leases);
        assert_eq!(
            events.recv_timeout(WAIT).unwrap(),
            ScreenEvent::UnInhibit(7)
        );
    }
}

#[test]
fn either_service_can_protect_playback_on_its_own() {
    let bus = Bus::new();
    assert!(acquire(Hold::Playback, || Ok(bus.connect())).is_none());
    let (_portal, _requests, closes) = portal(&bus, Some(0));
    let leases = acquire(Hold::Playback, || Ok(bus.connect())).unwrap();
    assert_eq!(leases.len(), 1);
    drop(leases);
    closes.recv_timeout(WAIT).unwrap();

    let bus = Bus::new();
    let (_screensaver, events) = screensaver(&bus, "/org/freedesktop/ScreenSaver", 1);
    let leases = acquire(Hold::Playback, || Ok(bus.connect())).unwrap();
    assert_eq!(leases.len(), 1);
    assert!(matches!(
        events.recv_timeout(WAIT).unwrap(),
        ScreenEvent::Inhibit(..)
    ));
    drop(leases);
    assert_eq!(
        events.recv_timeout(WAIT).unwrap(),
        ScreenEvent::UnInhibit(1)
    );
}

#[test]
fn worker_releases_both_services_on_pause_and_owner_drop() {
    let bus = Bus::new();
    let (_portal, requests, closes) = portal(&bus, Some(0));
    let (_screensaver, events) = screensaver(&bus, "/org/freedesktop/ScreenSaver", 9);
    let (state, receiver) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        worker(&receiver, || acquire(Hold::Playback, || Ok(bus.connect())));
    });
    state.send(true).unwrap();
    requests.recv_timeout(WAIT).unwrap();
    assert!(matches!(
        events.recv_timeout(WAIT).unwrap(),
        ScreenEvent::Inhibit(..)
    ));
    state.send(false).unwrap();
    closes.recv_timeout(WAIT).unwrap();
    assert_eq!(
        events.recv_timeout(WAIT).unwrap(),
        ScreenEvent::UnInhibit(9)
    );
    state.send(true).unwrap();
    requests.recv_timeout(WAIT).unwrap();
    assert!(matches!(
        events.recv_timeout(WAIT).unwrap(),
        ScreenEvent::Inhibit(..)
    ));
    drop(state);
    closes.recv_timeout(WAIT).unwrap();
    assert_eq!(
        events.recv_timeout(WAIT).unwrap(),
        ScreenEvent::UnInhibit(9)
    );
    thread.join().unwrap();
}

struct Guard(Sender<&'static str>);

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.send("released").unwrap();
    }
}

#[test]
fn worker_releases_on_pause_resume_and_owner_drop() {
    let (state, receiver) = mpsc::channel();
    let (events, observed) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        worker(&receiver, || {
            events.send("acquired").unwrap();
            Some(Guard(events.clone()))
        });
    });
    state.send(true).unwrap();
    assert_eq!(observed.recv_timeout(WAIT).unwrap(), "acquired");
    state.send(false).unwrap();
    assert_eq!(observed.recv_timeout(WAIT).unwrap(), "released");
    state.send(true).unwrap();
    assert_eq!(observed.recv_timeout(WAIT).unwrap(), "acquired");
    drop(state);
    assert_eq!(observed.recv_timeout(WAIT).unwrap(), "released");
    thread.join().unwrap();
}

#[test]
fn closing_during_a_pending_inhibit_cannot_leave_a_late_lease_alive() {
    let (state, receiver) = mpsc::channel();
    let (events, observed) = mpsc::channel();
    let (finish, finishing) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        worker(&receiver, || {
            events.send("requesting").unwrap();
            finishing.recv_timeout(WAIT).unwrap();
            Some(Guard(events.clone()))
        });
    });
    state.send(true).unwrap();
    assert_eq!(observed.recv_timeout(WAIT).unwrap(), "requesting");
    drop(state);
    finish.send(()).unwrap();
    assert_eq!(observed.recv_timeout(WAIT).unwrap(), "released");
    thread.join().unwrap();
}

#[test]
fn a_failed_request_can_be_retried_after_pause_and_resume() {
    let (state, receiver) = mpsc::channel();
    let (tried, attempts) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        worker::<()>(&receiver, || {
            tried.send(()).unwrap();
            None
        });
    });
    state.send(true).unwrap();
    attempts.recv_timeout(WAIT).unwrap();
    state.send(false).unwrap();
    state.send(true).unwrap();
    attempts.recv_timeout(WAIT).unwrap();
    assert_eq!(
        attempts.recv_timeout(Duration::from_millis(20)),
        Err(RecvTimeoutError::Timeout)
    );
    drop(state);
    thread.join().unwrap();
}

#[test]
fn a_file_task_holds_off_suspend_only() {
    let bus = Bus::new();
    let (_portal, requests, closes) = portal(&bus, Some(0));
    let (_screensaver, events) = screensaver(&bus, "/org/freedesktop/ScreenSaver", 3);
    let leases = acquire(Hold::Suspend, || Ok(bus.connect())).unwrap();
    assert_eq!(leases.len(), 1);
    assert_eq!(
        requests.recv_timeout(WAIT).unwrap(),
        (String::new(), 4, WORKING.into())
    );
    assert_eq!(events.try_recv(), Err(mpsc::TryRecvError::Empty));
    drop(leases);
    closes.recv_timeout(WAIT).unwrap();
}
