mod task;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ::trash::TrashItem;

pub use self::task::{Event, Task};
use crate::files::archive;
use crate::files::entries;
use crate::files::ops::{self, Conflict};
use crate::files::trash;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Couldn't remove {subject}: {source}")]
    Trash {
        subject: String,
        source: ::trash::Error,
    },
    #[error("Couldn't remove {name}: {source}")]
    Delete { name: String, source: io::Error },
    #[error("Couldn't restore {subject}: {why}")]
    Restore { subject: String, why: String },
    #[error("Couldn't delete {subject}: {why}")]
    Purge { subject: String, why: String },
    #[error("Couldn't copy {name}: {source}")]
    Copy { name: String, source: io::Error },
    #[error("Couldn't move {name}{}: {source}", partly_note(*partly))]
    Move {
        name: String,
        source: io::Error,
        partly: bool,
    },
    #[error("Couldn't compress {subject}: {source}")]
    Compress {
        subject: String,
        source: archive::Error,
    },
    #[error("Couldn't extract {name}: {source}")]
    Extract {
        name: String,
        source: archive::Error,
    },
    #[error("Couldn't finish writing to {folder}: {source}")]
    Sync { folder: String, source: io::Error },
    #[error(
        "Something went wrong inside Filepad while working on {subject}, so it stopped and may have left a partial copy"
    )]
    Crashed { subject: String },
    #[error("Cancelled {0}")]
    Cancelled(String),
    #[error(transparent)]
    Refused(#[from] Refusal),
    #[error("Extracted {done} of {total}. {first}{}", more_failed(*.more))]
    SomeExtracted {
        done: usize,
        total: usize,
        first: Box<Error>,
        more: usize,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("{0} already here")]
    AlreadyHere(String),
    #[error("Can't paste {0} inside itself")]
    IntoItself(String),
    #[error("Something called {0} is already here")]
    Taken(String),
}

impl Refusal {
    fn nameless(&self) -> &'static str {
        match self {
            Refusal::AlreadyHere(_) => "refused: already there",
            Refusal::IntoItself(_) => "refused: into itself",
            Refusal::Taken(_) => "refused: the name is taken",
        }
    }
}

