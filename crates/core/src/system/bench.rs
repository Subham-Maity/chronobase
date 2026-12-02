//! Built-in local encryption & compression throughput benchmark (`chronobase bench`) (P5-12).

use std::io::Write;
use std::time::Instant;

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use flate2::Compression;
use flate2::write::GzEncoder;
use serde::Serialize;

/// Throughput benchmark results in MB/s.
#[derive(Debug, Clone, Serialize)]
pub struct BenchReport {
    /// Synthetic payload size in bytes (4 MiB).
    pub payload_bytes: usize,
    /// Gzip compression speed in MB/s.
    pub gzip_mb_per_sec: f64,
    /// Compressed output ratio (compressed / original).
    pub gzip_ratio: f64,
    /// XChaCha20-Poly1305 encryption speed in MB/s.
    pub xchacha20_mb_per_sec: f64,
}

/// Benchmarks local gzip compression and `XChaCha20-Poly1305` encryption on a 4 MiB buffer.
pub fn run_local_bench() -> BenchReport {
    let payload_bytes = 4 * 1024 * 1024;
    let data = vec![b'A'; payload_bytes];

    let t0 = Instant::now();
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    let _ = enc.write_all(&data);
    let compressed = enc.finish().unwrap_or_default();
    let gzip_secs = t0.elapsed().as_secs_f64().max(0.0001);

    let key = [0x42u8; 32];
    let nonce = XNonce::from([0x24u8; 24]);
    let cipher = XChaCha20Poly1305::new((&key).into());
    let t1 = Instant::now();
    let _ = cipher.encrypt(&nonce, data.as_slice());
    let enc_secs = t1.elapsed().as_secs_f64().max(0.0001);

    let mb = payload_bytes as f64 / (1024.0 * 1024.0);
    BenchReport {
        payload_bytes,
        gzip_mb_per_sec: (mb / gzip_secs * 10.0).round() / 10.0,
        gzip_ratio: (compressed.len() as f64 / payload_bytes as f64 * 1000.0).round() / 1000.0,
        xchacha20_mb_per_sec: (mb / enc_secs * 10.0).round() / 10.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bench_runs_and_reports_positive_throughput() {
        let r = run_local_bench();
        assert!(r.gzip_mb_per_sec > 0.0);
        assert!(r.xchacha20_mb_per_sec > 0.0);
    }
}
