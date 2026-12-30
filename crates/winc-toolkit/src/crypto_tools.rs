//! X.509/PEM 解码、AES-256-GCM 与 TOTP/HOTP。

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine as _;
use hmac::digest::KeyInit as HmacKeyInit;
use hmac::{Hmac, Mac};
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};
use std::time::{SystemTime, UNIX_EPOCH};
use x509_parser::prelude::*;

fn fingerprint(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// 解析 PEM 证书并输出主要字段与 SHA-256 指纹。
///
/// # Errors
///
/// PEM 不是证书、DER 损坏或缺少证书块时返回错误。
pub fn decode_certificate(input: &str) -> Result<String, String> {
    let block = ::pem::parse(input.trim()).map_err(|e| format!("invalid PEM: {e}"))?;
    if block.tag() != "CERTIFICATE" {
        return Err(format!("expected CERTIFICATE, got {}", block.tag()));
    }
    let (_, cert) =
        parse_x509_certificate(block.contents()).map_err(|e| format!("invalid X.509: {e}"))?;
    let mut out = String::new();
    out.push_str(&format!("Subject: {}\n", cert.subject()));
    out.push_str(&format!("Issuer: {}\n", cert.issuer()));
    out.push_str(&format!("Serial: {}\n", cert.raw_serial_as_string()));
    out.push_str(&format!("Version: {:?}\n", cert.version()));
    let validity = cert.validity();
    out.push_str(&format!("Not Before: {}\n", validity.not_before));
    out.push_str(&format!("Not After: {}\n", validity.not_after));
    out.push_str(&format!(
        "Signature Algorithm: {}\n",
        cert.signature_algorithm.algorithm
    ));
    out.push_str(&format!(
        "Public Key Algorithm: {}\n",
        cert.public_key().algorithm.algorithm
    ));
    out.push_str(&format!(
        "SHA-256 Fingerprint: {}\n",
        fingerprint(block.contents())
    ));
    Ok(out)
}

/// 解析 PEM 公钥/私钥：输出标签、长度、指纹；PUBLIC KEY 额外给出算法标识。
///
/// # Errors
///
/// PEM 无效或 PUBLIC KEY 的 DER 无法解析时返回错误。
pub fn decode_public_key(input: &str) -> Result<String, String> {
    let block = ::pem::parse(input.trim()).map_err(|e| format!("invalid PEM: {e}"))?;
    let tag = block.tag();
    if !tag.contains("KEY") {
        return Err(format!("expected a public/private key PEM, got {tag}"));
    }
    let der = block.contents();
    let mut out = format!("Type: {tag}\nBytes: {}\n", der.len());
    if tag == "PUBLIC KEY" {
        let (_, spki) =
            SubjectPublicKeyInfo::from_der(der).map_err(|e| format!("invalid SPKI: {e}"))?;
        out.push_str(&format!("Algorithm: {}\n", spki.algorithm.algorithm));
        out.push_str(&format!(
            "Key Bytes: {}\n",
            spki.subject_public_key.data.len()
        ));
    }
    out.push_str(&format!("SHA-256 Fingerprint: {}\n", fingerprint(der)));
    Ok(out)
}

const AES_ITERATIONS: u32 = 100_000;
const AES_LEGACY_ITERATIONS: u32 = 210_000;

fn derive_key_with(password: &str, salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut key = [0_u8; 32];
    pbkdf2_hmac::<Sha256>(password.as_bytes(), salt, iterations, &mut key);
    key
}

fn parse_raw_key(input: &str) -> Result<[u8; 32], String> {
    let trimmed = input.trim();
    if !trimmed.is_empty()
        && trimmed.len().is_multiple_of(2)
        && trimmed.chars().all(|ch| ch.is_ascii_hexdigit())
    {
        let mut out = [0_u8; 32];
        if trimmed.len() != 64 {
            return Err("hex key must be 256-bit (64 hex chars)".into());
        }
        for (index, byte) in out.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&trimmed[index * 2..index * 2 + 2], 16)
                .map_err(|_| "invalid hex key".to_owned())?;
        }
        return Ok(out);
    }
    let bytes = crate::codec_tools::base64_decode_loose(trimmed)
        .map_err(|_| "key must be 256-bit (64 hex chars or 44 base64 chars)".to_owned())?;
    bytes
        .try_into()
        .map_err(|_| "key must be 256-bit (64 hex chars or 44 base64 chars)".to_owned())
}

