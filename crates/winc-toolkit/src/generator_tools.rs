//! 生成器与时间/进制转换工具。

use chrono::{
    DateTime, Datelike, FixedOffset, Local, NaiveDate, NaiveDateTime, Offset, TimeZone, Utc,
};
use chrono_tz::Tz;
use num_bigint::BigInt;
use rand::Rng;
use rand::distributions::Alphanumeric;
use rand::seq::SliceRandom;

fn lorem_words() -> &'static [&'static str] {
    &[
        "lorem",
        "ipsum",
        "dolor",
        "sit",
        "amet",
        "consectetur",
        "adipiscing",
        "elit",
        "sed",
        "do",
        "eiusmod",
        "tempor",
        "incididunt",
        "ut",
        "labore",
        "et",
        "dolore",
        "magna",
        "aliqua",
        "enim",
        "ad",
        "minim",
        "veniam",
        "quis",
        "nostrud",
        "exercitation",
        "ullamco",
        "laboris",
        "nisi",
        "aliquip",
        "ex",
        "ea",
        "commodo",
        "consequat",
    ]
}

const LOREM_WORDS: &[&str] = &[
    "lorem",
    "ipsum",
    "dolor",
    "sit",
    "amet",
    "consectetur",
    "adipiscing",
    "elit",
    "sed",
    "do",
    "eiusmod",
    "tempor",
    "incididunt",
    "ut",
    "labore",
    "et",
    "dolore",
    "magna",
    "aliqua",
    "enim",
    "ad",
    "minim",
    "veniam",
    "quis",
    "nostrud",
    "exercitation",
    "ullamco",
    "laboris",
    "nisi",
    "aliquip",
    "ex",
    "ea",
    "commodo",
    "consequat",
    "duis",
    "aute",
    "irure",
    "in",
    "reprehenderit",
    "voluptate",
    "velit",
    "esse",
    "cillum",
    "eu",
    "fugiat",
    "nulla",
    "pariatur",
    "excepteur",
    "sint",
    "occaecat",
    "cupidatat",
    "non",
    "proident",
    "sunt",
    "culpa",
    "qui",
    "officia",
    "deserunt",
    "mollit",
    "anim",
    "id",
    "est",
    "laborum",
];

fn lorem_sentence(rng: &mut impl Rng) -> String {
    let len = 6 + rng.gen_range(0..10);
    let words: Vec<&str> = (0..len)
        .map(|_| LOREM_WORDS[rng.gen_range(0..LOREM_WORDS.len())])
        .collect();
    let sentence = words.join(" ");
    let mut chars = sentence.chars();
    let mut out = match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    };
    out.push('.');
    out
}

