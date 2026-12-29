//! Base64 编解码：标准字母表与 URL 安全字母表；宽松模式忽略空白并接受缺少的填充，
//! 严格模式要求规范字母表、填充与末尾位。
//!
//! 除基础文本编解码外，还提供多模式入口 [`execute`]（文本 / URL / CSS / HTML / Hex /
//! ASCII / Basic Auth 与文件类模式）、二进制嗅探与数据 URL 辅助函数。

use base64::Engine as _;
use base64::alphabet::{STANDARD as STANDARD_ALPHABET, URL_SAFE as URL_SAFE_ALPHABET};
use base64::engine::general_purpose::{
    GeneralPurpose, STANDARD as BASE64_STANDARD, URL_SAFE as BASE64_URL_SAFE,
};
use base64::engine::{DecodePaddingMode, GeneralPurposeConfig};

/// 转换方向。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Action {
    /// 编码为 Base64。
    Encode,
    /// 从 Base64 解码（默认方向，与 qraft 一致）。
    #[default]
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

/// 编解码模式，与 qraft 工具页的模式列表一一对应。
///
/// 文本类模式共用 `text` 语义；`url` / `css` / `html` 仅作为界面上的语义提示，
/// 实际编解码规则与 `text` 相同。`hex` 在编码时要求输入为十六进制字节串，
/// 在解码时输出十六进制文本。文件类模式（`file` / `image` / `audio` / `video` /
/// `pdf`）编码走 [`encode_bytes`]，解码走二进制嗅探，结果放在 [`Outcome::binary`]。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    /// 文本（编码 / 解码）。
    #[default]
    Text,
    /// URL 文本（编码，规则同 `Text`）。
    Url,
    /// CSS 文本（编码，规则同 `Text`）。
    Css,
    /// HTML 文本（编码，规则同 `Text`）。
    Html,
    /// 十六进制字节串（编码 / 解码）。
    Hex,
    /// ASCII / Latin-1 解码模式。
    Ascii,
    /// Basic Auth 凭据解码模式（可剥离 `Basic ` 前缀）。
    BasicAuth,
    /// 文件类模式（编码 / 解码均按二进制处理）。
    File,
    /// 图片文件类模式。
    Image,
    /// 音频文件类模式。
    Audio,
    /// 视频文件类模式。
    Video,
    /// PDF 文件类模式。
    Pdf,
}

/// 编码方向可选模式，顺序与 qraft 的 `ENCODE_MODES` 一致。
pub const ENCODE_MODES: [Mode; 10] = [
    Mode::Text,
    Mode::Url,
    Mode::Css,
    Mode::Html,
    Mode::Hex,
    Mode::File,
    Mode::Image,
    Mode::Audio,
    Mode::Video,
    Mode::Pdf,
];

/// 解码方向可选模式，顺序与 qraft 的 `DECODE_MODES` 一致。
pub const DECODE_MODES: [Mode; 9] = [
    Mode::Text,
    Mode::Ascii,
    Mode::Hex,
    Mode::BasicAuth,
    Mode::File,
    Mode::Image,
    Mode::Audio,
    Mode::Video,
    Mode::Pdf,
];

impl Mode {
    /// 模式的稳定标识字符串（小写，与 qraft 的 `toolId` 参数一致）。
    pub const fn id(self) -> &'static str {
        match self {
            Mode::Text => "text",
            Mode::Url => "url",
            Mode::Css => "css",
            Mode::Html => "html",
            Mode::Hex => "hex",
            Mode::Ascii => "ascii",
            Mode::BasicAuth => "basic_auth",
            Mode::File => "file",
            Mode::Image => "image",
            Mode::Audio => "audio",
            Mode::Video => "video",
            Mode::Pdf => "pdf",
        }
    }

    /// 按标识字符串查找模式；未知标识返回 `None`。
    pub fn from_id(id: &str) -> Option<Mode> {
        [
            Mode::Text,
            Mode::Url,
            Mode::Css,
            Mode::Html,
            Mode::Hex,
            Mode::Ascii,
            Mode::BasicAuth,
            Mode::File,
            Mode::Image,
            Mode::Audio,
            Mode::Video,
            Mode::Pdf,
        ]
        .into_iter()
        .find(|mode| mode.id() == id)
    }

    /// 是否为文件类模式（`File` / `Image` / `Audio` / `Video` / `Pdf`）。
    pub const fn is_file(self) -> bool {
        matches!(
            self,
            Mode::File | Mode::Image | Mode::Audio | Mode::Video | Mode::Pdf
        )
    }
}

