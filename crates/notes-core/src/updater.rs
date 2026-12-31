//! GitHub Releases update checker using strict SemVer comparison.
//!
//! Works inside both Windows (`.exe` / `.msi`) and Android (`.apk`) builds without
//! requiring heavy platform-specific auto-updater plugins.
//!
//! - If the GitHub repository is **public**, checks work with zero configuration.
//! - If the GitHub repository is **private**, users can optionally provide a
//!   fine-grained read-only GitHub token (`Contents: Read`) in Settings → Updates.

use serde::{Deserialize, Serialize};

/// Default GitHub repository (`owner/repo`) queried for new releases.
pub const DEFAULT_GITHUB_REPO: &str = "Yogesh9502/rust-notes";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl SemVer {
    /// Parses `1.2.3` or `v1.2.3` (ignores optional `-prerelease` / `+build` suffixes).
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim().trim_start_matches(['v', 'V']);
        let core = trimmed.split(['-', '+']).next()?;
        let mut parts = core.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
        })
    }
}

/// Returns `true` when `latest` represents a strictly newer SemVer than `current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (SemVer::parse(current), SemVer::parse(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UpdateStatus {
    UpdateAvailable,
    UpToDate,
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub status: UpdateStatus,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub release_url: Option<String>,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub published_at: Option<String>,
    pub release_notes: Option<String>,
    pub message: String,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    body: Option<String>,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

/// Selects the best download asset for the current platform (`android` vs `windows`).
fn pick_platform_asset<'a>(assets: &'a [GithubAsset], platform: &str) -> Option<&'a GithubAsset> {
    match platform {
        "android" => assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with(".apk")),
        "windows" => assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
            .or_else(|| {
                assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".msi"))
            }),
        _ => None,
    }
}

fn trim_notes(body: Option<String>) -> Option<String> {
    let cleaned = body.unwrap_or_default().trim().to_string();
    if cleaned.is_empty() {
        return None;
    }
    const MAX_LEN: usize = 600;
    if cleaned.chars().count() > MAX_LEN {
        let truncated: String = cleaned.chars().take(MAX_LEN).collect();
        Some(format!("{}…", truncated.trim_end()))
    } else {
        Some(cleaned)
    }
}