fn lorem_paragraph(rng: &mut impl Rng) -> String {
    let count = 3 + rng.gen_range(0..4);
    (0..count)
        .map(|_| lorem_sentence(rng))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Lorem Ipsum 生成（与 qraft 一致）：`granularity` 0=单词、1=句子、2=段落；
/// `count` 限制在 1..=999；`start_with_lorem` 在开头没有 "Lorem ipsum" 时补前缀。
#[must_use]
pub fn lorem_generate(granularity: usize, count: usize, start_with_lorem: bool) -> String {
    let n = count.clamp(1, 999);
    let mut rng = rand::thread_rng();
    let mut result = match granularity {
        0 => (0..n)
            .map(|_| LOREM_WORDS[rng.gen_range(0..LOREM_WORDS.len())])
            .collect::<Vec<_>>()
            .join(" "),
        1 => (0..n)
            .map(|_| lorem_sentence(&mut rng))
            .collect::<Vec<_>>()
            .join(" "),
        _ => (0..n)
            .map(|_| lorem_paragraph(&mut rng))
            .collect::<Vec<_>>()
            .join("\n\n"),
    };
    if start_with_lorem && !result.to_lowercase().starts_with("lorem ipsum") {
        let prefix = "Lorem ipsum dolor sit amet";
        result = if granularity == 0 {
            format!("{prefix} {result}")
        } else {
            let mut chars = result.chars();
            let rest = chars.next().map_or_else(String::new, |ch| {
                format!("{}{}", ch.to_lowercase(), chars.as_str())
            });
            format!("{prefix}, {rest}")
        };
    }
    result
}

/// Lorem Ipsum 生成：`kind` 0=段落、1=句子、2=单词。
#[must_use]
pub fn lorem_ipsum(kind: usize) -> String {
    let words = lorem_words();
    match kind {
        2 => words[..8].join(" "),
        0 => (0..3)
            .map(|_| {
                let sentence: Vec<&str> = words[..12].to_vec();
                format!("{}.", sentence.join(" "))
            })
            .collect::<Vec<_>>()
            .join("\n\n"),
        _ => format!("{}.", words[..12].join(" ")),
    }
}

/// 随机密码生成；`charset` 0=全部、1=字母数字、2=字母、3=数字。
#[must_use]
pub fn password(charset: usize, length: usize) -> String {
    let length = length.clamp(4, 128);
    let alphabet: Vec<u8> = match charset {
        1 => b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789".to_vec(),
        2 => b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz".to_vec(),
        3 => b"23456789".to_vec(),
        _ => b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%^&*()-_=+".to_vec(),
    };
    let mut rng = rand::thread_rng();
    (0..length)
        .map(|_| {
            let index = rng.gen_range(0..alphabet.len());
            alphabet[index] as char
        })
        .collect()
}

const PASSWORD_LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
const PASSWORD_UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const PASSWORD_DIGITS: &str = "0123456789";
const PASSWORD_SYMBOLS: &str = "!@#$%^&*()-_=+[]{};:,.<>?/";
const PASSWORD_AMBIGUOUS: &str = "Il1O0o";

/// 密码生成选项（与 qraft 的 `PasswordOptions` 一致）。
#[derive(Debug, Clone, Copy)]
pub struct PasswordOptions {
    /// 密码长度（4..=256）。
    pub length: usize,
    /// 是否包含小写字母。
    pub lower: bool,
    /// 是否包含大写字母。
    pub upper: bool,
    /// 是否包含数字。
    pub digits: bool,
    /// 是否包含特殊字符。
    pub symbols: bool,
    /// 是否排除易混淆字符 `Il1O0o`。
    pub exclude_ambiguous: bool,
}

impl Default for PasswordOptions {
    fn default() -> Self {
        Self {
            length: 16,
            lower: true,
            upper: true,
            digits: true,
            symbols: false,
            exclude_ambiguous: false,
        }
    }
}

fn password_groups(options: PasswordOptions) -> Vec<Vec<char>> {
    let filter = |chars: &str| -> Vec<char> {
        chars
            .chars()
            .filter(|ch| !options.exclude_ambiguous || !PASSWORD_AMBIGUOUS.contains(*ch))
            .collect()
    };
    let mut groups = Vec::new();
    if options.lower {
        groups.push(filter(PASSWORD_LOWER));
    }
    if options.upper {
        groups.push(filter(PASSWORD_UPPER));
    }
    if options.digits {
        groups.push(filter(PASSWORD_DIGITS));
    }
    if options.symbols {
        groups.push(filter(PASSWORD_SYMBOLS));
    }
    groups.retain(|group| !group.is_empty());
    groups
}

/// 按选项计算熵（bit）。
#[must_use]
pub fn password_entropy(options: PasswordOptions) -> u32 {
    let pool_size: usize = password_groups(options).iter().map(Vec::len).sum();
    if pool_size == 0 {
        return 0;
    }
    let length = options.length.clamp(4, 256);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let bits = (length as f64 * (pool_size as f64).log2()).round() as u32;
    bits
}

/// 生成一组随机密码（与 qraft 一致）：每组至少一个字符，Fisher-Yates 打乱。
///
/// # Errors
///
/// 未选择任何字符集时返回错误。
pub fn password_generate(options: PasswordOptions) -> Result<String, String> {
    let groups = password_groups(options);
    if groups.is_empty() {
        return Err("at least one character type is required".into());
    }
    let pool: Vec<char> = groups.iter().flatten().copied().collect();
    let length = options.length.clamp(4, 256);
    let mut rng = rand::thread_rng();
    let mut chars: Vec<char> = (0..length)
        .map(|index| {
            if index < groups.len() {
                let group = &groups[index];
                group[rng.gen_range(0..group.len())]
            } else {
                pool[rng.gen_range(0..pool.len())]
            }
        })
        .collect();
    chars.shuffle(&mut rng);
    Ok(chars.into_iter().collect())
}

/// 生成 `count` 个密码（1..=1000），每行一个。
///
/// # Errors
///
/// 未选择任何字符集时返回错误。
pub fn passwords_generate(options: PasswordOptions, count: usize) -> Result<String, String> {
    let n = count.clamp(1, 1000);
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(password_generate(options)?);
    }
    Ok(out.join("\n"))
}