fn more_failed(more: usize) -> String {
    match more {
        0 => String::new(),
        n => format!(" (+{n} more failed)"),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Waiting,
    Working,
    Done,
    As(String),
    Partly(String),
    Interrupted(Option<String>),
    Locked,
    Skipped(String),
    Failed(String),
}

pub trait Report {
    fn bytes(&mut self, done: u64, total: u64) -> io::Result<()>;
    fn item(&mut self, index: usize, state: State);
    fn password(&mut self, index: usize, wrong: bool) -> Option<String>;
    fn stopped(&self) -> bool;
}

pub enum Operation {
    Trash(Vec<PathBuf>),
    Delete(Vec<PathBuf>),
    Restore(Vec<TrashItem>),
    Purge(Vec<TrashItem>),
    Copy {
        pairs: Vec<(PathBuf, PathBuf)>,
        conflict: Conflict,
    },
    Move {
        pairs: Vec<(PathBuf, PathBuf)>,
        conflict: Conflict,
    },
    Extract {
        archives: Vec<PathBuf>,
        into: PathBuf,
        conflict: Conflict,
    },
    Compress {
        items: Vec<PathBuf>,
        to: PathBuf,
    },
}

impl Operation {
    pub fn items(&self) -> Vec<String> {
        match self {
            Operation::Trash(paths) | Operation::Delete(paths) => {
                paths.iter().map(|p| name(p)).collect()
            }
            Operation::Restore(items) | Operation::Purge(items) => items
                .iter()
                .map(|item| item.name.to_string_lossy().into_owned())
                .collect(),
            Operation::Copy { pairs, .. } | Operation::Move { pairs, .. } => {
                pairs.iter().map(|(from, _)| name(from)).collect()
            }
            Operation::Extract { archives, .. } => archives.iter().map(|p| name(p)).collect(),
            Operation::Compress { to, .. } => vec![name(to)],
        }
    }

    fn subject(&self) -> String {
        match self {
            Operation::Compress { items, .. } => {
                subject_of(&items.iter().map(|p| name(p)).collect::<Vec<_>>())
            }
            _ => subject_of(&self.items()),
        }
    }

    pub fn title(&self) -> String {
        let subject = self.subject();
        match self {
            Operation::Trash(_) => format!("Moving {subject} to Trash"),
            Operation::Delete(_) => format!("Deleting {subject}"),
            Operation::Purge(_) => format!("Deleting {subject} forever"),
            Operation::Restore(_) => format!("Restoring {subject}"),
            Operation::Copy { pairs, .. } => format!("Copying {subject} to {}", into(pairs)),
            Operation::Move { pairs, .. } => format!("Moving {subject} to {}", into(pairs)),
            Operation::Extract { .. } => format!("Extracting {subject}"),
            Operation::Compress { to, .. } => format!("Compressing {subject} into {}", name(to)),
        }
    }

    pub fn verb(&self) -> &'static str {
        match self {
            Operation::Trash(_) => "moving to Trash",
            Operation::Delete(_) | Operation::Purge(_) => "deleting",
            Operation::Restore(_) => "restoring",
            Operation::Copy { .. } => "copying",
            Operation::Move { .. } => "moving",
            Operation::Extract { .. } => "extracting",
            Operation::Compress { .. } => "compressing",
        }
    }

    fn cancelled(&self, partly: bool) -> Error {
        Error::Cancelled(format!(
            "{} {}{}",
            self.verb(),
            self.subject(),
            partly_note(partly)
        ))
    }

    pub fn run(&self, report: &mut dyn Report) -> Result<String, Error> {
        match self.written(report) {
            Err(err) if err.is_cancelled() => {
                Err(self.cancelled(matches!(err, Error::Move { partly: true, .. })))
            }
            result => result,
        }
    }

    fn written(&self, report: &mut dyn Report) -> Result<String, Error> {
        let result = self.work(report);
        let Some(folder) = self.writes_into() else {
            return result;
        };
        match ops::sync_folder(folder) {
            Err(source) if result.is_ok() => Err(Error::Sync {
                folder: name(folder),
                source,
            }),
            _ => result,
        }
    }

    fn writes_into(&self) -> Option<&Path> {
        match self {
            Operation::Trash(_)
            | Operation::Delete(_)
            | Operation::Restore(_)
            | Operation::Purge(_) => None,
            Operation::Copy { pairs, .. } | Operation::Move { pairs, .. } => {
                pairs.first().and_then(|(_, to)| to.parent())
            }
            Operation::Extract { into, .. } => Some(into),
            Operation::Compress { to, .. } => to.parent(),
        }
    }

    fn work(&self, report: &mut dyn Report) -> Result<String, Error> {
        let subject = self.subject();
        match self {
            Operation::Trash(paths) => {
                one_by_one(paths, report, |path| {
                    ops::trash(std::slice::from_ref(path)).map_err(|source| Error::Trash {
                        subject: name(path),
                        source,
                    })
                })?;
                Ok(format!("Moved {subject} to Trash"))
            }
            Operation::Delete(paths) => {
                one_by_one(paths, report, |path| {
                    ops::delete_permanently(path).map_err(|source| Error::Delete {
                        name: name(path),
                        source,
                    })
                })?;
                Ok(format!("Deleted {subject}"))
            }
            Operation::Restore(items) => {
                one_by_one(items, report, |item| {
                    trash::restore(vec![item.clone()]).map_err(|why| Error::Restore {
                        subject: item.name.to_string_lossy().into_owned(),
                        why,
                    })
                })?;
                Ok(format!("Restored {subject}"))
            }
            Operation::Purge(items) => {
                one_by_one(items, report, |item| {
                    trash::purge(std::slice::from_ref(item)).map_err(|why| Error::Purge {
                        subject: item.name.to_string_lossy().into_owned(),
                        why,
                    })
                })?;
                Ok(format!("Deleted {subject}"))
            }
            Operation::Copy { pairs, conflict } => {
                transfer(pairs, *conflict, true, &subject, report)
            }
            Operation::Move { pairs, conflict } => {
                transfer(pairs, *conflict, false, &subject, report)
            }
            Operation::Extract {
                archives,
                into,
                conflict,
            } => extract_all(archives, into, *conflict, report),
            Operation::Compress { items, to } => {
                report.item(0, State::Working);
                let Ok(total) = sum_sizes(items.iter(), report) else {
                    report.item(0, State::Waiting);
                    return Err(cancelled());
                };
                let mut done = 0;
                let result = archive::compress(items, to, &mut |n| {
                    done += n;
                    report.bytes(done, total)
                });
                match result {
                    Ok(skipped) => {
                        report.item(0, State::Done);
                        Ok(format!(
                            "Compressed {subject} into {}{}",
                            name(to),
                            ops::skipped_note(skipped)
                        ))
                    }
                    Err(source) => {
                        report.item(0, failed(source.is_cancelled(), source.to_string()));
                        Err(Error::Compress { subject, source })
                    }
                }
            }
        }
    }
}

