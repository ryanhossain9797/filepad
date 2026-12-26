#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use self::linux as os;
#[cfg(windows)]
use self::windows as os;

use std::path::{Path, PathBuf};

pub struct Command {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

pub fn command() -> Command {
    os::command(super::child_env())
}

pub fn cwd(pid: u32) -> Option<PathBuf> {
    os::cwd(pid)
}

pub fn at_prompt(pid: u32) -> bool {
    os::at_prompt(pid)
}

pub fn deleted(cwd: &Path) -> bool {
    os::deleted(cwd)
}

pub fn cd_keys(dir: &Path) -> Option<Vec<u8>> {
    os::cd_keys(dir)
}

pub fn run_keys(script: &Path) -> Option<Vec<u8>> {
    os::run_keys(script)
}
