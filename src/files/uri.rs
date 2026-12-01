use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::platform::fs as native;

const ALLOWED: &[u8] = b"-._~!$&'()*+,;=:@/";
const SCHEME: &str = "file://";

pub fn encode(path: &Path) -> String {
    let mut uri = SCHEME.to_owned();
    for &byte in path.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || ALLOWED.contains(&byte) {
            uri.push(byte as char);
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

pub fn decode(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix(SCHEME)?.as_bytes();
    let mut bytes = Vec::with_capacity(rest.len());
    let mut at = 0;
    while at < rest.len() {
        if rest[at] == b'%' {
            let hex = std::str::from_utf8(rest.get(at + 1..at + 3)?).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            bytes.push(rest[at]);
            at += 1;
        }
    }
    let path = native::path_from_bytes(bytes);
    path.has_root().then_some(path)
}

#[cfg(test)]
mod tests;