/// AES-256-GCM 加密（qraft 兼容的密钥来源）：`use_passphrase` 为真时用
/// PBKDF2-SHA256 100k 迭代派生密钥并生成随机盐，否则使用 256-bit 原始密钥
/// （hex 64 字符或 base64 32 字节）。输出为 Base64 信封 `iv(12) + [salt(16)] + ciphertext`。
///
/// # Errors
///
/// 密钥为空、格式非法或加密失败时返回错误。
pub fn aes_encrypt_with(
    plaintext: &str,
    key_source: &str,
    use_passphrase: bool,
) -> Result<String, String> {
    if key_source.is_empty() {
        return Err("empty key".into());
    }
    let mut iv = [0_u8; 12];
    rand::thread_rng().fill_bytes(&mut iv);
    let (key, salt): ([u8; 32], Vec<u8>) = if use_passphrase {
        let mut salt = vec![0_u8; 16];
        rand::thread_rng().fill_bytes(&mut salt);
        (derive_key_with(key_source, &salt, AES_ITERATIONS), salt)
    } else {
        (parse_raw_key(key_source)?, Vec::new())
    };
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| format!("aes key: {e}"))?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&iv), plaintext.as_bytes())
        .map_err(|e| format!("aes encrypt: {e}"))?;
    let mut envelope = Vec::with_capacity(iv.len() + salt.len() + ciphertext.len());
    envelope.extend_from_slice(&iv);
    envelope.extend_from_slice(&salt);
    envelope.extend_from_slice(&ciphertext);
    Ok(base64::engine::general_purpose::STANDARD.encode(envelope))
}

/// AES-256-GCM 解密，兼容 qraft Base64 信封与旧版 `v1:<salt>:<nonce>:<ciphertext>`。
///
/// # Errors
///
/// 密钥为空、格式非法、密钥错误或明文不是 UTF-8 时返回错误。
pub fn aes_decrypt_with(
    encoded: &str,
    key_source: &str,
    use_passphrase: bool,
) -> Result<String, String> {
    if key_source.is_empty() {
        return Err("empty key".into());
    }
    let trimmed = encoded.trim();
    if let Some(legacy) = trimmed.strip_prefix("v1:") {
        return aes_decrypt_legacy(key_source, legacy);
    }
    let envelope = crate::codec_tools::base64_decode_loose(trimmed)?;
    let minimum = if use_passphrase {
        12 + 16 + 16
    } else {
        12 + 16
    };
    if envelope.len() < minimum {
        return Err("ciphertext too short".into());
    }
    let iv = &envelope[..12];
    let (key, ciphertext) = if use_passphrase {
        let salt = &envelope[12..28];
        (
            derive_key_with(key_source, salt, AES_ITERATIONS),
            &envelope[28..],
        )
    } else {
        (parse_raw_key(key_source)?, &envelope[12..])
    };
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| format!("aes key: {e}"))?;
    let plaintext = cipher
        .decrypt(Nonce::from_slice(iv), ciphertext)
        .map_err(|_| "decryption failed (wrong key or corrupted data)".to_owned())?;
    String::from_utf8(plaintext).map_err(|_| "decrypted data is not UTF-8".to_owned())
}

fn aes_decrypt_legacy(password: &str, encoded: &str) -> Result<String, String> {
    let parts: Vec<&str> = encoded.split(':').collect();
    if parts.len() != 3 {
        return Err("expected v1:<salt>:<nonce>:<ciphertext>".into());
    }
    let engine = base64::engine::general_purpose::STANDARD;
    let salt = engine.decode(parts[0]).map_err(|e| format!("salt: {e}"))?;
    let nonce = engine.decode(parts[1]).map_err(|e| format!("nonce: {e}"))?;
    let ciphertext = engine
        .decode(parts[2])
        .map_err(|e| format!("ciphertext: {e}"))?;
    if salt.len() != 16 || nonce.len() != 12 {
        return Err("invalid salt or nonce length".into());
    }
    let key = derive_key_with(password, &salt, AES_LEGACY_ITERATIONS);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| format!("aes key: {e}"))?;
    let plaintext = cipher
        .decrypt(Nonce::from_slice(&nonce), ciphertext.as_slice())
        .map_err(|_| "decryption failed (wrong password or corrupted data)".to_owned())?;
    String::from_utf8(plaintext).map_err(|_| "decrypted data is not UTF-8".to_owned())
}