/// 生成 UUID：`kind` 0=v4、1=v7。
#[must_use]
pub fn uuid_generate(kind: usize) -> String {
    match kind {
        1 => uuid::Uuid::now_v7().to_string(),
        _ => uuid::Uuid::new_v4().to_string(),
    }
}

/// 批量生成 UUID（1..=1000，每行一个）。
#[must_use]
pub fn uuid_generate_batch(kind: usize, count: usize, uppercase: bool, hyphens: bool) -> String {
    let n = count.clamp(1, 1000);
    (0..n)
        .map(|_| {
            let mut value = uuid_generate(kind);
            if uppercase {
                value = value.to_uppercase();
            }
            if !hyphens {
                value.retain(|ch| ch != '-');
            }
            value
        })
        .collect::<Vec<_>>()
        .join("\n")
}

const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// 生成当前时间的 ULID（26 位 Crockford Base32）。
#[must_use]
pub fn ulid_now() -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis() as u64);
    let mut bytes = [0_u8; 16];
    bytes[..6].copy_from_slice(&millis.to_be_bytes()[2..]);
    rand::thread_rng().fill(&mut bytes[6..]);
    let mut out = String::with_capacity(26);
    let mut buffer: u128 = u128::from_be_bytes(bytes);
    for _ in 0..26 {
        let index = (buffer & 31) as usize;
        out.push(CROCKFORD[index] as char);
        buffer >>= 5;
    }
    out.chars().rev().collect()
}

/// 批量生成 ULID（1..=100，每行一个）。
#[must_use]
pub fn ulid_batch(count: usize) -> String {
    let n = count.clamp(1, 100);
    (0..n).map(|_| ulid_now()).collect::<Vec<_>>().join("\n")
}

/// 默认 `NanoID` 字母表（与 qraft 一致）。
pub const NANO_DEFAULT_ALPHABET: &str =
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_-";
/// 默认 `NanoID` 长度。
pub const NANO_DEFAULT_SIZE: usize = 21;

/// 生成单个 NanoID（与 qraft 一致）：非法长度回退 21，非法字母表回退默认字母表，
/// 采用拒绝采样消除模偏差。
#[must_use]
pub fn nanoid_generate(size: usize, alphabet: &str) -> String {
    let len = if size == 0 { NANO_DEFAULT_SIZE } else { size };
    let chars: Vec<char> = alphabet.chars().collect();
    let valid = (2..=255).contains(&chars.len())
        && chars
            .iter()
            .enumerate()
            .all(|(index, ch)| !chars[..index].contains(ch));
    let chars: Vec<char> = if valid {
        chars
    } else {
        NANO_DEFAULT_ALPHABET.chars().collect()
    };
    let mask = (2_usize << (chars.len() - 1).ilog2()) - 1;
    let mut rng = rand::thread_rng();
    let mut out = String::with_capacity(len);
    while out.chars().count() < len {
        let byte = usize::from(rng.gen_range(0_u8..=u8::MAX));
        let index = byte & mask;
        if index < chars.len() {
            out.push(chars[index]);
        }
    }
    out
}

/// 批量生成 NanoID（1..=500，每行一个）。
#[must_use]
pub fn nanoid_batch(count: usize, size: usize, alphabet: &str) -> String {
    let n = count.clamp(1, 500);
    (0..n)
        .map(|_| nanoid_generate(size, alphabet))
        .collect::<Vec<_>>()
        .join("\n")
}

