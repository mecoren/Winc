//! Base64 Basic Auth、哈希/HMAC 与 JWT 编解码。

use base64::Engine as _;
use hmac::{Hmac, Mac};
use md5::Md5;
use sha1::Sha1;
use sha2::{Digest as _, Sha224, Sha256, Sha384, Sha512};

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// 生成 `Authorization: Basic ...` 请求头值（凭据为空时返回空串，与 qraft 一致）。
#[must_use]
pub fn basic_auth(username: &str, password: &str) -> String {
    if username.is_empty() || password.is_empty() {
        return String::new();
    }
    let joined = format!("{username}:{password}");
    format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(joined.as_bytes())
    )
}

/// 解码 `Authorization: Basic ...` 请求头、裸 Base64 或明文 `user:password`。
///
/// # Errors
///
/// 输入不是合法 Base64 或缺少 `:` 分隔符时返回错误。
pub fn basic_auth_decode(input: &str) -> Result<(String, String), String> {
    let value = input.trim();
    let value = if let Some(rest) = value.strip_prefix("Basic ") {
        rest.trim()
    } else {
        let bytes = value.as_bytes();
        if bytes.len() > 5
            && bytes[..5].eq_ignore_ascii_case(b"basic")
            && bytes[5].is_ascii_whitespace()
            && let Some(rest) = value.get(5..)
        {
            rest.trim_start()
        } else {
            value
        }
    }
    .trim();
    let decoded = if value.contains(':') {
        value.to_owned()
    } else {
        let bytes = crate::codec_tools::base64_decode_loose(value)?;
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let Some((user, password)) = decoded.split_once(':') else {
        return Err("decoded value has no user:password separator".into());
    };
    Ok((user.to_owned(), password.to_owned()))
}

/// 计算文本的哈希摘要（算法下标与分段控件一致）。
///
/// # Errors
///
/// 算法下标未知时返回错误。
pub fn hash_text(algorithm: usize, input: &str) -> Result<String, String> {
    let bytes = input.as_bytes();
    let digest = match algorithm {
        0 => {
            use md5::Digest as _;
            Md5::digest(bytes).to_vec()
        }
        1 => {
            use sha1::Digest as _;
            Sha1::digest(bytes).to_vec()
        }
        2 => {
            use sha2::Digest as _;
            Sha224::digest(bytes).to_vec()
        }
        3 => {
            use sha2::Digest as _;
            Sha256::digest(bytes).to_vec()
        }
        4 => {
            use sha2::Digest as _;
            Sha384::digest(bytes).to_vec()
        }
        5 => {
            use sha2::Digest as _;
            Sha512::digest(bytes).to_vec()
        }
        6 => blake3::hash(bytes).as_bytes().to_vec(),
        _ => return Err(format!("unknown hash algorithm: {algorithm}")),
    };
    Ok(hex(&digest))
}

/// 计算文件的哈希摘要（按 64KB 分块读取）。
///
/// # Errors
///
/// 算法下标未知或文件读取失败时返回错误。
#[allow(
    clippy::disallowed_methods,
    reason = "只访问本机：文件路径来自本机文件对话框/拖放"
)]
pub fn hash_file(algorithm: usize, path: &std::path::Path) -> Result<String, String> {
    hash_file_controlled(algorithm, path, None, None)
}

/// 可取消 / 可上报进度的文件哈希（进度参数为已读取字节数、文件总字节数）。
///
/// # Errors
///
/// 算法下标未知、文件读取失败或已取消时返回错误。
pub fn hash_file_cancellable(
    algorithm: usize,
    path: &std::path::Path,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &dyn Fn(u64, u64),
) -> Result<String, String> {
    hash_file_controlled(algorithm, path, Some(cancel), Some(progress))
}