/// Base64 编解码失败的原因。
#[derive(Debug, Clone, PartialEq, Eq)]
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
    /// 十六进制字节串无效；消息说明奇数长度或非法字符位置。
    InvalidHex(String),
    /// 输入数据或模式不适用于当前方向；例如文件类模式不能走文本编码。
    InvalidData(String),
    /// 引擎解码失败；消息为可读错误文本，能定位时末尾附 `[offset=N]`（原始输入的字节偏移）。
    InvalidBase64(String),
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
            Base64Error::InvalidHex(message) => write!(f, "invalid hex: {message}"),
            Base64Error::InvalidData(message) => write!(f, "invalid data: {message}"),
            Base64Error::InvalidBase64(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Base64Error {}

const STANDARD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const URL_SAFE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// 宽松解码引擎：padding 可有可无（`Indifferent`）并容忍非零尾随位，
/// 覆盖 PEM / MIME 换行折叠、unpadded JWT 与宽松编码器输出的常见粘贴输入。
static LENIENT_STANDARD: GeneralPurpose = GeneralPurpose::new(
    &STANDARD_ALPHABET,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);
static LENIENT_URL_SAFE: GeneralPurpose = GeneralPurpose::new(
    &URL_SAFE_ALPHABET,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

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

/// 二进制解码结果：嗅探出的 MIME、解码字节与按当前引擎字母表归一化的 Base64 文本。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binary {
    /// 解码得到的原始字节。
    pub bytes: Vec<u8>,
    /// 依据 magic bytes 嗅探出的 MIME 类型；无法识别时为 `application/octet-stream`。
    pub mime: &'static str,
    /// 用当前解码引擎字母表重新编码的规范 Base64（宽松嗅探到 URL 安全字母表时可能含 `-` / `_`）。
    pub base64: String,
}

/// [`execute`] 的执行结果：文本输出、可选二进制结果与可选告警。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    /// 文本输出；文件类解码时为空字符串。
    pub text: String,
    /// 文件类解码时的二进制结果；文本模式为 `None`。
    pub binary: Option<Binary>,
    /// 宽松模式下的提示（例如非 UTF-8 字节按 Latin-1 展示）。
    pub alert: Option<String>,
}

/// 多模式执行入口，语义与 qraft-core 的 `Base64Codec` 对齐。
///
/// 引擎选择：
/// - `strict || url_safe`：按 `url_safe` 选用严格的 `STANDARD` / `URL_SAFE` 引擎
///   （必须补齐 padding、只接受对应字母表、禁止非规范尾位；`strict` 为真时同时拒绝空白）。
/// - 否则：解码时若 `smells_url_safe` 命中则用宽松 URL 安全引擎，否则用宽松标准引擎
///   （忽略 ASCII 空白、padding 可选、容忍尾随位）；编码始终按 `url_safe` 开关选字母表。
///
/// 模式规则：
/// - 编码：`Text` / `Url` / `Css` / `Html` 按文本字节编码；`Hex` 先按空白拆分拼接并
///   解码十六进制字节，再编码；文件类模式返回 [`Base64Error::InvalidData`]。
/// - 解码：`Text` / `Url` / `Css` / `Html` 为 UTF-8，宽松模式非 UTF-8 回退 Latin-1
///   并在 [`Outcome::alert`] 标记，严格模式报 [`Base64Error::InvalidUtf8`]；`Ascii` 一律
///   Latin-1；`Hex` 按 `hex_upper` 输出大小写十六进制；`BasicAuth` 先剥离大小写不敏感的
///   `Basic ` 前缀再解码为 UTF-8；文件类模式剥离可选 `data:<mime>;base64,` 前缀，
///   解码字节、嗅探 MIME 并返回规范化 Base64。
///
/// # Errors
///
/// 输入不符合模式要求时返回 [`Base64Error`]；解码类错误消息尽量保留原始输入中的
/// `[offset=N]` 字节偏移标记。
pub fn execute(
    input: &str,
    action: Action,
    mode: Mode,
    url_safe: bool,
    strict: bool,
    hex_upper: bool,
) -> Result<Outcome, Base64Error> {
    let engine: &GeneralPurpose = if strict || url_safe {
        if url_safe {
            &BASE64_URL_SAFE
        } else {
            &BASE64_STANDARD
        }
    } else if action == Action::Decode && smells_url_safe(input) {
        &LENIENT_URL_SAFE
    } else {
        &LENIENT_STANDARD
    };

    match action {
        Action::Encode => encode_mode(input, mode, engine),
        Action::Decode => decode_mode(input, mode, engine, strict, hex_upper),
    }
}

/// 把字节编码为 Base64；`data_url_prefix` 为真时返回 `data:{mime};base64,{b64}`。
///
/// `url_safe` 为真时使用 URL 安全字母表（`-`、`_`），两者都带填充。
pub fn encode_bytes(bytes: &[u8], url_safe: bool, data_url_prefix: bool, mime: &str) -> String {
    let engine = if url_safe {
        &BASE64_URL_SAFE
    } else {
        &BASE64_STANDARD
    };
    let encoded = engine.encode(bytes);
    if data_url_prefix {
        format!("data:{mime};base64,{encoded}")
    } else {
        encoded
    }
}

