use crate::{VericodeError, VericodeResult};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256, Sha512};

/// Supported HMAC hash algorithms for RFC 6238 TOTP (Google Authenticator defaults to SHA1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "UPPERCASE")]
pub enum TotpAlgorithm {
    #[default]
    Sha1,
    Sha256,
    Sha512,
}

impl TotpAlgorithm {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Sha1 => "SHA1",
            Self::Sha256 => "SHA256",
            Self::Sha512 => "SHA512",
        }
    }

    pub fn from_str_lossy(value: &str) -> Self {
        match value.trim().to_ascii_uppercase().as_str() {
            "SHA256" | "SHA-256" => Self::Sha256,
            "SHA512" | "SHA-512" => Self::Sha512,
            _ => Self::Sha1,
        }
    }
}

/// Parsed fields from an `otpauth://totp/...` URI or raw Base32 secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedTotpUri {
    pub name: String,
    pub issuer: String,
    pub account_name: String,
    pub secret_base32: String,
    pub digits: u8,
    pub period_secs: u32,
    pub algorithm: TotpAlgorithm,
}

/// Normalizes and validates an RFC 4648 Base32 secret (ignoring spaces, hyphens, case, and `=` padding).
/// Accepts standard 16-character Google Authenticator keys as well as longer/shorter valid Base32 keys (>= 8 chars).
pub fn normalize_base32_secret(raw: &str) -> VericodeResult<String> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '=')
        .map(|c| c.to_ascii_uppercase())
        .collect();

    if cleaned.len() < 8 {
        return Err(VericodeError::InvalidInput(
            "TOTP secret key must be at least 8 Base32 characters (Google Authenticator keys are typically 16 characters)".to_string(),
        ));
    }

    decode_base32(&cleaned)?;
    Ok(cleaned)
}

/// Decodes an RFC 4648 Base32 string (A-Z, 2-7; padding optional) into raw key bytes.
pub fn decode_base32(input: &str) -> VericodeResult<Vec<u8>> {
    let mut output = Vec::with_capacity(input.len() * 5 / 8);
    let mut buffer: u32 = 0;
    let mut bits_left: u8 = 0;

    for ch in input.chars() {
        if ch.is_whitespace() || ch == '-' || ch == '=' {
            continue;
        }
        let val: u32 = match ch.to_ascii_uppercase() {
            'A'..='Z' => (ch.to_ascii_uppercase() as u32) - ('A' as u32),
            '2'..='7' => (ch as u32) - ('2' as u32) + 26,
            _ => {
                return Err(VericodeError::InvalidInput(format!(
                    "Invalid Base32 character '{ch}' in TOTP secret (expected A-Z and 2-7)"
                )));
            }
        };

        buffer = (buffer << 5) | val;
        bits_left += 5;
        if bits_left >= 8 {
            bits_left -= 8;
            output.push(((buffer >> bits_left) & 0xff) as u8);
        }
    }

    if output.is_empty() {
        return Err(VericodeError::InvalidInput(
            "TOTP secret decoded to zero bytes".to_string(),
        ));
    }

    Ok(output)
}

