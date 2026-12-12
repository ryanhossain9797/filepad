use std::ffi::{OsStr, OsString};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rars::{
    Archive, ArchiveFamily, ArchiveReadOptions, ArchiveReader, AttrSource, ErrorKind,
    ExtractedEntryMeta,
};

use super::{Error, Sink, enclosed};
use crate::platform::fs as native;

const WORKSPACE_LIMIT: u64 = 2 << 30;
const CHUNKS_IN_FLIGHT: usize = 4;

fn options(password: Option<&str>) -> ArchiveReadOptions<'_> {
    ArchiveReadOptions::with_optional_password(password.map(str::as_bytes))
        .with_max_reader_workspace_bytes(WORKSPACE_LIMIT)
}

#[derive(Clone, Copy)]
enum Check {
    PasswordVerified,
    ChecksumOnly,
}

fn failure(err: &rars::Error, password: Option<&str>, check: Check) -> Error {
    match (err.kind(), password, check) {
        (ErrorKind::PasswordRequired, None, _) => Error::NeedsPassword,
        (ErrorKind::PasswordRequired | ErrorKind::BadPassword, Some(_), _)
        | (ErrorKind::ChecksumMismatch, Some(_), Check::ChecksumOnly) => Error::WrongPassword,
        (ErrorKind::Io | ErrorKind::SourceChanged, _, _) => {
            Error::Io(io::Error::other(err.to_string()))
        }
        _ => Error::Unreadable("RAR", err.to_string()),
    }
}

fn opening(password: Option<&str>) -> impl Fn(rars::Error) -> Error + '_ {
    move |err| failure(&err, password, Check::PasswordVerified)
}

fn volumes(archive: &Path, password: Option<&str>) -> Result<Vec<Archive>, Error> {
    let open = |path: &Path| {
        ArchiveReader::read_path_with_options(path, options(password)).map_err(opening(password))
    };
    let first = open(archive)?;
    if !first.is_volume() {
        return Ok(vec![first]);
    }
    if first.is_first_volume() == Some(false) {
        return Err(Error::LaterPart);
    }
    let mut set = Vec::new();
    let next = |index| {
        first
            .volume_path(archive, index)
            .filter(|path| path.is_file())
    };
    let rest: Vec<PathBuf> = (1..).map_while(next).collect();
    set.push(first);
    for path in rest {
        set.push(open(&path)?);
    }
    Ok(set)
}

pub(super) fn size(archive: &Path, password: Option<&str>) -> u64 {
    volumes(archive, password)
        .and_then(|set| rars::volume_members(&set).map_err(opening(password)))
        .map_or(0, |members| {
            members
                .iter()
                .filter(|m| !m.meta.is_directory && !m.meta.is_redirection)
                .map(|m| m.meta.unpacked_size)
                .sum()
        })
}

fn part_digits(stem: &OsStr) -> Option<(usize, usize)> {
    let bytes = stem.as_encoded_bytes();
    let dot = bytes
        .iter()
        .rposition(|&b| b == b'.')
        .filter(|&dot| dot > 0)?;
    let part = &bytes[dot + 1..];
    let numbered = part.len() > 4
        && part[..4].eq_ignore_ascii_case(b"part")
        && part[4..].iter().all(u8::is_ascii_digit);
    numbered.then_some((dot, dot + 5))
}

pub(super) fn first_part_stem(stem: &OsStr) -> OsString {
    let Some((dot, _)) = part_digits(stem) else {
        return stem.to_owned();
    };
    // SAFETY: `dot` splits the stem's own encoded bytes right before an ASCII '.', which `from_encoded_bytes_unchecked` allows. ~keep
    unsafe { OsStr::from_encoded_bytes_unchecked(&stem.as_encoded_bytes()[..dot]) }.to_owned()
}

pub(super) fn numbered_volume_first(name: &OsStr) -> Option<OsString> {
    let bytes = name.as_encoded_bytes();
    let dot = bytes
        .iter()
        .rposition(|&b| b == b'.')
        .filter(|&dot| dot > 0)?;
    let extension = &bytes[dot + 1..];
    let numbered = extension.len() >= 3
        && extension[0].eq_ignore_ascii_case(&b'r')
        && extension[1..].iter().all(u8::is_ascii_digit);
    if !numbered {
        return None;
    }
    let mut first = bytes[..=dot].to_vec();
    first.extend_from_slice(if extension[0] == b'R' { b"RAR" } else { b"rar" });
    // SAFETY: the name is its own bytes up to and including an ASCII '.', then ASCII letters. ~keep
    Some(unsafe { OsString::from_encoded_bytes_unchecked(first) })
}

