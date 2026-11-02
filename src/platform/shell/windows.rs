use std::path::{Path, PathBuf};

use super::Command;
use crate::platform::EnvChange;

pub fn command(changes: &[EnvChange]) -> Command {
    Command {
        program: std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".to_owned()),
        args: Vec::new(),
        env: changes
            .iter()
            .filter_map(|(name, value)| Some(((*name).to_owned(), value.clone()?)))
            .collect(),
    }
}

pub fn cwd(_pid: u32) -> Option<PathBuf> {
    None
}

pub fn at_prompt(_pid: u32) -> bool {
    false
}

pub fn cd_keys(dir: &Path) -> Vec<u8> {
    format!("cd /d \"{}\"\r", dir.display()).into_bytes()
}