/// Checks GitHub Releases for a newer version matching `platform` (`"windows"` or `"android"`).
pub async fn check_github_release(
    repo: &str,
    current_version: &str,
    token: Option<&str>,
    platform: &str,
) -> UpdateCheckResult {
    let api_url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .build()
    {
        Ok(c) => c,
        Err(err) => {
            return UpdateCheckResult {
                status: UpdateStatus::Unavailable,
                current_version: current_version.to_string(),
                latest_version: None,
                release_url: Some(format!("https://github.com/{repo}/releases")),
                download_url: None,
                asset_name: None,
                published_at: None,
                release_notes: None,
                message: format!("Could not initialize update client: {err}"),
            };
        }
    };

    let mut req = client
        .get(&api_url)
        .header("User-Agent", format!("rust-notes/{current_version}"))
        .header("Accept", "application/vnd.github+json");

    if let Some(tok) = token.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.bearer_auth(tok);
    }

    let resp = match req.send().await {
        Ok(r) => r,
        Err(err) => {
            return UpdateCheckResult {
                status: UpdateStatus::Unavailable,
                current_version: current_version.to_string(),
                latest_version: None,
                release_url: Some(format!("https://github.com/{repo}/releases")),
                download_url: None,
                asset_name: None,
                published_at: None,
                release_notes: None,
                message: format!("Unable to reach GitHub right now: {err}"),
            };
        }
    };

    let status_code = resp.status();
    if status_code == reqwest::StatusCode::NOT_FOUND {
        let msg = if token.map(str::trim).unwrap_or("").is_empty() {
            "No public release found yet. If the repository is private, add a read-only GitHub token below (or publish a v* tag release on a public repo)."
        } else {
            "No published GitHub release found yet. Push a version tag like v1.0.1 to publish one."
        };
        return UpdateCheckResult {
            status: UpdateStatus::Unavailable,
            current_version: current_version.to_string(),
            latest_version: None,
            release_url: Some(format!("https://github.com/{repo}/releases")),
            download_url: None,
            asset_name: None,
            published_at: None,
            release_notes: None,
            message: msg.to_string(),
        };
    }

    if status_code == reqwest::StatusCode::UNAUTHORIZED
        || status_code == reqwest::StatusCode::FORBIDDEN
    {
        return UpdateCheckResult {
            status: UpdateStatus::Unavailable,
            current_version: current_version.to_string(),
            latest_version: None,
            release_url: Some(format!("https://github.com/{repo}/releases")),
            download_url: None,
            asset_name: None,
            published_at: None,
            release_notes: None,
            message: format!(
                "GitHub returned HTTP {} — check your token or wait if rate-limited.",
                status_code.as_u16()
            ),
        };
    }

    if !status_code.is_success() {
        return UpdateCheckResult {
            status: UpdateStatus::Unavailable,
            current_version: current_version.to_string(),
            latest_version: None,
            release_url: Some(format!("https://github.com/{repo}/releases")),
            download_url: None,
            asset_name: None,
            published_at: None,
            release_notes: None,
            message: format!("Update check failed (HTTP {}).", status_code.as_u16()),
        };
    }

    let bytes = match resp.bytes().await {
        Ok(b) => b,
        Err(err) => {
            return UpdateCheckResult {
                status: UpdateStatus::Unavailable,
                current_version: current_version.to_string(),
                latest_version: None,
                release_url: Some(format!("https://github.com/{repo}/releases")),
                download_url: None,
                asset_name: None,
                published_at: None,
                release_notes: None,
                message: format!("Failed to read release response: {err}"),
            };
        }
    };

    let release: GithubRelease = match serde_json::from_slice(&bytes) {
        Ok(r) => r,
        Err(err) => {
            return UpdateCheckResult {
                status: UpdateStatus::Unavailable,
                current_version: current_version.to_string(),
                latest_version: None,
                release_url: Some(format!("https://github.com/{repo}/releases")),
                download_url: None,
                asset_name: None,
                published_at: None,
                release_notes: None,
                message: format!("Invalid release metadata from GitHub: {err}"),
            };
        }
    };

    let latest = release.tag_name.trim_start_matches(['v', 'V']).to_string();
    let asset = pick_platform_asset(&release.assets, platform);
    let newer = is_newer_version(current_version, &latest);

    UpdateCheckResult {
        status: if newer {
            UpdateStatus::UpdateAvailable
        } else {
            UpdateStatus::UpToDate
        },
        current_version: current_version.to_string(),
        latest_version: Some(latest.clone()),
        release_url: Some(release.html_url),
        download_url: asset.map(|a| a.browser_download_url.clone()),
        asset_name: asset.map(|a| a.name.clone()),
        published_at: release.published_at,
        release_notes: trim_notes(release.body),
        message: if newer {
            format!("Rust Notes v{latest} is available.")
        } else {
            format!("You are on the latest version (v{current_version}).")
        },
    }
}

/// Validates that a URL points strictly to the configured GitHub repository releases.
pub fn is_allowed_github_url(url: &str, repo: &str) -> bool {
    let trimmed = url.trim();
    let base = format!("https://github.com/{repo}/");
    trimmed.starts_with(&base)
}

/// Keeps only a safe single-segment filename for downloaded installers.
pub fn sanitize_asset_filename(name: &str) -> Option<String> {
    let base = std::path::Path::new(name.trim()).file_name()?.to_str()?;
    let lower = base.to_ascii_lowercase();
    let allowed_ext = lower.ends_with(".exe") || lower.ends_with(".msi") || lower.ends_with(".apk");
    let safe_chars = base
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if !allowed_ext || !safe_chars || base.is_empty() {
        return None;
    }
    Some(base.to_string())
}

