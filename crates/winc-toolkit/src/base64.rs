//! Base64 编解码：标准字母表与 URL 安全字母表；宽松模式忽略空白并接受缺少的填充，
//! 严格模式要求规范字母表、填充与末尾位。

/// 转换方向。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Action {
    /// 编码为 Base64。
    #[default]
    Encode,
    /// 从 Base64 解码。
    Decode,
}

impl Action {
    /// 全部方向，顺序与工具页配置中的顺序一致。
    pub const ALL: [Action; 2] = [Action::Encode, Action::Decode];
}

/// 解码输出的格式。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OutputFormat {
    /// UTF-8 文本；字节不是有效 UTF-8 时报错。
    #[default]
    Text,
    /// 小写十六进制字节串。
    Hex,
}

impl OutputFormat {
    /// 全部输出格式，按选择菜单中的顺序。
    pub const ALL: [OutputFormat; 2] = [OutputFormat::Text, OutputFormat::Hex];
}

/// Base64 编解码失败的原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base64Error {
    /// 出现字母表以外的字符：字符及其在输入中的字符序号（从 0 起）。
    InvalidCharacter {
        /// 无效字符。
        ch: char,
        /// 字符序号（从 0 起）。
        index: usize,
    },
    /// 填充 `=` 不在末尾、多于两个，或在严格模式下缺少填充。
    InvalidPadding,
    /// 有效字符数除以 4 余 1，位数不足。
    InvalidLength,
    /// 严格模式下末尾有多余的非零位（不是规范的 Base64 编码）。
    NonCanonical,
    /// 解码出的字节不是有效的 UTF-8 文本。
    InvalidUtf8,
}

impl std::fmt::Display for Base64Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Base64Error::InvalidCharacter { ch, index } => {
                write!(f, "invalid Base64 character {ch:?} at {index}")
            }
            Base64Error::InvalidPadding => f.write_str("invalid Base64 padding"),
            Base64Error::InvalidLength => f.write_str("invalid Base64 length"),
            Base64Error::NonCanonical => f.write_str("non-canonical Base64 encoding"),
            Base64Error::InvalidUtf8 => f.write_str("decoded bytes are not valid UTF-8"),
        }
    }
}

impl std::error::Error for Base64Error {}

