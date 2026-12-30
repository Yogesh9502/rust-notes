use async_trait::async_trait;
use quick_xml::{events::Event, Reader};
use reqwest::{Client, Method, StatusCode};
use url::Url;
use zeroize::Zeroizing;

use crate::{
    error::{NotesError, Result},
    sync::{CloudSync, RemoteObject},
};

const PROVIDER: &str = "koofr-webdav";

/// Configuration for WebDAV cloud storage (works out of the box with **Koofr** free 10 GB).
#[derive(Clone)]
pub struct WebDavConfig {
    /// Example for Koofr: `https://app.koofr.net/dav/Koofr`
    pub base_url: String,
    /// Your Koofr account email address.
    pub username: String,
    /// Koofr **WebDAV app password** (NOT your regular web login password).
    pub password: Zeroizing<String>,
}

/// Minimal async WebDAV client built on `reqwest` + `rustls` (no OpenSSL needed on Windows/Android).
pub struct WebDavSync {
    client: Client,
    base_url: Url,
    username: String,
    password: Zeroizing<String>,
}

impl WebDavSync {
    pub fn new(config: WebDavConfig) -> Result<Self> {
        let trimmed = config.base_url.trim().trim_end_matches('/');
        let base_url = Url::parse(&format!("{trimmed}/"))?;
        let client = Client::builder().build()?;
        Ok(Self {
            client,
            base_url,
            username: config.username.trim().to_string(),
            password: config.password,
        })
    }

    fn object_url(&self, prefix: &str, name: &str) -> Result<Url> {
        let mut path = String::new();
        let clean_prefix = prefix.trim_matches('/');
        if !clean_prefix.is_empty() {
            path.push_str(clean_prefix);
            path.push('/');
        }
        path.push_str(name.trim_start_matches('/'));
        Ok(self.base_url.join(&path)?)
    }

    fn dir_url(&self, prefix: &str) -> Result<Url> {
        let clean_prefix = prefix.trim_matches('/');
        if clean_prefix.is_empty() {
            return Ok(self.base_url.clone());
        }
        Ok(self.base_url.join(&format!("{clean_prefix}/"))?)
    }
}

#[async_trait]
impl CloudSync for WebDavSync {
    fn provider_name(&self) -> &'static str {
        PROVIDER
    }

    async fn ensure_prefix(&self, prefix: &str) -> Result<()> {
        let mkcol = Method::from_bytes(b"MKCOL")
            .map_err(|e| NotesError::Sync { provider: PROVIDER.into(), message: e.to_string() })?;

        let mut current = String::new();
        for segment in prefix.split('/').filter(|s| !s.is_empty()) {
            if !current.is_empty() {
                current.push('/');
            }
            current.push_str(segment);
            let url = self.dir_url(&current)?;
            let resp = self
                .client
                .request(mkcol.clone(), url)
                .basic_auth(&self.username, Some(self.password.as_str()))
                .send()
                .await?;

            let status = resp.status();
            // 201 Created, 405 Method Not Allowed (collection already exists), or 200/204/301 OK.
            if status.is_success()
                || status == StatusCode::METHOD_NOT_ALLOWED
                || status == StatusCode::MOVED_PERMANENTLY
            {
                continue;
            }
            return Err(NotesError::Sync {
                provider: PROVIDER.into(),
                message: format!("MKCOL {current} failed with HTTP {status}"),
            });
        }
        Ok(())
    }

    async fn list(&self, prefix: &str) -> Result<Vec<RemoteObject>> {
        let propfind = Method::from_bytes(b"PROPFIND")
            .map_err(|e| NotesError::Sync { provider: PROVIDER.into(), message: e.to_string() })?;

        let url = self.dir_url(prefix)?;
        let body = r#"<?xml version="1.0" encoding="utf-8" ?>
<d:propfind xmlns:d="DAV:">
  <d:prop>
    <d:getcontentlength/>
    <d:getetag/>
  </d:prop>
</d:propfind>"#;

        let resp = self
            .client
            .request(propfind, url.clone())
            .basic_auth(&self.username, Some(self.password.as_str()))
            .header("Depth", "1")
            .header("Content-Type", "application/xml; charset=utf-8")
            .body(body)
            .send()
            .await?;

        let status = resp.status();
        if status == StatusCode::NOT_FOUND {
            return Ok(Vec::new());
        }
        if !status.is_success() && status != StatusCode::MULTI_STATUS {
            return Err(NotesError::Sync {
                provider: PROVIDER.into(),
                message: format!("PROPFIND failed with HTTP {status}"),
            });
        }

        let xml = resp.text().await?;
        parse_webdav_multistatus(&xml, url.path())
    }

    async fn download(&self, prefix: &str, name: &str) -> Result<Vec<u8>> {
        let url = self.object_url(prefix, name)?;
        let resp = self
            .client
            .get(url)
            .basic_auth(&self.username, Some(self.password.as_str()))
            .send()
            .await?;

        let status = resp.status();
        if status == StatusCode::NOT_FOUND {
            return Err(NotesError::RemoteNotFound(format!("{prefix}/{name}")));
        }
        if !status.is_success() {
            return Err(NotesError::Sync {
                provider: PROVIDER.into(),
                message: format!("GET {name} failed with HTTP {status}"),
            });
        }
        Ok(resp.bytes().await?.to_vec())
    }

    async fn upload(&self, prefix: &str, name: &str, data: Vec<u8>) -> Result<()> {
        let url = self.object_url(prefix, name)?;
        let resp = self
            .client
            .put(url)
            .basic_auth(&self.username, Some(self.password.as_str()))
            .header("Content-Type", "application/octet-stream")
            .body(data)
            .send()
            .await?;

        let status = resp.status();
        if !status.is_success() {
            return Err(NotesError::Sync {
                provider: PROVIDER.into(),
                message: format!("PUT {name} failed with HTTP {status}"),
            });
        }
        Ok(())
    }

    async fn delete(&self, prefix: &str, name: &str) -> Result<()> {
        let url = self.object_url(prefix, name)?;
        let resp = self
            .client
            .delete(url)
            .basic_auth(&self.username, Some(self.password.as_str()))
            .send()
            .await?;

        let status = resp.status();
        if status.is_success() || status == StatusCode::NOT_FOUND {
            return Ok(());
        }
        Err(NotesError::Sync {
            provider: PROVIDER.into(),
            message: format!("DELETE {name} failed with HTTP {status}"),
        })
    }
}