pub(super) fn first_part_name(stem: &OsStr, suffix: &[u8]) -> Option<OsString> {
    let (_, digits) = part_digits(stem)?;
    let bytes = stem.as_encoded_bytes();
    let number = &bytes[digits..];
    let later = std::str::from_utf8(number)
        .ok()
        .and_then(|n| n.parse::<u64>().ok())
        .is_some_and(|n| n > 1);
    if !later {
        return None;
    }
    let mut name = bytes[..digits].to_vec();
    name.extend(std::iter::repeat_n(b'0', number.len() - 1));
    name.push(b'1');
    name.extend_from_slice(suffix);
    // SAFETY: the name is the stem's own bytes up to its ASCII digits, then ASCII digits and the suffix's own bytes, split only at ASCII characters. ~keep
    Some(unsafe { OsString::from_encoded_bytes_unchecked(name) })
}

enum Item {
    Folder(ExtractedEntryMeta),
    File(ExtractedEntryMeta, Receiver<Vec<u8>>),
}

struct Chunks(SyncSender<Vec<u8>>);

impl Write for Chunks {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0
            .send(buf.to_vec())
            .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Received {
    chunks: Receiver<Vec<u8>>,
    pending: Vec<u8>,
    at: usize,
}

impl Read for Received {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while self.at == self.pending.len() {
            match self.chunks.recv() {
                Ok(chunk) => {
                    self.pending = chunk;
                    self.at = 0;
                }
                Err(_) => return Ok(0),
            }
        }
        let n = buf.len().min(self.pending.len() - self.at);
        buf[..n].copy_from_slice(&self.pending[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

fn relative(meta: &ExtractedEntryMeta) -> Option<PathBuf> {
    let name: Vec<u8> = meta
        .name_bytes()
        .iter()
        .map(|&b| if b == b'\\' { b'/' } else { b })
        .collect();
    enclosed(&native::path_from_bytes(name))
}

fn mode(meta: &ExtractedEntryMeta) -> Option<u32> {
    (meta.attr_source == AttrSource::Unix).then_some((meta.file_attr & 0o7777) as u32)
}

fn modified(meta: &ExtractedEntryMeta) -> Option<SystemTime> {
    let time = meta.modified?;
    let seconds = u64::try_from(time.unix_seconds()).ok()?;
    Some(UNIX_EPOCH + Duration::new(seconds, time.nanoseconds()))
}

fn write_entries(items: &Receiver<Item>, sink: &mut Sink<'_>) -> Result<(), Error> {
    for item in items {
        sink.check()?;
        match item {
            Item::Folder(meta) => {
                if let Some(relative) = relative(&meta) {
                    sink.folder(&relative)?;
                }
            }
            Item::File(meta, chunks) => {
                let mut data = Received {
                    chunks,
                    pending: Vec::new(),
                    at: 0,
                };
                match relative(&meta) {
                    Some(relative) => {
                        sink.file(&relative, &mut data, mode(&meta), modified(&meta))?;
                    }
                    None => {
                        io::copy(&mut data, &mut io::sink())?;
                    }
                }
            }
        }
    }
    Ok(())
}

pub(super) fn extract(
    archive: &Path,
    password: Option<&str>,
    stem: &mut OsString,
    sink: &mut Sink<'_>,
) -> Result<(), Error> {
    let set = volumes(archive, password)?;
    if set.len() > 1 || set[0].is_volume() {
        *stem = first_part_stem(stem);
    }
    let members = rars::volume_members(&set).map_err(opening(password))?;
    let encrypted = members.iter().any(|m| m.meta.is_encrypted);
    if password.is_none() && encrypted {
        return Err(Error::NeedsPassword);
    }
    let check = if encrypted && set[0].family() == ArchiveFamily::Rar15To40 {
        Check::ChecksumOnly
    } else {
        Check::PasswordVerified
    };
    let (send, items) = mpsc::sync_channel(0);
    thread::scope(|scope| {
        let decoder = thread::Builder::new()
            .name("rar-decode".into())
            .spawn_scoped(scope, move || {
                rars::extract_volumes_to_with_options(&set, options(password), |meta| {
                    if meta.is_directory {
                        send.send(Item::Folder(meta.clone()))
                            .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))?;
                        return Ok(Box::new(io::sink()) as Box<dyn Write>);
                    }
                    let (chunks, received) = mpsc::sync_channel(CHUNKS_IN_FLIGHT);
                    send.send(Item::File(meta.clone(), received))
                        .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))?;
                    Ok(Box::new(Chunks(chunks)) as Box<dyn Write>)
                })
            })?;
        let written = write_entries(&items, sink);
        drop(items);
        let decoded = decoder
            .join()
            .unwrap_or(Err(rars::Error::InvalidHeader("the RAR decoder panicked")));
        written?;
        decoded.map_err(|err| failure(&err, password, check))?;
        sink.check()?;
        Ok(())
    })
}
