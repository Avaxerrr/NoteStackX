//! Fixed GitHub endpoints. Never pass account credentials to the editor.
//! The optional CLI handles its own authentication and redirects.
use nsx_application::updates::{Access, REPOSITORY};
use std::{
    fs::File,
    io::{Read, Seek, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
use ureq::{
    Agent,
    tls::{RootCerts, TlsConfig, TlsProvider},
};
const NETWORK: &str = "Could not reach GitHub. Check your connection and try again.";
const ACCESS: &str = "GitHub could not find the repository. For a private repo, enable GitHub CLI access and sign in with gh.";
const IO: &str = "Unable to write the update. Check disk space and folder permissions.";

pub(super) fn fetch(
    access: Access,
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
    match access {
        Access::Public => {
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
                        ureq::Error::StatusCode(404) => ACCESS,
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
        }
        Access::GitHubCli => {
            let path = cli_path().ok_or(
                "GitHub CLI was not found. Install gh and sign in, or use Release history.",
            )?;
            let mut cmd = Command::new(path);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
            }
            // No shell, repository discovery, user URL, token capture or prompts.
            let mut child = cmd
                .args([
                    "api",
                    "--hostname",
                    "github.com",
                    "-H",
                    &format!("Accept: {accept}"),
                    &endpoint,
                ])
                .env("GH_PROMPT_DISABLED", "1")
                .env("GH_NO_UPDATE_NOTIFIER", "1")
                .env_remove("GH_DEBUG")
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .stdout(Stdio::from(out.try_clone().map_err(|_| IO)?))
                .spawn()
                .map_err(|_| "Unable to start GitHub CLI.")?;
            let start = Instant::now();
            loop {
                let size = out.metadata().map(|m| m.len()).unwrap_or(limit + 1);
                progress.store(size, Ordering::Relaxed);
                match child.try_wait(){
                    Ok(Some(status)) if status.success()=>break,
                    Ok(Some(_))=>return Err("GitHub CLI could not access the release. Check your gh sign-in, repository access and connection.".into()),
                    Ok(None) if size<=limit && start.elapsed()<timeout=>std::thread::sleep(Duration::from_millis(80)),
                    _=>{let _=child.kill();let _=child.wait();return Err("GitHub CLI timed out or exceeded the download limit.".into());}
                }
            }
        }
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

#[cfg(windows)]
fn cli_path() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(root) = std::env::var_os("ProgramFiles") {
        candidates.push(PathBuf::from(root).join("GitHub CLI/gh.exe"));
    }
    if let Some(root) = std::env::var_os("LOCALAPPDATA") {
        let dir = PathBuf::from(root).join("Programs/GitHub CLI");
        candidates.push(dir.join("gh.exe"));
        if let Ok(entries) = std::fs::read_dir(dir) {
            let mut versions = entries
                .flatten()
                .filter(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .bytes()
                        .all(|b| b.is_ascii_digit() || b == b'.')
                })
                .map(|e| e.path().join("bin/gh.exe"))
                .collect::<Vec<_>>();
            versions.sort();
            candidates.extend(versions.into_iter().rev());
        }
    }
    candidates
        .into_iter()
        .find(|p| p.is_absolute() && p.is_file() && crate::pictures::check_local(p).is_ok())
}
#[cfg(not(windows))]
fn cli_path() -> Option<PathBuf> {
    ["/usr/bin/gh", "/usr/local/bin/gh", "/opt/homebrew/bin/gh"]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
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