impl Error {
    pub fn is_cancelled(&self) -> bool {
        match self {
            Error::Cancelled(_) => true,
            Error::Copy { source, .. } | Error::Move { source, .. } => ops::is_cancelled(source),
            Error::Compress { source, .. } | Error::Extract { source, .. } => source.is_cancelled(),
            _ => false,
        }
    }

    pub fn reason(&self) -> String {
        match self {
            Error::Trash { source, .. } => source.to_string(),
            Error::Delete { source, .. }
            | Error::Copy { source, .. }
            | Error::Move { source, .. }
            | Error::Sync { source, .. } => source.to_string(),
            Error::Restore { why, .. } | Error::Purge { why, .. } => why.clone(),
            Error::Compress { source, .. } | Error::Extract { source, .. } => source.to_string(),
            other => other.to_string(),
        }
    }

    pub fn nameless(&self) -> String {
        match self {
            Error::Trash { .. } => "the Trash refused it".to_owned(),
            Error::Restore { .. } | Error::Purge { .. } => "the Trash refused it".to_owned(),
            Error::Delete { source, .. }
            | Error::Copy { source, .. }
            | Error::Move { source, .. } => source.kind().to_string(),
            Error::Sync { source, .. } => format!("finishing the writes: {}", source.kind()),
            Error::Compress { source, .. } | Error::Extract { source, .. } => {
                archive_nameless(source)
            }
            Error::Crashed { .. } => "crashed".to_owned(),
            Error::Cancelled(_) => "cancelled".to_owned(),
            Error::Refused(refusal) => refusal.nameless().to_owned(),
            Error::SomeExtracted {
                done, total, first, ..
            } => format!(
                "{done} of {total} extracted, first failure: {}",
                first.nameless()
            ),
        }
    }
}

fn archive_nameless(error: &archive::Error) -> String {
    match error {
        archive::Error::Taken(_) => "the name is taken".to_owned(),
        archive::Error::Entry { source, .. } | archive::Error::Io(source) => {
            source.kind().to_string()
        }
        archive::Error::Unreadable(format, _) => format!("not a readable {format} archive"),
        archive::Error::Zip(_) => "not a readable zip archive".to_owned(),
        other => other.to_string(),
    }
}

fn one_by_one<T>(
    items: &[T],
    report: &mut dyn Report,
    mut act: impl FnMut(&T) -> Result<(), Error>,
) -> Result<(), Error> {
    for (i, item) in items.iter().enumerate() {
        go_on(report)?;
        report.item(i, State::Working);
        match act(item) {
            Ok(()) => report.item(i, State::Done),
            Err(err) => {
                report.item(i, failed(err.is_cancelled(), err.reason()));
                return Err(err);
            }
        }
    }
    Ok(())
}

fn failed(cancelled: bool, reason: String) -> State {
    if cancelled {
        State::Waiting
    } else {
        State::Failed(reason)
    }
}

fn partly_note(partly: bool) -> &'static str {
    if partly {
        " after part of it had moved"
    } else {
        ""
    }
}

fn go_on(report: &dyn Report) -> Result<(), Error> {
    if report.stopped() {
        return Err(cancelled());
    }
    Ok(())
}

fn cancelled() -> Error {
    Error::Cancelled(String::new())
}

fn sizes(pairs: &[(PathBuf, PathBuf)], report: &dyn Report) -> io::Result<u64> {
    sum_sizes(pairs.iter().map(|(from, _)| from), report)
}

fn sum_sizes<'a>(
    mut paths: impl Iterator<Item = &'a PathBuf>,
    report: &dyn Report,
) -> io::Result<u64> {
    paths.try_fold(0, |total, path| {
        match ops::size_of(path, &|| report.stopped()) {
            Err(err) if ops::is_cancelled(&err) => Err(err),
            size => Ok(total + size.unwrap_or(0)),
        }
    })
}

