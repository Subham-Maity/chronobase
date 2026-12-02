//! Pure-Rust AWS Signature Version 4 (`AWS4-HMAC-SHA256`) S3 client over OS `curl`.

use std::path::Path;
use std::time::Duration;

use chrono::Utc;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::process::Command;

use crate::bridge::crypto::hex_encode;
use crate::offsite::error::OffsiteError;

type HmacSha256 = Hmac<Sha256>;

/// S3-compatible offsite storage destination configuration.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct S3Config {
    /// Enable automatic offsite upload after successful backups.
    #[serde(default)]
    pub enabled: bool,
    /// HTTPS endpoint (e.g., `"https://s3.us-east-1.amazonaws.com"` or R2/B2/MinIO URL).
    #[serde(default)]
    pub endpoint: String,
    /// AWS region (e.g., `"us-east-1"` or `"auto"` for R2).
    #[serde(default)]
    pub region: String,
    /// Target bucket name.
    #[serde(default)]
    pub bucket: String,
    /// Optional object key prefix (e.g., `"chronobase/"`).
    #[serde(default)]
    pub prefix: String,
    /// Access Key ID.
    #[serde(default)]
    pub access_key: String,
    /// Secret Access Key (stored in OS keyring/vault when enabled, or inline fallback).
    #[serde(default)]
    pub secret_key: String,
    /// Use path-style URLs (`endpoint/bucket/key`, recommended for MinIO/R2/B2).
    #[serde(default)]
    pub force_path_style: bool,
    /// Optional local cache cap in MB after offsite upload (`None` = keep all locally).
    #[serde(default)]
    pub local_cache_limit_mb: Option<u64>,
    /// Optional S3 Object Lock mode (`"GOVERNANCE"` or `"COMPLIANCE"`).
    #[serde(default)]
    pub object_lock_mode: Option<String>,
    /// Optional S3 Object Lock retention period in days.
    #[serde(default)]
    pub object_lock_days: Option<u32>,
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Result<Vec<u8>, OffsiteError> {
    let mut mac = <HmacSha256 as KeyInit>::new_from_slice(key)
        .map_err(|_| OffsiteError::Validation("Invalid HMAC key".into()))?;
    mac.update(data);
    Ok(mac.finalize().into_bytes().to_vec())
}

fn sha256_hex_bytes(data: &[u8]) -> String {
    hex_encode(&Sha256::digest(data))
}

fn sha256_file_hex(path: &Path) -> Result<String, OffsiteError> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_encode(&hasher.finalize()))
}

/// Computes AWS SigV4 `Authorization`, `x-amz-date`, and `x-amz-content-sha256` headers.
#[allow(clippy::too_many_arguments)]
pub fn sign_s3_headers(
    method: &str,
    host: &str,
    canonical_uri: &str,
    region: &str,
    access_key: &str,
    secret_key: &str,
    payload_sha256: &str,
    amz_date: &str,
) -> Result<Vec<(String, String)>, OffsiteError> {
    let date_stamp = &amz_date[..8];
    let canonical_headers =
        format!("host:{host}\nx-amz-content-sha256:{payload_sha256}\nx-amz-date:{amz_date}\n");
    let signed_headers = "host;x-amz-content-sha256;x-amz-date";
    let canonical_request = format!(
        "{method}\n{canonical_uri}\n\n{canonical_headers}\n{signed_headers}\n{payload_sha256}"
    );
    let scope = format!("{date_stamp}/{region}/s3/aws4_request");
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
        sha256_hex_bytes(canonical_request.as_bytes())
    );

    let k_date = hmac_sha256(
        format!("AWS4{secret_key}").as_bytes(),
        date_stamp.as_bytes(),
    )?;
    let k_region = hmac_sha256(&k_date, region.as_bytes())?;
    let k_service = hmac_sha256(&k_region, b"s3")?;
    let k_signing = hmac_sha256(&k_service, b"aws4_request")?;
    let signature = hex_encode(&hmac_sha256(&k_signing, string_to_sign.as_bytes())?);

    let auth = format!(
        "AWS4-HMAC-SHA256 Credential={access_key}/{scope}, SignedHeaders={signed_headers}, Signature={signature}"
    );
    Ok(vec![
        ("Authorization".to_string(), auth),
        ("x-amz-date".to_string(), amz_date.to_string()),
        (
            "x-amz-content-sha256".to_string(),
            payload_sha256.to_string(),
        ),
    ])
}

fn build_s3_url_and_uri(
    cfg: &S3Config,
    object_key: &str,
) -> Result<(String, String, String), OffsiteError> {
    let ep = cfg.endpoint.trim().trim_end_matches('/');
    if ep.is_empty() || cfg.bucket.trim().is_empty() {
        return Err(OffsiteError::Validation(
            "S3 endpoint and bucket are required".into(),
        ));
    }
    let parsed = url::Url::parse(ep)
        .map_err(|e| OffsiteError::Validation(format!("Invalid S3 endpoint URL: {e}")))?;
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return Err(OffsiteError::Validation(
            "S3 endpoint must use https:// or http://".into(),
        ));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| OffsiteError::Validation("S3 endpoint missing host".into()))?;
    let host_header = match parsed.port() {
        Some(p) => format!("{host}:{p}"),
        None => host.to_string(),
    };

    let clean_prefix = cfg.prefix.trim().trim_matches('/');
    let clean_key = object_key.trim_start_matches('/');
    let full_key = if clean_prefix.is_empty() {
        clean_key.to_string()
    } else {
        format!("{clean_prefix}/{clean_key}")
    };

    let bucket = cfg.bucket.trim();
    if cfg.force_path_style {
        let uri = format!("/{bucket}/{full_key}");
        let url = format!("{ep}{uri}");
        Ok((url, host_header, uri))
    } else {
        let uri = format!("/{full_key}");
        let url = format!("{}://{bucket}.{host_header}{uri}", parsed.scheme());
        Ok((url, format!("{bucket}.{host_header}"), uri))
    }
}