/// 依据 magic bytes 嗅探 MIME 类型；无法识别时回退为 `application/octet-stream`。
///
/// 支持：`PNG` / `JPEG` / `GIF` / `WebP` / `BMP` / `ICO` / `SVG` / `PDF` /
/// `MP3` / `WAV` / `OGG` / `MP4` / `WebM`。
pub fn sniff_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF") {
        "image/gif"
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.starts_with(b"BM") {
        "image/bmp"
    } else if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        "image/x-icon"
    } else if bytes.starts_with(b"%PDF") {
        "application/pdf"
    } else if bytes.starts_with(b"ID3")
        || (bytes.len() >= 2 && bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0)
    {
        "audio/mpeg"
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
        "audio/wav"
    } else if bytes.starts_with(b"OggS") {
        "audio/ogg"
    } else if bytes.len() >= 8 && &bytes[4..8] == b"ftyp" {
        "video/mp4"
    } else if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        "video/webm"
    } else {
        // SVG 为文本格式，只嗅探开头标记（限制头部长度，避免大文件整段小写化）。
        let head_bytes = &bytes[..bytes.len().min(512)];
        let head = String::from_utf8_lossy(head_bytes)
            .trim_start()
            .to_lowercase();
        if head.starts_with("<svg") || head.starts_with("<?xml") {
            "image/svg+xml"
        } else {
            "application/octet-stream"
        }
    }
}

/// 按文件名扩展名推断 MIME 类型，用于数据 URL 前缀；未知扩展名回退为
/// `application/octet-stream`。
pub fn mime_for_name(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "m4a" => "audio/mp4",
        "flac" => "audio/flac",
        "aac" => "audio/aac",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

/// 人类可读的文件大小（与 qraft 的 `format_bytes` 同口径，如 `1.2 KB`、`100 KB`）。
pub fn format_bytes(bytes: usize) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        return format!("{bytes} B");
    }
    if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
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
    hex_string(bytes, false)
}

fn hex_string(bytes: &[u8], upper: bool) -> String {
    const LOWER: &[u8; 16] = b"0123456789abcdef";
    const UPPER: &[u8; 16] = b"0123456789ABCDEF";
    let digits = if upper { UPPER } else { LOWER };
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(digits[(byte >> 4) as usize] as char);
        out.push(digits[(byte & 0x0F) as usize] as char);
    }
    out
}

fn hex_nibble(ch: char) -> Option<u8> {
    Some(match ch {
        '0'..='9' => ch as u8 - b'0',
        'a'..='f' => ch as u8 - b'a' + 10,
        'A'..='F' => ch as u8 - b'A' + 10,
        _ => return None,
    })
}

/// 解码十六进制字节串：先按空白拆分并拼接，再按每两个字符一个字节解析。
fn decode_hex(input: &str) -> Result<Vec<u8>, Base64Error> {
    let cleaned: String = input.split_whitespace().collect();
    let chars: Vec<char> = cleaned.chars().collect();
    if !chars.len().is_multiple_of(2) {
        return Err(Base64Error::InvalidHex("odd number of digits".to_string()));
    }
    let mut out = Vec::with_capacity(chars.len() / 2);
    for (pair_index, pair) in chars.as_chunks::<2>().0.iter().enumerate() {
        let Some(high) = hex_nibble(pair[0]) else {
            return Err(Base64Error::InvalidHex(format!(
                "invalid character {:?} at index {}",
                pair[0],
                pair_index * 2
            )));
        };
        let Some(low) = hex_nibble(pair[1]) else {
            return Err(Base64Error::InvalidHex(format!(
                "invalid character {:?} at index {}",
                pair[1],
                pair_index * 2 + 1
            )));
        };
        out.push((high << 4) | low);
    }
    Ok(out)
}

/// 剥离可选 data URL 前缀 `data:<mime>;base64,`；无前缀时返回去除首尾空白后的原字符串。
fn strip_data_url_prefix(input: &str) -> &str {
    let trimmed = input.trim();
    let Some(comma) = trimmed.find(',') else {
        return trimmed;
    };
    let head = &trimmed[..comma];
    if head.starts_with("data:") && head.ends_with(";base64") {
        trimmed[comma + 1..].trim()
    } else {
        trimmed
    }
}

/// 剥离可选 Basic 认证前缀（`Basic `，scheme 大小写不敏感，RFC 7617），其余部分返回。
fn strip_basic_prefix(input: &str) -> &str {
    let trimmed = input.trim();
    // get(..6) 在非字符边界（如多字节字符开头）返回 None，天然规避切片 panic。
    match trimmed.get(..6) {
        Some(head) if head.eq_ignore_ascii_case("Basic ") => &trimmed[6..],
        _ => trimmed,
    }
}

/// 宽松清洗结果：剔除空白后的字节序列 + 每个字节在原始输入中的偏移（等长，索引同步）。
struct CleanedBase64 {
    bytes: Vec<u8>,
    offsets: Vec<usize>,
}

/// 宽松清洗：剔除全部 ASCII 空白（空格 / 制表 / 换行），逐字节保留原始偏移。
fn clean_base64(input: &str) -> CleanedBase64 {
    let mut bytes = Vec::with_capacity(input.len());
    let mut offsets = Vec::with_capacity(input.len());
    for (index, &byte) in input.as_bytes().iter().enumerate() {
        if byte.is_ascii_whitespace() {
            continue;
        }
        bytes.push(byte);
        offsets.push(index);
    }
    CleanedBase64 { bytes, offsets }
}

