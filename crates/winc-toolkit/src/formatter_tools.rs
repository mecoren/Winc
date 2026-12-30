//! 文本处理、SQL/XML/YAML/TOML 格式化与正则测试。

use regex::Regex;

fn escape_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\'' => out.push_str("\\'"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_text(input: &str) -> Result<String, String> {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('\'') => out.push('\''),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    Ok(out)
}

fn url_encode(input: &str) -> String {
    let mut out = String::new();
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn url_decode(input: &str) -> Result<String, String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return Err("incomplete percent escape".into());
            }
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3])
                .map_err(|_| "invalid percent escape".to_owned())?;
            out.push(u8::from_str_radix(hex, 16).map_err(|_| "invalid percent escape".to_owned())?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).map_err(|_| "decoded text is not UTF-8".to_owned())
}

/// 文本处理操作，下标与分段控件一致。
///
/// # Errors
///
/// URL 解码或转义输入非法、操作下标未知时返回错误。
pub fn text_operation(operation: usize, input: &str) -> Result<String, String> {
    match operation {
        0 => Ok(escape_text(input)),
        1 => unescape_text(input),
        2 => Ok(input.trim().to_owned()),
        3 => Ok(url_encode(input)),
        4 => url_decode(input),
        5 => Ok(input.to_uppercase()),
        6 => Ok(input.to_lowercase()),
        7 => {
            let mut lines: Vec<&str> = input.lines().collect();
            lines.sort_unstable();
            lines.dedup();
            Ok(lines.join("\n"))
        }
        _ => Err(format!("unknown text operation: {operation}")),
    }
}

/// 格式化 SQL（支持 Generic/PostgreSQL/SQLServer 方言下标）。
#[must_use]
pub fn sql_format(dialect: usize, input: &str) -> String {
    use sqlformat::{Dialect, FormatOptions, QueryParams};
    let options = FormatOptions {
        uppercase: Some(true),
        dialect: match dialect {
            1 => Dialect::PostgreSql,
            2 => Dialect::SQLServer,
            _ => Dialect::Generic,
        },
        ..FormatOptions::default()
    };
    sqlformat::format(input, &QueryParams::None, &options)
}

fn xml_tokens(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut rest = input.trim();
    while !rest.is_empty() {
        if let Some(start) = rest.find('<') {
            let text = rest[..start].trim();
            if !text.is_empty() {
                tokens.push(text.to_owned());
            }
            rest = &rest[start..];
            if let Some(end) = rest.find('>') {
                tokens.push(rest[..=end].to_owned());
                rest = &rest[end + 1..];
            } else {
                tokens.push(rest.to_owned());
                break;
            }
        } else {
            let text = rest.trim();
            if !text.is_empty() {
                tokens.push(text.to_owned());
            }
            break;
        }
    }
    tokens
}

/// 格式化 XML：按标签层级缩进。
#[must_use]
pub fn xml_format(input: &str) -> String {
    let mut out = String::new();
    let mut depth = 0_usize;
    for token in xml_tokens(input) {
        if token.starts_with("</") {
            depth = depth.saturating_sub(1);
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&"  ".repeat(depth));
        out.push_str(&token);
        if token.starts_with('<')
            && !token.starts_with("</")
            && !token.starts_with("<?")
            && !token.starts_with("<!")
            && !token.ends_with("/>")
        {
            depth += 1;
        }
    }
    out
}

/// 精简 XML：移除标签之间与文本两侧的空格。
#[must_use]
pub fn xml_minify(input: &str) -> String {
    xml_tokens(input).concat()
}

/// 格式化 YAML；解析失败时返回错误。
///
/// # Errors
///
/// YAML 语法非法时返回错误。
pub fn yaml_format(input: &str) -> Result<String, String> {
    let value: serde_yaml::Value =
        serde_yaml::from_str(input).map_err(|e| format!("invalid YAML: {e}"))?;
    serde_yaml::to_string(&value).map_err(|e| format!("YAML format failed: {e}"))
}