fn transfer(
    pairs: &[(PathBuf, PathBuf)],
    conflict: Conflict,
    copy: bool,
    subject: &str,
    report: &mut dyn Report,
) -> Result<String, Error> {
    check(pairs, conflict, copy, subject, report)?;
    let mut total = copy
        .then(|| sizes(pairs, report))
        .transpose()
        .map_err(|_| cancelled())?;
    let (mut done, mut skipped, mut left, mut renamed) = (0, 0, false, Vec::new());
    let mut special = 0;
    for (i, (from, wanted)) in pairs.iter().enumerate() {
        go_on(report)?;
        report.item(i, State::Working);
        let to = destination(wanted, conflict, &mut renamed);
        let mut changed = false;
        let result = {
            let mut progress = |n: u64| {
                if n == 0 {
                    return if report.stopped() {
                        Err(io::Error::other(ops::Cancelled))
                    } else {
                        Ok(())
                    };
                }
                let total = match total {
                    Some(total) => total,
                    None => *total.insert(done + sizes(&pairs[i..], &*report)?),
                };
                done += n;
                report.bytes(done, total)
            };
            if copy {
                ops::copy(from, &to, conflict.overwrites(), &mut progress).map(|skipped| {
                    ops::Moved {
                        skipped,
                        left: false,
                    }
                })
            } else {
                ops::move_tracked(
                    from,
                    &to,
                    conflict.overwrites(),
                    &mut progress,
                    &mut changed,
                )
            }
        };
        match result {
            Ok(moved) => {
                skipped += moved.skipped;
                left |= moved.left;
                let state = if moved.skipped > 0
                    && fs::symlink_metadata(from).is_ok_and(|meta| ops::is_special(&meta))
                {
                    special += 1;
                    State::Skipped("it's a special file".to_owned())
                } else if moved.left {
                    State::Partly("some items stayed behind".to_owned())
                } else if to == *wanted {
                    State::Done
                } else {
                    State::As(name(&to))
                };
                report.item(i, state);
            }
            Err(source) => {
                let cancelled = ops::is_cancelled(&source);
                report.item(
                    i,
                    if changed {
                        State::Interrupted((!cancelled).then(|| source.to_string()))
                    } else {
                        failed(cancelled, source.to_string())
                    },
                );
                return Err(transfer_error(name(from), source, copy, changed));
            }
        }
    }
    let (verb, done_verb) = if copy {
        ("copy", "Copied")
    } else {
        ("move", "Moved")
    };
    if special == pairs.len() {
        return Ok(format!(
            "Didn't {verb} {subject}: special files are skipped"
        ));
    }
    let what = if special > 0 {
        format!("{} of {} items", pairs.len() - special, pairs.len())
    } else {
        subject.to_owned()
    };
    Ok(format!(
        "{done_verb} {what}{}{}{}",
        renamed_note(&renamed, pairs.len()),
        ops::skipped_note(skipped),
        left_note(left)
    ))
}

fn transfer_error(name: String, source: io::Error, copy: bool, partly: bool) -> Error {
    if copy {
        Error::Copy { name, source }
    } else {
        Error::Move {
            name,
            source,
            partly,
        }
    }
}

fn check(
    pairs: &[(PathBuf, PathBuf)],
    conflict: Conflict,
    copy: bool,
    subject: &str,
    report: &dyn Report,
) -> Result<(), Error> {
    if !(copy && conflict == Conflict::Rename) {
        let mut known: Option<(&Path, &Path, bool)> = None;
        for (from, to) in pairs {
            let (Some(source), Some(target)) = (from.parent(), to.parent()) else {
                continue;
            };
            if from.file_name() != to.file_name() {
                continue;
            }
            let same = match known {
                Some((s, t, same)) if s == source && t == target => same,
                _ => {
                    go_on(report)?;
                    let same = ops::same_folder(source, target);
                    known = Some((source, target, same));
                    same
                }
            };
            if same {
                return Err(Refusal::AlreadyHere(subject.to_owned()).into());
            }
        }
    }
    for (from, to) in pairs {
        go_on(report)?;
        if ops::is_inside(to, from) {
            return Err(Refusal::IntoItself(name(from)).into());
        }
    }
    if conflict == Conflict::Fail {
        for (_, to) in pairs {
            go_on(report)?;
            if fs::symlink_metadata(to).is_ok() {
                return Err(Refusal::Taken(name(to)).into());
            }
        }
    }
    Ok(())
}

#[derive(Default)]
struct Extracted<'a> {
    outputs: Vec<(&'a Path, PathBuf)>,
    failures: Vec<Error>,
    skipped: usize,
    links: usize,
    special: usize,
}