/// Parses either a standard `otpauth://totp/...` URI or returns `None` if the input is a plain Base32 key.
pub fn try_parse_otpauth_uri(raw: &str) -> VericodeResult<Option<ParsedTotpUri>> {
    let trimmed = raw.trim();
    if !trimmed.to_ascii_lowercase().starts_with("otpauth://") {
        return Ok(None);
    }

    let without_scheme = &trimmed["otpauth://".len()..];
    let (kind, rest) = without_scheme.split_once('/').ok_or_else(|| {
        VericodeError::InvalidInput("Malformed otpauth URI".to_string())
    })?;
    if !kind.eq_ignore_ascii_case("totp") {
        return Err(VericodeError::InvalidInput(
            "Only otpauth://totp/ (time-based) keys are supported".to_string(),
        ));
    }

    let (raw_label, raw_query) = rest.split_once('?').ok_or_else(|| {
        VericodeError::InvalidInput("otpauth URI is missing query parameters".to_string())
    })?;

    let decoded_label = percent_decode(raw_label);
    let (mut issuer, account_name) = match decoded_label.split_once(':') {
        Some((iss, acc)) => (iss.trim().to_string(), acc.trim().to_string()),
        None => (String::new(), decoded_label.trim().to_string()),
    };

    let mut secret_raw: Option<String> = None;
    let mut digits: u8 = 6;
    let mut period_secs: u32 = 30;
    let mut algorithm = TotpAlgorithm::Sha1;

    for pair in raw_query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let val = percent_decode(v);
        match k.to_ascii_lowercase().as_str() {
            "secret" => secret_raw = Some(val),
            "issuer" if !val.trim().is_empty() => issuer = val.trim().to_string(),
            "digits" => {
                if let Ok(d) = val.trim().parse::<u8>() {
                    if d == 6 || d == 8 {
                        digits = d;
                    }
                }
            }
            "period" => {
                if let Ok(p) = val.trim().parse::<u32>() {
                    if (10..=120).contains(&p) {
                        period_secs = p;
                    }
                }
            }
            "algorithm" => algorithm = TotpAlgorithm::from_str_lossy(&val),
            _ => {}
        }
    }

    let secret_base32 = normalize_base32_secret(secret_raw.as_deref().ok_or_else(|| {
        VericodeError::InvalidInput("otpauth URI is missing required 'secret' parameter".to_string())
    })?)?;

    let name = if !issuer.is_empty() {
        issuer.clone()
    } else if !account_name.is_empty() {
        account_name.clone()
    } else {
        "Authenticator".to_string()
    };

    Ok(Some(ParsedTotpUri {
        name,
        issuer,
        account_name,
        secret_base32,
        digits,
        period_secs,
        algorithm,
    }))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Computes an RFC 6238 TOTP code and remaining validity seconds at `unix_timestamp_secs`.
pub fn generate_totp(
    secret_base32: &str,
    unix_timestamp_secs: u64,
    digits: u8,
    period_secs: u32,
    algorithm: TotpAlgorithm,
) -> VericodeResult<(String, u32)> {
    let key = decode_base32(secret_base32)?;
    let period = u64::from(period_secs.clamp(10, 120));
    let digit_count = if digits == 8 { 8 } else { 6 };

    let counter = unix_timestamp_secs / period;
    let remaining = (period - (unix_timestamp_secs % period)) as u32;
    let code = generate_hotp(&key, counter, digit_count, algorithm);
    Ok((code, remaining))
}

/// Computes an RFC 4226 HOTP code for `counter` using the specified HMAC algorithm.
pub fn generate_hotp(key: &[u8], counter: u64, digits: u8, algorithm: TotpAlgorithm) -> String {
    let msg = counter.to_be_bytes();
    let digest = match algorithm {
        TotpAlgorithm::Sha1 => hmac_sha1(key, &msg).to_vec(),
        TotpAlgorithm::Sha256 => hmac_sha256(key, &msg).to_vec(),
        TotpAlgorithm::Sha512 => hmac_sha512(key, &msg).to_vec(),
    };

    let offset = (digest[digest.len() - 1] & 0x0f) as usize;
    let bin_code: u32 = ((u32::from(digest[offset]) & 0x7f) << 24)
        | (u32::from(digest[offset + 1]) << 16)
        | (u32::from(digest[offset + 2]) << 8)
        | u32::from(digest[offset + 3]);

    let modulo: u32 = 10u32.pow(u32::from(digits));
    let otp = bin_code % modulo;
    format!("{otp:0width$}", width = usize::from(digits))
}

