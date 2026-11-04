use std::io;
use std::path::{Path, PathBuf};

use ::trash::TrashItem;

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
    #[error("Couldn't move {name}: {source}")]
    Move { name: String, source: io::Error },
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
    #[error("Extracted {done} of {total}. {first}{}", more_failed(*.more))]
    SomeExtracted {
        done: usize,
        total: usize,
        first: Box<Error>,
        more: usize,
    },
}

fn more_failed(more: usize) -> String {
    match more {
        0 => String::new(),
        n => format!(" (+{n} more failed)"),
    }
}

pub struct Locked {
    pub archive: PathBuf,
    pub into: PathBuf,
    pub conflict: Conflict,
    pub wrong: bool,
}

pub enum Job {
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
        password: Option<String>,
    },
    Compress {
        items: Vec<PathBuf>,
        to: PathBuf,
    },
}

impl Job {
    pub(super) fn paths(&self) -> Vec<PathBuf> {
        match self {
            Job::Trash(paths) | Job::Delete(paths) => paths.clone(),
            Job::Restore(items) | Job::Purge(items) => items.iter().map(trash::key).collect(),
            Job::Extract { archives, .. } => archives.clone(),
            Job::Compress { items, to } => items.iter().chain([to]).cloned().collect(),
            Job::Copy { pairs, .. } | Job::Move { pairs, .. } => pairs
                .iter()
                .flat_map(|(from, to)| [from.clone(), to.clone()])
                .collect(),
        }
    }

    pub(super) fn subject(&self) -> String {
        let first = match self {
            Job::Restore(items) | Job::Purge(items) => {
                return match items.as_slice() {
                    [one] => one.name.to_string_lossy().into_owned(),
                    many => entries::items(many.len()),
                };
            }
            Job::Trash(paths) | Job::Delete(paths) => paths.first(),
            Job::Extract { archives, .. } => archives.first(),
            Job::Compress { items, .. } => items.first(),
            Job::Copy { pairs, .. } | Job::Move { pairs, .. } => {
                pairs.first().map(|(from, _)| from)
            }
        };
        match self.len() {
            1 => first.map_or_default(|p| name(p)),
            n => entries::items(n),
        }
    }

    pub(super) fn len(&self) -> usize {
        match self {
            Job::Trash(paths) | Job::Delete(paths) => paths.len(),
            Job::Restore(items) | Job::Purge(items) => items.len(),
            Job::Extract { archives, .. } => archives.len(),
            Job::Compress { items, .. } => items.len(),
            Job::Copy { pairs, .. } | Job::Move { pairs, .. } => pairs.len(),
        }
    }

    pub(super) fn running_text(&self) -> String {
        let subject = self.subject();
        match self {
            Job::Trash(_) => format!("Moving {subject} to Trash…"),
            Job::Delete(_) | Job::Purge(_) => format!("Deleting {subject}…"),
            Job::Restore(_) => format!("Restoring {subject}…"),
            Job::Copy { .. } => format!("Copying {subject}…"),
            Job::Move { .. } => format!("Moving {subject}…"),
            Job::Extract { .. } => format!("Extracting {subject}…"),
            Job::Compress { .. } => format!("Compressing {subject}…"),
        }
    }

    pub(super) fn cancelled(&self) -> Error {
        let text = self.running_text();
        let mut chars = text.trim_end_matches('…').chars();
        let lowered = chars
            .next()
            .map(|first| first.to_lowercase().chain(chars).collect())
            .unwrap_or_default();
        Error::Cancelled(lowered)
    }