impl<'a> Extracted<'a> {
    fn record(
        &mut self,
        index: usize,
        path: &'a Path,
        result: Result<archive::Extracted, archive::Error>,
        report: &mut dyn Report,
    ) -> Result<(), Error> {
        match result {
            Ok(out) => {
                self.links += out.skipped_links;
                self.special += out.skipped_special;
                report.item(index, State::As(name(&out.output)));
                self.outputs.push((path, out.output));
            }
            Err(source) if source.is_cancelled() => {
                report.item(index, State::Waiting);
                return Err(Error::Cancelled(String::new()));
            }
            Err(source) => {
                report.item(index, State::Failed(source.to_string()));
                self.failures.push(Error::Extract {
                    name: name(path),
                    source,
                });
            }
        }
        Ok(())
    }

    fn finish(self) -> Result<String, Error> {
        let mut notes = match self.links {
            0 => String::new(),
            1 => " (skipped 1 link)".to_owned(),
            n => format!(" (skipped {n} links)"),
        } + &ops::skipped_note(self.special);
        if self.skipped > 0 {
            notes = format!("{notes} ({} left out without a password)", self.skipped);
        }
        let attempted = self.outputs.len() + self.failures.len();
        let mut failures = self.failures.into_iter();
        let Some(first) = failures.next() else {
            return Ok(match self.outputs.as_slice() {
                [] => format!("Nothing extracted{notes}"),
                [(path, folder)] => {
                    format!("Extracted {} into {}{notes}", name(path), name(folder))
                }
                many => format!("Extracted {} archives{notes}", many.len()),
            });
        };
        if self.outputs.is_empty() && failures.len() == 0 {
            return Err(first);
        }
        Err(Error::SomeExtracted {
            done: self.outputs.len(),
            total: attempted,
            first: Box::new(first),
            more: failures.len(),
        })
    }
}

fn extract_all(
    archives: &[PathBuf],
    into: &Path,
    conflict: Conflict,
    report: &mut dyn Report,
) -> Result<String, Error> {
    let mut total = 0;
    for path in archives {
        go_on(report)?;
        total += archive::size_of(path, None);
    }
    let mut done = 0;
    let mut extract = |path: &Path, password: Option<&str>, report: &mut dyn Report| {
        archive::extract(path, into, conflict, password, &mut |n| {
            done += n;
            report.bytes(done, total.max(done))
        })
    };
    let mut outcome = Extracted::default();
    let mut locked = Vec::new();
    for (i, path) in archives.iter().enumerate() {
        go_on(report)?;
        if let Some(first) = archive::first_part_of(path).filter(|first| archives.contains(first)) {
            report.item(i, State::Skipped(format!("Part of {}", name(&first))));
            continue;
        }
        report.item(i, State::Working);
        match extract(path, None, report) {
            Err(archive::Error::NeedsPassword | archive::Error::WrongPassword) => {
                report.item(i, State::Locked);
                locked.push(i);
            }
            result => outcome.record(i, path, result, report)?,
        }
    }
    for i in locked {
        let path = &archives[i];
        let mut wrong = false;
        loop {
            go_on(report)?;
            let Some(password) = report.password(i, wrong) else {
                go_on(report)?;
                report.item(i, State::Skipped("Left out without a password".to_owned()));
                outcome.skipped += 1;
                break;
            };
            report.item(i, State::Working);
            match extract(path, Some(&password), report) {
                Err(archive::Error::NeedsPassword | archive::Error::WrongPassword) => {
                    report.item(i, State::Locked);
                    wrong = true;
                }
                result => {
                    outcome.record(i, path, result, report)?;
                    break;
                }
            }
        }
    }
    outcome.finish()
}

fn subject_of(names: &[String]) -> String {
    match names {
        [one] => one.clone(),
        many => entries::items(many.len()),
    }
}

fn into(pairs: &[(PathBuf, PathBuf)]) -> String {
    pairs
        .first()
        .and_then(|(_, to)| to.parent())
        .map(|dir| match dir.file_name() {
            Some(name) => name.to_string_lossy().into_owned(),
            None => dir.display().to_string(),
        })
        .unwrap_or_default()
}

fn destination(to: &Path, conflict: Conflict, renamed: &mut Vec<PathBuf>) -> PathBuf {
    if conflict != Conflict::Rename {
        return to.to_owned();
    }
    let free = ops::free_name(to);
    if free != to {
        renamed.push(free.clone());
    }
    free
}

fn left_note(left: bool) -> String {
    if left {
        " (some items stayed behind)".to_owned()
    } else {
        String::new()
    }
}

fn renamed_note(renamed: &[PathBuf], total: usize) -> String {
    match renamed {
        [] => String::new(),
        [one] if total == 1 => format!(" as {}", name(one)),
        many => format!(" ({} renamed)", many.len()),
    }
}

fn name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests;