/// 精简 YAML：转为单行 JSON（JSON 是合法 YAML，语义不变）。
///
/// # Errors
///
/// YAML 语法非法时返回错误。
pub fn yaml_minify(input: &str) -> Result<String, String> {
    let value: serde_yaml::Value =
        serde_yaml::from_str(input).map_err(|e| format!("invalid YAML: {e}"))?;
    serde_json::to_string(&value).map_err(|e| format!("YAML minify failed: {e}"))
}

/// 格式化 TOML；解析失败时返回错误。
///
/// # Errors
///
/// TOML 语法非法时返回错误。
pub fn toml_format(input: &str) -> Result<String, String> {
    let value: toml::Value = toml::from_str(input).map_err(|e| format!("invalid TOML: {e}"))?;
    toml::to_string(&value).map_err(|e| format!("TOML format failed: {e}"))
}

/// 正则测试：`replace` 为 `None` 时返回全部匹配，否则返回替换结果。
///
/// # Errors
///
/// 正则表达式非法或替换失败时返回错误。
pub fn regex_run(pattern: &str, input: &str, replace: Option<&str>) -> Result<String, String> {
    let regex = Regex::new(pattern).map_err(|e| format!("invalid regex: {e}"))?;
    if let Some(replacement) = replace {
        return Ok(regex.replace_all(input, replacement).into_owned());
    }
    let mut out = String::new();
    for (index, captures) in regex.captures_iter(input).enumerate() {
        let Some(found) = captures.get(0) else {
            continue;
        };
        if index > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "{}..{}: {}",
            found.start(),
            found.end(),
            found.as_str()
        ));
        for (group_index, group) in captures.iter().skip(1).enumerate() {
            if let Some(group) = group {
                out.push_str(&format!(
                    "\n  ${} {}..{}: {}",
                    group_index + 1,
                    group.start(),
                    group.end(),
                    group.as_str()
                ));
            }
        }
    }
    if out.is_empty() {
        out.push_str("no matches");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_operations_cover_escape_url_case_and_lines() {
        assert_eq!(text_operation(0, "a\"b\n").expect("escape"), "a\\\"b\\n");
        assert_eq!(text_operation(1, "a\\\"b\\n").expect("unescape"), "a\"b\n");
        assert_eq!(text_operation(2, "  x  ").expect("trim"), "x");
        assert_eq!(text_operation(3, "a b").expect("encode"), "a%20b");
        assert_eq!(text_operation(4, "a%20b").expect("decode"), "a b");
        assert_eq!(text_operation(5, "ab").expect("upper"), "AB");
        assert_eq!(text_operation(6, "AB").expect("lower"), "ab");
        assert_eq!(text_operation(7, "b\na\nb").expect("sort"), "a\nb");
    }

    #[test]
    fn sql_xml_yaml_toml_formatters_work() {
        assert!(sql_format(0, "select * from users where id=1").contains("SELECT"));
        let xml = "<root><a>1</a></root>";
        assert_eq!(xml_minify(&xml_format(xml)), xml);
        assert_eq!(
            yaml_format("a: 1\nb:\n  - x\n").expect("yaml"),
            "a: 1\nb:\n- x\n"
        );
        assert_eq!(yaml_minify("a: 1").expect("yaml min"), "{\"a\":1}");
        assert!(toml_format("a=1").expect("toml").contains("a = 1"));
        assert!(yaml_format("a: [").is_err());
    }

    #[test]
    fn regex_run_lists_matches_and_replaces() {
        let found = regex_run(r"(\d+)", "a1 b22", None).expect("find");
        assert!(found.contains("1..2: 1"));
        assert!(found.contains("$1 1..2: 1"));
        assert_eq!(
            regex_run(r"\d+", "a1 b22", Some("#")).expect("replace"),
            "a# b#"
        );
        assert!(regex_run("(", "x", None).is_err());
    }
}
