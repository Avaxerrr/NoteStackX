//! Filesystem and network boundaries for pictures. The UI never requests an
//! external resource without the user's approval for that specific URL.
use nsx_application::rich::MAX_IMAGE_BYTES;
use std::{io::Read, net::IpAddr, path::Path, time::Duration};
use ureq::{
    Agent, Error,
    config::Config,
    http::Uri,
    tls::{RootCerts, TlsConfig, TlsProvider},
    unversioned::{
        resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
        transport::{DefaultConnector, NextTimeout},
    },
};

// Check ancestors in order before touching the next component. Resolve
// neither junctions into shares nor symlinked folders during preview.
pub(super) fn check_local(path: &Path) -> Result<(), String> {
    let invalid = "Choose a picture in a regular local folder.";
    let path = std::path::absolute(path).map_err(|_| invalid)?;
    #[cfg(windows)]
    if !nsx_platform::local_drive(&path) {
        return Err(invalid.into());
    }
    let mut part = std::path::PathBuf::new();
    for component in path.components() {
        part.push(component);
        if !matches!(component, std::path::Component::Normal(_)) {
            continue;
        }
        let info = part.symlink_metadata().map_err(|_| invalid)?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            // FILE_ATTRIBUTE_REPARSE_POINT includes junctions and cloud files.
            if info.file_attributes() & 0x400 != 0 {
                return Err(invalid.into());
            }
        }
        if info.is_symlink() {
            return Err(invalid.into());
        }
    }
    Ok(())
}

#[derive(Debug)]
struct PublicResolver;

fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(addr) => {
            !addr.is_private()
                && !addr.is_loopback()
                && !addr.is_link_local()
                && !addr.is_broadcast()
                && !addr.is_documentation()
                && !matches!(
                    addr.octets(),
                    [0 | 224.., ..]
                        | [100, 64..=127, ..]
                        | [192, 0, 0, _]
                        | [192, 88, 99, _]
                        | [198, 18..=19, ..]
                )
        }
        // Permit global unicast, excluding documentation and transition ranges.
        IpAddr::V6(addr) => {
            matches!(addr.segments()[0], 0x2000..=0x3fff)
                && !matches!(
                    addr.segments(),
                    [0x2001, 0..=0x1ff | 0xdb8, ..] | [0x2002 | 0x3fff, ..]
                )
        }
    }
}
impl Resolver for PublicResolver {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, Error> {
        // Filter the exact addresses passed to the connector, with no second DNS lookup.
        let addrs = DefaultResolver::default().resolve(uri, config, timeout)?;
        if addrs.is_empty() || !addrs.iter().all(|a| a.port() == 443 && public(a.ip())) {
            return Err(Error::HostNotFound);
        }
        Ok(addrs)
    }
}
fn request_uri(url: &str) -> Option<Uri> {
    if url.len() > 2048 || !url.starts_with("https://") {
        return None;
    }
    let uri = url.parse::<Uri>().ok()?;
    let authority = uri.authority()?;
    if authority.as_str().contains('@') || uri.port_u16().is_some_and(|p| p != 443) {
        return None;
    }
    let host = authority.host();
    if !host.contains('.')
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
    {
        return None;
    }
    Some(uri)
}

pub(super) fn fetch(url: &str) -> Result<Vec<u8>, String> {
    let err = "Could not load this HTTPS picture.";
    let uri = request_uri(url).ok_or(err)?;
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let config = Agent::config_builder()
        .tls_config(tls)
        .proxy(None)
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(10)))
        .max_redirects(0)
        .build();
    let agent = Agent::with_parts(config, DefaultConnector::default(), PublicResolver);
    let mut response = agent
        .get(uri)
        .header(
            "Accept",
            "image/png,image/jpeg,image/gif,image/webp,image/svg+xml",
        )
        .call()
        .map_err(|_| err)?;
    if response.status().as_u16() != 200 {
        return Err(err.into());
    }
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_IMAGE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| err)?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err("Image exceeds 4 MiB.".into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn external_picture_restrictions_run_without_network() {
        for url in [
            "http://example.org/a",
            "https://x:y@example.org/a",
            "https://example.org:8888/a",
            "file:///tmp/a",
            "https://intranet/a",
        ] {
            assert!(request_uri(url).is_none());
        }
        assert!(request_uri("https://example.org/image.jpg?a=1").is_some());
        for addr in [
            "127.0.0.1",
            "0.0.0.0",
            "169.254.169.254",
            "192.168.1.1",
            "10.0.0.1",
            "172.16.0.1",
            "::1",
            "::ffff:192.168.1.1",
            "fd00::1",
            "fe80::1",
        ] {
            assert!(!public(addr.parse().unwrap()));
        }
        assert!(public("1.1.1.1".parse().unwrap()));
    }
    #[test]
    fn regular_local_subfolders_are_readable() {
        let dir = tempfile::tempdir().unwrap();
        use nsx_application::Services;
        let path = dir.path().join("local folder").join("画像");
        std::fs::create_dir_all(&path).unwrap();
        let image = path.join("sample photo.png");
        std::fs::write(&image, b"test").unwrap();
        let backend = crate::Backend::default();
        assert_eq!(backend.read_picture(&image).unwrap(), b"test");
        assert!(backend.read_picture(&path).is_err());
    }
}
