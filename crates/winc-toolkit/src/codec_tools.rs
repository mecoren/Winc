//! `GZip` 文本压缩/解压与 HTML 实体编码/解码。

use std::io::{Read, Write};

use base64::Engine as _;
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;

/// 压缩 UTF-8 文本为 Base64 编码的 `GZip` 数据（便于在文本工具中显示与复制）。
///
/// # Errors
///
/// `GZip` 写入或 Base64 编码失败时返回原因。
pub fn gzip_encode_text(text: &str) -> Result<String, String> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(text.as_bytes())
        .map_err(|e| format!("gzip encode failed: {e}"))?;
    let compressed = encoder
        .finish()
        .map_err(|e| format!("gzip finish failed: {e}"))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(compressed))
}

/// 解码 Base64 `GZip` 数据并还原为 UTF-8 文本。
///
/// # Errors
///
/// Base64 非法、GZip 损坏或解压结果不是 UTF-8 时返回原因。
pub fn gzip_decode_text(text: &str) -> Result<String, String> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(compact)
        .map_err(|e| format!("invalid base64: {e}"))?;
    let mut decoder = GzDecoder::new(&bytes[..]);
    let mut out = String::new();
    decoder
        .read_to_string(&mut out)
        .map_err(|e| format!("gzip decode failed: {e}"))?;
    Ok(out)
}

/// HTML 文本编码：转义 `& < > " '`。
#[must_use]
pub fn html_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// HTML 文本解码：还原命名实体与十进制/十六进制数值实体。
#[must_use]
pub fn html_decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';') else {
            out.push_str(rest);
            return out;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => {
                entity[1..].parse::<u32>().ok().and_then(char::from_u32)
            }
            _ => None,
        };
        if let Some(ch) = decoded {
            out.push(ch);
            rest = &rest[end + 1..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gzip_roundtrip_handles_unicode() {
        let text = "hello 世界\nline2";
        let encoded = gzip_encode_text(text).expect("encode");
        assert_eq!(gzip_decode_text(&encoded).expect("decode"), text);
    }

    #[test]
    fn gzip_rejects_invalid_base64_and_data() {
        assert!(gzip_decode_text("***").is_err());
        assert!(gzip_decode_text("aGVsbG8=").is_err());
    }

    #[test]
    fn html_codec_roundtrip_and_numeric_entities() {
        let text = "<a href=\"x\">Tom & Jerry's</a>";
        let encoded = html_encode(text);
        assert_eq!(
            encoded,
            "&lt;a href=&quot;x&quot;&gt;Tom &amp; Jerry&#39;s&lt;/a&gt;"
        );
        assert_eq!(html_decode(&encoded), text);
        assert_eq!(html_decode("&#65;&#x42;&amp;"), "AB&");
        assert_eq!(html_decode("a & b"), "a & b");
    }
}
