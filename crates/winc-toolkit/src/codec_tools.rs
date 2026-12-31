//! `GZip` 文本压缩/解压与 HTML 实体编码/解码。

use std::io::{Read, Write};

use base64::Engine as _;
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;

/// 宽松解码 Base64：去除空白、兼容 URL-safe 字母表并补齐 padding。
///
/// # Errors
///
/// Base64 非法时返回原因。
pub fn base64_decode_loose(text: &str) -> Result<Vec<u8>, String> {
    let cleaned: String = text
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .map(|ch| match ch {
            '-' => '+',
            '_' => '/',
            other => other,
        })
        .collect();
    let mut padded = cleaned;
    while !padded.len().is_multiple_of(4) {
        padded.push('=');
    }
    base64::engine::general_purpose::STANDARD
        .decode(padded)
        .map_err(|e| format!("invalid base64: {e}"))
}

/// 压缩原始字节为 `GZip` 字节（文件模式）。
///
/// # Errors
///
/// `GZip` 写入失败时返回原因。
pub fn gzip_encode_bytes(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(bytes)
        .map_err(|e| format!("gzip encode failed: {e}"))?;
    encoder
        .finish()
        .map_err(|e| format!("gzip finish failed: {e}"))
}

/// 解压原始 `GZip` 字节为 UTF-8 文本（非 UTF-8 按替换字符处理，与 qraft 文件模式一致）。
///
/// # Errors
///
/// `GZip` 数据损坏时返回原因。
pub fn gzip_decode_bytes_text(bytes: &[u8]) -> Result<String, String> {
    let mut decoder = GzDecoder::new(bytes);
    let mut out = Vec::new();
    decoder
        .read_to_end(&mut out)
        .map_err(|e| format!("gzip decode failed: {e}"))?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// 压缩 UTF-8 文本为 Base64 编码的 `GZip` 数据（便于在文本工具中显示与复制）。
///
/// # Errors
///
/// `GZip` 写入或 Base64 编码失败时返回原因。
pub fn gzip_encode_text(text: &str) -> Result<String, String> {
    let compressed = gzip_encode_bytes(text.as_bytes())?;
    Ok(base64::engine::general_purpose::STANDARD.encode(compressed))
}

/// 解码 Base64 `GZip` 数据并还原为 UTF-8 文本（与 qraft 一致：剥 data URL 前缀，
/// 宽松 Base64，非 UTF-8 字节按替换字符处理而不失败）。
///
/// # Errors
///
/// Base64 非法或 `GZip` 数据损坏时返回原因。
pub fn gzip_decode_text(text: &str) -> Result<String, String> {
    let trimmed = text.trim();
    let raw = trimmed
        .split_once(',')
        .filter(|(_, tail)| looks_like_gzip_base64(tail))
        .map_or(trimmed, |(_, tail)| tail);
    let bytes = base64_decode_loose(raw)?;
    gzip_decode_bytes_text(&bytes)
}

fn looks_like_gzip_base64(text: &str) -> bool {
    base64_decode_loose(text).is_ok_and(|bytes| bytes.starts_with(&[0x1f, 0x8b]))
}

/// HTML 编码模式（与 qraft 一致）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HtmlEncodeMode {
    /// 仅转义 `& < > " '`。
    Minimal,
    /// minimal 基础上把非 ASCII 码点转为数字实体（输出纯 ASCII）。
    NonAscii,
    /// 全部非空白字符转命名实体或数字实体。
    All,
}

const HTML_ESCAPE: [(char, &str); 5] = [
    ('&', "&amp;"),
    ('<', "&lt;"),
    ('>', "&gt;"),
    ('"', "&quot;"),
    ('\'', "&#39;"),
];

