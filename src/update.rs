pub mod install;

use std::env;
use std::path::PathBuf;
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
const SUMS: &str = "SHA256SUMS";
const SIGNATURE: &str = "SHA256SUMS.minisig";
const HIGHLIGHTS: usize = 8;
const HIGHLIGHT_LENGTH: usize = 400;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub url: String,
    pub size: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub appimage: Option<Asset>,
    pub sums: Option<Asset>,
    pub signature: Option<Asset>,
    pub highlights: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Checked {
    Newer(Release),
    Latest,
    Failed,
}

#[derive(Clone, Default)]
pub struct Update(Arc<OnceLock<Checked>>);

impl Update {
    pub fn check(ctx: egui::Context) -> Self {
        let update = Self::default();
        let result = update.clone();
        let spawned = thread::Builder::new()
            .name("update-check".to_owned())
            .spawn(move || {
                let checked = match latest() {
                    Ok(body) => {
                        let checked = judge(OWN, Some(&body));
                        if matches!(checked, Checked::Failed) {
                            log::warn!("update check: no usable release in the reply");
                        }
                        checked
                    }
                    Err(why) => {
                        log::warn!("update check failed: {why}");
                        Checked::Failed
                    }
                };
                match &checked {
                    Checked::Newer(release) => log::info!(
                        "update check: {} is out; AppImage for this computer: {}, signed: {}",
                        release.version,
                        release.appimage.is_some(),
                        release.sums.is_some() && release.signature.is_some()
                    ),
                    Checked::Latest => log::info!("update check: this is the latest version"),
                    Checked::Failed => {}
                }
                let _ = result.0.set(checked);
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

    pub fn available(&self) -> Option<&Release> {
        match self.checked()? {
            Checked::Newer(release) => Some(release),
            Checked::Latest | Checked::Failed => None,
        }
    }
}

pub fn appimage_name() -> String {
    format!("Filepad-{}.AppImage", env::consts::ARCH)
}

pub fn running_appimage() -> Option<PathBuf> {
    let path = PathBuf::from(crate::platform::var_os("APPIMAGE")?);
    (path.is_absolute() && path.is_file()).then_some(path)
}

pub fn skipped(version: &str, ignore_until: Option<&str>) -> bool {
    match (parse(version), ignore_until.and_then(parse)) {
        (Some(version), Some(until)) => version <= until,
        _ => false,
    }
}

fn agent(body: Duration) -> ureq::Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::WebPki)
        .unversioned_rustls_crypto_provider(Arc::new(ring()))
        .build();
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .tls_config(tls)
        .user_agent("Filepad")
        .timeout_connect(Some(TIMEOUT))
        .timeout_recv_response(Some(TIMEOUT))
        .timeout_recv_body(Some(body));
    config.build().into()
}

fn latest() -> Result<String, ureq::Error> {
    agent(TIMEOUT)
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .call()?
        .into_body()
        .with_config()
        .limit(LIMIT)
        .read_to_string()
}

#[expect(
    deprecated,
    reason = "ring has no post-quantum key exchange, which a public release tag doesn't need"
)]
fn ring() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

fn judge(own: &str, body: Option<&str>) -> Checked {
    let Some(reply) = body.and_then(|body| serde_json::from_str::<Value>(body).ok()) else {
        return Checked::Failed;
    };
    let tag = reply.get("tag_name").and_then(Value::as_str);
    let version = tag.and_then(|tag| tag.strip_prefix('v'));
    match (version.and_then(parse), parse(own)) {
        (Some(latest), Some(own)) if latest > own => {
            let asset = |name: &str| asset(&reply, name);
            Checked::Newer(Release {
                version: version.unwrap_or_default().to_owned(),
                appimage: asset(&appimage_name()),
                sums: asset(SUMS),
                signature: asset(SIGNATURE),
                highlights: reply
                    .get("body")
                    .and_then(Value::as_str)
                    .map(highlights)
                    .unwrap_or_default(),
            })
        }
        (Some(_), Some(_)) => Checked::Latest,
        _ => Checked::Failed,
    }
}

fn asset(reply: &Value, name: &str) -> Option<Asset> {
    let asset = reply
        .get("assets")?
        .as_array()?
        .iter()
        .find(|asset| asset.get("name").and_then(Value::as_str) == Some(name))?;
    Some(Asset {
        url: asset.get("browser_download_url")?.as_str()?.to_owned(),
        size: asset.get("size")?.as_u64()?,
    })
}

fn highlights(body: &str) -> Vec<String> {
    body.lines()
        .map(str::trim)
        .skip_while(|line| !line.eq_ignore_ascii_case("## Highlights"))
        .skip(1)
        .filter(|line| !line.is_empty())
        .map_while(|line| line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")))
        .take(HIGHLIGHTS)
        .map(|line| {
            line.replace("**", "")
                .replace('`', "")
                .chars()
                .take(HIGHLIGHT_LENGTH)
                .collect()
        })
        .collect()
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
