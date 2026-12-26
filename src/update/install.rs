use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use minisign_verify::{PublicKey, Signature};
use sha2::{Digest, Sha256};

use super::{Release, appimage_name};
use crate::files::ops;
use crate::platform;
use crate::worker::{Job, Outbox, Stop, Throttle, Wake};

type Progress<'a> = dyn FnMut(u64, u64) -> io::Result<()> + 'a;

pub type Install = Job<(u64, u64), Result<(), Error>>;

const KEYS: &[&str] = &[include_str!("../../packaging/minisign.pub")];
const SMALL: u64 = 64 << 10;
const LARGEST: u64 = 512 << 20;
const DOWNLOAD: Duration = Duration::from_mins(10);
const SELF_CHECK: Duration = Duration::from_secs(60);
const CHUNK: usize = 64 << 10;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("this release has no AppImage for this computer")]
    NoAppImage,
    #[error("this release isn't signed")]
    Unsigned,
    #[error("its signature doesn't match Filepad's release key")]
    BadSignature,
    #[error("its signature is for {0}, not this release")]
    WrongRelease(String),
    #[error("its signed checksums don't list {0}")]
    NotListed(String),
    #[error("the download doesn't match its signed checksum")]
    BadChecksum,
    #[error("the download is too large")]
    TooLarge,
    #[error("the download isn't an AppImage")]
    NotAnAppImage,
    #[error("the new version didn't start: {0}")]
    SelfCheck(String),
    #[error("couldn't download it: {0}")]
    Download(String),
    #[error(
        "something went wrong inside Filepad, so it stopped and may have left a partial download"
    )]
    Crashed,
    #[error("{0}")]
    Io(#[from] io::Error),
}

impl Error {
    pub fn is_cancelled(&self) -> bool {
        matches!(self, Error::Io(e) if ops::is_cancelled(e))
    }
}

trait Fetch {
    fn open(&self, url: &str) -> Result<(Box<dyn Read>, Option<u64>), Error>;
}

struct Https;

impl Fetch for Https {
    fn open(&self, url: &str) -> Result<(Box<dyn Read>, Option<u64>), Error> {
        let response = super::agent(DOWNLOAD)
            .get(url)
            .call()
            .map_err(|why| Error::Download(why.to_string()))?;
        let length = response
            .headers()
            .get("content-length")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse().ok());
        let body = response
            .into_body()
            .into_with_config()
            .limit(LARGEST + 1)
            .reader();
        Ok((Box::new(body), length))
    }
}

fn install(
    release: &Release,
    target: &Path,
    fetch: &dyn Fetch,
    keys: &[&str],
    progress: &mut Progress,
) -> Result<(), Error> {
    let appimage = release.appimage.as_ref().ok_or(Error::NoAppImage)?;
    let (Some(sums), Some(signature)) = (&release.sums, &release.signature) else {
        return Err(Error::Unsigned);
    };
    log::info!("updating {} to {}", target.display(), release.version);
    let signature = small(fetch, &signature.url)?;
    let sums = small(fetch, &sums.url)?;
    let sums = verified(&sums, &signature, keys, &release.version)?;
    log::info!("the checksums' signature is good");
    let name = appimage_name();
    let expected = checksum(sums, &name).ok_or(Error::NotListed(name))?;
    let mut failure = None;
    let replaced = ops::replace_via_part(target, |part| {
        prepare(
            part,
            fetch,
            &appimage.url,
            appimage.size,
            expected,
            &release.version,
            progress,
        )
        .map_err(|why| {
            let io = io::Error::other(why.to_string());
            failure = Some(why);
            io
        })
    });
    if let Err(io) = replaced {
        return Err(failure.unwrap_or(Error::Io(io)));
    }
    ops::sync_folder_of(target);
    log::info!("replaced the AppImage with {}", release.version);
    Ok(())
}

pub fn start(release: Release, target: PathBuf, wake: Wake) -> Install {
    Job::spawn(
        "update",
        wake,
        move |outbox, stop| {
            let result = install(&release, &target, &Https, KEYS, &mut reporter(outbox, stop));
            match &result {
                Ok(()) => log::info!("updating finished"),
                Err(why) => log::warn!("updating failed: {why}"),
            }
            result
        },
        crashed,
    )
}

fn reporter<'a>(
    outbox: &'a Outbox<(u64, u64), Result<(), Error>>,
    stop: &'a Stop,
) -> impl FnMut(u64, u64) -> io::Result<()> + 'a {
    let mut throttle = Throttle::default();
    move |done, total| {
        if stop.requested() {
            return Err(io::Error::other(ops::Cancelled));
        }
        if throttle.due() {
            outbox.send((done, total));
        }
        Ok(())
    }
}

fn crashed() -> Result<(), Error> {
    log::warn!("updating failed: crashed");
    Err(Error::Crashed)
}