/// 嗅探字母表：仅出现 URL 安全特有符号（`-` / `_`）时自动切 URL 安全引擎；
/// 与标准特有符号（`+` / `/`）同时出现视为歧义，保持标准字母表让引擎如实报错。
fn smells_url_safe(input: &str) -> bool {
    let has_url_safe = input.contains('-') || input.contains('_');
    has_url_safe && !input.contains('+') && !input.contains('/')
}

/// 解码 Base64 为字节；错误统一映射为 [`Base64Error::InvalidBase64`]，
/// 消息中尽量附 `[offset=N]`（`N` 为原始输入中的字节偏移）。
fn decode_base64(
    engine: &GeneralPurpose,
    input: &str,
    strict: bool,
) -> Result<Vec<u8>, Base64Error> {
    if strict {
        return engine.decode(input.as_bytes()).map_err(|error| {
            let message = format_decode_error(&error, error_index(&error));
            Base64Error::InvalidBase64(message)
        });
    }

    let cleaned = clean_base64(input);
    // 4n+1 长度无论怎么补 padding 都不可能是有效输入，如实报错。
    if cleaned.bytes.len() % 4 == 1 {
        let offset = cleaned.offsets.last().copied().unwrap_or(0);
        return Err(Base64Error::InvalidBase64(format!(
            "invalid base64 length (4n+1 after removing whitespace) [offset={offset}]"
        )));
    }
    engine.decode(cleaned.bytes.as_slice()).map_err(|error| {
        // 引擎偏移是清洗后序列内的下标，回映到原始输入偏移；末尾类错误下标可达
        // offsets.len()，按最后一个保留字符处理。
        let orig = error_index(&error).map(|index| {
            cleaned
                .offsets
                .get(index)
                .or_else(|| cleaned.offsets.last())
                .copied()
                .unwrap_or(0)
        });
        Base64Error::InvalidBase64(format_decode_error(&error, orig))
    })
}

/// 提取引擎错误中的符号下标；长度 / padding 类错误返回 `None`（无法定位到具体字符）。
const fn error_index(error: &base64::DecodeError) -> Option<usize> {
    match error {
        base64::DecodeError::InvalidByte(index, _)
        | base64::DecodeError::InvalidLastSymbol(index, _) => Some(*index),
        base64::DecodeError::InvalidLength(_) | base64::DecodeError::InvalidPadding => None,
    }
}

/// 生成可读错误消息；`offset` 为原始输入偏移，有定位时附 `[offset=N]` 标记。
fn format_decode_error(error: &base64::DecodeError, offset: Option<usize>) -> String {
    let base_msg = match error {
        base64::DecodeError::InvalidByte(index, byte) => {
            format!("invalid base64 symbol 0x{byte:02X} at index {index}")
        }
        base64::DecodeError::InvalidLength(len) => format!("invalid base64 length {len}"),
        base64::DecodeError::InvalidLastSymbol(index, byte) => {
            format!("invalid base64 last symbol 0x{byte:02X} at index {index}")
        }
        base64::DecodeError::InvalidPadding => "invalid base64 padding".to_string(),
    };
    match offset {
        Some(offset) => format!("{base_msg} [offset={offset}]"),
        None => base_msg,
    }
}

fn encode_mode(input: &str, mode: Mode, engine: &GeneralPurpose) -> Result<Outcome, Base64Error> {
    let text = match mode {
        Mode::Text | Mode::Url | Mode::Css | Mode::Html => engine.encode(input.as_bytes()),
        Mode::Hex => {
            let bytes = decode_hex(input)?;
            engine.encode(bytes)
        }
        Mode::File | Mode::Image | Mode::Audio | Mode::Video | Mode::Pdf => {
            return Err(Base64Error::InvalidData(
                "binary encode requires bytes".to_string(),
            ));
        }
        Mode::Ascii | Mode::BasicAuth => {
            return Err(Base64Error::InvalidData(format!(
                "mode '{}' is not supported for encode, use 'text' or 'hex'",
                mode.id()
            )));
        }
    };
    Ok(text_outcome(text))
}