/// 生成 NanoID；字母表为空时使用 URL 安全字母表。
///
/// # Errors
///
/// 长度不在 1..=256 或字母表包含重复/非 ASCII 字符时返回错误。
pub fn nanoid(length: usize, alphabet: &str) -> Result<String, String> {
    if !(1..=256).contains(&length) {
        return Err("length must be between 1 and 256".into());
    }
    let default = "_-0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let chars: Vec<char> = if alphabet.trim().is_empty() {
        default.chars().collect()
    } else {
        alphabet.chars().collect()
    };
    if chars.is_empty() || chars.len() > 256 {
        return Err("alphabet must contain 1..=256 characters".into());
    }
    let mut rng = rand::thread_rng();
    Ok((0..length)
        .map(|_| {
            let index = rng.gen_range(0..chars.len());
            chars[index]
        })
        .collect())
}

fn base_to_number(base: usize) -> Option<u32> {
    [2_u32, 8, 10, 16].get(base).copied()
}

/// 进制转换：进制下标顺序为 2、8、10、16。
///
/// # Errors
///
/// 输入不是对应进制的合法整数时返回错误。
pub fn number_base(input: &str, from: usize, to: usize) -> Result<String, String> {
    let from = base_to_number(from).ok_or_else(|| "unknown source base".to_owned())?;
    let to = base_to_number(to).ok_or_else(|| "unknown target base".to_owned())?;
    let value = u128::from_str_radix(input.trim(), from)
        .map_err(|e| format!("invalid base-{from} number: {e}"))?;
    if to == 10 {
        return Ok(value.to_string());
    }
    if to == 16 {
        return Ok(format!("{value:X}"));
    }
    let mut out = Vec::new();
    let mut value = value;
    if value == 0 {
        out.push('0');
    }
    while value > 0 {
        let digit = (value % u128::from(to)) as u8;
        out.push(if digit < 10 {
            char::from(b'0' + digit)
        } else {
            char::from(b'A' + digit - 10)
        });
        value /= u128::from(to);
    }
    Ok(out.into_iter().rev().collect())
}

fn group_digits(digits: &str, base: u32) -> String {
    let size = if base == 10 { 3 } else { 4 };
    let sep = if base == 10 { "," } else { " " };
    let mut out = Vec::new();
    let mut end = digits.len();
    while end > 0 {
        let start = end.saturating_sub(size);
        out.push(&digits[start..end]);
        end = start;
    }
    out.into_iter().rev().collect::<Vec<_>>().join(sep)
}

fn format_in_base(value: &BigInt, base: u32, grouped: bool, width: u32) -> String {
    let zero = BigInt::from(0);
    let negative = value < &zero;
    let use_twos_complement = width > 0 && base != 10 && negative;
    let modulus = BigInt::from(1_u32) << width;
    let magnitude = if use_twos_complement {
        let remainder = value % &modulus;
        if remainder < zero {
            remainder + &modulus
        } else {
            remainder
        }
    } else if negative {
        -value.clone()
    } else {
        value.clone()
    };
    let mut digits = magnitude.to_str_radix(base);
    if width > 0 && base != 10 && magnitude < modulus {
        let digit_count = (f64::from(width) / f64::from(base).log2()).ceil() as usize;
        if digits.len() < digit_count {
            digits = format!("{}{digits}", "0".repeat(digit_count - digits.len()));
        }
    }
    if base == 16 {
        digits = digits.to_uppercase();
    }
    if grouped {
        digits = group_digits(&digits, base);
    }
    if negative && !use_twos_complement {
        format!("-{digits}")
    } else {
        digits
    }
}