    pub(super) fn run(
        &self,
        claim: &mut dyn FnMut(&Path),
        report: &mut dyn FnMut(u64, u64) -> io::Result<()>,
        locked: &mut Vec<Locked>,
    ) -> Result<String, Error> {
        let result = self.work(claim, report, locked);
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
            Job::Trash(_) | Job::Delete(_) | Job::Restore(_) | Job::Purge(_) => None,
            Job::Copy { pairs, .. } | Job::Move { pairs, .. } => {
                pairs.first().and_then(|(_, to)| to.parent())
            }
            Job::Extract { into, .. } => Some(into),
            Job::Compress { to, .. } => to.parent(),
        }
    }

    fn trash_work(&self, subject: String) -> Result<String, Error> {
        match self {
            Job::Trash(paths) => ops::trash(paths)
                .map(|()| format!("Moved {subject} to Trash"))
                .map_err(|source| Error::Trash { subject, source }),
            Job::Restore(items) => trash::restore(items.clone())
                .map(|()| format!("Restored {subject}"))
                .map_err(|why| Error::Restore { subject, why }),
            Job::Purge(items) => trash::purge(items)
                .map(|()| format!("Deleted {subject}"))
                .map_err(|why| Error::Purge { subject, why }),
            _ => Ok(String::new()),
        }
    }

    fn work(
        &self,
        claim: &mut dyn FnMut(&Path),
        report: &mut dyn FnMut(u64, u64) -> io::Result<()>,
        locked: &mut Vec<Locked>,
    ) -> Result<String, Error> {
        let subject = self.subject();
        match self {
            Job::Trash(_) | Job::Restore(_) | Job::Purge(_) => self.trash_work(subject),
            Job::Delete(paths) => {
                for path in paths {
                    report(0, 0)
                        .and_then(|()| ops::delete_permanently(path))
                        .map_err(|source| Error::Delete {
                            name: name(path),
                            source,
                        })?;
                }
                Ok(format!("Deleted {subject}"))
            }
            Job::Copy { pairs, conflict } => {
                let total = pairs
                    .iter()
                    .map(|(from, _)| ops::size_of(from).unwrap_or(0))
                    .sum();
                let (mut done, mut skipped, mut renamed) = (0, 0, Vec::new());
                for (from, to) in pairs {
                    let to = destination(to, *conflict, &mut renamed);
                    claim(&to);
                    skipped += ops::copy(from, &to, conflict.overwrites(), &mut |n| {
                        done += n;
                        report(done, total)
                    })
                    .map_err(|source| Error::Copy {
                        name: name(from),
                        source,
                    })?;
                }
                Ok(format!(
                    "Copied {subject}{}{}",
                    renamed_note(&renamed, pairs.len()),
                    ops::skipped_note(skipped)
                ))
            }
            Job::Move { pairs, conflict } => {
                let mut total = None;
                let (mut done, mut skipped, mut renamed) = (0, 0, Vec::new());
                for (i, (from, to)) in pairs.iter().enumerate() {
                    let to = destination(to, *conflict, &mut renamed);
                    claim(&to);
                    skipped += ops::move_to(from, &to, conflict.overwrites(), &mut |n| {
                        let total = *total.get_or_insert_with(|| {
                            let rest: u64 = pairs[i..]
                                .iter()
                                .map(|(from, _)| ops::size_of(from).unwrap_or(0))
                                .sum();
                            done + rest
                        });
                        done += n;
                        report(done, total)
                    })
                    .map_err(|source| Error::Move {
                        name: name(from),
                        source,
                    })?;
                }
                Ok(format!(
                    "Moved {subject}{}{}",
                    renamed_note(&renamed, pairs.len()),
                    ops::skipped_note(skipped)
                ))
            }
            Job::Extract {
                archives,
                into,
                conflict,
                password,
            } => {
                let password = password.as_deref();
                let to = Target {
                    into,
                    conflict: *conflict,
                    password,
                };
                extract_all(archives, &to, claim, report, locked)
            }
            Job::Compress { items, to } => {
                let total = items.iter().map(|i| ops::size_of(i).unwrap_or(0)).sum();
                let mut done = 0;
                archive::compress(items, to, &mut |n| {
                    done += n;
                    report(done, total)
                })
                .map(|skipped| {
                    format!(
                        "Compressed {subject} into {}{}",
                        name(to),
                        ops::skipped_note(skipped)
                    )
                })
                .map_err(|source| Error::Compress { subject, source })
            }
        }
    }
}

struct Target<'a> {
    into: &'a Path,
    conflict: Conflict,
    password: Option<&'a str>,
}

fn extract_all(
    archives: &[PathBuf],
    to: &Target<'_>,
    claim: &mut dyn FnMut(&Path),
    report: &mut dyn FnMut(u64, u64) -> io::Result<()>,
    locked: &mut Vec<Locked>,
) -> Result<String, Error> {
    let total = archives
        .iter()
        .map(|a| archive::size_of(a, to.password))
        .sum();
    let mut done = 0;
    let (mut extracted, mut failures) = (Vec::new(), Vec::new());
    let (mut links, mut special) = (0, 0);
    for path in archives {
        let result = archive::extract(path, to.into, to.conflict, to.password, claim, &mut |n| {
            done += n;
            report(done, total)
        });
        match result {
            Ok(out) => {
                links += out.skipped_links;
                special += out.skipped_special;
                extracted.push((path, out.folder));
            }
            Err(source @ (archive::Error::NeedsPassword | archive::Error::WrongPassword)) => {
                locked.push(Locked {
                    archive: path.clone(),
                    into: to.into.to_path_buf(),
                    conflict: to.conflict,
                    wrong: matches!(source, archive::Error::WrongPassword),
                });
            }
            Err(source) => failures.push(Error::Extract {
                name: name(path),
                source,
            }),
        }
    }

    let skipped = match links {
        0 => String::new(),
        1 => " (skipped 1 link)".to_owned(),
        n => format!(" (skipped {n} links)"),
    } + &ops::skipped_note(special);
    let attempted = extracted.len() + failures.len();
    let mut failures = failures.into_iter();
    let Some(first) = failures.next() else {
        return Ok(match extracted.as_slice() {
            [] => String::new(),
            [(path, folder)] => format!("Extracted {} into {}{skipped}", name(path), name(folder)),
            many => format!("Extracted {} archives{skipped}", many.len()),
        });
    };
    if extracted.is_empty() && failures.len() == 0 {
        return Err(first);
    }
    Err(Error::SomeExtracted {
        done: extracted.len(),
        total: attempted,
        first: Box::new(first),
        more: failures.len(),
    })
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