fn small(fetch: &dyn Fetch, url: &str) -> Result<Vec<u8>, Error> {
    let (body, _) = fetch.open(url)?;
    let mut bytes = Vec::new();
    body.take(SMALL + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > SMALL {
        return Err(Error::TooLarge);
    }
    Ok(bytes)
}

fn verified<'a>(
    sums: &'a [u8],
    signature: &[u8],
    keys: &[&str],
    version: &str,
) -> Result<&'a str, Error> {
    let signature = std::str::from_utf8(signature)
        .ok()
        .and_then(|text| Signature::decode(text).ok())
        .ok_or(Error::BadSignature)?;
    let trusted = keys
        .iter()
        .filter_map(|key| PublicKey::decode(key).ok())
        .any(|key| key.verify(sums, &signature, false).is_ok());
    if !trusted {
        return Err(Error::BadSignature);
    }
    let comment = signature.trusted_comment();
    if comment != format!("Filepad v{version}") {
        return Err(Error::WrongRelease(comment.to_owned()));
    }
    std::str::from_utf8(sums).map_err(|_| Error::BadSignature)
}

fn checksum(sums: &str, name: &str) -> Option<[u8; 32]> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.split_once(' ')?;
        let file = file.trim_start_matches(' ').trim_start_matches('*');
        (file == name).then(|| hex(hash)).flatten()
    })
}

fn hex(text: &str) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    for (byte, pair) in out.iter_mut().zip(text.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

fn prepare(
    part: &Path,
    fetch: &dyn Fetch,
    url: &str,
    size: u64,
    expected: [u8; 32],
    version: &str,
    progress: &mut Progress,
) -> Result<(), Error> {
    let (body, length) = fetch.open(url)?;
    log::info!("downloading {} bytes", length.unwrap_or(size));
    download(body, length.unwrap_or(size), part, expected, progress)?;
    log::info!("the download matches its signed checksum");
    if !is_appimage(part)? {
        return Err(Error::NotAnAppImage);
    }
    if let Some(mode) = platform::fs::with_mode(0o755) {
        let _ = fs::set_permissions(part, mode);
    }
    self_check(part, version)?;
    log::info!("the new version passed its self-check");
    Ok(())
}

fn download(
    mut body: Box<dyn Read>,
    total: u64,
    part: &Path,
    expected: [u8; 32],
    progress: &mut Progress,
) -> Result<(), Error> {
    if total > LARGEST {
        return Err(Error::TooLarge);
    }
    let mut file = OpenOptions::new().write(true).create_new(true).open(part)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; CHUNK];
    let mut done = 0;
    progress(0, total)?;
    loop {
        let read = body.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        done += read as u64;
        if done > LARGEST {
            return Err(Error::TooLarge);
        }
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read])?;
        progress(done, total.max(done))?;
    }
    file.sync_all()?;
    if hasher.finalize().as_slice() != expected {
        return Err(Error::BadChecksum);
    }
    Ok(())
}

fn is_appimage(path: &Path) -> io::Result<bool> {
    let mut head = [0; 11];
    let mut file = File::open(path)?;
    if file.read_exact(&mut head).is_err() {
        return Ok(false);
    }
    Ok(head[..4] == *b"\x7fELF" && head[8..] == *b"AI\x02")
}

pub fn restart(target: &Path) -> io::Result<()> {
    log::info!("restarting into {}", target.display());
    let mut command = Command::new(target);
    command
        .args(std::env::args_os().skip(1))
        .stdin(Stdio::null());
    for variable in ["APPIMAGE", "APPDIR", "ARGV0", "OWD"] {
        command.env_remove(variable);
    }
    command.spawn().map(drop)
}

fn self_check(path: &Path, version: &str) -> Result<(), Error> {
    let mut command = Command::new(path);
    command
        .arg("--self-check")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for variable in ["APPIMAGE", "APPDIR", "ARGV0", "OWD"] {
        command.env_remove(variable);
    }
    for (key, value) in platform::child_env() {
        command.env(key, value);
    }
    let mut child = command
        .spawn()
        .map_err(|why| Error::SelfCheck(why.to_string()))?;
    let out = child.stdout.take().map(collect);
    let err = child.stderr.take().map(collect);
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() > SELF_CHECK {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::SelfCheck(
                "it didn't answer within a minute".to_owned(),
            ));
        }
        thread::sleep(Duration::from_millis(50));
    };
    let said = out.and_then(|out| out.join().ok()).unwrap_or_default();
    let complaint = err.and_then(|err| err.join().ok()).unwrap_or_default();
    let expected = format!("Filepad {version}");
    if status.success() && said.trim() == expected {
        Ok(())
    } else if status.success() {
        Err(Error::SelfCheck(format!("it said {:?}", said.trim())))
    } else {
        let last = complaint.lines().rev().find(|line| !line.trim().is_empty());
        Err(Error::SelfCheck(match last {
            Some(line) => format!(
                "{status}: {}",
                line.trim().chars().take(300).collect::<String>()
            ),
            None => status.to_string(),
        }))
    }
}

fn collect(stream: impl Read + Send + 'static) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut stream = stream;
        let mut text = String::new();
        let _ = (&mut stream).take(SMALL).read_to_string(&mut text);
        let _ = io::copy(&mut stream, &mut io::sink());
        text
    })
}

#[cfg(test)]
mod tests;