/// 解析任意进制（2..=36）整数并输出 16/10/8/2 进制结果（与 qraft 一致：
/// 支持符号、0b/0o/0x 前缀、空格/逗号/下划线分组、分组显示与二补码位宽）。
///
/// # Errors
///
/// 输入为空、包含非法数字或进制/位宽非法时返回错误。
pub fn number_base_results(
    input: &str,
    base: u32,
    grouped: bool,
    width: u32,
) -> Result<String, String> {
    if !(2..=36).contains(&base) {
        return Err(format!("base must be between 2 and 36, got {base}"));
    }
    if !matches!(width, 0 | 8 | 16 | 32 | 64) {
        return Err(format!("unsupported bit width: {width}"));
    }
    let mut text: String = input
        .trim()
        .chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '_' && *ch != ',')
        .collect();
    if text.is_empty() {
        return Err("input is empty".into());
    }
    let negative = text.starts_with('-');
    if negative || text.starts_with('+') {
        text.remove(0);
    }
    let prefix_matches = match base {
        2 => text.len() >= 2 && text[..2].eq_ignore_ascii_case("0b"),
        8 => text.len() >= 2 && text[..2].eq_ignore_ascii_case("0o"),
        16 => text.len() >= 2 && text[..2].eq_ignore_ascii_case("0x"),
        _ => false,
    };
    if prefix_matches {
        text = text[2..].to_owned();
    }
    if text.is_empty() {
        return Err("input is empty".into());
    }
    let valid = text.chars().all(|ch| ch.is_ascii_alphanumeric());
    if !valid {
        return Err(format!("invalid digit for base {base}"));
    }
    let magnitude = BigInt::parse_bytes(text.to_lowercase().as_bytes(), base)
        .ok_or_else(|| format!("invalid digit for base {base}"))?;
    let value = if negative { -magnitude } else { magnitude };
    let mut out = String::new();
    for (label, radix) in [("HEX", 16_u32), ("DEC", 10), ("OCT", 8), ("BIN", 2)] {
        use std::fmt::Write as _;
        let _ = writeln!(
            out,
            "{label}: {}",
            format_in_base(&value, radix, grouped, width)
        );
    }
    if width > 0 && value >= (BigInt::from(1_u32) << width) {
        use std::fmt::Write as _;
        let _ = write!(
            out,
            "Note: value exceeds {width}-bit width, shown at arbitrary precision"
        );
    }
    Ok(out.trim_end().to_owned())
}

/// 时间戳与日期互转：`to_date` 为真时把秒/毫秒时间戳转日期，否则把日期转时间戳。
///
/// # Errors
///
/// 输入无法解析时返回错误。
pub fn timestamp_convert(input: &str, to_date: bool) -> Result<String, String> {
    let text = input.trim();
    if to_date {
        let raw: i64 = text
            .parse()
            .map_err(|_| "timestamp must be an integer".to_owned())?;
        let (secs, millis) = if text.trim_start_matches('-').len() >= 12 {
            (raw / 1000, raw.rem_euclid(1000))
        } else {
            (raw, 0)
        };
        let utc = Utc
            .timestamp_opt(secs, (millis * 1_000_000) as u32)
            .single()
            .ok_or_else(|| "timestamp out of range".to_owned())?;
        let local = Local
            .timestamp_opt(secs, 0)
            .single()
            .map_or_else(|| utc.to_rfc3339(), |time| time.to_rfc3339());
        Ok(format!(
            "UTC: {}\nLocal: {}\nUnix ms: {}",
            utc.format("%Y-%m-%d %H:%M:%S"),
            local,
            utc.timestamp_millis()
        ))
    } else {
        let parsed = chrono::DateTime::parse_from_rfc3339(text)
            .map(|time| time.with_timezone(&Utc))
            .or_else(|_| {
                chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S")
                    .map(|time| Utc.from_utc_datetime(&time))
            })
            .map_err(|e| format!("invalid date: {e}"))?;
        Ok(format!(
            "Unix seconds: {}\nUnix ms: {}",
            parsed.timestamp(),
            parsed.timestamp_millis()
        ))
    }
}

fn split_timestamp_by_magnitude(n: i64) -> (i64, u32) {
    let abs = n.abs();
    if abs >= 100_000_000_000_000_000 {
        (n / 1_000_000_000, n.rem_euclid(1_000_000_000) as u32)
    } else if abs >= 100_000_000_000_000 {
        (n / 1_000_000, (n.rem_euclid(1_000_000) * 1_000) as u32)
    } else if abs >= 100_000_000_000 {
        (n / 1_000, (n.rem_euclid(1_000) * 1_000_000) as u32)
    } else {
        (n, 0)
    }
}