#[allow(
    clippy::disallowed_methods,
    reason = "只访问本机：文件路径来自本机文件对话框/拖放"
)]
fn hash_file_controlled(
    algorithm: usize,
    path: &std::path::Path,
    cancel: Option<&std::sync::atomic::AtomicBool>,
    progress: Option<&dyn Fn(u64, u64)>,
) -> Result<String, String> {
    use std::io::Read as _;
    if algorithm > 6 {
        return Err(format!("unknown hash algorithm: {algorithm}"));
    }
    let total = std::fs::metadata(path).map_or(0, |meta| meta.len());
    let file = std::fs::File::open(path).map_err(|e| format!("open file: {e}"))?;
    let mut reader = std::io::BufReader::new(file);
    let mut buffer = vec![0_u8; 64 * 1024];
    let mut done = 0_u64;
    let mut md5 = Md5::new();
    let mut sha1 = Sha1::new();
    let mut sha224 = Sha224::new();
    let mut sha256 = Sha256::new();
    let mut sha384 = Sha384::new();
    let mut sha512 = Sha512::new();
    let mut blake = blake3::Hasher::new();
    loop {
        if cancel.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
            return Err("Cancelled".into());
        }
        let read = reader
            .read(&mut buffer)
            .map_err(|e| format!("read file: {e}"))?;
        if read == 0 {
            break;
        }
        done += read as u64;
        if let Some(progress) = progress {
            progress(done, total);
        }
        let chunk = &buffer[..read];
        match algorithm {
            0 => md5.update(chunk),
            1 => sha1.update(chunk),
            2 => sha224.update(chunk),
            3 => sha256.update(chunk),
            4 => sha384.update(chunk),
            5 => sha512.update(chunk),
            _ => {
                blake.update(chunk);
            }
        }
    }
    let digest: Vec<u8> = match algorithm {
        0 => {
            use md5::Digest as _;
            md5.finalize().to_vec()
        }
        1 => {
            use sha1::Digest as _;
            sha1.finalize().to_vec()
        }
        2 => {
            use sha2::Digest as _;
            sha224.finalize().to_vec()
        }
        3 => {
            use sha2::Digest as _;
            sha256.finalize().to_vec()
        }
        4 => {
            use sha2::Digest as _;
            sha384.finalize().to_vec()
        }
        5 => {
            use sha2::Digest as _;
            sha512.finalize().to_vec()
        }
        _ => blake.finalize().as_bytes().to_vec(),
    };
    Ok(hex(&digest))
}

/// 按输出编码（0=hex、1=base64、2=base64url 无填充）编码字节。
#[must_use]
pub fn encode_digest(encoding: usize, bytes: &[u8]) -> String {
    match encoding {
        1 => base64::engine::general_purpose::STANDARD.encode(bytes),
        2 => base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes),
        _ => hex(bytes),
    }
}

/// 计算文本的 HMAC 摘要（算法下标与哈希工具一致），输出小写十六进制。
///
/// # Errors
///
/// 算法下标未知或密钥初始化失败时返回错误。
pub fn hmac_text(algorithm: usize, key: &str, input: &str) -> Result<String, String> {
    hmac_text_encoded(algorithm, 0, key, input)
}

/// 计算文本的 HMAC 摘要并按 encodings（0=hex、1=base64、2=base64url）输出。
///
/// # Errors
///
/// 算法下标未知或密钥初始化失败时返回错误。
pub fn hmac_text_encoded(
    algorithm: usize,
    encoding: usize,
    key: &str,
    input: &str,
) -> Result<String, String> {
    macro_rules! compute {
        ($digest:ty) => {{
            let mut mac = Hmac::<$digest>::new_from_slice(key.as_bytes())
                .map_err(|e| format!("hmac: {e}"))?;
            mac.update(input.as_bytes());
            mac.finalize().into_bytes().to_vec()
        }};
    }
    let bytes = match algorithm {
        0 => compute!(Sha1),
        1 => compute!(Sha224),
        2 => compute!(Sha256),
        3 => compute!(Sha384),
        4 => compute!(Sha512),
        _ => return Err(format!("unknown hmac algorithm: {algorithm}")),
    };
    Ok(encode_digest(encoding, &bytes))
}

const JWT_ALGS: [&str; 3] = ["HS256", "HS384", "HS512"];

