//! Anonymous HTTPS requests to the public release API and GitHub asset hosts.
use nsx_application::updates::REPOSITORY;
use std::{
    fs::File,
    io::{Read, Seek, Write},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use ureq::{
    Agent,
    tls::{RootCerts, TlsConfig, TlsProvider},
};
const NETWORK: &str = "Could not reach GitHub. Check your connection and try again.";
const UNAVAILABLE: &str = "Public updates are unavailable. The repository may be private or missing. Try Release history in your browser.";
const IO: &str = "Unable to write the update. Check disk space and folder permissions.";

pub(super) fn fetch(
    asset: Option<u64>,
    out: &mut File,
    limit: u64,
    progress: &AtomicU64,
) -> Result<(), String> {
    let endpoint = match asset {
        Some(id) => format!("repos/{REPOSITORY}/releases/assets/{id}"),
        None => format!("repos/{REPOSITORY}/releases?per_page=50"),
    };
    let accept = if asset.is_some() {
        "application/octet-stream"
    } else {
        "application/vnd.github+json"
    };
    let timeout = Duration::from_secs(if asset.is_some() { 120 } else { 15 });
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let agent: Agent = Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(timeout))
        .build()
        .into();
    let request = |url: &str| {
        agent
            .get(url)
            .header("User-Agent", "NoteStackX")
            .header("Accept", accept)
            .call()
            .map_err(|e| match e {
                ureq::Error::StatusCode(404) if asset.is_some() => {
                    "This download is no longer available. Check for updates again."
                }
                ureq::Error::StatusCode(404) => UNAVAILABLE,
                ureq::Error::StatusCode(403 | 429) => {
                    "GitHub declined the request or hit a rate limit. Try again later."
                }
                _ => NETWORK,
            })
    };
    let mut response = request(&format!("https://api.github.com/{endpoint}"))?;
    if asset.is_some() && response.status().is_redirection() {
        let url = response
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .filter(|s| allowed_redirect(s))
            .ok_or("GitHub returned an unexpected download host.")?;
        response = request(url)?;
    }
    if response.status().as_u16() != 200 {
        return Err(NETWORK.into());
    }
    let mut body = response.body_mut().as_reader().take(limit + 1);
    let mut chunk = [0; 32768];
    loop {
        let n = body.read(&mut chunk).map_err(|_| NETWORK)?;
        if n == 0 {
            break;
        }
        out.write_all(&chunk[..n]).map_err(|_| IO)?;
        progress.fetch_add(n as u64, Ordering::Relaxed);
    }
    if out.metadata().map_err(|_| IO)?.len() > limit {
        return Err("GitHub response exceeded the allowed size.".into());
    }
    out.rewind().map_err(|_| IO.into())
}

fn allowed_redirect(s: &str) -> bool {
    s.starts_with("https://release-assets.githubusercontent.com/")
        || s.starts_with("https://objects.githubusercontent.com/")
}

#[test]
fn asset_redirects_stay_on_github() {
    assert!(allowed_redirect(
        "https://release-assets.githubusercontent.com/file"
    ));
    assert!(!allowed_redirect(
        "https://release-assets.githubusercontent.com.example.org/file"
    ));
    assert!(!allowed_redirect(
        "http://objects.githubusercontent.com/file"
    ));
}
