//! Base64 Basic Auth、哈希/HMAC 与 JWT 编解码。

use base64::Engine as _;
use hmac::{Hmac, Mac};
use md5::Md5;
use sha1::Sha1;
use sha2::{Sha224, Sha256, Sha384, Sha512};

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// 生成 `Authorization: Basic ...` 请求头值。
#[must_use]
pub fn basic_auth(username: &str, password: &str) -> String {
    let joined = format!("{username}:{password}");
    format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(joined.as_bytes())
    )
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
        _ => return Err(format!("unknown hash algorithm: {algorithm}")),
    };
    Ok(hex(&digest))
}

/// 计算文本的 HMAC 摘要（算法下标与哈希工具一致）。
///
/// # Errors
///
/// 算法下标未知或密钥初始化失败时返回错误。
pub fn hmac_text(algorithm: usize, key: &str, input: &str) -> Result<String, String> {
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
    Ok(hex(&bytes))
}

const JWT_ALGS: [&str; 3] = ["HS256", "HS384", "HS512"];

fn b64url_encode(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn b64url_decode(text: &str) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(text)
        .map_err(|e| format!("invalid base64url: {e}"))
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

/// JWT 解码：返回 Header / Payload / 签名校验结果。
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
    let header_bytes = b64url_decode(header)?;
    let payload_bytes = b64url_decode(payload)?;
    let header_json: serde_json::Value = serde_json::from_slice(&header_bytes)
        .map_err(|e| format!("invalid JWT header JSON: {e}"))?;
    let payload_json: serde_json::Value = serde_json::from_slice(&payload_bytes)
        .map_err(|e| format!("invalid JWT payload JSON: {e}"))?;
    let mut out = format!(
        "Header:\n{}\n\nPayload:\n{}\n\nSignature:\n{}",
        serde_json::to_string_pretty(&header_json).unwrap_or_default(),
        serde_json::to_string_pretty(&payload_json).unwrap_or_default(),
        signature
    );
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
            let provided = b64url_decode(signature)?;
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
        assert!(hash_text(99, "abc").is_err());
    }

    #[test]
    fn hmac_known_vector() {
        assert_eq!(
            hmac_text(2, "key", "The quick brown fox jumps over the lazy dog").expect("hmac"),
            "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"
        );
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
}
