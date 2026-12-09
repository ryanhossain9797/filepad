use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::panic::{self, PanicHookInfo};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::thread;
use std::time::Duration;

use directories::ProjectDirs;
use log::{Level, LevelFilter, Log, Metadata, Record};

pub const FILE: &str = "filepad.log";
const OLD: &str = "filepad.old.log";
const CAP: u64 = 1 << 20;
const FULL: &str = "The log is full; later lines are left out\n";
const FLUSH_WAIT: Duration = Duration::from_secs(1);

static PATH: OnceLock<PathBuf> = OnceLock::new();
static HOME: OnceLock<Option<String>> = OnceLock::new();

enum Message {
    Line(String),
    Flush(SyncSender<()>),
}

struct Logger {
    sender: Sender<Message>,
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        ours(metadata.target()) && metadata.level() <= Level::Info
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            let now = jiff::Timestamp::now();
            let text = private(&record.args().to_string());
            let _ = self.sender.send(Message::Line(line(
                &format!("{now:.3}"),
                record.level(),
                record.target(),
                &text,
            )));
        }
    }

    fn flush(&self) {
        let (done, wait) = mpsc::sync_channel(1);
        if self.sender.send(Message::Flush(done)).is_ok() {
            let _ = wait.recv_timeout(FLUSH_WAIT);
        }
    }
}

pub fn start() {
    let Some(dir) = folder() else {
        return;
    };
    let Ok(file) = open(&dir) else {
        return;
    };
    let (sender, receiver) = mpsc::channel();
    let writer = thread::Builder::new()
        .name("log".into())
        .spawn(move || write_lines(file, &receiver));
    if writer.is_err() || log::set_boxed_logger(Box::new(Logger { sender })).is_err() {
        return;
    }
    log::set_max_level(LevelFilter::Info);
    let _ = PATH.set(dir.join(FILE));
    let default = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        log::error!("{}", panicked(info));
        log::logger().flush();
        default(info);
    }));
}

pub fn path() -> Option<&'static Path> {
    PATH.get().map(PathBuf::as_path)
}

pub fn folder() -> Option<PathBuf> {
    let dirs = ProjectDirs::from("io.github", "ryanhossain9797", "Filepad")?;
    Some(
        dirs.state_dir()
            .unwrap_or_else(|| dirs.data_local_dir())
            .to_owned(),
    )
}

pub fn private(text: &str) -> String {
    let home = HOME.get_or_init(|| {
        dirs::home_dir()
            .and_then(|home| {
                home.to_str()
                    .map(|home| home.trim_end_matches('/').to_owned())
            })
            .filter(|home| !home.is_empty())
    });
    match home {
        Some(home) => without_home(text, home),
        None => text.to_owned(),
    }
}

fn without_home(text: &str, home: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(home) {
        let after = &rest[at + home.len()..];
        out.push_str(&rest[..at]);
        if after.is_empty() || after.starts_with(['/', ' ', '"', '\'', ')', ',', ':']) {
            out.push('~');
        } else {
            out.push_str(home);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

fn ours(target: &str) -> bool {
    target == "filepad" || target.starts_with("filepad::")
}

fn line(time: &str, level: Level, target: &str, text: &str) -> String {
    let place = target.strip_prefix("filepad::").unwrap_or(target);
    let mut line = format!("{time} {level:<5} {place}: ");
    for (i, part) in text.lines().enumerate() {
        if i > 0 {
            line.push_str(" | ");
        }
        line.push_str(part);
    }
    line.push('\n');
    line
}

fn panicked(info: &PanicHookInfo) -> String {
    let thread = thread::current();
    let mut text = format!("panicked in {}", thread.name().unwrap_or("a thread"));
    if let Some(at) = info.location() {
        let _ = write!(text, " at {}:{}", at.file(), at.line());
    }
    let payload = info
        .payload()
        .downcast_ref::<&str>()
        .map(|why| (*why).to_owned())
        .or_else(|| info.payload().downcast_ref::<String>().cloned());
    if let Some(why) = payload {
        let _ = write!(text, ": {why}");
    }
    text
}

fn open(dir: &Path) -> io::Result<File> {
    fs::create_dir_all(dir)?;
    match fs::rename(dir.join(FILE), dir.join(OLD)) {
        Err(why) if why.kind() != io::ErrorKind::NotFound => return Err(why),
        _ => {}
    }
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(dir.join(FILE))
}

fn write_lines(mut file: File, messages: &Receiver<Message>) {
    let mut written = 0;
    let mut full = false;
    for message in messages {
        match message {
            Message::Line(line) if !full => {
                let length = line.len() as u64;
                if written + length + FULL.len() as u64 > CAP {
                    full = true;
                    let _ = file.write_all(FULL.as_bytes());
                } else if file.write_all(line.as_bytes()).is_ok() {
                    written += length;
                }
            }
            Message::Line(_) => {}
            Message::Flush(done) => {
                let _ = file.sync_data();
                let _ = done.send(());
            }
        }
    }
}

#[cfg(test)]
mod tests;
