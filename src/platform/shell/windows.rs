use std::path::{Path, PathBuf};

use super::Command;
use crate::platform::EnvChange;

pub fn command(changes: &[EnvChange]) -> Command {
    Command {
        program: crate::platform::var("COMSPEC").unwrap_or_else(|| "cmd.exe".to_owned()),
        args: Vec::new(),
        env: changes
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect(),
    }
}

pub fn cwd(_pid: u32) -> Option<PathBuf> {
    None
}

pub fn deleted(_cwd: &Path) -> bool {
    false
}

pub fn at_prompt(_pid: u32) -> bool {
    false
}

pub fn cd_keys(dir: &Path) -> Option<Vec<u8>> {
    let dir = dir.to_str()?;
    if dir.chars().any(|c| c.is_control() || c == '"') {
        return None;
    }
    Some(format!("cd /d \"{dir}\"\r").into_bytes())
}

pub fn run_keys(script: &Path) -> Option<Vec<u8>> {
    let script = script.to_str()?;
    if script.chars().any(|c| c.is_control() || c == '"') {
        return None;
    }
    Some(format!("\"{script}\"\r").into_bytes())
}