/// Downloads a GitHub release installer directly to `dest_path` (follows redirects to GitHub CDN).
/// Streams to a `.part` temp file and renames atomically on success while reporting progress.
pub async fn download_release_asset<F>(
    url: &str,
    repo: &str,
    dest_path: &std::path::Path,
    current_version: &str,
    mut on_progress: F,
) -> std::result::Result<u64, String>
where
    F: FnMut(u64, Option<u64>),
{
    use std::io::Write;

    if !is_allowed_github_url(url, repo) {
        return Err("Refusing to download from an unexpected URL.".into());
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|e| format!("Failed to initialize downloader: {e}"))?;

    let mut resp = client
        .get(url.trim())
        .header("User-Agent", format!("rust-notes/{current_version}"))
        .send()
        .await
        .map_err(|e| format!("Download failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Download failed (HTTP {}).", resp.status().as_u16()));
    }

    let total_bytes = resp.content_length();
    if let Some(parent) = dest_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create download directory: {e}"))?;
    }

    let part_path = dest_path.with_extension(format!(
        "{}.part",
        dest_path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("bin")
    ));
    let mut file = std::fs::File::create(&part_path)
        .map_err(|e| format!("Could not create temp installer file: {e}"))?;

    let mut downloaded: u64 = 0;
    let mut last_emit: u64 = 0;
    on_progress(0, total_bytes);

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| {
            let _ = std::fs::remove_file(&part_path);
            format!("Failed reading installer bytes: {e}")
        })?
    {
        file.write_all(&chunk).map_err(|e| {
            let _ = std::fs::remove_file(&part_path);
            format!("Could not write installer: {e}")
        })?;
        downloaded += chunk.len() as u64;
        if downloaded - last_emit >= 64 * 1024 {
            last_emit = downloaded;
            on_progress(downloaded, total_bytes);
        }
    }

    file.flush().map_err(|e| {
        let _ = std::fs::remove_file(&part_path);
        format!("Could not flush installer: {e}")
    })?;
    drop(file);

    if downloaded == 0 {
        let _ = std::fs::remove_file(&part_path);
        return Err("Downloaded file was empty.".into());
    }

    if dest_path.exists() {
        let _ = std::fs::remove_file(dest_path);
    }
    std::fs::rename(&part_path, dest_path)
        .map_err(|e| format!("Could not finalize installer: {e}"))?;
    on_progress(downloaded, total_bytes);
    Ok(downloaded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_prefixes_and_suffixes() {
        assert!(is_newer_version("1.0.0", "1.0.1"));
        assert!(is_newer_version("1.0.0", "v1.1.0"));
        assert!(is_newer_version("v0.9.9", "1.0.0"));
        assert!(is_newer_version("1.2.3", "v1.2.10"));
        assert!(!is_newer_version("1.0.0", "1.0.0"));
        assert!(!is_newer_version("1.1.0", "v1.0.9"));
        assert!(!is_newer_version("1.0.0", "not-a-version"));
        assert_eq!(
            SemVer::parse("v2.3.4-rc.1"),
            Some(SemVer {
                major: 2,
                minor: 3,
                patch: 4
            })
        );
    }

    #[test]
    fn selects_correct_platform_asset() {
        let assets = vec![
            GithubAsset {
                name: "RustNotes_1.1.0_x64_en-US.msi".into(),
                browser_download_url: "https://example.com/app.msi".into(),
            },
            GithubAsset {
                name: "RustNotes_1.1.0_x64-setup.exe".into(),
                browser_download_url: "https://example.com/app.exe".into(),
            },
            GithubAsset {
                name: "rust-notes-arm64.apk".into(),
                browser_download_url: "https://example.com/app.apk".into(),
            },
        ];

        assert_eq!(
            pick_platform_asset(&assets, "windows").map(|a| a.name.as_str()),
            Some("RustNotes_1.1.0_x64-setup.exe")
        );
        assert_eq!(
            pick_platform_asset(&assets, "android").map(|a| a.name.as_str()),
            Some("rust-notes-arm64.apk")
        );
        assert!(pick_platform_asset(&assets, "linux").is_none());
    }

    #[test]
    fn validates_download_urls_and_filenames() {
        assert!(is_allowed_github_url(
            "https://github.com/Yogesh9502/rust-notes/releases/download/v1.3.0/app.exe",
            DEFAULT_GITHUB_REPO
        ));
        assert!(!is_allowed_github_url(
            "https://evil.example/Yogesh9502/rust-notes/app.exe",
            DEFAULT_GITHUB_REPO
        ));
        assert_eq!(
            sanitize_asset_filename("Rust.Notes_1.3.0_x64-setup.exe").as_deref(),
            Some("Rust.Notes_1.3.0_x64-setup.exe")
        );
        assert_eq!(
            sanitize_asset_filename("Rust-Notes-v1.5.0-android.apk").as_deref(),
            Some("Rust-Notes-v1.5.0-android.apk")
        );
        assert_eq!(
            sanitize_asset_filename("app-universal-debug.apk").as_deref(),
            Some("app-universal-debug.apk")
        );
        assert!(sanitize_asset_filename("../../evil.bat").is_none());
        assert!(sanitize_asset_filename("script.ps1").is_none());
    }
}