/// Parses a WebDAV `207 Multi-Status` XML body into [`RemoteObject`] entries,
/// ignoring namespace prefixes (e.g. `d:href`, `D:href`, `href`) and skipping the folder itself.
pub(crate) fn parse_webdav_multistatus(xml: &str, folder_path: &str) -> Result<Vec<RemoteObject>> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let normalized_folder = folder_path.trim_end_matches('/');
    let mut objects = Vec::new();
    let mut current_tag = String::new();
    let mut in_response = false;
    let mut href: Option<String> = None;
    let mut size: Option<u64> = None;
    let mut etag: Option<String> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let local = local_name(e.name().as_ref());
                if local.eq_ignore_ascii_case("response") {
                    in_response = true;
                    href = None;
                    size = None;
                    etag = None;
                }
                current_tag = local;
            }
            Ok(Event::Text(t)) if in_response => {
                let text = t.unescape().unwrap_or_default().trim().to_string();
                if text.is_empty() {
                    continue;
                }
                if current_tag.eq_ignore_ascii_case("href") {
                    href = Some(text);
                } else if current_tag.eq_ignore_ascii_case("getcontentlength") {
                    size = text.parse::<u64>().ok();
                } else if current_tag.eq_ignore_ascii_case("getetag") {
                    etag = Some(text.trim_matches('"').to_string());
                }
            }
            Ok(Event::End(e)) => {
                let local = local_name(e.name().as_ref());
                if local.eq_ignore_ascii_case("response") {
                    in_response = false;
                    if let Some(raw_href) = href.take() {
                        let parsed_path = Url::parse(&raw_href)
                            .map(|u| u.path().to_string())
                            .unwrap_or(raw_href);
                        let trimmed = parsed_path.trim_end_matches('/');
                        // Skip the collection directory entry itself and any nested sub-collections.
                        if trimmed == normalized_folder || parsed_path.ends_with('/') {
                            continue;
                        }
                        if let Some(name) = trimmed.rsplit('/').next().filter(|n| !n.is_empty()) {
                            objects.push(RemoteObject {
                                name: name.to_string(),
                                size,
                                etag: etag.take(),
                            });
                        }
                    }
                }
                current_tag.clear();
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(NotesError::Sync {
                    provider: PROVIDER.into(),
                    message: format!("invalid WebDAV XML response: {e}"),
                });
            }
            _ => {}
        }
    }

    Ok(objects)
}

fn local_name(raw: &[u8]) -> String {
    let s = std::str::from_utf8(raw).unwrap_or("");
    s.rsplit(':').next().unwrap_or(s).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_koofr_style_propfind_xml() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<d:multistatus xmlns:d="DAV:">
  <d:response>
    <d:href>/dav/Koofr/rust-notes/abc123/</d:href>
    <d:propstat><d:prop></d:prop></d:propstat>
  </d:response>
  <d:response>
    <d:href>/dav/Koofr/rust-notes/abc123/vault.meta.json</d:href>
    <d:propstat>
      <d:prop>
        <d:getcontentlength>312</d:getcontentlength>
        <d:getetag>"deadbeef"</d:getetag>
      </d:prop>
    </d:propstat>
  </d:response>
  <d:response>
    <d:href>https://app.koofr.net/dav/Koofr/rust-notes/abc123/1234.rnote</d:href>
    <d:propstat>
      <d:prop>
        <d:getcontentlength>512</d:getcontentlength>
      </d:prop>
    </d:propstat>
  </d:response>
</d:multistatus>"#;

        let objs = parse_webdav_multistatus(xml, "/dav/Koofr/rust-notes/abc123/").unwrap();
        assert_eq!(objs.len(), 2);
        assert_eq!(objs[0].name, "vault.meta.json");
        assert_eq!(objs[0].size, Some(312));
        assert_eq!(objs[0].etag.as_deref(), Some("deadbeef"));
        assert_eq!(objs[1].name, "1234.rnote");
        assert_eq!(objs[1].size, Some(512));
    }
}
