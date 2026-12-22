use anyhow::{Result, ensure};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

macro_rules! config_type {
    ($name:ident { $($key:ident: $ty:ty),* $(,)? }) => {
        #[derive(Debug, Clone, Serialize, Deserialize,PartialEq,Eq)]
        #[cfg_attr(feature="schema", derive(schemars::JsonSchema))]
        #[serde(deny_unknown_fields)]
        pub struct $name { $(pub $key: $ty),* }
    }
}
config_type!(Config {
    schema_version: u32,
    app: App,
    shortcuts: Shortcuts,
    associations: Associations,
    appearance: Appearance,
    payload: Payload,
});
config_type!(App {
    id: String,
    name: String,
    publisher: String,
    version: Version,
    executable: String
});
config_type!(Shortcuts {
    start_menu: bool,
    desktop: bool
});
config_type!(ExtensionGroup { name:String, extensions:Vec<String> });
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Associations {
    // Keep v1 field order and omit absent fields for existing receipt hashes.
    pub enabled: bool,
    pub extensions: Vec<String>,
    pub argument_separator: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<ExtensionGroup>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_icon: Option<u16>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub icons: BTreeMap<String, u16>,
}
impl Associations {
    pub fn all(&self) -> impl Iterator<Item = &String> {
        self.extensions
            .iter()
            .chain(self.groups.iter().flat_map(|g| &g.extensions))
    }
}
config_type!(Appearance { accent: String });
config_type!(Payload { files:Vec<String> });

#[cfg(feature = "schema")]
pub fn schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(Config)).unwrap()
}

pub fn safe_component(part: &str) -> bool {
    let base = part
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_uppercase();
    !part.is_empty()
        && part.len() <= 180
        && !part.ends_with(['.', ' '])
        && !part
            .chars()
            .any(|c| c.is_control() || r#"\/:*?"<>|%"#.contains(c))
        && !matches!(&*base, "AUX" | "CON" | "PRN" | "NUL" | "CONIN$" | "CONOUT$")
        && !["LPT", "COM"].iter().any(|p| {
            base.strip_prefix(p)
                .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
        })
}

pub fn safe_relative(path: &str) -> bool {
    path.len() <= 512
        && path.split('/').all(safe_component)
        && !path
            .split('/')
            .next()
            .unwrap_or("")
            .eq_ignore_ascii_case(".setup")
}

impl Config {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            matches!(self.schema_version, 1 | 2),
            "Unsupported configuration version"
        );
        let a = &self.app;
        ensure!(
            (3..=90).contains(&a.id.len())
                && safe_component(&a.id)
                && a.id
                    .split('.')
                    .all(|s| !s.is_empty()
                        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')),
            "Use a stable product ID, for example com.example.editor"
        );
        ensure!(
            safe_component(&a.name) && a.name.trim() == a.name && a.name.len() <= 64,
            "Invalid application name"
        );
        ensure!(
            !a.publisher.trim().is_empty()
                && a.publisher.len() <= 120
                && !a.publisher.chars().any(char::is_control),
            "Invalid publisher"
        );
        ensure!(
            a.version.to_string().len() <= 64 && a.version.build.is_empty(),
            "Use a short semantic version without build metadata"
        );
        ensure!(
            a.executable.to_ascii_lowercase().ends_with(".exe")
                && self.payload.files.contains(&a.executable),
            "Include the .exe entry point in payload.files"
        );
        let types = &self.associations;
        ensure!(
            self.schema_version == 2
                || (types.groups.is_empty()
                    && types.icons.is_empty()
                    && types.default_icon.is_none()),
            "File groups and icons require schema version 2"
        );
        ensure!(
            types.groups.len() <= 3
                && types.groups.iter().all(|g| !g.name.trim().is_empty()
                    && g.name.len() <= 32
                    && !g.name.chars().any(char::is_control)
                    && (1..=20).contains(&g.extensions.len()))
                && (types.groups.is_empty() || (1..=20).contains(&types.extensions.len())),
            "Specify up to three additional groups with 1 to 20 extensions each"
        );
        let ext = &types.extensions;
        let mut used = HashSet::new();
        ensure!(
            types.all().count() <= 64
                && (!self.associations.enabled || !ext.is_empty())
                && types.all().all(|e| (1..=24).contains(&e.len())
                    && e.bytes()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                    && used.insert(e)),
            "Extensions must be unique lowercase names without a dot"
        );
        ensure!(
            types.icons.keys().all(|e| used.contains(e))
                && types
                    .icons
                    .values()
                    .chain(types.default_icon.iter())
                    .all(|&id| id > 0),
            "Document icons must reference a declared extension and positive resource ID"
        );
        ensure!(
            self.appearance.accent.len() == 7
                && self.appearance.accent.starts_with('#')
                && self.appearance.accent[1..]
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit()),
            "Use #RRGGBB for the accent"
        );
        ensure!(self.payload.files.len() <= 4096, "Too many files");
        let mut names = HashSet::new();
        for f in &self.payload.files {
            ensure!(
                safe_relative(f) && names.insert(f.to_uppercase()),
                "Unsafe or duplicate payload path: {f}"
            );
        }
        for f in &names {
            for (pos, _) in f.match_indices('/') {
                ensure!(
                    !names.contains(&f[..pos]),
                    "File and directory conflict in payload"
                );
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portable_paths() {
        for path in [
            "",
            ".",
            "a/../b",
            "/abs",
            "d:/file",
            r"\\host\share",
            r"a\b",
            "a:b",
            "bad.",
            "NUL.txt",
            "com1",
            "lpt¹.log",
            "foo//b",
            ".setup/state",
            "x/CON .txt",
        ] {
            assert!(!safe_relative(path), "{path}");
        }
        assert!(safe_relative("docs/テスト file.md"));
    }
}
