//! Release selection is independent of network, filesystem and desktop state.
mod notes;
pub use notes::Notes;
use semver::Version;
use serde::Deserialize;

/// A verified temporary download. Dropping it without applying discards it.
pub trait Prepared: Send + Sync + std::fmt::Debug {
    fn apply(&self) -> Result<(), String>;
}
pub type Download = std::sync::Arc<dyn Prepared>;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPOSITORY: &str = "Avaxerrr/NoteStackX";
pub const MAX_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Build {
    Standard,
    Portable,
    Installed,
    Gpu,
    Compact,
}

impl Build {
    pub fn filename(self) -> &'static str {
        match self {
            Self::Standard => "NoteStackX.exe",
            Self::Portable => "NoteStackX-Portable.exe",
            Self::Installed => "NoteStackX-Installer.exe",
            Self::Gpu => "NoteStackX-GPU.exe",
            Self::Compact => "NoteStackX-Compact.exe",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Portable => "Portable",
            Self::Installed => "Installed",
            Self::Gpu => "GPU",
            Self::Compact => "Compact GPU",
        }
    }
}
#[derive(Clone, Debug)]
pub enum Link {
    Notes { version: Version, prefixed: bool },
    Project,
    Releases,
    Issues,
    Developer,
}
impl Link {
    pub fn current_notes() -> Self {
        Self::Notes {
            version: Version::parse(VERSION).expect("Cargo version"),
            prefixed: true,
        }
    }
    pub fn url(self) -> String {
        let project = format!("https://github.com/{REPOSITORY}");
        match self {
            Self::Notes { version, prefixed } => {
                let prefix = if prefixed { "v" } else { "" };
                format!("{project}/releases/tag/{prefix}{version}")
            }
            Self::Project => project,
            Self::Releases => format!("{project}/releases"),
            Self::Issues => format!("{project}/issues"),
            Self::Developer => "https://github.com/Avaxerrr".into(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub notes: Notes,
    prefixed: bool,
    pub asset: Option<Asset>,
    pub build: Build,
}
impl Release {
    pub fn notes_link(&self) -> Link {
        Link::Notes {
            version: self.version.clone(),
            prefixed: self.prefixed,
        }
    }
    pub fn newer(&self) -> bool {
        self.version > Version::parse(VERSION).expect("Cargo version")
            && self.version.pre.is_empty()
            && self.version.build.is_empty()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub id: u64,
    pub size: u64,
    pub sha256: String,
}

#[derive(Deserialize)]
struct Entry {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    published_at: Option<String>,
    body: Option<String>,
    assets: Vec<File>,
}
#[derive(Deserialize)]
struct File {
    name: String,
    state: String,
    id: u64,
    size: u64,
    digest: Option<String>,
}

pub fn latest(json: &[u8], build: Build) -> Result<Option<Release>, String> {
    let entries: Vec<Entry> =
        serde_json::from_slice(json).map_err(|_| "GitHub returned invalid release information.")?;
    let Some((version, entry)) = entries
        .into_iter()
        .filter(|e| !e.draft && !e.prerelease && e.published_at.is_some())
        .filter_map(|e| {
            let v = Version::parse(e.tag_name.strip_prefix('v').unwrap_or(&e.tag_name)).ok()?;
            (v.pre.is_empty() && v.build.is_empty()).then_some((v, e))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
    else {
        return Ok(None);
    };
    let mut matches = entry
        .assets
        .into_iter()
        .filter(|f| f.name == build.filename());
    let asset = matches
        .next()
        .filter(|_| matches.next().is_none())
        .and_then(|f| {
            let sha = f.digest.as_deref()?.strip_prefix("sha256:")?;
            (f.state == "uploaded"
                && f.id > 0
                && (1..=MAX_BYTES).contains(&f.size)
                && sha.len() == 64
                && sha.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| Asset {
                id: f.id,
                size: f.size,
                sha256: sha.to_ascii_lowercase(),
            })
        });
    Ok(Some(Release {
        version,
        notes: Notes::parse(entry.body.as_deref().unwrap_or_default()),
        prefixed: entry.tag_name.starts_with('v'),
        asset,
        build,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn entry(tag: &str) -> serde_json::Value {
        json!({"tag_name":tag,"draft":false,"prerelease":false,"published_at":"2026-01-01",
            "body":"Update", "assets":[{"id":42,"name":"NoteStackX.exe","size":500,"state":"uploaded","digest":format!("sha256:{}", "a".repeat(64))}]})
    }
    #[test]
    fn notes_links_use_exact_selected_tag_and_fixed_repository() {
        for tag in ["v1.2.3", "1.2.3"] {
            let mut e = entry(tag);
            e["body"] =
                json!("## Highlights\n- New reader\n## Full release notes\n- Additional details");
            e["html_url"] = json!("https://example.org");
            let r = latest(json!([e]).to_string().as_bytes(), Build::Standard)
                .unwrap()
                .unwrap();
            assert_eq!(r.notes.highlights, ["New reader"]);
            assert_eq!(
                r.notes_link().url(),
                format!("https://github.com/{REPOSITORY}/releases/tag/{tag}")
            );
        }
        assert!(
            Link::current_notes()
                .url()
                .ends_with(&format!("/tag/v{VERSION}"))
        );
    }
    #[test]
    fn previous_update_preferences_still_load() {
        let prefs: crate::Preferences =
            serde_json::from_str(r#"{"github_cli":true,"check_updates":true,"font_size":19}"#)
                .unwrap();
        assert!(prefs.check_updates);
        assert_eq!(prefs.font_size, 19);
        assert!(
            serde_json::to_value(prefs)
                .unwrap()
                .get("github_cli")
                .is_none()
        );
    }

    #[test]
    fn installed_copies_only_offer_the_setup_asset() {
        let mut release = entry("v1.2.3");
        assert!(
            latest(
                json!([release.clone()]).to_string().as_bytes(),
                Build::Installed
            )
            .unwrap()
            .unwrap()
            .asset
            .is_none()
        );
        let mut setup = release["assets"][0].clone();
        setup["name"] = json!("NoteStackX-Installer.exe");
        setup["id"] = json!(99);
        release["assets"].as_array_mut().unwrap().push(setup);
        let data = json!([release]).to_string();
        assert_eq!(
            latest(data.as_bytes(), Build::Installed)
                .unwrap()
                .unwrap()
                .asset
                .unwrap()
                .id,
            99
        );
        assert_eq!(
            latest(data.as_bytes(), Build::Standard)
                .unwrap()
                .unwrap()
                .asset
                .unwrap()
                .id,
            42
        );
    }
    #[test]
    fn portable_updates_require_one_matching_asset() {
        let mut r = entry("v1.2.3");
        let mut portable = r["assets"][0].clone();
        portable["name"] = json!("NoteStackX-Portable.exe");
        portable["id"] = json!(17);
        let get = |r: &serde_json::Value, build| {
            latest(json!([r]).to_string().as_bytes(), build)
                .unwrap()
                .unwrap()
                .asset
        };
        assert!(get(&r, Build::Portable).is_none());
        r["assets"].as_array_mut().unwrap().push(portable.clone());
        assert_eq!(get(&r, Build::Portable).unwrap().id, 17);
        assert!(get(&r, Build::Installed).is_none());
        r["assets"].as_array_mut().unwrap().push(portable);
        assert!(get(&r, Build::Portable).is_none());
    }

    #[test]
    fn stable_numeric_order_ignores_drafts_and_previews() {
        let mut draft = entry("v99.0.0");
        draft["draft"] = json!(true);
        let mut beta = entry("98.0.0");
        beta["prerelease"] = json!(true);
        let data = json!([
            entry("v1.9.0"),
            entry("1.10.0"),
            draft,
            beta,
            entry("2.0.0-alpha.1"),
            entry("bad")
        ])
        .to_string();
        let r = latest(data.as_bytes(), Build::Standard).unwrap().unwrap();
        assert_eq!(r.version.to_string(), "1.10.0");
        assert_eq!(r.asset.unwrap().id, 42);
        assert!(
            latest(data.as_bytes(), Build::Gpu)
                .unwrap()
                .unwrap()
                .asset
                .is_none()
        );
        assert!(latest(b"[]", Build::Compact).unwrap().is_none());
        assert!(latest(b"{}", Build::Standard).is_err());
    }
    #[test]
    fn invalid_assets_and_downgrades_are_unavailable() {
        for (key, value) in [
            ("size", json!(MAX_BYTES + 1)),
            ("digest", json!("sha256:aa")),
            ("id", json!(0)),
            ("state", json!("new")),
            ("name", json!("../NoteStackX.exe")),
        ] {
            let mut e = entry("v0.0.1");
            e["assets"][0][key] = value;
            let r = latest(json!([e]).to_string().as_bytes(), Build::Standard)
                .unwrap()
                .unwrap();
            assert!(r.asset.is_none() && !r.newer());
        }
    }
}