/// AES-256-GCM 口令加密（qraft 兼容信封）。
///
/// # Errors
///
/// 口令为空或加密失败时返回错误。
pub fn aes_encrypt(password: &str, plaintext: &str) -> Result<String, String> {
    aes_encrypt_with(plaintext, password, true)
}

/// AES-256-GCM 口令解密。
///
/// # Errors
///
/// 口令错误或格式非法时返回错误。
pub fn aes_decrypt(password: &str, encoded: &str) -> Result<String, String> {
    aes_decrypt_with(encoded, password, true)
}

fn base32_decode(secret: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut buffer = 0_u32;
    let mut bits = 0_u32;
    for ch in secret
        .chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '=' && *ch != '-')
    {
        let value = match ch.to_ascii_uppercase() {
            'A'..='Z' => ch.to_ascii_uppercase() as u32 - 'A' as u32,
            '2'..='7' => ch.to_ascii_uppercase() as u32 - '2' as u32 + 26,
            _ => return Err(format!("invalid base32 character: {ch}")),
        };
        buffer = (buffer << 5) | value;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    if out.is_empty() {
        return Err("empty base32 secret".into());
    }
    Ok(out)
}

fn hmac_digest(algorithm: usize, key: &[u8], message: &[u8]) -> Result<Vec<u8>, String> {
    macro_rules! compute {
        ($digest:ty) => {{
            let mut mac = <Hmac<$digest> as HmacKeyInit>::new_from_slice(key)
                .map_err(|e| format!("hmac: {e}"))?;
            mac.update(message);
            mac.finalize().into_bytes().to_vec()
        }};
    }
    match algorithm {
        0 => Ok(compute!(Sha1)),
        1 => Ok(compute!(Sha256)),
        2 => Ok(compute!(Sha512)),
        _ => Err(format!("unknown otp algorithm: {algorithm}")),
    }
}

fn otp_code(secret: &str, algorithm: usize, counter: u64, digits: u32) -> Result<String, String> {
    let key = base32_decode(secret)?;
    let digest = hmac_digest(algorithm, &key, &counter.to_be_bytes())?;
    let offset = usize::from(digest[digest.len() - 1] & 0x0f);
    if offset + 4 > digest.len() {
        return Err("OTP digest too short".into());
    }
    let binary = u32::from_be_bytes([
        digest[offset] & 0x7f,
        digest[offset + 1],
        digest[offset + 2],
        digest[offset + 3],
    ]);
    let modulo = 10_u32.pow(digits.min(10));
    Ok(format!(
        "{:0width$}",
        binary % modulo,
        width = digits as usize
    ))
}

/// 生成指定位置数的 HOTP 动态口令（位数限制 6..=10）。
///
/// # Errors
///
/// 密钥不是合法 Base32 或算法未知时返回错误。
pub fn hotp_with(
    secret: &str,
    algorithm: usize,
    counter: u64,
    digits: u32,
) -> Result<String, String> {
    otp_code(secret, algorithm, counter, digits.clamp(6, 10))
}

/// 生成 HOTP 动态口令（6 位）。
///
/// # Errors
///
/// 密钥不是合法 Base32 或算法未知时返回错误。
pub fn hotp(secret: &str, algorithm: usize, counter: u64) -> Result<String, String> {
    hotp_with(secret, algorithm, counter, 6)
}

/// 生成指定位置数的 TOTP 动态口令（30 秒周期）。
///
/// # Errors
///
/// 密钥不是合法 Base32 或算法未知时返回错误。
pub fn totp_at_with(
    secret: &str,
    algorithm: usize,
    unix_secs: u64,
    digits: u32,
) -> Result<String, String> {
    otp_code(secret, algorithm, unix_secs / 30, digits.clamp(6, 10))
}