const STANDARD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const URL_SAFE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// 把 `input` 编码为 Base64；`url_safe` 为真时使用 URL 安全字母表（`-`、`_`），两者都带填充。
pub fn encode(input: &str, url_safe: bool) -> String {
    let table = if url_safe { URL_SAFE } else { STANDARD };
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(table[((n >> 18) & 63) as usize] as char);
        out.push(table[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(table[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(table[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// 把 `input` 从 Base64 解码为文本（宽松模式、文本输出）。
///
/// 忽略 ASCII 空白，接受两种字母表和省略的末尾填充。
///
/// # Errors
///
/// 出现字母表以外的字符、填充或长度无效，或解码结果不是 UTF-8 文本时返回 [`Base64Error`]。
pub fn decode(input: &str) -> Result<String, Base64Error> {
    decode_bytes(input, false, false)
        .and_then(|bytes| String::from_utf8(bytes).map_err(|_| Base64Error::InvalidUtf8))
}

/// 按 `action`、字母表、严格模式与输出格式处理 `input`。
///
/// 编码时忽略 `strict` 与 `format`；解码时严格模式要求只使用选定字母表、不得含空白、
/// 必须补齐填充且末尾没有多余的非零位。
///
/// # Errors
///
/// 解码失败时返回 [`Base64Error`]，见 [`decode`]。
pub fn run(
    input: &str,
    action: Action,
    url_safe: bool,
    strict: bool,
    format: OutputFormat,
) -> Result<String, Base64Error> {
    match action {
        Action::Encode => Ok(encode(input, url_safe)),
        Action::Decode => {
            let bytes = decode_bytes(input, url_safe, strict)?;
            match format {
                OutputFormat::Text => {
                    String::from_utf8(bytes).map_err(|_| Base64Error::InvalidUtf8)
                }
                OutputFormat::Hex => Ok(hex(&bytes)),
            }
        }
    }
}

fn decode_bytes(input: &str, url_safe: bool, strict: bool) -> Result<Vec<u8>, Base64Error> {
    let mut symbols = Vec::with_capacity(input.len());
    let mut padding = 0usize;
    for (index, ch) in input.chars().enumerate() {
        if ch.is_ascii_whitespace() {
            if strict {
                return Err(Base64Error::InvalidCharacter { ch, index });
            }
            continue;
        }
        if ch == '=' {
            padding += 1;
            if padding > 2 {
                return Err(Base64Error::InvalidPadding);
            }
            continue;
        }
        if padding > 0 {
            return Err(Base64Error::InvalidPadding);
        }
        let value = if strict {
            symbol_for(ch, url_safe)
        } else {
            symbol(ch)
        };
        match value {
            Some(value) => symbols.push(value),
            None => return Err(Base64Error::InvalidCharacter { ch, index }),
        }
    }
    if symbols.len() % 4 == 1 {
        return Err(Base64Error::InvalidLength);
    }
    if strict {
        if !(symbols.len() + padding).is_multiple_of(4) {
            return Err(Base64Error::InvalidPadding);
        }
        let trailing = match symbols.len() % 4 {
            2 => symbols.last().copied().unwrap_or(0) & 0x0F,
            3 => symbols.last().copied().unwrap_or(0) & 0x03,
            _ => 0,
        };
        if trailing != 0 {
            return Err(Base64Error::NonCanonical);
        }
    } else if padding > 0 && !(symbols.len() + padding).is_multiple_of(4) {
        return Err(Base64Error::InvalidPadding);
    }
    let mut out = Vec::with_capacity(symbols.len() / 4 * 3 + 2);
    for chunk in symbols.chunks(4) {
        match *chunk {
            [a, b, c, d] => {
                let n = (u32::from(a) << 18)
                    | (u32::from(b) << 12)
                    | (u32::from(c) << 6)
                    | u32::from(d);
                out.push((n >> 16) as u8);
                out.push((n >> 8) as u8);
                out.push(n as u8);
            }
            [a, b] => {
                let n = (u32::from(a) << 18) | (u32::from(b) << 12);
                out.push((n >> 16) as u8);
            }
            [a, b, c] => {
                let n = (u32::from(a) << 18) | (u32::from(b) << 12) | (u32::from(c) << 6);
                out.push((n >> 16) as u8);
                out.push((n >> 8) as u8);
            }
            _ => {}
        }
    }
    Ok(out)
}

fn symbol(ch: char) -> Option<u8> {
    Some(match ch {
        'A'..='Z' => ch as u8 - b'A',
        'a'..='z' => ch as u8 - b'a' + 26,
        '0'..='9' => ch as u8 - b'0' + 52,
        '+' | '-' => 62,
        '/' | '_' => 63,
        _ => return None,
    })
}

fn symbol_for(ch: char, url_safe: bool) -> Option<u8> {
    Some(match ch {
        'A'..='Z' => ch as u8 - b'A',
        'a'..='z' => ch as u8 - b'a' + 26,
        '0'..='9' => ch as u8 - b'0' + 52,
        '+' if !url_safe => 62,
        '-' if url_safe => 62,
        '/' if !url_safe => 63,
        '_' if url_safe => 63,
        _ => return None,
    })
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0F) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_standard_and_url_safe() {
        assert_eq!(encode("hello", false), "aGVsbG8=");
        assert_eq!(encode("hi?", false), "aGk/");
        assert_eq!(encode("hi?", true), "aGk_");
        assert_eq!(encode("", false), "");
    }

    #[test]
    fn encodes_utf8_text() {
        assert_eq!(encode("你好", false), "5L2g5aW9");
    }

    #[test]
    fn decodes_round_trip() {
        for text in ["", "a", "ab", "abc", "hello world", "你好，世界"] {
            let encoded = encode(text, false);
            assert_eq!(decode(&encoded).unwrap(), text);
        }
    }

    #[test]
    fn decodes_with_whitespace_and_missing_padding() {
        assert_eq!(decode("aGVs\nbG8=").unwrap(), "hello");
        assert_eq!(decode("aGVsbG8").unwrap(), "hello");
        assert_eq!(decode("aGk_").unwrap(), "hi?");
        assert_eq!(decode("aGk/").unwrap(), "hi?");
    }

    #[test]
    fn strict_mode_rejects_lenient_forms() {
        let strict = |input| run(input, Action::Decode, false, true, OutputFormat::Text);
        // 空白。
        assert_eq!(
            strict("aGVs\nbG8="),
            Err(Base64Error::InvalidCharacter { ch: '\n', index: 4 })
        );
        // 缺少填充。
        assert_eq!(strict("aGVsbG8"), Err(Base64Error::InvalidPadding));
        // 另一套字母表。
        assert_eq!(
            strict("aGk_"),
            Err(Base64Error::InvalidCharacter { ch: '_', index: 3 })
        );
        // 末尾有多余位。
        assert_eq!(strict("aGk="), Ok("hi".to_owned()));
        assert_eq!(strict("aGl="), Err(Base64Error::NonCanonical));
        // URL 安全字母表下只接受 URL 安全字符。
        let url_safe = run("aGk_", Action::Decode, true, true, OutputFormat::Text);
        assert_eq!(url_safe, Ok("hi?".to_owned()));
        let standard_in_url_safe = run("aGk/", Action::Decode, true, true, OutputFormat::Text);
        assert_eq!(
            standard_in_url_safe,
            Err(Base64Error::InvalidCharacter { ch: '/', index: 3 })
        );
    }

    #[test]
    fn hex_output_handles_non_utf8_bytes() {
        assert_eq!(
            run("/w==", Action::Decode, false, false, OutputFormat::Hex),
            Ok("ff".to_owned())
        );
        assert_eq!(
            run("/w==", Action::Decode, false, false, OutputFormat::Text),
            Err(Base64Error::InvalidUtf8)
        );
    }

    #[test]
    fn rejects_invalid_characters() {
        assert_eq!(
            decode("aGVs*bG8="),
            Err(Base64Error::InvalidCharacter { ch: '*', index: 4 })
        );
    }

    #[test]
    fn rejects_invalid_padding_and_length() {
        assert_eq!(decode("aGVsbG8=="), Err(Base64Error::InvalidPadding));
        assert_eq!(decode("aGVsbG8=x"), Err(Base64Error::InvalidPadding));
        assert_eq!(decode("a"), Err(Base64Error::InvalidLength));
        assert_eq!(decode("aGVsbG8="), Ok("hello".to_owned()));
    }

    #[test]
    fn rejects_invalid_utf8() {
        // 0xFF 不是合法的 UTF-8 首字节。
        assert_eq!(decode("/w=="), Err(Base64Error::InvalidUtf8));
    }

    #[test]
    fn run_dispatches_on_action() {
        assert_eq!(
            run("hi", Action::Encode, false, false, OutputFormat::Text).unwrap(),
            "aGk="
        );
        assert_eq!(
            run("aGk=", Action::Decode, false, false, OutputFormat::Text).unwrap(),
            "hi"
        );
    }
}
