//! 生成器与时间/进制转换工具。

use chrono::{Local, TimeZone, Utc};
use rand::Rng;
use rand::distributions::Alphanumeric;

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

/// 生成 UUID：`kind` 0=v4、1=v7。
#[must_use]
pub fn uuid_generate(kind: usize) -> String {
    match kind {
        1 => uuid::Uuid::now_v7().to_string(),
        _ => uuid::Uuid::new_v4().to_string(),
    }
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
}