fn curl_bin() -> &'static str {
    #[cfg(windows)]
    {
        "curl.exe"
    }
    #[cfg(not(windows))]
    {
        "curl"
    }
}

/// Uploads `local_path` to S3-compatible storage at `object_key` using SigV4 over `curl`.
pub async fn upload_file_to_s3(
    cfg: &S3Config,
    secret_key: &str,
    local_path: &Path,
    object_key: &str,
) -> Result<String, OffsiteError> {
    if cfg.access_key.trim().is_empty() || secret_key.trim().is_empty() {
        return Err(OffsiteError::Validation(
            "S3 access key and secret key are required".into(),
        ));
    }
    let region = if cfg.region.trim().is_empty() {
        "us-east-1"
    } else {
        cfg.region.trim()
    };
    let (url, host, uri) = build_s3_url_and_uri(cfg, object_key)?;
    let payload_sha = sha256_file_hex(local_path)?;
    let amz_date = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let headers = sign_s3_headers(
        "PUT",
        &host,
        &uri,
        region,
        cfg.access_key.trim(),
        secret_key.trim(),
        &payload_sha,
        &amz_date,
    )?;

    let mut cmd = Command::new(curl_bin());
    cmd.kill_on_drop(true);
    crate::platform::configure_background_command(&mut cmd);
    cmd.args(["-fsSL", "--max-time", "600", "-X", "PUT", "-T"]);
    cmd.arg(local_path);
    for (k, v) in headers {
        cmd.arg("-H");
        cmd.arg(format!("{k}: {v}"));
    }
    if let (Some(mode), Some(days)) = (&cfg.object_lock_mode, cfg.object_lock_days)
        && !mode.trim().is_empty()
        && days > 0
    {
        let retain_until = (Utc::now() + chrono::Duration::days(i64::from(days)))
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string();
        cmd.arg("-H")
            .arg(format!("x-amz-object-lock-mode: {}", mode.trim()));
        cmd.arg("-H").arg(format!(
            "x-amz-object-lock-retain-until-date: {retain_until}"
        ));
    }
    cmd.arg(&url);

    let out = tokio::time::timeout(Duration::from_secs(620), cmd.output())
        .await
        .map_err(|_| OffsiteError::Transfer("S3 upload timed out".into()))?
        .map_err(|e| OffsiteError::Transfer(format!("Failed to launch curl: {e}")))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(OffsiteError::Transfer(if stderr.is_empty() {
            format!("S3 upload failed with status {}", out.status)
        } else {
            stderr
        }));
    }
    Ok(url)
}

/// Downloads `object_key` from S3-compatible storage into `dest_path`.
pub async fn download_file_from_s3(
    cfg: &S3Config,
    secret_key: &str,
    object_key: &str,
    dest_path: &Path,
) -> Result<(), OffsiteError> {
    let region = if cfg.region.trim().is_empty() {
        "us-east-1"
    } else {
        cfg.region.trim()
    };
    let (url, host, uri) = build_s3_url_and_uri(cfg, object_key)?;
    let empty_sha = sha256_hex_bytes(b"");
    let amz_date = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let headers = sign_s3_headers(
        "GET",
        &host,
        &uri,
        region,
        cfg.access_key.trim(),
        secret_key.trim(),
        &empty_sha,
        &amz_date,
    )?;

    let mut cmd = Command::new(curl_bin());
    cmd.kill_on_drop(true);
    crate::platform::configure_background_command(&mut cmd);
    cmd.args(["-fsSL", "--max-time", "600", "-o"]);
    cmd.arg(dest_path);
    for (k, v) in headers {
        cmd.arg("-H");
        cmd.arg(format!("{k}: {v}"));
    }
    cmd.arg(&url);

    let out = tokio::time::timeout(Duration::from_secs(620), cmd.output())
        .await
        .map_err(|_| OffsiteError::Transfer("S3 download timed out".into()))?
        .map_err(|e| OffsiteError::Transfer(format!("Failed to launch curl: {e}")))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(OffsiteError::Transfer(if stderr.is_empty() {
            format!("S3 download failed with status {}", out.status)
        } else {
            stderr
        }));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sigv4_signature_is_deterministic_and_formatted() {
        let headers = sign_s3_headers(
            "PUT",
            "s3.us-east-1.amazonaws.com",
            "/mybucket/Prod/snap.sql",
            "us-east-1",
            "AKIAIOSFODNN7EXAMPLE",
            "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            "20261202T000000Z",
        )
        .expect("sign");
        assert_eq!(headers.len(), 3);
        assert!(headers[0].1.starts_with(
            "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20261202/us-east-1/s3/aws4_request"
        ));
    }
}
