use std::io::Cursor;
use std::path::Path;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::error::{AppError, AppResult};

pub const ZAPRET_REPO: &str = "Flowseal/zapret-discord-youtube";

const ZAPRET_BUNDLE_TAG: &str = "2.0.0";
const ZAPRET_BUNDLE_URL: &str = "https://github.com/Flowseal/zapret-discord-youtube/releases/download/2.0.0/zapret-discord-youtube-2.0.0.zip";
const ZAPRET_BUNDLE_SHA: &str = "d684dd566ff286a4c4fc5615e06455058859f01e98142e2853468a9509ac3d70";

const UA: &str = concat!("FN/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
    #[serde(default)]
    prerelease: bool,
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

fn client() -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(UA)
        .build()
        .map_err(Into::into)
}

/// Latest release tag for a repo (used to detect whether an update exists).
pub async fn latest_tag(repo: &str) -> AppResult<String> {
    let rel = fetch_latest(repo).await?;
    Ok(rel.tag_name)
}

/// (tag, download url) of the first `.zip` asset on the latest release.
pub async fn latest_zip(repo: &str) -> AppResult<(String, String)> {
    let rel = fetch_latest(repo).await?;
    let asset = rel
        .assets
        .into_iter()
        .find(|a| a.name.to_lowercase().ends_with(".zip"))
        .ok_or_else(|| AppError::Msg(format!("в релизе {repo} нет .zip-архива")))?;
    Ok((rel.tag_name, asset.browser_download_url))
}

pub async fn download_latest_zapret() -> AppResult<(String, Vec<u8>)> {
    if let Ok(release) = fetch_latest(ZAPRET_REPO).await {
        let tag = release.tag_name;
        let version: Vec<_> = tag.split('.').collect();
        if !release.prerelease
            && version.len() == 3
            && version[0] == "2"
            && version
                .iter()
                .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        {
            let name = format!("zapret-discord-youtube-{tag}.zip");
            let url = format!("https://github.com/{ZAPRET_REPO}/releases/download/{tag}/{name}");
            if let Some(a) = release
                .assets
                .into_iter()
                .find(|a| a.name == name && a.browser_download_url == url)
            {
                if let Some(digest) = a.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")) {
                    if let Ok(bytes) = download_checked(&url, digest).await {
                        return Ok((tag, bytes));
                    }
                }
            }
        }
    }
    Ok((
        ZAPRET_BUNDLE_TAG.into(),
        download_checked(ZAPRET_BUNDLE_URL, ZAPRET_BUNDLE_SHA).await?,
    ))
}

async fn download_checked(url: &str, digest: &str) -> AppResult<Vec<u8>> {
    let bytes = download_bytes(url).await?;
    if !format!("{:x}", Sha256::digest(&bytes)).eq_ignore_ascii_case(digest) {
        return Err(AppError::Msg(
            "Контрольная сумма архива Zapret не совпала".into(),
        ));
    }
    Ok(bytes)
}

async fn fetch_latest(repo: &str) -> AppResult<Release> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let http = client()?;
    let resp = http
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?;
    if resp.status().is_success() {
        return Ok(resp.json::<Release>().await?);
    }

    // `releases/latest` ignores pre-releases and can also be unavailable while
    // the chronological list still works. Try the list before using mirrors.
    let list_url = format!("https://api.github.com/repos/{repo}/releases?per_page=20");
    let list_resp = http
        .get(list_url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?;
    if list_resp.status().is_success() {
        let releases = list_resp.json::<Vec<Release>>().await?;
        if let Some(release) = releases
            .into_iter()
            .find(|r| !r.prerelease && !r.assets.is_empty())
        {
            return Ok(release);
        }
    }

    Err(AppError::Http(format!(
        "GitHub API недоступен для {repo}; резервное зеркало также будет проверено"
    )))
}

/// Download an arbitrary URL into memory.
pub async fn download_bytes(url: &str) -> AppResult<Vec<u8>> {
    let resp = client()?.get(url).send().await?;
    if !resp.status().is_success() {
        return Err(AppError::Http(format!(
            "загрузка вернула {}",
            resp.status()
        )));
    }
    Ok(resp.bytes().await?.to_vec())
}

/// Extract a zip archive (in memory) into `dest`, flattening a single
/// top-level folder if the archive wraps everything in one (common for
/// GitHub-generated archives).
pub fn extract_zip(bytes: &[u8], dest: &Path) -> AppResult<()> {
    let reader = Cursor::new(bytes);
    let mut archive =
        zip::ZipArchive::new(reader).map_err(|e| AppError::Msg(format!("zip: {e}")))?;

    let strip = single_root_prefix(&mut archive);

    std::fs::create_dir_all(dest)?;
    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .map_err(|e| AppError::Msg(format!("zip: {e}")))?;
        // `enclosed_name` returns &Path or PathBuf depending on the zip
        // version; normalise to an owned PathBuf either way.
        let enclosed: std::path::PathBuf = match file.enclosed_name() {
            Some(n) => n.to_path_buf(),
            None => continue, // skip unsafe / absolute paths
        };
        let rel = match &strip {
            Some(prefix) => enclosed
                .strip_prefix(prefix)
                .map(|p| p.to_path_buf())
                .unwrap_or(enclosed),
            None => enclosed,
        };
        if rel.as_os_str().is_empty() {
            continue;
        }
        let out = dest.join(rel);
        if file.is_dir() {
            std::fs::create_dir_all(&out)?;
        } else {
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut writer = std::fs::File::create(&out)?;
            std::io::copy(&mut file, &mut writer)?;
        }
    }
    Ok(())
}

/// If every entry lives under the same first path segment, return it so we can
/// strip it during extraction.
fn single_root_prefix(archive: &mut zip::ZipArchive<Cursor<&[u8]>>) -> Option<std::path::PathBuf> {
    let mut root: Option<std::path::PathBuf> = None;
    for i in 0..archive.len() {
        let file = archive.by_index(i).ok()?;
        let name = file.enclosed_name()?.to_path_buf();
        let first = name.components().next()?;
        let first = std::path::PathBuf::from(first.as_os_str());
        match &root {
            None => root = Some(first),
            Some(r) if *r == first => {}
            Some(_) => return None, // more than one top-level entry
        }
    }
    root
}