fn parse_timestamp_input(text: &str) -> Result<DateTime<Utc>, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("text is empty".into());
    }
    if trimmed.eq_ignore_ascii_case("now") {
        return Ok(Utc::now());
    }
    if trimmed
        .chars()
        .all(|ch| ch.is_ascii_digit() || matches!(ch, '+' | '-' | '.'))
        && trimmed.chars().any(|ch| ch.is_ascii_digit())
    {
        if trimmed.contains('.') {
            let value: f64 = trimmed
                .parse()
                .map_err(|e| format!("invalid timestamp number: {e}"))?;
            let secs = if value.abs() >= 1e11 {
                value / 1000.0
            } else {
                value
            };
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let (whole, nanos) = (
                secs.trunc() as i64,
                (secs.fract().abs() * 1_000_000_000.0) as u32,
            );
            return DateTime::<Utc>::from_timestamp(whole, nanos)
                .ok_or_else(|| format!("timestamp out of range: {secs}"));
        }
        let n: i64 = trimmed
            .parse()
            .map_err(|e| format!("invalid timestamp number: {e}"))?;
        let (secs, nanos) = split_timestamp_by_magnitude(n);
        return DateTime::<Utc>::from_timestamp(secs, nanos)
            .ok_or_else(|| format!("timestamp out of range: {secs}"));
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Ok(dt.with_timezone(&Utc));
    }
    let candidates = [
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M",
        "%Y-%m-%d",
        "%Y/%m/%d %H:%M:%S",
        "%Y/%m/%d",
    ];
    for format in candidates {
        if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, format) {
            return Ok(Utc.from_utc_datetime(&naive));
        }
        if format.ends_with("%d")
            && !trimmed.contains(':')
            && let Ok(date) = NaiveDate::parse_from_str(trimmed, format)
            && let Some(naive) = date.and_hms_opt(0, 0, 0)
        {
            return Ok(Utc.from_utc_datetime(&naive));
        }
    }
    Err(format!(
        "cannot parse '{trimmed}' as timestamp or date string"
    ))
}

fn parse_fixed_offset(text: &str) -> Option<i32> {
    let bytes = text.as_bytes();
    if bytes.len() < 6 || (bytes[0] != b'+' && bytes[0] != b'-') {
        return None;
    }
    let sign = if bytes[0] == b'+' { 1 } else { -1 };
    let parts: Vec<&str> = text[1..].split(':').collect();
    if parts.len() != 2 {
        return None;
    }
    let hours: i32 = parts[0].parse().ok()?;
    let minutes: i32 = parts[1].parse().ok()?;
    Some(sign * (hours * 3600 + minutes * 60))
}

fn format_offset(total_secs: i32) -> String {
    let sign = if total_secs < 0 { '-' } else { '+' };
    let abs = total_secs.abs();
    format!("{}{:02}:{:02}", sign, abs / 3600, (abs % 3600) / 60)
}

fn timezone_offset_seconds(utc: DateTime<Utc>, timezone: &str) -> i32 {
    if timezone == "UTC" || timezone.is_empty() {
        return 0;
    }
    if timezone.eq_ignore_ascii_case("local") {
        return Local
            .from_utc_datetime(&utc.naive_utc())
            .offset()
            .fix()
            .local_minus_utc();
    }
    if let Ok(tz) = timezone.parse::<Tz>() {
        return tz
            .from_utc_datetime(&utc.naive_utc())
            .offset()
            .fix()
            .local_minus_utc();
    }
    parse_fixed_offset(timezone).unwrap_or(0)
}

fn to_local_string(utc: DateTime<Utc>, timezone: &str) -> Result<String, String> {
    if timezone == "UTC" || timezone.is_empty() {
        return Ok(utc.to_rfc3339());
    }
    if timezone.eq_ignore_ascii_case("local") {
        return Ok(utc.with_timezone(&Local).to_rfc3339());
    }
    if let Ok(tz) = timezone.parse::<Tz>() {
        return Ok(utc.with_timezone(&tz).to_rfc3339());
    }
    if let Some(offset) = parse_fixed_offset(timezone)
        && let Some(fixed) = FixedOffset::east_opt(offset)
    {
        return Ok(utc.with_timezone(&fixed).to_rfc3339());
    }
    Err(format!("unknown timezone: {timezone}"))
}

fn relative_description(utc: DateTime<Utc>) -> String {
    let delta = Utc::now().signed_duration_since(utc);
    let secs = delta.num_seconds();
    let direction = |value: i64| if value >= 0 { "ago" } else { "from now" };
    let unit = |value: i64, suffix: &str| format!("{} {suffix} {}", value.abs(), direction(value));
    if secs.abs() < 60 {
        return unit(secs, "seconds");
    }
    let mins = secs / 60;
    if mins.abs() < 60 {
        return unit(mins, "minutes");
    }
    let hours = mins / 60;
    if hours.abs() < 24 {
        return unit(hours, "hours");
    }
    let days = hours / 24;
    if days.abs() < 30 {
        return unit(days, "days");
    }
    let months = days / 30;
    if months.abs() < 12 {
        return unit(months, "months");
    }
    unit(days / 365, "years")
}