fn decode_mode(
    input: &str,
    mode: Mode,
    engine: &GeneralPurpose,
    strict: bool,
    hex_upper: bool,
) -> Result<Outcome, Base64Error> {
    match mode {
        Mode::Text | Mode::Url | Mode::Css | Mode::Html => {
            let bytes = decode_base64(engine, input, strict)?;
            match String::from_utf8(bytes) {
                Ok(decoded) => Ok(text_outcome(decoded)),
                Err(_) if strict => Err(Base64Error::InvalidUtf8),
                // 宽松回退：UTF-8 失败按 Latin-1 逐字节映射展示，附 alert 如实告知。
                Err(original) => {
                    let bytes = original.into_bytes();
                    let decoded = bytes.iter().map(|&b| char::from(b)).collect();
                    let mut outcome = text_outcome(decoded);
                    outcome.alert =
                        Some("decoded bytes are not valid utf8; displayed as latin-1".to_string());
                    Ok(outcome)
                }
            }
        }
        Mode::Ascii => {
            // 逐字节映射为 Latin-1，容忍任意字节序列。
            let bytes = decode_base64(engine, input, strict)?;
            Ok(text_outcome(bytes.iter().map(|&b| char::from(b)).collect()))
        }
        Mode::Hex => {
            let bytes = decode_base64(engine, input, strict)?;
            Ok(text_outcome(hex_string(&bytes, hex_upper)))
        }
        Mode::BasicAuth => {
            let cleaned = strip_basic_prefix(input);
            let bytes = decode_base64(engine, cleaned, strict)?;
            let decoded = String::from_utf8(bytes).map_err(|_| Base64Error::InvalidUtf8)?;
            Ok(text_outcome(decoded))
        }
        Mode::File | Mode::Image | Mode::Audio | Mode::Video | Mode::Pdf => {
            let cleaned = strip_data_url_prefix(input);
            let bytes = decode_base64(engine, cleaned, strict)?;
            let mime = sniff_mime(&bytes);
            let base64 = engine.encode(&bytes);
            Ok(Outcome {
                text: String::new(),
                binary: Some(Binary {
                    bytes,
                    mime,
                    base64,
                }),
                alert: None,
            })
        }
    }
}