const HTML_FULL_ESCAPE: &[(char, &str)] = &[
    ('&', "&amp;"),
    ('<', "&lt;"),
    ('>', "&gt;"),
    ('"', "&quot;"),
    ('\'', "&#39;"),
    ('\u{a0}', "&nbsp;"),
    ('\u{a9}', "&copy;"),
    ('\u{ae}', "&reg;"),
    ('\u{2122}', "&trade;"),
    ('\u{2026}', "&hellip;"),
    ('\u{2014}', "&mdash;"),
    ('\u{2013}', "&ndash;"),
    ('\u{2018}', "&lsquo;"),
    ('\u{2019}', "&rsquo;"),
    ('\u{201c}', "&ldquo;"),
    ('\u{201d}', "&rdquo;"),
    ('\u{2022}', "&bull;"),
    ('\u{2190}', "&larr;"),
    ('\u{2191}', "&uarr;"),
    ('\u{2192}', "&rarr;"),
    ('\u{2193}', "&darr;"),
    ('\u{2194}', "&harr;"),
    ('\u{221e}', "&infin;"),
    ('\u{b1}', "&plusmn;"),
    ('\u{d7}', "&times;"),
    ('\u{f7}', "&divide;"),
    ('\u{b0}', "&deg;"),
    ('\u{a3}', "&pound;"),
    ('\u{a5}', "&yen;"),
    ('\u{20ac}', "&euro;"),
    ('\u{a2}', "&cent;"),
    ('\u{a7}', "&sect;"),
    ('\u{b6}', "&para;"),
    ('\u{b7}', "&middot;"),
    ('\u{ab}', "&laquo;"),
    ('\u{bb}', "&raquo;"),
    ('\u{bd}', "&frac12;"),
    ('\u{bc}', "&frac14;"),
    ('\u{be}', "&frac34;"),
    ('\u{b9}', "&sup1;"),
    ('\u{b2}', "&sup2;"),
    ('\u{b3}', "&sup3;"),
    ('\u{a1}', "&iexcl;"),
    ('\u{bf}', "&iquest;"),
];

const NAMED_ENTITIES: &[(&str, char)] = &[
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
    ("nbsp", '\u{a0}'),
    ("copy", '\u{a9}'),
    ("reg", '\u{ae}'),
    ("trade", '\u{2122}'),
    ("hellip", '\u{2026}'),
    ("mdash", '\u{2014}'),
    ("ndash", '\u{2013}'),
    ("lsquo", '\u{2018}'),
    ("rsquo", '\u{2019}'),
    ("ldquo", '\u{201c}'),
    ("rdquo", '\u{201d}'),
    ("bull", '\u{2022}'),
    ("dagger", '\u{2020}'),
    ("permil", '\u{2030}'),
    ("larr", '\u{2190}'),
    ("uarr", '\u{2191}'),
    ("rarr", '\u{2192}'),
    ("darr", '\u{2193}'),
    ("harr", '\u{2194}'),
    ("infin", '\u{221e}'),
    ("ne", '\u{2260}'),
    ("le", '\u{2264}'),
    ("ge", '\u{2265}'),
    ("plusmn", '\u{b1}'),
    ("times", '\u{d7}'),
    ("divide", '\u{f7}'),
    ("deg", '\u{b0}'),
    ("micro", '\u{b5}'),
    ("para", '\u{b6}'),
    ("sect", '\u{a7}'),
    ("middot", '\u{b7}'),
    ("laquo", '\u{ab}'),
    ("raquo", '\u{bb}'),
    ("frac12", '\u{bd}'),
    ("frac14", '\u{bc}'),
    ("frac34", '\u{be}'),
    ("sup1", '\u{b9}'),
    ("sup2", '\u{b2}'),
    ("sup3", '\u{b3}'),
    ("euro", '\u{20ac}'),
    ("pound", '\u{a3}'),
    ("yen", '\u{a5}'),
    ("cent", '\u{a2}'),
    ("iexcl", '\u{a1}'),
    ("iquest", '\u{bf}'),
    ("szlig", '\u{df}'),
    ("agrave", '\u{e0}'),
    ("aacute", '\u{e1}'),
    ("eacute", '\u{e9}'),
    ("egrave", '\u{e8}'),
    ("ugrave", '\u{f9}'),
    ("uacute", '\u{fa}'),
    ("ccedil", '\u{e7}'),
    ("auml", '\u{e4}'),
    ("ouml", '\u{f6}'),
    ("uuml", '\u{fc}'),
    ("Alpha", '\u{391}'),
    ("Beta", '\u{392}'),
    ("Gamma", '\u{393}'),
    ("Delta", '\u{394}'),
    ("Omega", '\u{3a9}'),
    ("alpha", '\u{3b1}'),
    ("beta", '\u{3b2}'),
    ("gamma", '\u{3b3}'),
    ("delta", '\u{3b4}'),
    ("omega", '\u{3c9}'),
    ("pi", '\u{3c0}'),
];

fn numeric_entity(ch: char) -> String {
    let code = ch as u32;
    if code > 0xffff {
        format!("&#x{code:X};")
    } else {
        format!("&#{code};")
    }
}

/// HTML 文本编码（默认 minimal 模式，转义 `& < > " '`）。
#[must_use]
pub fn html_encode(text: &str) -> String {
    html_encode_mode(HtmlEncodeMode::Minimal, text)
}

