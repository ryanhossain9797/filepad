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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Checked {
    Newer(String),
    Latest,
    Failed,
    Off,
}

#[derive(Clone, Default)]
pub struct Update(Arc<OnceLock<Checked>>);

impl Update {
    pub fn check(ctx: egui::Context) -> Self {
        let update = Self::default();
        if switched_off(env::var(SWITCH).ok().as_deref()) {
            let _ = update.0.set(Checked::Off);
            return update;
        }
        let result = update.clone();
        let spawned = thread::Builder::new()
            .name("update-check".to_owned())
            .spawn(move || {
                let _ = result.0.set(judge(OWN, latest().as_deref()));
                ctx.request_repaint();
            });
        if spawned.is_err() {
            let _ = update.0.set(Checked::Failed);
        }
        update
    }

    #[cfg(test)]
    pub fn with(checked: Checked) -> Self {
        let update = Self::default();
        let _ = update.0.set(checked);
        update
    }

    pub fn checked(&self) -> Option<&Checked> {
        self.0.get()
    }

    pub fn available(&self) -> Option<&str> {
        match self.checked()? {
            Checked::Newer(version) => Some(version),
            Checked::Latest | Checked::Failed | Checked::Off => None,
        }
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

fn judge(own: &str, tag: Option<&str>) -> Checked {
    let version = tag.and_then(|tag| tag.strip_prefix('v'));
    match (version.and_then(parse), parse(own)) {
        (Some(latest), Some(own)) if latest > own => {
            Checked::Newer(version.unwrap_or_default().to_owned())
        }
        (Some(_), Some(_)) => Checked::Latest,
        _ => Checked::Failed,
    }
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
