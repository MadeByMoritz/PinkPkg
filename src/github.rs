// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The newest release of a project, from the GitHub REST API (no login).

use crate::error::{Error, Result};
use crate::fetch::{self, FetchError};
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// `sha256:<hex>`, computed by GitHub when the file was uploaded.
    pub digest: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Release {
    pub tag: String,
    pub html_url: String,
    pub assets: Vec<Asset>,
}

pub enum Latest {
    Found(Release),
    /// The repository has no published release yet.
    None,
}

fn valid_part(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        && s != "."
        && s != ".."
}

pub fn valid_repo(owner: &str, repo: &str) -> bool {
    valid_part(owner) && valid_part(repo)
}

fn valid_tag(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && !s.starts_with('-')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.+".contains(&c))
}

/// Parse the answer of `GET /repos/{owner}/{repo}/releases/latest`. Every
/// download address must point into that repository's own releases.
pub fn parse_release(text: &str, owner: &str, repo: &str) -> Result<Release> {
    let v: Value = serde_json::from_str(text).map_err(|e| {
        Error(tr!(
            "Antwort von GitHub unlesbar: {}",
            "Unreadable answer from GitHub: {}",
            e
        ))
    })?;
    let tag = v["tag_name"].as_str().unwrap_or_default().to_string();
    if !valid_tag(&tag) {
        bail!(
            "GitHub nennt einen ungültigen Release-Tag: {:?}",
            "GitHub names an invalid release tag: {:?}",
            tag
        );
    }
    let prefix = format!(
        "{}/{}/{}/releases/download/",
        crate::paths::github_web(),
        owner,
        repo
    )
    .to_lowercase();
    let mut assets = Vec::new();
    for a in v["assets"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let name = a["name"].as_str().unwrap_or_default().to_string();
        let url = a["browser_download_url"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        if name.is_empty() || name.contains('/') || !url.to_lowercase().starts_with(&prefix) {
            continue;
        }
        let digest = a["digest"]
            .as_str()
            .and_then(|d| d.strip_prefix("sha256:"))
            .filter(|d| fetch::is_sha256(d))
            .map(|d| d.to_lowercase());
        assets.push(Asset {
            name,
            url,
            size: a["size"].as_u64().unwrap_or(0),
            digest,
        });
    }
    Ok(Release {
        tag,
        html_url: v["html_url"].as_str().unwrap_or_default().to_string(),
        assets,
    })
}

pub fn latest(owner: &str, repo: &str) -> Result<Latest> {
    let url = format!(
        "{}/repos/{owner}/{repo}/releases/latest",
        crate::paths::github_api()
    );
    match fetch::text(&url, None) {
        Ok(text) => Ok(Latest::Found(parse_release(&text, owner, repo)?)),
        Err(FetchError::NotFound) => Ok(Latest::None),
        Err(e) => Err(Error(e.message(&url))),
    }
}

/// The commit a release tag points to.
pub fn tag_commit(owner: &str, repo: &str, tag: &str) -> Result<String> {
    let url = format!(
        "{}/repos/{owner}/{repo}/commits/{tag}",
        crate::paths::github_api()
    );
    let text = fetch::text(&url, None).map_err(|e| Error(e.message(&url)))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| {
        Error(tr!(
            "Antwort von GitHub unlesbar: {}",
            "Unreadable answer from GitHub: {}",
            e
        ))
    })?;
    let sha = v["sha"].as_str().unwrap_or_default();
    if sha.len() != 40 || !sha.bytes().all(|c| c.is_ascii_hexdigit()) {
        bail!(
            "GitHub nennt keinen Commit für {}",
            "GitHub names no commit for {}",
            tag
        );
    }
    Ok(sha.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_json() {
        let text = r#"{"tag_name":"v1.1.1","html_url":"https://github.com/MadeByMoritz/Sputnik-Bootmanager/releases/tag/v1.1.1",
          "assets":[
            {"name":"sputnik-grub_1.1.1_all.deb","size":100,"digest":"sha256:520d74754e362af55cd1e827a86ba909672a79ec021cb3ac2b2c83772aa61331",
             "browser_download_url":"https://github.com/MadeByMoritz/Sputnik-Bootmanager/releases/download/v1.1.1/sputnik-grub_1.1.1_all.deb"},
            {"name":"evil_1.0_all.deb","size":1,
             "browser_download_url":"https://example.com/evil_1.0_all.deb"},
            {"name":"other_1.0_all.deb","size":1,
             "browser_download_url":"https://github.com/Someone/Else/releases/download/v1/other_1.0_all.deb"}
          ]}"#;
        let r = parse_release(text, "MadeByMoritz", "Sputnik-Bootmanager").unwrap();
        assert_eq!(r.tag, "v1.1.1");
        assert_eq!(r.assets.len(), 1);
        assert_eq!(
            r.assets[0].digest.as_deref(),
            Some("520d74754e362af55cd1e827a86ba909672a79ec021cb3ac2b2c83772aa61331")
        );
        assert!(parse_release(r#"{"tag_name":"--upload-pack=x"}"#, "a", "b").is_err());
        assert!(parse_release("nope", "a", "b").is_err());
    }

    #[test]
    fn repo_names() {
        assert!(valid_repo("MadeByMoritz", "Sputnik-Bootmanager"));
        assert!(!valid_repo("MadeByMoritz", "../x"));
        assert!(!valid_repo("", "x"));
    }
}
