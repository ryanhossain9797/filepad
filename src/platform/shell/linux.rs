use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::Command;
use crate::platform::EnvChange;

pub fn command(changes: &[EnvChange]) -> Command {
    Command {
        program: shell(),
        args: Vec::new(),
        env: environment(changes),
    }
}

pub fn cwd(pid: u32) -> Option<PathBuf> {
    fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

pub fn deleted(cwd: &Path) -> bool {
    cwd.as_os_str().as_bytes().ends_with(b" (deleted)")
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

fn typed(path: &Path, before: &[u8]) -> Option<Vec<u8>> {
    let bytes = path.as_os_str().as_bytes();
    if bytes.iter().any(|&byte| byte < b' ' || byte == 0x7f) {
        return None;
    }
    let mut keys = before.to_vec();
    keys.extend(quoted(bytes));
    keys.push(b'\r');
    Some(keys)
}

pub fn cd_keys(dir: &Path) -> Option<Vec<u8>> {
    typed(dir, b"\x05\x15 cd -- ")
}

pub fn run_keys(script: &Path) -> Option<Vec<u8>> {
    typed(script, b"\x05\x15")
}

fn environment(changes: &[EnvChange]) -> Vec<(String, String)> {
    let terminal = [("TERM", "xterm-256color"), ("COLORTERM", "truecolor")];
    changes
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .chain(terminal)
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect()
}

fn shell() -> String {
    let uid = fs::metadata("/proc/self").map(|meta| meta.uid());
    let accounts = fs::read_to_string("/etc/passwd").unwrap_or_default();
    uid.ok()
        .and_then(|uid| login_shell(&accounts, uid))
        .filter(|shell| runnable(shell))
        .or_else(|| {
            ["/bin/bash", "/bin/sh"]
                .into_iter()
                .find(|shell| runnable(shell))
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "/bin/sh".to_owned())
}

fn login_shell(accounts: &str, uid: u32) -> Option<String> {
    accounts.lines().find_map(|line| {
        let fields: Vec<&str> = line.split(':').collect();
        (fields.len() == 7 && fields[2].parse() == Ok(uid)).then(|| fields[6].to_owned())
    })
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
