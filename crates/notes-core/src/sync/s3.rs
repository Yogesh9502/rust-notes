use async_trait::async_trait;
use chrono::Utc;
use hmac::{Hmac, Mac};
use quick_xml::{events::Event, Reader};
use reqwest::{Client, Method, StatusCode};
use sha2::{Digest, Sha256};
use url::Url;
use zeroize::Zeroizing;

use crate::{
    error::{NotesError, Result},
    sync::{CloudSync, RemoteObject},
};

type HmacSha256 = Hmac<Sha256>;

const PROVIDER: &str = "backblaze-b2-s3";

/// Configuration for S3-compatible object storage (works with **Backblaze B2** free 10 GB,
/// MinIO, or any AWS Signature v4 provider).
#[derive(Clone)]
pub struct S3Config {
    /// Example for Backblaze B2: `https://s3.us-west-004.backblazeb2.com`
    pub endpoint: String,
    /// Example for Backblaze B2: `us-west-004`
    pub region: String,
    /// Your **Private** bucket name.
    pub bucket: String,
    /// Backblaze B2 `keyID` (Access Key ID).
    pub access_key_id: String,
    /// Backblaze B2 `applicationKey` (Secret Access Key).
    pub secret_access_key: Zeroizing<String>,
}

/// Lightweight S3-compatible client signed with AWS Signature Version 4 (`s3v4`).
///
/// Built directly on `reqwest` + `hmac` + `sha2` to avoid heavy SDK bloat on Windows and Android.
pub struct S3Sync {
    client: Client,
    endpoint: Url,
    region: String,
    bucket: String,
    access_key_id: String,
    secret_access_key: Zeroizing<String>,
}

impl S3Sync {
    pub fn new(config: S3Config) -> Result<Self> {
        let endpoint = Url::parse(config.endpoint.trim().trim_end_matches('/'))?;
        let client = Client::builder().build()?;
        Ok(Self {
            client,
            endpoint,
            region: config.region.trim().to_string(),
            bucket: config.bucket.trim().to_string(),
            access_key_id: config.access_key_id.trim().to_string(),
            secret_access_key: config.secret_access_key,
        })
    }

    fn host_header(&self) -> String {
        let host = self.endpoint.host_str().unwrap_or("");
        match self.endpoint.port() {
            Some(port) => format!("{host}:{port}"),
            None => host.to_string(),
        }
    }

    fn canonical_path(&self, key: Option<&str>) -> String {
        let base = self.endpoint.path().trim_end_matches('/');
        let mut path = format!("{base}/{}", encode_uri_segment(&self.bucket));
        if let Some(k) = key {
            let trimmed = k.trim_start_matches('/');
            if !trimmed.is_empty() {
                path.push('/');
                path.push_str(
                    &trimmed
                        .split('/')
                        .map(encode_uri_segment)
                        .collect::<Vec<_>>()
                        .join("/"),
                );
            }
        }
        path
    }

