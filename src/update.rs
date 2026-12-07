use std::env;
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

use serde_json::Value;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const LATEST: &str = "https://api.github.com/repos/ryanhossain9797/filepad/releases/latest";
pub const OWN: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES: &str = "github.com/ryanhossain9797/filepad/releases";
const TIMEOUT: Duration = Duration::from_secs(20);
const LIMIT: u64 = 1 << 20;
const SWITCH: &str = "FILEPAD_NO_UPDATE_CHECK";

#[derive(Clone, Default)]
pub struct Update(Arc<OnceLock<String>>);

impl Update {
    pub fn check(ctx: egui::Context) -> Self {
        let update = Self::default();
        if switched_off(env::var(SWITCH).ok().as_deref()) {
            return update;
        }
        let found = update.clone();
        let _ = thread::Builder::new()
            .name("update-check".to_owned())
            .spawn(move || {
                if let Some(version) = latest().and_then(|tag| newer(OWN, &tag)) {
                    let _ = found.0.set(version);
                    ctx.request_repaint();
                }
            });
        update
    }

    #[cfg(test)]
    pub fn found(version: &str) -> Self {
        let update = Self::default();
        let _ = update.0.set(version.to_owned());
        update
    }

    pub fn available(&self) -> Option<&str> {
        self.0.get().map(String::as_str)
    }
}

fn switched_off(value: Option<&str>) -> bool {
    value.is_some_and(|value| !value.is_empty() && value != "0")
}

fn latest() -> Option<String> {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::WebPki)
        .unversioned_rustls_crypto_provider(Arc::new(ring()))
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .tls_config(tls)
        .timeout_global(Some(TIMEOUT))
        .user_agent("Filepad")
        .build()
        .into();
    let body = agent
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .call()
        .ok()?
        .into_body()
        .with_config()
        .limit(LIMIT)
        .read_to_string()
        .ok()?;
    tag_name(&body)
}

#[expect(
    deprecated,
    reason = "ring has no post-quantum key exchange, which a public release tag doesn't need"
)]
fn ring() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

fn tag_name(body: &str) -> Option<String> {
    let reply: Value = serde_json::from_str(body).ok()?;
    Some(reply.get("tag_name")?.as_str()?.to_owned())
}

fn newer(own: &str, tag: &str) -> Option<String> {
    let version = tag.strip_prefix('v')?;
    (parse(version)? > parse(own)?).then(|| version.to_owned())
}

fn parse(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.split('.').map(|part| {
        (!part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse().ok())
            .flatten()
    });
    let parsed = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(parsed)
}

#[cfg(test)]
mod tests;
