use super::*;
use percent_encoding::percent_decode_str;
use std::path::Path;

#[derive(PartialEq, Eq, Debug)]
pub(super) enum Source {
    Local(PathBuf),
    Parent(PathBuf),
    Remote,
    Inline,
}

impl Source {
    pub fn parse(key: &str, doc: Option<&Path>) -> Option<Self> {
        if let Some((mime, data)) = key.split_once(";base64,")
            && matches!(
                mime,
                "data:image/png"
                    | "data:image/jpeg"
                    | "data:image/gif"
                    | "data:image/webp"
                    | "data:image/svg+xml"
            )
            && data.len() <= 512 * 1024
        {
            return Some(Self::Inline);
        }
        if key.len() > 2048 || key.chars().any(char::is_control) {
            return None;
        }
        if let Some(url) = key.strip_prefix("https://") {
            let domain = url.split(['/', '?', '#']).next()?;
            let host = domain.strip_suffix(":443").unwrap_or(domain);
            if url.is_ascii()
                && host.contains('.')
                && host
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
                && !url.contains([' ', '\\'])
            {
                return Some(Self::Remote);
            }
            return None;
        }
        let mut path = doc?.parent()?.to_owned();
        let name = percent_decode_str(key).decode_utf8().ok()?;
        if name.chars().any(char::is_control)
            || name.contains(['\\', ':', '?', '*', '"', '<', '>', '|', '#'])
        {
            return None;
        }
        let ext = Path::new(&*name)
            .extension()?
            .to_str()?
            .to_ascii_lowercase();
        if !matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg"
        ) {
            return None;
        }
        let mut parent = false;
        for part in name.split('/') {
            if part == "." {
                continue;
            }
            if part == ".." {
                parent = true;
                if !path.pop() {
                    return None;
                }
                continue;
            }
            if part.is_empty() || part.ends_with([' ', '.']) || part.len() > 255 {
                return None;
            }
            let stem = part.split('.').next()?.trim_end().to_ascii_uppercase();
            if matches!(
                stem.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            ) || ["COM", "LPT"].iter().any(|p| {
                stem.strip_prefix(p)
                    .is_some_and(|s| s.chars().count() == 1 && s.chars().all(char::is_numeric))
            }) {
                return None;
            }
            path.push(part);
        }
        Some(if parent {
            Self::Parent(path)
        } else {
            Self::Local(path)
        })
    }
    pub fn automatic(&self) -> bool {
        matches!(self, Self::Local(_) | Self::Inline)
    }
    pub fn read(&self, services: &dyn Services, key: &str) -> Result<image::Handle, String> {
        let bytes = match self {
            Self::Local(p) | Self::Parent(p) => services.read_picture(p)?,
            Self::Remote => services.remote_picture(key)?,
            Self::Inline => STANDARD
                .decode(key.split_once(',').ok_or("Invalid picture.")?.1)
                .map_err(|_| "Invalid picture.")?,
        };
        thumbnail(&bytes)
    }
}

pub(super) fn source_gallery(
    services: &dyn Services,
    text: &str,
    doc: Option<&Path>,
    mut cached: Vec<(String, image::Handle)>,
) -> Vec<(String, image::Handle)> {
    let mut gallery = Vec::new();
    for event in Parser::new(text)
        .filter(|e| matches!(e, Event::Start(Tag::Image { .. })))
        .take(64)
    {
        let Event::Start(Tag::Image { dest_url, .. }) = event else {
            continue;
        };
        let key = dest_url.into_string();
        if gallery.iter().any(|(k, _)| k == &key) {
            continue;
        }
        if let Some(i) = cached.iter().position(|(k, _)| k == &key) {
            gallery.push(cached.swap_remove(i));
        } else if let Some(src) = Source::parse(&key, doc)
            && src.automatic()
            && let Ok(handle) = src.read(services, &key)
        {
            gallery.push((key, handle));
        }
        if gallery.len() >= MAX_IMAGES {
            break;
        }
    }
    gallery
}
