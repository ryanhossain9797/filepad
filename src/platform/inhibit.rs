use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::Duration;

use futures_lite::{StreamExt, future};
use zbus::{
    Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Variant, connection,
};

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const REASON: &str = "Filepad is playing media";
const TIMEOUT: Duration = Duration::from_secs(3);
const SCREENSAVER: &str = "org.freedesktop.ScreenSaver";

pub struct Inhibitor {
    sender: Sender<bool>,
    active: bool,
}

impl Inhibitor {
    pub fn new() -> Option<Self> {
        if !cfg!(target_os = "linux") {
            return None;
        }
        let (sender, receiver) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("playback-inhibit".into())
            .spawn(move || {
                worker(&receiver, || acquire(connect));
            });
        if let Err(why) = thread {
            eprintln!("Filepad couldn't start playback inhibition: {why}");
            return None;
        }
        Some(Self {
            sender,
            active: false,
        })
    }

    pub fn set_active(&mut self, active: bool) {
        if active != self.active {
            self.active = active;
            let _ = self.sender.send(active);
        }
    }

    #[cfg(test)]
    pub(crate) fn recording() -> (Self, Receiver<bool>) {
        let (sender, receiver) = mpsc::channel();
        (
            Self {
                sender,
                active: false,
            },
            receiver,
        )
    }
}

fn worker<L>(receiver: &Receiver<bool>, mut acquire: impl FnMut() -> Option<L>) {
    let mut lease = None;
    while let Ok(mut active) = receiver.recv() {
        loop {
            match receiver.try_recv() {
                Ok(next) => active = next,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        if active && lease.is_none() {
            lease = acquire();
        } else if !active {
            lease = None;
        }
    }
}

fn connect() -> zbus::Result<Connection> {
    zbus::block_on(
        connection::Builder::session()
            .method_timeout(TIMEOUT)
            .build(),
    )
}

fn acquire(connect: impl Fn() -> zbus::Result<Connection>) -> Option<Vec<Lease>> {
    let mut leases = Vec::new();
    for (name, acquire) in [
        ("screensaver", Lease::screensaver as fn(_) -> _),
        ("idle/suspend portal", Lease::portal as fn(_) -> _),
    ] {
        match connect().and_then(acquire) {
            Ok(lease) => leases.push(lease),
            Err(why) => eprintln!("Filepad couldn't inhibit {name}: {why}"),
        }
    }
    (!leases.is_empty()).then_some(leases)
}

enum Handle {
    Portal(OwnedObjectPath),
    Screensaver { path: &'static str, cookie: u32 },
}

struct Lease {
    connection: Connection,
    handle: Option<Handle>,
}

impl Lease {
    fn portal(connection: Connection) -> zbus::Result<Self> {
        let mut lease = Self {
            connection,
            handle: None,
        };
        zbus::block_on(future::or(
            async {
                let rule = MatchRule::builder()
                    .msg_type(zbus::message::Type::Signal)
                    .sender(DESTINATION)
                    .interface("org.freedesktop.portal.Request")
                    .member("Response")
                    .build()?;
                let mut responses =
                    MessageStream::for_match_rule(rule, &lease.connection, None).await?;
                let options = HashMap::from([("reason", Variant::from(REASON))]);
                let handle: OwnedObjectPath = lease
                    .connection
                    .call_method(
                        Some(DESTINATION),
                        PATH,
                        Some("org.freedesktop.portal.Inhibit"),
                        "Inhibit",
                        &("", 4_u32 | 8_u32, options),
                    )
                    .await?
                    .body()
                    .deserialize()?;
                lease.handle = Some(Handle::Portal(handle.clone()));
                while let Some(response) = responses.next().await {
                    let response = response?;
                    if response.header().path() != Some(&handle.as_ref()) {
                        continue;
                    }
                    let (status, _): (u32, HashMap<String, OwnedVariant>) =
                        response.body().deserialize()?;
                    return if status == 0 {
                        Ok(())
                    } else {
                        Err(zbus::Error::Failure(format!("portal response {status}")))
                    };
                }
                Err(zbus::Error::Failure("portal response stream closed".into()))
            },
            async {
                async_io::Timer::after(TIMEOUT).await;
                Err(zbus::Error::Failure("portal response timed out".into()))
            },
        ))?;
        Ok(lease)
    }

    fn screensaver(connection: Connection) -> zbus::Result<Self> {
        let mut lease = Self {
            connection,
            handle: None,
        };
        let mut error = zbus::Error::InterfaceNotFound;
        for path in ["/org/freedesktop/ScreenSaver", "/ScreenSaver"] {
            match zbus::block_on(lease.connection.call_method(
                Some(SCREENSAVER),
                path,
                Some(SCREENSAVER),
                "Inhibit",
                &("Filepad", REASON),
            )) {
                Ok(reply) => {
                    lease.handle = Some(Handle::Screensaver {
                        path,
                        cookie: reply.body().deserialize()?,
                    });
                    return Ok(lease);
                }
                Err(why) => error = why,
            }
        }
        Err(error)
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        zbus::block_on(async {
            match &self.handle {
                Some(Handle::Portal(handle)) => {
                    let _ = self
                        .connection
                        .call_method(
                            Some(DESTINATION),
                            handle,
                            Some("org.freedesktop.portal.Request"),
                            "Close",
                            &(),
                        )
                        .await;
                }
                Some(Handle::Screensaver { path, cookie }) => {
                    let _ = self
                        .connection
                        .call_method(
                            Some(SCREENSAVER),
                            *path,
                            Some(SCREENSAVER),
                            "UnInhibit",
                            &(cookie,),
                        )
                        .await;
                }
                None => {}
            }
            let _ = self.connection.clone().close().await;
        });
    }
}

#[cfg(test)]
mod tests;
