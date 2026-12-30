//! 剪贴板内容 → 建议工具的本地启发式探测，与 qraft 的 `clipboard-detect.ts` 同口径。
//!
//! 纯函数、零网络、零副作用；仅在用户开启智能检测后由界面层调用。

use base64::Engine as _;

/// 参与检测的剪贴板文本最大字符数，超过后不检测。
pub const MAX_INPUT_CHARS: usize = 65_536;
/// 一次最多返回的建议条数。
pub const MAX_RESULTS: usize = 3;

/// 一条检测建议。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Detection {
    /// 建议打开的工具标识。
    pub tool_id: &'static str,
    /// 命中原因（界面文案键）。
    pub reason: &'static str,
}

/// 高置信工具：同一次检测中排在标准工具之前。
const PREMIUM_TOOLS: [&str; 5] = [
    "certificate_decoder",
    "public_key_decoder",
    "jwt_parser",
    "timestamp_converter",
    "hash_calculator",
];

fn looks_like_jwt(text: &str) -> bool {
    let mut parts = text.split('.');
    let (Some(header), Some(payload), Some(signature), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    header.starts_with("eyJ")
        && !header.is_empty()
        && !payload.is_empty()
        && header
            .bytes()
            .chain(payload.bytes())
            .chain(signature.bytes())
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn looks_like_base64(text: &str) -> bool {
    if text.len() < 20 || !text.len().is_multiple_of(4) {
        return false;
    }
    if !text
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=')
    {
        return false;
    }
    let trimmed = text.trim_end_matches('=');
    let mut padded = trimmed.to_owned();
    while !padded.len().is_multiple_of(4) {
        padded.push('=');
    }
    base64::engine::general_purpose::STANDARD
        .decode(padded)
        .is_ok_and(|bytes| bytes.len() >= 8)
}

fn looks_like_url_encoded(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut count = 0;
    let mut index = 0;
    while index + 2 < bytes.len() {
        if bytes[index] == b'%'
            && bytes[index + 1].is_ascii_hexdigit()
            && bytes[index + 2].is_ascii_hexdigit()
        {
            count += 1;
            if count >= 2 {
                return true;
            }
            index += 3;
        } else {
            index += 1;
        }
    }
    false
}

fn is_probably_json(text: &str) -> bool {
    ((text.starts_with('{') && text.ends_with('}'))
        || (text.starts_with('[') && text.ends_with(']')))
        && serde_json::from_str::<serde_json::Value>(text).is_ok()
}

fn looks_like_url(text: &str) -> bool {
    if text.chars().any(char::is_whitespace) {
        return false;
    }
    let Some(rest) = text
        .strip_prefix("http://")
        .or_else(|| text.strip_prefix("https://"))
    else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !host.is_empty()
}

fn looks_like_timestamp(text: &str) -> bool {
    (text.len() == 10 || text.len() == 13) && text.bytes().all(|b| b.is_ascii_digit())
}

fn looks_like_hash(text: &str) -> bool {
    matches!(text.len(), 32 | 40 | 56 | 64 | 96 | 128)
        && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// 对剪贴板原文做类型探测，返回建议工具（置信度降序，至多 3 条）。
#[must_use]
pub fn detect(raw: &str) -> Vec<Detection> {
    let text = raw.trim();
    if text.is_empty() || text.chars().count() > MAX_INPUT_CHARS {
        return Vec::new();
    }
    let mut results = Vec::new();
    if text.starts_with("-----BEGIN CERTIFICATE-----") {
        results.push(Detection {
            tool_id: "certificate_decoder",
            reason: "chrome.detect.reason_pem",
        });
    }
    if text.starts_with("-----BEGIN ") && text.contains(" KEY-----") {
        results.push(Detection {
            tool_id: "public_key_decoder",
            reason: "chrome.detect.reason_key_pem",
        });
    }
    if looks_like_jwt(text) {
        results.push(Detection {
            tool_id: "jwt_parser",
            reason: "chrome.detect.reason_jwt",
        });
    }
    if looks_like_timestamp(text) {
        results.push(Detection {
            tool_id: "timestamp_converter",
            reason: "chrome.detect.reason_timestamp",
        });
    }
    if looks_like_hash(text) {
        results.push(Detection {
            tool_id: "hash_calculator",
            reason: "chrome.detect.reason_hash",
        });
    }
    if looks_like_url(text) {
        results.push(Detection {
            tool_id: "qrcode_tool",
            reason: "chrome.detect.reason_url",
        });
    }
    if is_probably_json(text) {
        results.push(Detection {
            tool_id: "json_formatter",
            reason: "chrome.detect.reason_json",
        });
    }
    if looks_like_base64(text) {
        results.push(Detection {
            tool_id: "base64_codec",
            reason: "chrome.detect.reason_base64",
        });
    }
    if looks_like_url_encoded(text) {
        results.push(Detection {
            tool_id: "json_minifier",
            reason: "chrome.detect.reason_url_encoded",
        });
    }
    let premium: Vec<Detection> = results
        .iter()
        .copied()
        .filter(|item| PREMIUM_TOOLS.contains(&item.tool_id))
        .collect();
    let standard: Vec<Detection> = results
        .into_iter()
        .filter(|item| !PREMIUM_TOOLS.contains(&item.tool_id))
        .collect();
    premium
        .into_iter()
        .chain(standard)
        .take(MAX_RESULTS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(raw: &str) -> Vec<&'static str> {
        detect(raw).into_iter().map(|item| item.tool_id).collect()
    }

    #[test]
    fn detects_pem_certificate_and_key() {
        assert_eq!(
            ids("-----BEGIN CERTIFICATE-----\nMIIB"),
            ["certificate_decoder"]
        );
        assert_eq!(
            ids("-----BEGIN PUBLIC KEY-----\nMIIB"),
            ["public_key_decoder"]
        );
        assert_eq!(
            ids("-----BEGIN RSA PRIVATE KEY-----\nMIIB"),
            ["public_key_decoder"]
        );
    }

    #[test]
    fn detects_timestamp_hash_and_jwt() {
        assert_eq!(ids("1700000000"), ["timestamp_converter"]);
        assert_eq!(ids("1700000000000"), ["timestamp_converter"]);
        let hash = ids(&"a".repeat(64));
        assert_eq!(hash[0], "hash_calculator");
        assert!(
            hash.contains(&"base64_codec"),
            "64 位十六进制也符合 Base64 字母表"
        );
        assert_eq!(
            ids("eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.sig"),
            ["jwt_parser"]
        );
    }

    #[test]
    fn detects_json_base64_and_url_encoded() {
        assert_eq!(ids("{\"a\":1}"), ["json_formatter"]);
        let b64 = base64::engine::general_purpose::STANDARD
            .encode("hello world, this is a clipboard payload");
        assert_eq!(ids(&b64), ["base64_codec"]);
        assert_eq!(ids("a=%20&b=%21"), ["json_minifier"]);
    }

    #[test]
    fn premium_ranking_and_limit() {
        let mixed = "{\"a\":1}";
        assert_eq!(ids(mixed)[0], "json_formatter");
        let hash = "a".repeat(64);
        let out = ids(&hash);
        assert_eq!(out[0], "hash_calculator");
        assert_eq!(out[1], "base64_codec");
        let joined = format!("{}\n{}", "-----BEGIN CERTIFICATE-----", "MIIB");
        assert_eq!(ids(&joined)[0], "certificate_decoder");
    }

    #[test]
    fn ignores_empty_blank_oversized_and_random_text() {
        assert!(detect("").is_empty());
        assert!(detect("  ").is_empty());
        assert!(detect(&"x".repeat(MAX_INPUT_CHARS + 1)).is_empty());
        assert!(detect("hello world").is_empty());
        assert!(detect("https://example.com/a").contains(&Detection {
            tool_id: "qrcode_tool",
            reason: "chrome.detect.reason_url"
        }));
    }
}