/// HTML 文本编码：minimal / nonAscii / all 三模式，与 qraft 一致。
#[must_use]
pub fn html_encode_mode(mode: HtmlEncodeMode, text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match mode {
            HtmlEncodeMode::Minimal => {
                if let Some((_, entity)) = HTML_ESCAPE.iter().find(|(key, _)| *key == ch) {
                    out.push_str(entity);
                } else {
                    out.push(ch);
                }
            }
            HtmlEncodeMode::NonAscii => {
                if let Some((_, entity)) = HTML_ESCAPE.iter().find(|(key, _)| *key == ch) {
                    out.push_str(entity);
                } else if ch.is_ascii() {
                    out.push(ch);
                } else {
                    out.push_str(&numeric_entity(ch));
                }
            }
            HtmlEncodeMode::All => {
                if ch.is_whitespace() {
                    out.push(ch);
                } else if let Some((_, entity)) =
                    HTML_FULL_ESCAPE.iter().find(|(key, _)| *key == ch)
                {
                    out.push_str(entity);
                } else {
                    out.push_str(&numeric_entity(ch));
                }
            }
        }
    }
    out
}

/// HTML 文本解码：还原命名实体与十进制/十六进制数值实体（与 qraft 一致：
/// 分号可省略、非法/代理区码点转 U+FFFD、未知实体原样保留）。
#[must_use]
pub fn html_decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let bytes = after.as_bytes();
        let mut end = 0_usize;
        let mut numeric = false;
        let mut hex = false;
        if bytes.first() == Some(&b'#') {
            numeric = true;
            end = 1;
            if matches!(bytes.get(1), Some(b'x' | b'X')) {
                hex = true;
                end = 2;
            }
            let start = end;
            while end < bytes.len()
                && if hex {
                    bytes[end].is_ascii_hexdigit()
                } else {
                    bytes[end].is_ascii_digit()
                }
            {
                end += 1;
            }
            if end == start {
                out.push('&');
                rest = after;
                continue;
            }
        } else {
            while end < bytes.len() && bytes[end].is_ascii_alphanumeric() {
                end += 1;
            }
            if end == 0 {
                out.push('&');
                rest = after;
                continue;
            }
        }
        let consumed = end + usize::from(bytes.get(end) == Some(&b';'));
        let body = &after[..end];
        let decoded = if numeric {
            let digits = &body[1 + usize::from(hex)..];
            let parsed = if hex {
                u64::from_str_radix(digits, 16).ok()
            } else {
                digits.parse::<u64>().ok()
            };
            Some(
                parsed
                    .filter(|code| *code <= 0x10ffff && !(0xd800..=0xdfff).contains(code))
                    .and_then(|code| u32::try_from(code).ok())
                    .and_then(char::from_u32)
                    .unwrap_or('\u{fffd}'),
            )
        } else {
            NAMED_ENTITIES
                .iter()
                .find(|(name, _)| *name == body)
                .map(|(_, ch)| *ch)
        };
        if let Some(ch) = decoded {
            out.push(ch);
            rest = &after[consumed..];
        } else {
            out.push('&');
            out.push_str(&after[..consumed]);
            rest = &after[consumed..];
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
    fn gzip_decode_accepts_data_url_url_safe_and_padding() {
        let encoded = gzip_encode_text("data url test").expect("encode");
        assert_eq!(
            gzip_decode_text(&format!("data:application/gzip;base64,{encoded}")).expect("data url"),
            "data url test"
        );
        let normalized = encoded.replace('+', "-").replace('/', "_");
        let loose = normalized.trim_end_matches('=');
        assert_eq!(gzip_decode_text(loose).expect("loose"), "data url test");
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

    #[test]
    fn html_encode_modes_match_qraft() {
        assert_eq!(html_encode_mode(HtmlEncodeMode::Minimal, "你好"), "你好");
        let non_ascii = html_encode_mode(HtmlEncodeMode::NonAscii, "中文 & <em>强调</em> 🎉");
        assert!(non_ascii.is_ascii());
        assert!(non_ascii.contains("&amp;"));
        assert_eq!(html_decode(&non_ascii), "中文 & <em>强调</em> 🎉");
        let all = html_encode_mode(HtmlEncodeMode::All, "a—b·c€d");
        assert!(all.contains("&mdash;"));
        assert!(all.contains("&middot;"));
        assert!(all.contains("&euro;"));
        assert_eq!(html_decode(&all), "a—b·c€d");
    }

    #[test]
    fn html_decode_handles_named_optional_semicolon_and_invalid_codepoints() {
        assert_eq!(html_decode("&nbsp;&copy;2024"), "\u{a0}\u{a9}2024");
        assert_eq!(html_decode("&hellip;"), "…");
        assert_eq!(html_decode("a &amp b"), "a & b");
        assert_eq!(html_decode("&unknownentity;"), "&unknownentity;");
        assert_eq!(html_decode("&#xD800;"), "\u{fffd}");
        assert_eq!(html_decode("&#x110000;"), "\u{fffd}");
    }
}
