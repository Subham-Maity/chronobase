//! Deterministic PII / financial data masking for staging clones (P2-16).

use sha2::{Digest, Sha256};

use crate::bridge::crypto::hex_encode;

/// Deterministic masking strategy for sensitive values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaskStrategy {
    /// Replaces email local-part with deterministic hash (`user_<8hex>@masked.local`).
    Email,
    /// Masks phone digits while preserving last 4 digits (`***-***-1234`).
    Phone,
    /// Redacts card/tax IDs with deterministic hash (`MASK_<10hex>`).
    Tokenize,
}

/// Applies deterministic masking to a single value (preserving referential consistency).
pub fn mask_value(strategy: MaskStrategy, raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut hasher = Sha256::new();
    hasher.update(trimmed.as_bytes());
    let digest = hex_encode(&hasher.finalize());
    match strategy {
        MaskStrategy::Email => format!("user_{}@masked.local", &digest[..8]),
        MaskStrategy::Phone => {
            let digits: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
            let tail = if digits.len() >= 4 {
                &digits[digits.len() - 4..]
            } else {
                "0000"
            };
            format!("***-***-{tail}")
        }
        MaskStrategy::Tokenize => format!("MASK_{}", &digest[..10]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masking_is_deterministic_and_preserves_format() {
        let a = mask_value(MaskStrategy::Email, "alice@example.com");
        let b = mask_value(MaskStrategy::Email, "alice@example.com");
        assert_eq!(a, b);
        assert!(a.ends_with("@masked.local"));
        assert_eq!(
            mask_value(MaskStrategy::Phone, "+1-555-867-5309"),
            "***-***-5309"
        );
        assert!(mask_value(MaskStrategy::Tokenize, "123-45-6789").starts_with("MASK_"));
    }
}