fn text_outcome(text: String) -> Outcome {
    Outcome {
        text,
        binary: None,
        alert: None,
    }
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

    // —— 模式定义测试 ——

    #[test]
    fn mode_lists_match_qraft_order_and_ids() {
        let encode_ids: Vec<&str> = ENCODE_MODES.iter().map(|mode| mode.id()).collect();
        assert_eq!(
            encode_ids,
            vec![
                "text", "url", "css", "html", "hex", "file", "image", "audio", "video", "pdf"
            ]
        );
        let decode_ids: Vec<&str> = DECODE_MODES.iter().map(|mode| mode.id()).collect();
        assert_eq!(
            decode_ids,
            vec![
                "text",
                "ascii",
                "hex",
                "basic_auth",
                "file",
                "image",
                "audio",
                "video",
                "pdf"
            ]
        );
        for mode in [
            Mode::Text,
            Mode::Url,
            Mode::Css,
            Mode::Html,
            Mode::Hex,
            Mode::Ascii,
            Mode::BasicAuth,
            Mode::File,
            Mode::Image,
            Mode::Audio,
            Mode::Video,
            Mode::Pdf,
        ] {
            assert_eq!(Mode::from_id(mode.id()), Some(mode));
        }
        assert_eq!(Mode::from_id("unknown"), None);
    }

    #[test]
    fn file_modes_are_flagged() {
        for mode in [
            Mode::Text,
            Mode::Url,
            Mode::Css,
            Mode::Html,
            Mode::Hex,
            Mode::Ascii,
            Mode::BasicAuth,
        ] {
            assert!(!mode.is_file(), "{} should not be a file mode", mode.id());
        }
        for mode in [Mode::File, Mode::Image, Mode::Audio, Mode::Video, Mode::Pdf] {
            assert!(mode.is_file(), "{} should be a file mode", mode.id());
        }
        assert!(ENCODE_MODES.iter().any(|mode| mode.is_file()));
        assert!(DECODE_MODES.iter().any(|mode| mode.is_file()));
    }

    // —— execute：编码 ——

    #[test]
    fn execute_encode_standard_and_url_safe() {
        assert_eq!(
            execute("hello", Action::Encode, Mode::Text, false, false, false).unwrap(),
            Outcome {
                text: "aGVsbG8=".to_string(),
                binary: None,
                alert: None,
            }
        );
        let url_safe = execute(">>>", Action::Encode, Mode::Url, true, false, false).unwrap();
        assert!(url_safe.text.contains('-'));
        assert!(!url_safe.text.contains('+'));
        assert!(!url_safe.text.contains('/'));
        for mode in [Mode::Text, Mode::Url, Mode::Css, Mode::Html] {
            let outcome = execute("hello", Action::Encode, mode, false, false, false).unwrap();
            assert_eq!(outcome.text, "aGVsbG8=");
        }
    }

    #[test]
    fn execute_encode_uses_url_safe_switch_not_sniffing() {
        // 编码方向不嗅探输入内容，只按 url_safe 开关选择字母表。
        let standard = execute("hi?", Action::Encode, Mode::Text, false, false, false).unwrap();
        assert_eq!(standard.text, "aGk/");
        let url_safe = execute("hi?", Action::Encode, Mode::Text, true, false, false).unwrap();
        assert_eq!(url_safe.text, "aGk_");
    }

    #[test]
    fn execute_encode_hex() {
        let outcome =
            execute("48656c6c6f", Action::Encode, Mode::Hex, false, false, false).unwrap();
        assert_eq!(outcome.text, "SGVsbG8=");

        let spaced = execute(
            "48 65 6c 6c 6f",
            Action::Encode,
            Mode::Hex,
            false,
            false,
            false,
        )
        .unwrap();
        assert_eq!(spaced.text, "SGVsbG8=");

        let upper = execute(
            "4865\n6C6C 6F",
            Action::Encode,
            Mode::Hex,
            false,
            false,
            false,
        )
        .unwrap();
        assert_eq!(upper.text, "SGVsbG8=");

        let url_safe = execute("ff", Action::Encode, Mode::Hex, true, false, false).unwrap();
        assert_eq!(url_safe.text, "_w==");
    }

    #[test]
    fn execute_encode_hex_rejects_odd_length_and_invalid_chars() {
        assert!(matches!(
            execute("486", Action::Encode, Mode::Hex, false, false, false),
            Err(Base64Error::InvalidHex(_))
        ));
        let invalid = execute("zz", Action::Encode, Mode::Hex, false, false, false);
        let Err(Base64Error::InvalidHex(message)) = invalid else {
            panic!("expected InvalidHex, got {invalid:?}");
        };
        assert!(message.contains("index 0"), "message: {message}");
    }

    #[test]
    fn execute_encode_file_modes_require_bytes() {
        for mode in [Mode::File, Mode::Image, Mode::Audio, Mode::Video, Mode::Pdf] {
            assert_eq!(
                execute("hello", Action::Encode, mode, false, false, false),
                Err(Base64Error::InvalidData(
                    "binary encode requires bytes".to_string()
                ))
            );
        }
    }

    #[test]
    fn execute_encode_rejects_decode_only_modes() {
        for mode in [Mode::Ascii, Mode::BasicAuth] {
            assert!(matches!(
                execute("hello", Action::Encode, mode, false, false, false),
                Err(Base64Error::InvalidData(_))
            ));
        }
    }

    // —— execute：解码 ——

    #[test]
    fn execute_lenient_decode_strips_newlines_and_unpadded() {
        let outcome = execute(
            "aGVs\nbG8=\r\n",
            Action::Decode,
            Mode::Text,
            false,
            false,
            false,
        )
        .unwrap();
        assert_eq!(outcome.text, "hello");
        assert!(outcome.alert.is_none());

        let unpadded = execute("aGVsbG8", Action::Decode, Mode::Text, false, false, false).unwrap();
        assert_eq!(unpadded.text, "hello");
    }

    #[test]
    fn execute_lenient_decode_sniffs_url_safe_alphabet() {
        let outcome = execute("Pj4-", Action::Decode, Mode::Text, false, false, false).unwrap();
        assert_eq!(outcome.text, ">>>");
    }

    #[test]
    fn execute_lenient_decode_sniffs_unpadded_jwt_fragment() {
        let outcome = execute(
            "eyJhbGciOiJIUzI1NiJ9",
            Action::Decode,
            Mode::Text,
            false,
            false,
            false,
        )
        .unwrap();
        assert_eq!(outcome.text, "{\"alg\":\"HS256\"}");
    }

    #[test]
    fn execute_lenient_decode_mixed_alphabets_stays_standard_and_fails() {
        // 同时含 '-'（URL 安全）与 '+'（标准）属歧义输入：保持标准字母表并在 '-' 上报错。
        let result = execute("Pj4-+abc", Action::Decode, Mode::Text, false, false, false);
        let Err(Base64Error::InvalidBase64(message)) = result else {
            panic!("expected InvalidBase64, got {result:?}");
        };
        assert!(message.contains("[offset=3]"), "message: {message}");
    }

    #[test]
    fn execute_lenient_decode_rejects_4n_plus_1_length() {
        assert!(matches!(
            execute("aGVsb", Action::Decode, Mode::Text, false, false, false),
            Err(Base64Error::InvalidBase64(_))
        ));
    }

    #[test]
    fn execute_lenient_decode_error_maps_offset_back_to_original_input() {
        // 前置 8 个空白字符，非法符号 '!' 在原始输入偏移 8 处。
        let result = execute(
            "        !abc",
            Action::Decode,
            Mode::Text,
            false,
            false,
            false,
        );
        let Err(Base64Error::InvalidBase64(message)) = result else {
            panic!("expected InvalidBase64, got {result:?}");
        };
        assert!(
            message.contains("[offset=8]"),
            "error message should carry original-input offset, got: {message}"
        );
    }

    #[test]
    fn execute_strict_decode_rejects_lenient_forms() {
        let strict = |input| execute(input, Action::Decode, Mode::Text, false, true, false);
        // 空白。
        assert!(matches!(
            strict("aGVs\nbG8="),
            Err(Base64Error::InvalidBase64(_))
        ));
        // 缺少填充。
        assert!(matches!(
            strict("aGVsbG8"),
            Err(Base64Error::InvalidBase64(_))
        ));
        // 末尾多余位。
        assert!(matches!(strict("aGl="), Err(Base64Error::InvalidBase64(_))));
        // URL 安全字符在严格标准模式下被拒绝。
        assert!(matches!(strict("aGk_"), Err(Base64Error::InvalidBase64(_))));
        // 合法输入通过。
        assert_eq!(strict("aGk=").unwrap().text, "hi");
    }

    #[test]
    fn execute_strict_decode_error_carries_engine_offset() {
        // 严格模式下引擎偏移即原始偏移；'!' 在下标 3 处。
        let result = execute("abc!defg", Action::Decode, Mode::Text, false, true, false);
        let Err(Base64Error::InvalidBase64(message)) = result else {
            panic!("expected InvalidBase64, got {result:?}");
        };
        assert!(message.contains("[offset=3]"), "message: {message}");
    }

    #[test]
    fn execute_url_safe_switch_selects_strict_alphabet_engine() {
        // url_safe 开关未配 strict 时切换到 URL 安全字母表的严格配置引擎
        // （必须补齐 padding、只接受 URL 安全字符）；空白清洗仍由非 strict 分支处理。
        let lenient_url_safe =
            |input| execute(input, Action::Decode, Mode::Text, true, false, false);
        assert_eq!(lenient_url_safe("Pj4-").unwrap().text, ">>>");
        assert_eq!(lenient_url_safe("Pj4-\n").unwrap().text, ">>>");
        assert!(matches!(
            lenient_url_safe("Pj4"),
            Err(Base64Error::InvalidBase64(_))
        ));
        assert!(matches!(
            lenient_url_safe("Pj4+"),
            Err(Base64Error::InvalidBase64(_))
        ));
        // 严格模式下空白也被拒绝。
        let strict_url_safe = |input| execute(input, Action::Decode, Mode::Text, true, true, false);
        assert!(matches!(
            strict_url_safe("Pj4-\n"),
            Err(Base64Error::InvalidBase64(_))
        ));
    }

    #[test]
    fn execute_lenient_decode_text_falls_back_to_latin1_with_alert() {
        // 0xE9 非 UTF-8：宽松 text 模式回退 Latin-1 逐字节映射并附 alert。
        let outcome = execute("6Q==", Action::Decode, Mode::Text, false, false, false).unwrap();
        assert_eq!(outcome.text, "\u{00E9}");
        let alert = outcome.alert.expect("latin-1 fallback alert");
        assert!(alert.contains("utf8"), "alert: {alert}");
    }

    #[test]
    fn execute_strict_decode_text_rejects_non_utf8() {
        let result = execute("6Q==", Action::Decode, Mode::Text, false, true, false);
        assert_eq!(result, Err(Base64Error::InvalidUtf8));
    }

    #[test]
    fn execute_decode_ascii_maps_bytes_to_latin1() {
        let outcome = execute("6Q==", Action::Decode, Mode::Ascii, false, false, false).unwrap();
        assert_eq!(outcome.text, "\u{00E9}");
        assert!(outcome.alert.is_none());
    }

    #[test]
    fn execute_decode_hex_lower_and_upper() {
        let lower = execute("SGVsbG8=", Action::Decode, Mode::Hex, false, false, false).unwrap();
        assert_eq!(lower.text, "48656c6c6f");
        let upper = execute("SGVsbG8=", Action::Decode, Mode::Hex, false, false, true).unwrap();
        assert_eq!(upper.text, "48656C6C6F");
    }

    #[test]
    fn execute_decode_basic_auth_with_case_insensitive_prefix() {
        let prefixed = execute(
            "BASIC YWRtaW46c2VjcmV0",
            Action::Decode,
            Mode::BasicAuth,
            false,
            false,
            false,
        )
        .unwrap();
        assert_eq!(prefixed.text, "admin:secret");

        let plain = execute(
            "YWRtaW46c2VjcmV0",
            Action::Decode,
            Mode::BasicAuth,
            false,
            false,
            false,
        )
        .unwrap();
        assert_eq!(plain.text, "admin:secret");
    }

    #[test]
    fn execute_decode_basic_auth_requires_utf8() {
        let result = execute("6Q==", Action::Decode, Mode::BasicAuth, false, false, false);
        assert_eq!(result, Err(Base64Error::InvalidUtf8));
    }

    #[test]
    fn execute_decode_file_sniffs_png() {
        let outcome = execute(
            "iVBORw0KGgo=",
            Action::Decode,
            Mode::Image,
            false,
            false,
            false,
        )
        .unwrap();
        assert_eq!(outcome.text, "");
        let binary = outcome.binary.expect("binary result");
        assert_eq!(binary.base64, "iVBORw0KGgo=");
        assert_eq!(binary.mime, "image/png");
        assert_eq!(binary.bytes.len(), 8);
        assert!(outcome.alert.is_none());
    }

    #[test]
    fn execute_decode_file_strips_data_url_prefix_and_newlines() {
        let outcome = execute(
            "data:image/png;base64,iVBOR\nw0KGgo=",
            Action::Decode,
            Mode::File,
            false,
            false,
            false,
        )
        .unwrap();
        let binary = outcome.binary.expect("binary result");
        assert_eq!(binary.base64, "iVBORw0KGgo=");
        assert_eq!(binary.mime, "image/png");
    }

    #[test]
    fn execute_decode_file_unknown_mime_is_octet_stream() {
        let outcome = execute("aGVsbG8=", Action::Decode, Mode::Pdf, false, false, false).unwrap();
        let binary = outcome.binary.expect("binary result");
        assert_eq!(binary.mime, "application/octet-stream");
        assert_eq!(binary.bytes, b"hello");
    }

    #[test]
    fn execute_decode_file_normalizes_with_sniffed_url_safe_alphabet() {
        // ">>>" 的 URL 安全编码为 "Pj4-"（含 '-' 且无 '+'/'/'），宽松嗅探切 URL 安全，
        // 归一化输出沿用该字母表。
        let outcome = execute("Pj4-", Action::Decode, Mode::File, false, false, false).unwrap();
        let binary = outcome.binary.expect("binary result");
        assert_eq!(binary.bytes, b">>>");
        assert_eq!(binary.base64, "Pj4-");
        assert_eq!(binary.mime, "application/octet-stream");
    }

    #[test]
    fn execute_decode_file_invalid_returns_error() {
        assert!(matches!(
            execute(
                "!!!not-base64!!!",
                Action::Decode,
                Mode::File,
                false,
                false,
                false
            ),
            Err(Base64Error::InvalidBase64(_))
        ));
    }

    // —— 辅助函数 ——

    #[test]
    fn encode_bytes_handles_data_url_prefix_and_url_safe() {
        let png = [0x89_u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        assert_eq!(
            encode_bytes(&png, false, false, "image/png"),
            "iVBORw0KGgo="
        );
        assert_eq!(
            encode_bytes(&png, false, true, "image/png"),
            "data:image/png;base64,iVBORw0KGgo="
        );
        assert_eq!(encode_bytes(b"hi?", true, false, "text/plain"), "aGk_");
        assert_eq!(
            encode_bytes(b"hi?", true, true, "text/plain"),
            "data:text/plain;base64,aGk_"
        );
    }

    #[test]
    fn sniff_mime_detects_supported_formats() {
        assert_eq!(sniff_mime(&[0x89, b'P', b'N', b'G', 0x0D]), "image/png");
        assert_eq!(sniff_mime(&[0xFF, 0xD8, 0xFF]), "image/jpeg");
        assert_eq!(sniff_mime(b"GIF89a"), "image/gif");
        assert_eq!(sniff_mime(b"RIFF\0\0\0\0WEBP"), "image/webp");
        assert_eq!(sniff_mime(b"BM\0\0"), "image/bmp");
        assert_eq!(sniff_mime(&[0x00, 0x00, 0x01, 0x00]), "image/x-icon");
        assert_eq!(sniff_mime(b"%PDF-1.7"), "application/pdf");
        assert_eq!(sniff_mime(b"ID3\x04"), "audio/mpeg");
        assert_eq!(sniff_mime(&[0xFF, 0xFB, 0x90]), "audio/mpeg");
        assert_eq!(sniff_mime(b"RIFF\0\0\0\0WAVE"), "audio/wav");
        assert_eq!(sniff_mime(b"OggS\0"), "audio/ogg");
        assert_eq!(sniff_mime(b"\0\0\0\x18ftypmp42"), "video/mp4");
        assert_eq!(sniff_mime(&[0x1A, 0x45, 0xDF, 0xA3]), "video/webm");
        assert_eq!(sniff_mime(b"  <svg xmlns=\"...\">"), "image/svg+xml");
        assert_eq!(sniff_mime(b"<?xml version=\"1.0\"?>"), "image/svg+xml");
        assert_eq!(sniff_mime(b"just text"), "application/octet-stream");
        assert_eq!(sniff_mime(&[]), "application/octet-stream");
    }

    #[test]
    fn mime_for_name_maps_extensions() {
        assert_eq!(mime_for_name("a.png"), "image/png");
        assert_eq!(mime_for_name("a.JPEG"), "image/jpeg");
        assert_eq!(mime_for_name("a.svg"), "image/svg+xml");
        assert_eq!(mime_for_name("a.ico"), "image/x-icon");
        assert_eq!(mime_for_name("a.mp3"), "audio/mpeg");
        assert_eq!(mime_for_name("a.wav"), "audio/wav");
        assert_eq!(mime_for_name("a.ogg"), "audio/ogg");
        assert_eq!(mime_for_name("a.m4a"), "audio/mp4");
        assert_eq!(mime_for_name("a.flac"), "audio/flac");
        assert_eq!(mime_for_name("a.mp4"), "video/mp4");
        assert_eq!(mime_for_name("a.webm"), "video/webm");
        assert_eq!(mime_for_name("a.mov"), "video/quicktime");
        assert_eq!(mime_for_name("a.pdf"), "application/pdf");
        assert_eq!(mime_for_name("noext"), "application/octet-stream");
        assert_eq!(mime_for_name("a.bin"), "application/octet-stream");
    }

    #[test]
    fn format_bytes_matches_qraft_boundaries() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1999), "2.0 KB");
        assert_eq!(format_bytes(100 * 1024), "100 KB");
        // 1048575 停在 KB 档并按 >=100 取整（不是 1.0 MB）。
        assert_eq!(format_bytes(1_048_575), "1024 KB");
        assert_eq!(format_bytes(1_048_576), "1.0 MB");
        assert_eq!(format_bytes(1024 * 1024 * 1024), "1.0 GB");
        assert_eq!(format_bytes(1024_usize.pow(4)), "1.0 TB");
    }
}