fn b64url_encode(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn b64url_decode(text: &str) -> Result<Vec<u8>, String> {
    // 宽容处理：去空白、兼容标准 base64 的 +/、补齐 padding（与 qraft 一致）。
    crate::codec_tools::base64_decode_loose(text)
}

/// JWT 编码：输入为 payload JSON，使用 HS256/384/512 与密钥签名。
///
/// # Errors
///
/// 密钥/算法非法、payload 不是合法 JSON 对象或签名失败时返回错误。
pub fn jwt_encode(algorithm: usize, secret: &str, payload: &str) -> Result<String, String> {
    let alg = *JWT_ALGS
        .get(algorithm)
        .ok_or_else(|| format!("unknown jwt algorithm: {algorithm}"))?;
    let payload_value: serde_json::Value =
        serde_json::from_str(payload).map_err(|e| format!("invalid payload JSON: {e}"))?;
    if !payload_value.is_object() {
        return Err("payload must be a JSON object".into());
    }
    let header = serde_json::json!({"alg": alg, "typ": "JWT"});
    let header = b64url_encode(header.to_string().as_bytes());
    let payload = b64url_encode(payload_value.to_string().as_bytes());
    let signing_input = format!("{header}.{payload}");
    let signature = match alg {
        "HS256" => hmac_text(2, secret, &signing_input)?,
        "HS384" => hmac_text(3, secret, &signing_input)?,
        _ => hmac_text(4, secret, &signing_input)?,
    };
    let signature = hex_to_bytes(&signature);
    Ok(format!("{signing_input}.{}", b64url_encode(&signature)))
}

/// JWT 解码：返回 Header / Payload / 标准时间 claims 与状态 / 签名校验结果。
///
/// # Errors
///
/// 令牌格式非法或 Header/Payload 无法解析时返回错误。
pub fn jwt_decode(token: &str, secret: &str) -> Result<String, String> {
    let mut parts = token.trim().split('.');
    let (Some(header), Some(payload), Some(signature), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err("JWT must have three dot-separated parts".into());
    };
    if header.is_empty() || payload.is_empty() {
        return Err("header or payload segment is empty".into());
    }
    let header_bytes = b64url_decode(header)?;
    let payload_bytes = b64url_decode(payload)?;
    let header_json: serde_json::Value = serde_json::from_slice(&header_bytes)
        .map_err(|e| format!("invalid JWT header JSON: {e}"))?;
    let payload_json: serde_json::Value = serde_json::from_slice(&payload_bytes)
        .map_err(|e| format!("invalid JWT payload JSON: {e}"))?;
    if !header_json.is_object() || !payload_json.is_object() {
        return Err("segment is not a JSON object".into());
    }
    let mut out = format!(
        "Header:\n{}\n\nPayload:\n{}\n\nSignature:\n{}",
        serde_json::to_string_pretty(&header_json).unwrap_or_default(),
        serde_json::to_string_pretty(&payload_json).unwrap_or_default(),
        signature
    );
    let claim = |key: &str| -> Option<(f64, String)> {
        let value = payload_json.get(key)?.as_f64()?;
        let secs = value.trunc() as i64;
        let date = chrono::DateTime::<chrono::Utc>::from_timestamp(secs, 0)?;
        Some((value, date.to_rfc3339()))
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |duration| duration.as_secs_f64());
    let issued_at = claim("iat");
    let not_before = claim("nbf");
    let expires_at = claim("exp");
    let status = if expires_at.is_some() || not_before.is_some() {
        if expires_at.as_ref().is_some_and(|(value, _)| now > *value) {
            "expired"
        } else if not_before.as_ref().is_some_and(|(value, _)| now < *value) {
            "not_yet_valid"
        } else {
            "valid"
        }
    } else {
        "unknown"
    };
    out.push_str("\n\nClaims:");
    for (label, value) in [("iat", issued_at), ("nbf", not_before), ("exp", expires_at)] {
        if let Some((raw, text)) = value {
            out.push_str(&format!("\n  {label}: {text} ({raw})"));
        }
    }
    out.push_str(&format!("\n  Status: {status}"));
    if !secret.is_empty() {
        let alg = header_json
            .get("alg")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let expected_alg = match alg {
            "HS256" => Some(2),
            "HS384" => Some(3),
            "HS512" => Some(4),
            _ => None,
        };
        if let Some(expected_alg) = expected_alg {
            let signing_input = format!("{header}.{payload}");
            let expected = hex_to_bytes(&hmac_text(expected_alg, secret, &signing_input)?);
            // 签名段无法解码时仍允许解析 header/payload，仅报告签名无效（与 qraft 一致）。
            let provided = b64url_decode(signature).unwrap_or_default();
            out.push_str(if expected == provided {
                "\n\nSignature: valid"
            } else {
                "\n\nSignature: invalid"
            });
        }
    }
    Ok(out)
}

fn hex_to_bytes(text: &str) -> Vec<u8> {
    text.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .filter_map(|pair| {
            std::str::from_utf8(pair)
                .ok()
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_auth_handles_utf8() {
        assert_eq!(basic_auth("user", "pass"), "Basic dXNlcjpwYXNz");
        assert_eq!(basic_auth("用户", "密码"), "Basic 55So5oi3OuWvhueggQ==");
        assert_eq!(basic_auth("", "pass"), "");
        assert_eq!(
            basic_auth_decode("Basic dXNlcjpwYXNz").expect("decode header"),
            ("user".to_owned(), "pass".to_owned())
        );
        assert_eq!(
            basic_auth_decode("dXNlcjpwYXNz").expect("bare base64"),
            ("user".to_owned(), "pass".to_owned())
        );
        assert_eq!(
            basic_auth_decode("user:pass").expect("plain"),
            ("user".to_owned(), "pass".to_owned())
        );
        assert!(basic_auth_decode("no-separator").is_err());
        // 只有 basic + 空白才算 Authorization 前缀，`basicfoo` 不能被当作 Basic 头剥离。
        assert!(basic_auth_decode("basicfoo").is_err());
        assert!(basic_auth_decode("basics").is_err());
        assert_eq!(
            basic_auth_decode("basic   dXNlcjpwYXNz").expect("mixed case with whitespace"),
            ("user".to_owned(), "pass".to_owned())
        );
    }

    #[test]
    fn jwt_decode_keeps_header_payload_when_signature_is_undecodable() {
        let token = jwt_encode(0, "secret", r#"{"sub":"1","exp":1700000000}"#).expect("encode");
        let broken = format!("{}.%%%", token.rsplit_once('.').expect("signature").0);
        let out = jwt_decode(&broken, "secret").expect("decode with bad signature");
        assert!(out.contains("\"alg\": \"HS256\""));
        assert!(out.contains("\"sub\": \"1\""));
        assert!(out.contains("Signature: invalid"));
    }

    #[test]
    fn hash_known_vectors() {
        assert_eq!(
            hash_text(0, "abc").expect("md5"),
            "900150983cd24fb0d6963f7d28e17f72"
        );
        assert_eq!(
            hash_text(3, "abc").expect("sha256"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(hash_text(6, "abc").expect("blake3").len(), 64);
        assert!(hash_text(99, "abc").is_err());
    }

    #[test]
    fn hmac_known_vector_and_encodings() {
        assert_eq!(
            hmac_text(2, "key", "The quick brown fox jumps over the lazy dog").expect("hmac"),
            "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"
        );
        let hex_digest = hmac_text(2, "key", "The quick brown fox").expect("hex");
        let expected_bytes: Vec<u8> = hex_digest
            .as_bytes()
            .chunks(2)
            .filter_map(|pair| {
                std::str::from_utf8(pair)
                    .ok()
                    .and_then(|pair| u8::from_str_radix(pair, 16).ok())
            })
            .collect();
        let b64 = hmac_text_encoded(2, 1, "key", "The quick brown fox").expect("base64");
        assert_eq!(
            b64,
            base64::engine::general_purpose::STANDARD.encode(&expected_bytes)
        );
        let url = hmac_text_encoded(2, 2, "key", "The quick brown fox").expect("base64url");
        assert!(!url.contains('=') && !url.contains('+') && !url.contains('/'));
    }

    #[test]
    fn jwt_roundtrip_and_verify() {
        let token = jwt_encode(0, "secret", r#"{"sub":"1","name":"乔"}"#).expect("encode");
        let decoded = jwt_decode(&token, "secret").expect("decode");
        assert!(decoded.contains("\"sub\": \"1\""));
        assert!(decoded.contains("Signature: valid"));
        let invalid = jwt_decode(&token, "other").expect("decode");
        assert!(invalid.contains("Signature: invalid"));
        assert!(jwt_decode("bad", "").is_err());
    }
    #[test]
    fn hash_file_can_cancel_and_report_progress() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let dir = std::env::temp_dir().join(format!("winc-hash-progress-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("data.bin");
        std::fs::write(&path, vec![7_u8; 200 * 1024]).expect("write");
        let cancel = AtomicBool::new(true);
        let seen = std::cell::Cell::new(0_u64);
        let progress = |done: u64, total: u64| {
            if done > 0 {
                assert!(total >= done);
                seen.set(done);
            }
        };
        let err = hash_file_cancellable(3, &path, &cancel, &progress).expect_err("cancelled");
        assert!(err.contains("Cancelled"), "{err}");
        cancel.store(false, Ordering::Relaxed);
        let digest = hash_file_cancellable(3, &path, &cancel, &progress).expect("hash");
        assert_eq!(digest, hash_file(3, &path).expect("sync hash"));
        assert_eq!(seen.get(), 200 * 1024);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