// --- Minimal Self-Contained RFC 2104 HMAC & FIPS 180-4 SHA-1 ---

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x67452301;
    let mut h1: u32 = 0xEFCDAB89;
    let mut h2: u32 = 0x98BADCFE;
    let mut h3: u32 = 0x10325476;
    let mut h4: u32 = 0xC3D2E1F0;

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0x00);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 80];
    for chunk in padded.chunks_exact(64) {
        for (i, word) in w.iter_mut().take(16).enumerate() {
            let j = i * 4;
            *word = u32::from_be_bytes([chunk[j], chunk[j + 1], chunk[j + 2], chunk[j + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}

fn hmac_sha1(key: &[u8], msg: &[u8]) -> [u8; 20] {
    const BLOCK_SIZE: usize = 64;
    let mut k_block = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let hashed = sha1(key);
        k_block[..20].copy_from_slice(&hashed);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }

    let mut inner = Vec::with_capacity(BLOCK_SIZE + msg.len());
    for &b in &k_block {
        inner.push(b ^ 0x36);
    }
    inner.extend_from_slice(msg);
    let inner_hash = sha1(&inner);

    let mut outer = Vec::with_capacity(BLOCK_SIZE + 20);
    for &b in &k_block {
        outer.push(b ^ 0x5c);
    }
    outer.extend_from_slice(&inner_hash);
    sha1(&outer)
}

fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    const BLOCK_SIZE: usize = 64;
    let mut k_block = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let hashed = Sha256::digest(key);
        k_block[..32].copy_from_slice(&hashed);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }

    let mut inner = Sha256::new();
    let ipad: [u8; BLOCK_SIZE] = k_block.map(|b| b ^ 0x36);
    inner.update(ipad);
    inner.update(msg);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    let opad: [u8; BLOCK_SIZE] = k_block.map(|b| b ^ 0x5c);
    outer.update(opad);
    outer.update(inner_hash);
    outer.finalize().into()
}

fn hmac_sha512(key: &[u8], msg: &[u8]) -> [u8; 64] {
    const BLOCK_SIZE: usize = 128;
    let mut k_block = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let hashed = Sha512::digest(key);
        k_block[..64].copy_from_slice(&hashed);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }

    let mut inner = Sha512::new();
    let ipad: [u8; BLOCK_SIZE] = k_block.map(|b| b ^ 0x36);
    inner.update(ipad);
    inner.update(msg);
    let inner_hash = inner.finalize();

    let mut outer = Sha512::new();
    let opad: [u8; BLOCK_SIZE] = k_block.map(|b| b ^ 0x5c);
    outer.update(opad);
    outer.update(inner_hash);
    outer.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc6238_official_test_vectors_match() {
        // RFC 6238 Appendix B: ASCII seed "12345678901234567890" (SHA1)
        let sha1_seed = b"12345678901234567890";
        assert_eq!(generate_hotp(sha1_seed, 59 / 30, 8, TotpAlgorithm::Sha1), "94287082");
        assert_eq!(
            generate_hotp(sha1_seed, 1111111109 / 30, 8, TotpAlgorithm::Sha1),
            "07081804"
        );
        assert_eq!(
            generate_hotp(sha1_seed, 1234567890 / 30, 8, TotpAlgorithm::Sha1),
            "89005924"
        );

        // SHA256 seed (32 bytes)
        let sha256_seed = b"12345678901234567890123456789012";
        assert_eq!(
            generate_hotp(sha256_seed, 59 / 30, 8, TotpAlgorithm::Sha256),
            "46119246"
        );

        // SHA512 seed (64 bytes)
        let sha512_seed = b"1234567890123456789012345678901234567890123456789012345678901234";
        assert_eq!(
            generate_hotp(sha512_seed, 59 / 30, 8, TotpAlgorithm::Sha512),
            "90693936"
        );
    }

    #[test]
    fn google_16_char_base32_and_otpauth_uri_work() {
        // Standard 16-char Google Authenticator Base32 secret (spaces/lowercase tolerated)
        let normalized = normalize_base32_secret("jbsw y3dp-ehpk 3pxp").expect("valid base32");
        assert_eq!(normalized, "JBSWY3DPEHPK3PXP");

        let (code, remaining) =
            generate_totp(&normalized, 59, 6, 30, TotpAlgorithm::Sha1).expect("totp");
        assert_eq!(code.len(), 6);
        assert_eq!(remaining, 1);

        let uri = "otpauth://totp/Google:alex%40example.com?secret=JBSWY3DPEHPK3PXP&issuer=Google&digits=6&period=30";
        let parsed = try_parse_otpauth_uri(uri)
            .expect("parse uri")
            .expect("should be otpauth");
        assert_eq!(parsed.issuer, "Google");
        assert_eq!(parsed.account_name, "alex@example.com");
        assert_eq!(parsed.secret_base32, "JBSWY3DPEHPK3PXP");
        assert_eq!(parsed.digits, 6);
        assert_eq!(parsed.period_secs, 30);
    }
}