/// 生成 TOTP 动态口令（6 位）。
///
/// # Errors
///
/// 密钥不是合法 Base32 或算法未知时返回错误。
pub fn totp_at(secret: &str, algorithm: usize, unix_secs: u64) -> Result<String, String> {
    totp_at_with(secret, algorithm, unix_secs, 6)
}

/// 用当前系统时间生成指定位置数的 TOTP。
///
/// # Errors
///
/// 密钥不是合法 Base32 或算法未知时返回错误。
pub fn totp_now_with(secret: &str, algorithm: usize, digits: u32) -> Result<String, String> {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    totp_at_with(secret, algorithm, secs, digits)
}

/// 用当前系统时间生成 TOTP（6 位）。
///
/// # Errors
///
/// 密钥不是合法 Base32 或算法未知时返回错误。
pub fn totp_now(secret: &str, algorithm: usize) -> Result<String, String> {
    totp_now_with(secret, algorithm, 6)
}

/// 常数时间比较用户输入与动态口令（与 qraft 一致）。
#[must_use]
pub fn constant_time_equal(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.bytes()
        .zip(b.bytes())
        .fold(0_u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

/// 剩余 TOTP 周期秒数。
#[must_use]
pub fn totp_remaining() -> u64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    30 - secs % 30
}

#[cfg(test)]
mod tests {
    use super::*;

    const CERT: &str = include_str!("../tests/fixtures/test_cert.pem");
    const PUB: &str = include_str!("../tests/fixtures/test_pub.pem");

    #[test]
    fn aes_roundtrip_and_wrong_password() {
        let encrypted = aes_encrypt("pw", "秘密").expect("encrypt");
        assert!(!encrypted.starts_with("v1:"), "新信封为 Base64");
        assert_eq!(aes_decrypt("pw", &encrypted).expect("decrypt"), "秘密");
        assert!(aes_decrypt("bad", &encrypted).is_err());

        let raw = [7_u8; 32];
        let hex_key: String = raw.iter().map(|byte| format!("{byte:02x}")).collect();
        let raw_encrypted = aes_encrypt_with("raw 明文", &hex_key, false).expect("raw encrypt");
        assert_eq!(
            aes_decrypt_with(&raw_encrypted, &hex_key, false).expect("raw decrypt"),
            "raw 明文"
        );
        let b64_key = base64::engine::general_purpose::STANDARD.encode(raw);
        assert!(
            aes_decrypt_with(&raw_encrypted, &b64_key, false)
                .expect("base64 key")
                .contains("明文")
        );
        assert!(aes_encrypt_with("x", &hex_key[..62], false).is_err());
        assert!(aes_decrypt_with(&raw_encrypted, "", false).is_err());
    }

    #[test]
    fn otp_rfc6238_vectors() {
        let secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        assert_eq!(totp_at(secret, 0, 59).expect("totp"), "287082");
        assert_eq!(hotp(secret, 0, 1).expect("hotp"), "287082");
        let sha256 = totp_at(secret, 1, 59).expect("sha256");
        let sha512 = totp_at(secret, 2, 59).expect("sha512");
        assert_eq!(sha256.len(), 6);
        assert_eq!(sha512.len(), 6);
        assert_ne!(sha256, "287082", "不同算法应产生不同口令");
        assert_eq!(hotp_with(secret, 0, 1, 8).expect("8 digits").len(), 8);
        assert!(constant_time_equal("123456", "123456"));
        assert!(!constant_time_equal("123456", "123457"));
    }

    #[test]
    fn certificate_decodes_fields_and_fingerprint() {
        let text = decode_certificate(CERT).expect("certificate");
        assert!(text.contains("Subject:"));
        assert!(text.contains("Issuer:"));
        assert!(text.contains("SHA-256 Fingerprint:"));
    }

    #[test]
    fn public_key_decodes_spki() {
        let text = decode_public_key(PUB).expect("public key");
        assert!(text.contains("Type: PUBLIC KEY"));
        assert!(text.contains("Algorithm:"));
        assert!(text.contains("SHA-256 Fingerprint:"));
        assert!(decode_public_key(CERT).is_err());
    }
}