    async fn signed_request(
        &self,
        method: Method,
        key: Option<&str>,
        query: &[(String, String)],
        payload: Vec<u8>,
        content_type: Option<&str>,
    ) -> Result<reqwest::Response> {
        let now = Utc::now();
        let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
        let date_stamp = now.format("%Y%m%d").to_string();

        let canonical_uri = self.canonical_path(key);
        let mut sorted_query = query.to_vec();
        sorted_query.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let canonical_query = sorted_query
            .iter()
            .map(|(k, v)| format!("{}={}", encode_uri_segment(k), encode_uri_segment(v)))
            .collect::<Vec<_>>()
            .join("&");

        let payload_hash = sha256_hex(&payload);
        let host = self.host_header();

        let canonical_headers = format!(
            "host:{host}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n"
        );
        let signed_headers = "host;x-amz-content-sha256;x-amz-date";

        let canonical_request = format!(
            "{}\n{}\n{}\n{}\n{}\n{}",
            method.as_str(),
            canonical_uri,
            canonical_query,
            canonical_headers,
            signed_headers,
            payload_hash
        );

        let credential_scope = format!("{date_stamp}/{}/s3/aws4_request", self.region);
        let string_to_sign = format!(
            "AWS4-HMAC-SHA256\n{amz_date}\n{credential_scope}\n{}",
            sha256_hex(canonical_request.as_bytes())
        );

        let signing_key = derive_signing_key(
            self.secret_access_key.as_str(),
            &date_stamp,
            &self.region,
            "s3",
        );
        let signature = hex::encode(hmac_sha256(&signing_key, string_to_sign.as_bytes()));
        let auth_header = format!(
            "AWS4-HMAC-SHA256 Credential={}/{credential_scope}, SignedHeaders={signed_headers}, Signature={signature}",
            self.access_key_id
        );

        let mut url = self.endpoint.clone();
        url.set_path(&canonical_uri);
        if !canonical_query.is_empty() {
            url.set_query(Some(&canonical_query));
        }

        let mut req = self
            .client
            .request(method, url)
            .header("x-amz-date", amz_date)
            .header("x-amz-content-sha256", payload_hash)
            .header("Authorization", auth_header);

        if let Some(ct) = content_type {
            req = req.header("Content-Type", ct);
        }

        if !payload.is_empty() {
            req = req.body(payload);
        }

        Ok(req.send().await?)
    }
}

#[async_trait]
impl CloudSync for S3Sync {
    fn provider_name(&self) -> &'static str {
        PROVIDER
    }

    async fn ensure_prefix(&self, _prefix: &str) -> Result<()> {
        // Object stores like Backblaze B2 use flat key prefixes; no folder creation needed.
        Ok(())
    }

    async fn list(&self, prefix: &str) -> Result<Vec<RemoteObject>> {
        let dir_prefix = format!("{}/", prefix.trim_matches('/'));
        let mut objects = Vec::new();
        let mut continuation_token: Option<String> = None;

        loop {
            let mut query = vec![
                ("list-type".to_string(), "2".to_string()),
                ("prefix".to_string(), dir_prefix.clone()),
            ];
            if let Some(token) = continuation_token.take() {
                query.push(("continuation-token".to_string(), token));
            }

            let resp = self
                .signed_request(Method::GET, None, &query, Vec::new(), None)
                .await?;
            let status = resp.status();
            if !status.is_success() {
                let text = resp.text().await.unwrap_or_default();
                return Err(NotesError::Sync {
                    provider: PROVIDER.into(),
                    message: format!("ListObjectsV2 failed with HTTP {status}: {text}"),
                });
            }

            let xml = resp.text().await?;
            let (page_objs, next_token) = parse_list_objects_v2(&xml, &dir_prefix)?;
            objects.extend(page_objs);

            if let Some(token) = next_token {
                continuation_token = Some(token);
            } else {
                break;
            }
        }

        Ok(objects)
    }

    async fn download(&self, prefix: &str, name: &str) -> Result<Vec<u8>> {
        let key = format!("{}/{}", prefix.trim_matches('/'), name.trim_start_matches('/'));
        let resp = self
            .signed_request(Method::GET, Some(&key), &[], Vec::new(), None)
            .await?;

        let status = resp.status();
        if status == StatusCode::NOT_FOUND {
            return Err(NotesError::RemoteNotFound(key));
        }
        if !status.is_success() {
            return Err(NotesError::Sync {
                provider: PROVIDER.into(),
                message: format!("GET {key} failed with HTTP {status}"),
            });
        }
        Ok(resp.bytes().await?.to_vec())
    }

    async fn upload(&self, prefix: &str, name: &str, data: Vec<u8>) -> Result<()> {
        let key = format!("{}/{}", prefix.trim_matches('/'), name.trim_start_matches('/'));
        let resp = self
            .signed_request(
                Method::PUT,
                Some(&key),
                &[],
                data,
                Some("application/octet-stream"),
            )
            .await?;

        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(NotesError::Sync {
                provider: PROVIDER.into(),
                message: format!("PUT {key} failed with HTTP {status}: {text}"),
            });
        }
        Ok(())
    }

    async fn delete(&self, prefix: &str, name: &str) -> Result<()> {
        let key = format!("{}/{}", prefix.trim_matches('/'), name.trim_start_matches('/'));
        let resp = self
            .signed_request(Method::DELETE, Some(&key), &[], Vec::new(), None)
            .await?;

        let status = resp.status();
        if status.is_success() || status == StatusCode::NOT_FOUND {
            return Ok(());
        }
        Err(NotesError::Sync {
            provider: PROVIDER.into(),
            message: format!("DELETE {key} failed with HTTP {status}"),
        })
    }
}

