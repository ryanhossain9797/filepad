use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use super::Command;
use crate::platform::EnvChange;

pub fn command(changes: &[EnvChange]) -> Command {
    Command {
        program: "env".to_owned(),
        args: env_args(changes, shell()),
        env: changes
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone().unwrap_or_default()))
            .collect(),
    }
}

pub fn cwd(pid: u32) -> Option<PathBuf> {
    fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

pub fn at_prompt(pid: u32) -> bool {
    let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return false;
    };
    let fields: Vec<&str> = stat
        .rsplit_once(')')
        .map_or_default(|(_, rest)| rest.split_whitespace().collect());
    fields.len() > 5 && fields[2] == fields[5]
}

pub fn cd_keys(dir: &Path) -> Vec<u8> {
    let mut keys = b"\x05\x15 cd -- ".to_vec();
    keys.extend(quoted(dir.as_os_str().as_bytes()));
    keys.push(b'\r');
    keys
}

fn env_args(changes: &[EnvChange], shell: String) -> Vec<String> {
    let terminal = [
        ("TERM", Some("xterm-256color".to_owned())),
        ("COLORTERM", Some("truecolor".to_owned())),
    ];
    let mut removed = Vec::new();
    let mut set = Vec::new();
    for (name, value) in changes.iter().cloned().chain(terminal) {
        match value {
            Some(value) => set.push(format!("{name}={value}")),
            None => removed.extend(["-u".to_owned(), name.to_owned()]),
        }
    }
    removed.into_iter().chain(set).chain([shell]).collect()
}

fn shell() -> String {
    std::env::var("SHELL")
        .ok()
        .filter(|shell| runnable(shell))
        .or_else(|| {
            ["/bin/bash", "/bin/sh"]
                .into_iter()
                .find(|shell| runnable(shell))
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "/bin/sh".to_owned())
}

fn runnable(shell: &str) -> bool {
    !shell.is_empty()
        && !shell.contains('=')
        && fs::metadata(shell)
            .is_ok_and(|meta| crate::platform::fs::is_executable(Path::new(shell), &meta))
}

fn quoted(bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![b'\''];
    for &byte in bytes {
        if byte == b'\'' {
            out.extend(b"'\\''");
        } else {
            out.push(byte);
        }
    }
    out.push(b'\'');
    out
}

#[cfg(test)]
mod tests;
