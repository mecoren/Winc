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

const AES_ITERATIONS: u32 = 210_000;

fn derive_key(password: &str, salt: &[u8]) -> [u8; 32] {
    let mut key = [0_u8; 32];
    pbkdf2_hmac::<Sha256>(password.as_bytes(), salt, AES_ITERATIONS, &mut key);
    key
}

/// AES-256-GCM 加密：格式 `v1:<salt>:<nonce>:<ciphertext>`（Base64）。
///
/// # Errors
///
/// 加密失败时返回错误。
pub fn aes_encrypt(password: &str, plaintext: &str) -> Result<String, String> {
    let mut salt = [0_u8; 16];
    let mut nonce = [0_u8; 12];
    rand::thread_rng().fill_bytes(&mut salt);
    rand::thread_rng().fill_bytes(&mut nonce);
    let key = derive_key(password, &salt);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| format!("aes key: {e}"))?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce), plaintext.as_bytes())
        .map_err(|e| format!("aes encrypt: {e}"))?;
    let engine = base64::engine::general_purpose::STANDARD;
    Ok(format!(
        "v1:{}:{}:{}",
        engine.encode(salt),
        engine.encode(nonce),
        engine.encode(ciphertext)
    ))
}

/// AES-256-GCM 解密，口令错误或格式非法时返回错误。
///
/// # Errors
///
/// 格式非法、口令错误、认证失败或明文不是 UTF-8 时返回错误。
pub fn aes_decrypt(password: &str, encoded: &str) -> Result<String, String> {
    let parts: Vec<&str> = encoded.trim().split(':').collect();
    if parts.len() != 4 || parts[0] != "v1" {
        return Err("expected v1:<salt>:<nonce>:<ciphertext>".into());
    }
    let engine = base64::engine::general_purpose::STANDARD;
    let salt = engine.decode(parts[1]).map_err(|e| format!("salt: {e}"))?;
    let nonce = engine.decode(parts[2]).map_err(|e| format!("nonce: {e}"))?;
    let ciphertext = engine
        .decode(parts[3])
        .map_err(|e| format!("ciphertext: {e}"))?;
    if salt.len() != 16 || nonce.len() != 12 {
        return Err("invalid salt or nonce length".into());
    }
    let key = derive_key(password, &salt);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| format!("aes key: {e}"))?;
    let plaintext = cipher
        .decrypt(Nonce::from_slice(&nonce), ciphertext.as_slice())
        .map_err(|_| "decryption failed (wrong password or corrupted data)".to_owned())?;
    String::from_utf8(plaintext).map_err(|_| "decrypted data is not UTF-8".to_owned())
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

/// 生成 HOTP 动态口令。
///
/// # Errors
///
/// 密钥不是合法 Base32 或算法未知时返回错误。
pub fn hotp(secret: &str, algorithm: usize, counter: u64) -> Result<String, String> {
    otp_code(secret, algorithm, counter, 6)
}

/// 生成 TOTP 动态口令（30 秒周期）。
///
/// # Errors
///
/// 密钥不是合法 Base32 或算法未知时返回错误。
pub fn totp_at(secret: &str, algorithm: usize, unix_secs: u64) -> Result<String, String> {
    otp_code(secret, algorithm, unix_secs / 30, 6)
}

/// 用当前系统时间生成 TOTP。
///
/// # Errors
///
/// 密钥不是合法 Base32 或算法未知时返回错误。
pub fn totp_now(secret: &str, algorithm: usize) -> Result<String, String> {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    totp_at(secret, algorithm, secs)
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
        assert!(encrypted.starts_with("v1:"));
        assert_eq!(aes_decrypt("pw", &encrypted).expect("decrypt"), "秘密");
        assert!(aes_decrypt("bad", &encrypted).is_err());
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