/// Parses an S3 `ListObjectsV2` XML response and returns `(objects, next_continuation_token)`.
pub(crate) fn parse_list_objects_v2(
    xml: &str,
    dir_prefix: &str,
) -> Result<(Vec<RemoteObject>, Option<String>)> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut objects = Vec::new();
    let mut current_tag = String::new();
    let mut in_contents = false;
    let mut key: Option<String> = None;
    let mut size: Option<u64> = None;
    let mut etag: Option<String> = None;
    let mut next_token: Option<String> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = std::str::from_utf8(e.name().as_ref()).unwrap_or("").to_string();
                if name == "Contents" {
                    in_contents = true;
                    key = None;
                    size = None;
                    etag = None;
                }
                current_tag = name;
            }
            Ok(Event::Text(t)) => {
                let text = t.unescape().unwrap_or_default().trim().to_string();
                if text.is_empty() {
                    continue;
                }
                if in_contents {
                    match current_tag.as_str() {
                        "Key" => key = Some(text),
                        "Size" => size = text.parse::<u64>().ok(),
                        "ETag" => etag = Some(text.trim_matches('"').to_string()),
                        _ => {}
                    }
                } else if current_tag == "NextContinuationToken" {
                    next_token = Some(text);
                }
            }
            Ok(Event::End(e)) => {
                let raw_name = e.name();
                let name = std::str::from_utf8(raw_name.as_ref()).unwrap_or("");
                if name == "Contents" {
                    in_contents = false;
                    if let Some(full_key) = key.take() {
                        let rel = full_key.strip_prefix(dir_prefix).unwrap_or(&full_key);
                        if !rel.is_empty() && !rel.contains('/') {
                            objects.push(RemoteObject {
                                name: rel.to_string(),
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
                    message: format!("invalid S3 XML response: {e}"),
                });
            }
            _ => {}
        }
    }

    Ok((objects, next_token))
}

fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(data);
    let result = mac.finalize().into_bytes();
    let mut out = [0u8; 32];
    out.copy_from_slice(&result);
    out
}

fn derive_signing_key(secret: &str, date_stamp: &str, region: &str, service: &str) -> [u8; 32] {
    let k_secret = format!("AWS4{secret}");
    let k_date = hmac_sha256(k_secret.as_bytes(), date_stamp.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, service.as_bytes());
    hmac_sha256(&k_service, b"aws4_request")
}

/// RFC 3986 URI encoding required by AWS Signature Version 4.
fn encode_uri_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_s3_list_objects_v2_xml() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<ListBucketResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/">
  <Name>my-notes</Name>
  <Prefix>rust-notes/abc123/</Prefix>
  <Contents>
    <Key>rust-notes/abc123/vault.meta.json</Key>
    <Size>312</Size>
    <ETag>"etag-1"</ETag>
  </Contents>
  <Contents>
    <Key>rust-notes/abc123/nested/skip-me.rnote</Key>
    <Size>99</Size>
  </Contents>
  <Contents>
    <Key>rust-notes/abc123/note-1.rnote</Key>
    <Size>450</Size>
  </Contents>
  <NextContinuationToken>tok-2</NextContinuationToken>
</ListBucketResult>"#;

        let (objs, next) = parse_list_objects_v2(xml, "rust-notes/abc123/").unwrap();
        assert_eq!(objs.len(), 2);
        assert_eq!(objs[0].name, "vault.meta.json");
        assert_eq!(objs[0].size, Some(312));
        assert_eq!(objs[0].etag.as_deref(), Some("etag-1"));
        assert_eq!(objs[1].name, "note-1.rnote");
        assert_eq!(next.as_deref(), Some("tok-2"));
    }
}