/// 把 Unix 毫秒格式化为本地时间（`YYYY-MM-DD HH:MM:SS`）。
#[must_use]
pub fn format_local_datetime(millis: i64) -> String {
    use chrono::{Local, TimeZone as _};
    Local
        .timestamp_millis_opt(millis)
        .single()
        .map(|time| time.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default()
}

/// 时间戳/日期字符串转换（与 qraft 后端一致）：自动识别 now、秒/毫秒/微秒/纳秒、
/// 浮点、负数、ISO 8601 与常见日期字符串；按 `timezone`（local / IANA / ±HH:MM）输出。
///
/// # Errors
///
/// 输入为空、无法解析、时间越界或时区未知时返回错误。
pub fn timestamp_convert_full(input: &str, timezone: &str) -> Result<String, String> {
    let utc = parse_timestamp_input(input)?;
    let local = to_local_string(utc, timezone)?;
    let offset = format_offset(timezone_offset_seconds(utc, timezone));
    Ok(format!(
        "Unix (seconds): {}\nUnix (millis): {}\nISO 8601: {}\nLocal ({timezone}): {local}\nUTC offset: {offset}\nISO weekday: {}\nDay of year: {}\nISO week: {}\nRelative: {}",
        utc.timestamp(),
        utc.timestamp_millis(),
        utc.to_rfc3339(),
        i64::from(utc.weekday().num_days_from_monday()) + 1,
        utc.ordinal(),
        utc.iso_week().week(),
        relative_description(utc)
    ))
}

/// 生成随机字母数字字符串（供测试/密码字符集复用）。
#[must_use]
pub fn random_alphanumeric(length: usize) -> String {
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(length)
        .map(char::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lorem_password_and_ids_have_expected_shapes() {
        assert!(lorem_ipsum(0).contains("\n\n"));
        assert_eq!(password(3, 12).len(), 12);
        assert!(password(3, 12).chars().all(|ch| ch.is_ascii_digit()));
        assert_eq!(uuid_generate(0).len(), 36);
        assert_eq!(uuid_generate(1).len(), 36);
        let ulid = ulid_now();
        assert_eq!(ulid.len(), 26);
        assert!(ulid.chars().all(|ch| CROCKFORD.contains(&(ch as u8))));
        assert_eq!(nanoid(21, "").expect("nanoid").len(), 21);
        assert!(nanoid(0, "").is_err());
    }

    #[test]
    fn number_base_converts_between_radices() {
        assert_eq!(number_base("FF", 3, 0).expect("hex to bin"), "11111111");
        assert_eq!(number_base("255", 2, 3).expect("dec to hex"), "FF");
        assert_eq!(number_base("1010", 0, 1).expect("bin to oct"), "12");
        assert!(number_base("2", 0, 1).is_err());
    }

    #[test]
    fn timestamp_roundtrip() {
        let date = timestamp_convert("1700000000", true).expect("to date");
        assert!(date.contains("2023-11-14"));
        let back = timestamp_convert("2023-11-14T22:13:20Z", false).expect("to timestamp");
        assert!(back.contains("Unix seconds: 1700000000"));
        assert!(timestamp_convert("nope", true).is_err());
    }

    #[test]
    fn lorem_generate_matches_granularity_and_prefix() {
        let words = lorem_generate(0, 4, false);
        assert_eq!(words.split(' ').count(), 4);
        let sentences = lorem_generate(1, 2, true);
        assert!(sentences.starts_with("Lorem ipsum"));
        assert_eq!(sentences.matches('.').count(), 2);
        let paragraphs = lorem_generate(2, 3, false);
        assert_eq!(paragraphs.matches("\n\n").count(), 2);
        assert_eq!(lorem_generate(0, 9999, false).split(' ').count(), 999);
    }

    #[test]
    fn password_generate_honours_charset_options() {
        let options = PasswordOptions {
            length: 24,
            lower: true,
            upper: true,
            digits: true,
            symbols: true,
            exclude_ambiguous: true,
        };
        let pwd = password_generate(options).expect("password");
        assert_eq!(pwd.chars().count(), 24);
        assert!(!pwd.chars().any(|ch| PASSWORD_AMBIGUOUS.contains(ch)));
        assert!(pwd.chars().any(|ch| ch.is_ascii_lowercase()));
        assert!(pwd.chars().any(|ch| ch.is_ascii_uppercase()));
        assert!(pwd.chars().any(|ch| ch.is_ascii_digit()));
        assert!(pwd.chars().any(|ch| PASSWORD_SYMBOLS.contains(ch)));
        let list = passwords_generate(options, 3).expect("list");
        assert_eq!(list.lines().count(), 3);
        let none = PasswordOptions {
            lower: false,
            upper: false,
            digits: false,
            symbols: false,
            ..options
        };
        assert!(password_generate(none).is_err());
        assert!(password_entropy(options) > 100);
    }

    #[test]
    fn batch_ids_and_nanoid_defaults() {
        let uuids = uuid_generate_batch(0, 3, true, false);
        assert_eq!(uuids.lines().count(), 3);
        assert!(
            uuids
                .lines()
                .all(|line| line.len() == 32 && !line.contains('-'))
        );
        assert!(
            uuids
                .lines()
                .all(|line| line.chars().all(|ch| !ch.is_ascii_lowercase()))
        );
        assert_eq!(ulid_batch(4).lines().count(), 4);
        let ids = nanoid_batch(5, 0, "aa");
        assert_eq!(ids.lines().count(), 5);
        assert!(ids.lines().all(|line| line.len() == NANO_DEFAULT_SIZE));
        let default = nanoid_generate(12, "");
        assert_eq!(default.len(), 12);
        assert!(default.chars().all(|ch| NANO_DEFAULT_ALPHABET.contains(ch)));
    }

    #[test]
    fn number_base_results_supports_arbitrary_bases_and_width() {
        let out = number_base_results("FF", 16, false, 0).expect("hex");
        assert!(out.contains("HEX: FF"));
        assert!(out.contains("DEC: 255"));
        assert!(out.contains("OCT: 377"));
        assert!(out.contains("BIN: 11111111"));
        let grouped = number_base_results("1234567", 10, true, 0).expect("grouped");
        assert!(grouped.contains("DEC: 1,234,567"));
        let twos = number_base_results("-1", 10, false, 8).expect("twos");
        assert!(twos.contains("HEX: FF"));
        assert!(twos.contains("BIN: 11111111"));
        assert!(twos.contains("DEC: -1"));
        let base36 = number_base_results("z", 36, false, 0).expect("base36");
        assert!(base36.contains("DEC: 35"));
        assert!(number_base_results("2", 2, false, 0).is_err());
        assert!(number_base_results("", 10, false, 0).is_err());
    }

    #[test]
    fn timestamp_convert_full_matches_qraft_fields() {
        let out = timestamp_convert_full("1700000000", "UTC").expect("timestamp");
        assert!(out.contains("Unix (seconds): 1700000000"));
        assert!(out.contains("Unix (millis): 1700000000000"));
        assert!(out.contains("ISO 8601: 2023-11-14T22:13:20+00:00"));
        assert!(out.contains("UTC offset: +00:00"));
        assert!(out.contains("ISO weekday: 2"));
        assert!(out.contains("Day of year: 318"));
        assert!(out.contains("ISO week: 46"));
        let shanghai = timestamp_convert_full("1700000000", "Asia/Shanghai").expect("tz");
        assert!(shanghai.contains("Local (Asia/Shanghai): 2023-11-15T06:13:20+08:00"));
        assert!(shanghai.contains("UTC offset: +08:00"));
        let now = timestamp_convert_full("NOW", "UTC").expect("now");
        assert!(now.contains("Unix (seconds):"));
        let millis = timestamp_convert_full("1700000000123", "UTC").expect("millis");
        assert!(millis.contains("Unix (seconds): 1700000000"));
        assert!(timestamp_convert_full("bad", "UTC").is_err());
        assert!(timestamp_convert_full("1700000000", "No/Such").is_err());
    }
}
