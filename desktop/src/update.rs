//! Is there a newer version? The web version is released from the same repository, so the desktop's
//! releases are the ones tagged `desktop-v1.2.3`.

use anyhow::Result;
use serde::Deserialize;

use crate::net;

const RELEASES: &str = "https://api.github.com/repos/xialeistudio/echoic/releases?per_page=50";
const PAGE: &str = "https://github.com/xialeistudio/echoic/releases/tag/";
const TAG: &str = "desktop-v";

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    /// Where to download it.
    pub page: String,
}

#[derive(Deserialize)]
struct Listed {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

/// Asks GitHub; `None` when this version is the latest.
pub fn check() -> Result<Option<Release>> {
    newest(&net::text(RELEASES)?, env!("CARGO_PKG_VERSION"))
}

fn newest(json: &str, current: &str) -> Result<Option<Release>> {
    let listed: Vec<Listed> = serde_json::from_str(json)?;
    let latest = listed
        .iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|r| r.tag_name.strip_prefix(TAG))
        .filter_map(|version| Some((number(version)?, version)))
        .max();
    Ok(latest
        .filter(|(found, _)| Some(*found) > number(current))
        .map(|(_, version)| Release {
            version: version.into(),
            page: format!("{PAGE}{TAG}{version}"),
        }))
}

fn number(version: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = version
        .split('.')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_newer_desktop_releases_count() {
        let list = |tags: &[(&str, bool)]| {
            let all: Vec<String> = tags
                .iter()
                .map(|(t, pre)| {
                    format!(r#"{{"tag_name":"{t}","draft":false,"prerelease":{pre},"x":1}}"#)
                })
                .collect();
            format!("[{}]", all.join(","))
        };
        let check = |tags: &[(&str, bool)]| {
            newest(&list(tags), "0.9.0")
                .unwrap()
                .map(|release| release.version)
        };
        assert_eq!(check(&[]), None);
        assert_eq!(check(&[("v1.6.0", false), ("desktop-v0.9.0", false)]), None);
        assert_eq!(check(&[("desktop-v2.0.0", true)]), None);
        assert_eq!(
            check(&[("desktop-v0.9.9", false), ("desktop-v0.10.0", false)]).as_deref(),
            Some("0.10.0")
        );
        assert!(newest("{}", "0.9.0").is_err());
    }
}
