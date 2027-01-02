//! 文本处理、SQL/XML/YAML/TOML 格式化与正则测试。

mod yaml_format;

use rand::seq::SliceRandom;
use regex::Regex;
use serde::Deserialize;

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
            '\u{c}' => out.push_str("\\f"),
            '\u{8}' => out.push_str("\\b"),
            '\u{b}' => out.push_str("\\v"),
            '\0' => out.push_str("\\0"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_text(input: &str) -> Result<String, String> {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        if ch != '\\' {
            out.push(ch);
            index += 1;
            continue;
        }
        let Some(&next) = chars.get(index + 1) else {
            out.push('\\');
            break;
        };
        if next == 'u' || next == 'x' {
            let width = if next == 'u' { 4 } else { 2 };
            let end = index + 2 + width;
            let hex = chars.get(index + 2..end).and_then(|slice| {
                slice
                    .iter()
                    .all(char::is_ascii_hexdigit)
                    .then(|| slice.iter().collect::<String>())
            });
            if let Some(hex) = hex
                && let Ok(code) = u32::from_str_radix(&hex, 16)
            {
                if (0xD800..=0xDBFF).contains(&code) && next == 'u' {
                    let low_start = end + 2;
                    let low_end = low_start + 4;
                    let low = chars
                        .get(end..)
                        .filter(|slice| slice.first() == Some(&'\\') && slice.get(1) == Some(&'u'))
                        .and_then(|slice| slice.get(2..6))
                        .filter(|slice| slice.iter().all(char::is_ascii_hexdigit))
                        .and_then(|slice| {
                            u32::from_str_radix(&slice.iter().collect::<String>(), 16).ok()
                        });
                    if let Some(low) = low.filter(|low| (0xDC00..=0xDFFF).contains(low)) {
                        let combined = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                        if let Some(decoded) = char::from_u32(combined) {
                            out.push(decoded);
                            index = low_end;
                            continue;
                        }
                    }
                    out.push('\u{fffd}');
                    index = end;
                    continue;
                }
                if let Some(decoded) = char::from_u32(code) {
                    out.push(decoded);
                    index = end;
                    continue;
                }
            }
            out.push('\\');
            out.push(next);
            index += 2;
            continue;
        }
        if let Some((_, mapped)) = UNESCAPE_SIMPLE.iter().find(|(key, _)| *key == next) {
            out.push(*mapped);
        } else {
            out.push('\\');
            out.push(next);
        }
        index += 2;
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

/// 把 YAML 解析错误转成带行列的提示。
fn yaml_error(error: serde_yaml::Error) -> String {
    match error.location() {
        Some(location) => format!(
            "L{}:{} invalid YAML: {error}",
            location.line(),
            location.column()
        ),
        None => format!("invalid YAML: {error}"),
    }
}

/// 格式化 YAML；解析失败时返回错误。
///
/// # Errors
///
/// YAML 语法非法时返回错误。
pub fn yaml_format(input: &str) -> Result<String, String> {
    let value: serde_yaml::Value = serde_yaml::from_str(input).map_err(yaml_error)?;
    serde_yaml::to_string(&value).map_err(|e| format!("YAML format failed: {e}"))
}

/// 精简 YAML：转为单行 JSON（JSON 是合法 YAML，语义不变）。
///
/// # Errors
///
/// YAML 语法非法时返回错误。
pub fn yaml_minify(input: &str) -> Result<String, String> {
    let value: serde_yaml::Value = serde_yaml::from_str(input).map_err(yaml_error)?;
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

/// SQL 方言名（顺序与 qraft `SqlFormatter` 的 dialect 列表一致）。
pub const SQL_DIALECTS: [&str; 12] = [
    "sql",
    "mysql",
    "postgresql",
    "sqlite",
    "mariadb",
    "transactsql",
    "plsql",
    "bigquery",
    "db2",
    "hive",
    "singlestoredb",
    "trino",
];

/// 格式化 SQL（对齐 qraft 选项：12 方言映射、2/4/Tab 缩进、关键字大小写、minify）。
///
/// # Errors
///
/// 保留错误通道以便与 qraft 的失败提示一致（当前 `sqlformat` 不返回格式化错误）。
pub fn sql_format_with(
    dialect: usize,
    indent: usize,
    keyword_case: usize,
    minify: bool,
    input: &str,
) -> Result<String, String> {
    use sqlformat::{Dialect, FormatOptions, Indent, QueryParams};
    let (prepared, protected, sentinel) = protect_sql_literals(dialect, input);
    let base = match dialect {
        2 | 7 | 8 | 9 | 11 => Dialect::PostgreSql,
        5 => Dialect::SQLServer,
        _ => Dialect::Generic,
    };
    let indent = match indent {
        1 => Indent::Spaces(4),
        2 => Indent::Tabs,
        _ => Indent::Spaces(2),
    };
    let uppercase = match keyword_case {
        0 => Some(true),
        1 => Some(false),
        _ => None,
    };
    let options = FormatOptions {
        uppercase,
        indent,
        dialect: base,
        ..FormatOptions::default()
    };
    let formatted = sqlformat::format(&prepared, &QueryParams::None, &options);
    let restored = restore_sql_literals(&formatted, &protected, &sentinel);
    if minify {
        Ok(restored.split_whitespace().collect::<Vec<_>>().join(" "))
    } else {
        Ok(restored)
    }
}

/// 将 sqlformat tokenizer 覆盖不到的方言字面量/标识符替换为唯一字符串占位，格式化后还原。
fn protect_sql_literals(dialect: usize, input: &str) -> (String, Vec<String>, String) {
    let mut sentinel = "__WINC_SQL_PROTECTED_".to_owned();
    while input.contains(&sentinel) {
        sentinel.push('_');
    }
    let mut out = String::with_capacity(input.len());
    let mut protected: Vec<String> = Vec::new();
    let bytes = input.as_bytes();
    let mut index = 0_usize;
    while index < bytes.len() {
        // 注释与 sqlformat 已支持的字符串/标识符原样复制，不在这里处理。
        if let Some(end) = skip_sql_comment_or_plain(input, index) {
            out.push_str(&input[index..end]);
            index = end;
            continue;
        }
        if let Some(end) = dialect_literal_end(dialect, input, index) {
            let placeholder = format!("'{sentinel}{}__'", protected.len());
            out.push_str(&placeholder);
            protected.push(input[index..end].to_owned());
            index = end;
            continue;
        }
        let ch = input[index..].chars().next().expect("字符边界");
        out.push(ch);
        index += ch.len_utf8();
    }
    (out, protected, sentinel)
}

/// 还原占位字符串为原始字面量。
fn restore_sql_literals(formatted: &str, protected: &[String], sentinel: &str) -> String {
    if protected.is_empty() {
        return formatted.to_owned();
    }
    let mut out = formatted.to_owned();
    for (index, original) in protected.iter().enumerate() {
        let placeholder = format!("'{sentinel}{index}__'");
        out = out.replace(&placeholder, original);
    }
    out
}

#[derive(Debug)]
struct XmlFrame {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<XmlNode>,
}

#[derive(Debug)]
enum XmlNode {
    Element {
        name: String,
        attrs: Vec<(String, String)>,
        children: Vec<XmlNode>,
    },
    Text(String),
    Comment(String),
    CData(String),
    Pi(String),
    RawDecl(String),
}

fn find_tag_end(input: &str, start: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut quote: Option<u8> = None;
    let mut brackets = 0_usize;
    for (offset, &byte) in bytes.iter().enumerate().skip(start) {
        if let Some(q) = quote {
            if byte == q {
                quote = None;
            }
            continue;
        }
        match byte {
            b'"' | b'\'' => quote = Some(byte),
            b'[' => brackets += 1,
            b']' => brackets = brackets.saturating_sub(1),
            b'>' if brackets == 0 => return Some(offset),
            _ => {}
        }
    }
    None
}

fn xml_unescape(input: &str) -> String {
    crate::codec_tools::html_decode(input)
}

fn xml_escape_text(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn xml_escape_attr(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

fn parse_xml_attrs(inner: &str) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let mut rest = inner.trim();
    while !rest.is_empty() {
        let name_end = rest
            .find(|ch: char| ch.is_whitespace() || ch == '=')
            .unwrap_or(rest.len());
        let name = rest[..name_end].to_owned();
        rest = rest[name_end..].trim_start();
        if let Some(after) = rest.strip_prefix('=') {
            rest = after.trim_start();
            let quote = rest.chars().next().unwrap_or('"');
            if quote == '"' || quote == '\'' {
                rest = &rest[quote.len_utf8()..];
                let end = rest.find(quote).unwrap_or(rest.len());
                let value = xml_unescape(&rest[..end]);
                attrs.push((name, value));
                rest = rest
                    .get(end + quote.len_utf8()..)
                    .unwrap_or("")
                    .trim_start();
            } else {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                attrs.push((name, xml_unescape(&rest[..end])));
                rest = rest[end..].trim_start();
            }
        } else if name.is_empty() {
            break;
        } else {
            attrs.push((name, String::new()));
        }
    }
    attrs
}

fn parse_xml(input: &str) -> Result<Vec<XmlNode>, String> {
    let mut root = Vec::new();
    let mut stack: Vec<XmlFrame> = Vec::new();
    let mut pos = 0_usize;
    while pos < input.len() {
        if let Some(rel) = input[pos..].find('<') {
            let text = &input[pos..pos + rel];
            if !text.trim().is_empty() {
                let node = XmlNode::Text(xml_unescape(text));
                if let Some(frame) = stack.last_mut() {
                    frame.children.push(node);
                } else {
                    root.push(node);
                }
            }
            pos += rel;
        } else {
            let text = &input[pos..];
            if !text.trim().is_empty() {
                let node = XmlNode::Text(xml_unescape(text));
                if let Some(frame) = stack.last_mut() {
                    frame.children.push(node);
                } else {
                    root.push(node);
                }
            }
            break;
        }
        if input[pos..].starts_with("<!--") {
            let Some(rel) = input[pos + 4..].find("-->") else {
                return Err("unterminated XML comment".into());
            };
            let content = input[pos + 4..pos + 4 + rel].to_owned();
            pos += 4 + rel + 3;
            if let Some(frame) = stack.last_mut() {
                frame.children.push(XmlNode::Comment(content));
            } else {
                root.push(XmlNode::Comment(content));
            }
            continue;
        }
        if input[pos..].starts_with("<![CDATA[") {
            let Some(rel) = input[pos + 9..].find("]]>") else {
                return Err("unterminated CDATA section".into());
            };
            let content = input[pos + 9..pos + 9 + rel].to_owned();
            pos += 9 + rel + 3;
            if let Some(frame) = stack.last_mut() {
                frame.children.push(XmlNode::CData(content));
            } else {
                root.push(XmlNode::CData(content));
            }
            continue;
        }
        let Some(end) = find_tag_end(input, pos) else {
            return Err("unterminated XML tag".into());
        };
        let inner = input[pos + 1..end].trim();
        if let Some(pi) = inner.strip_prefix('?') {
            let content = pi.trim_end_matches('?').to_owned();
            if let Some(frame) = stack.last_mut() {
                frame.children.push(XmlNode::Pi(content));
            } else {
                root.push(XmlNode::Pi(content));
            }
            pos = end + 1;
            continue;
        }
        if inner.starts_with('!') {
            let raw = input[pos..=end].to_owned();
            if let Some(frame) = stack.last_mut() {
                frame.children.push(XmlNode::RawDecl(raw));
            } else {
                root.push(XmlNode::RawDecl(raw));
            }
            pos = end + 1;
            continue;
        }
        if let Some(closing) = inner.strip_prefix('/') {
            let name = closing.trim();
            let Some(frame) = stack.pop() else {
                return Err(format!("unexpected closing tag: {name}"));
            };
            if frame.name != name {
                return Err(format!(
                    "mismatched closing tag: expected {}, got {name}",
                    frame.name
                ));
            }
            let element = XmlNode::Element {
                name: frame.name,
                attrs: frame.attrs,
                children: frame.children,
            };
            if let Some(parent) = stack.last_mut() {
                parent.children.push(element);
            } else {
                root.push(element);
            }
            pos = end + 1;
            continue;
        }
        let self_closing = inner.ends_with('/');
        let body = inner.strip_suffix('/').unwrap_or(inner).trim();
        let name_end = body.find(char::is_whitespace).unwrap_or(body.len());
        let name = body[..name_end].to_owned();
        if name.is_empty() {
            return Err("empty XML tag name".into());
        }
        let attrs = parse_xml_attrs(&body[name_end..]);
        if self_closing {
            let element = XmlNode::Element {
                name,
                attrs,
                children: Vec::new(),
            };
            if let Some(frame) = stack.last_mut() {
                frame.children.push(element);
            } else {
                root.push(element);
            }
        } else {
            stack.push(XmlFrame {
                name,
                attrs,
                children: Vec::new(),
            });
        }
        pos = end + 1;
    }
    if let Some(frame) = stack.pop() {
        return Err(format!("unclosed XML tag: {}", frame.name));
    }
    Ok(root)
}

#[allow(clippy::too_many_arguments)]
fn serialize_xml_element(
    name: &str,
    attrs: &[(String, String)],
    children: &[XmlNode],
    depth: usize,
    indent: &str,
    attr_newline: bool,
    minify: bool,
    out: &mut String,
) {
    let pad = if minify {
        String::new()
    } else {
        indent.repeat(depth)
    };
    out.push_str(&pad);
    out.push('<');
    out.push_str(name);
    let attr_text = |value: &str| xml_escape_attr(value);
    if !attrs.is_empty() {
        if attr_newline && attrs.len() > 1 && !minify {
            out.push('\n');
            for (key, value) in attrs {
                out.push_str(&indent.repeat(depth + 1));
                out.push_str(key);
                out.push_str("=\"");
                out.push_str(&attr_text(value));
                out.push_str("\"\n");
            }
            out.push_str(&pad);
        } else {
            for (key, value) in attrs {
                out.push(' ');
                out.push_str(key);
                out.push_str("=\"");
                out.push_str(&attr_text(value));
                out.push('"');
            }
        }
    }
    if children.is_empty() {
        out.push_str(" />");
        return;
    }
    out.push('>');
    let inline_text = children.len() == 1 && matches!(children[0], XmlNode::Text(_));
    if inline_text {
        if let XmlNode::Text(text) = &children[0] {
            out.push_str(&xml_escape_text(text.trim()));
        }
        out.push_str("</");
        out.push_str(name);
        out.push('>');
        return;
    }
    if minify {
        for child in children {
            serialize_xml_node(child, depth, indent, attr_newline, minify, out);
        }
    } else {
        out.push('\n');
        for child in children {
            serialize_xml_node(child, depth + 1, indent, attr_newline, minify, out);
            out.push('\n');
        }
        out.push_str(&pad);
    }
    out.push_str("</");
    out.push_str(name);
    out.push('>');
}

fn serialize_xml_node(
    node: &XmlNode,
    depth: usize,
    indent: &str,
    attr_newline: bool,
    minify: bool,
    out: &mut String,
) {
    match node {
        XmlNode::Element {
            name,
            attrs,
            children,
            ..
        } => serialize_xml_element(
            name,
            attrs,
            children,
            depth,
            indent,
            attr_newline,
            minify,
            out,
        ),
        XmlNode::Text(text) => out.push_str(&xml_escape_text(text.trim())),
        XmlNode::Comment(content) => {
            if !minify {
                out.push_str(&indent.repeat(depth));
            }
            out.push_str("<!--");
            out.push_str(content);
            out.push_str("-->");
        }
        XmlNode::CData(content) => {
            if !minify {
                out.push_str(&indent.repeat(depth));
            }
            out.push_str("<![CDATA[");
            out.push_str(content);
            out.push_str("]]>");
        }
        XmlNode::Pi(content) => {
            if !minify {
                out.push_str(&indent.repeat(depth));
            }
            out.push_str("<?");
            out.push_str(content);
            out.push_str("?>");
        }
        XmlNode::RawDecl(raw) => {
            if !minify {
                out.push_str(&indent.repeat(depth));
            }
            out.push_str(raw);
        }
    }
}

/// 格式化 XML（对齐 qraft：2/4/Tab/精简缩进、属性换行、解析错误、保留声明/注释/CDATA/DOCTYPE）。
///
/// # Errors
///
/// XML 标签未闭合或闭合标签不匹配时返回错误。
pub fn xml_format_with(indent: usize, attr_newline: bool, input: &str) -> Result<String, String> {
    if input.trim().is_empty() {
        return Ok(String::new());
    }
    // 与 qraft 一致：先做完整 XML 良构性校验（重复属性、非法实体、多根、嵌套错误等），
    // 再走保留声明/DOCTYPE/注释/CDATA 的自定义格式化。
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..roxmltree::ParsingOptions::default()
    };
    roxmltree::Document::parse_with_options(input, options)
        .map_err(|e| format!("invalid XML: {e}"))?;
    let nodes = parse_xml(input)?;
    let minify = indent == 3;
    let indent_str = match indent {
        1 => "    ",
        2 => "\t",
        _ => "  ",
    };
    let mut out = String::new();
    for (index, node) in nodes.iter().enumerate() {
        if index > 0 && !minify {
            out.push('\n');
        }
        serialize_xml_node(node, 0, indent_str, attr_newline, minify, &mut out);
    }
    Ok(out.trim_end().to_owned())
}

fn sort_yaml_value(value: &serde_yaml::Value) -> serde_yaml::Value {
    match value {
        serde_yaml::Value::Mapping(mapping) => {
            let mut sorted = serde_yaml::Mapping::new();
            let mut pairs: Vec<(&serde_yaml::Value, &serde_yaml::Value)> = mapping.iter().collect();
            pairs.sort_by_key(|(key, _)| format!("{key:?}"));
            for (key, value) in pairs {
                sorted.insert(key.clone(), sort_yaml_value(value));
            }
            serde_yaml::Value::Mapping(sorted)
        }
        serde_yaml::Value::Sequence(sequence) => {
            serde_yaml::Value::Sequence(sequence.iter().map(sort_yaml_value).collect())
        }
        serde_yaml::Value::Tagged(tagged) => {
            let mut tagged = tagged.clone();
            tagged.value = sort_yaml_value(&tagged.value);
            serde_yaml::Value::Tagged(tagged)
        }
        other => other.clone(),
    }
}

fn yaml_scalar(value: &serde_yaml::Value) -> String {
    match value {
        serde_yaml::Value::Null => "null".to_owned(),
        serde_yaml::Value::Bool(value) => value.to_string(),
        serde_yaml::Value::Number(value) => value.to_string(),
        serde_yaml::Value::String(text) => {
            let plain = !text.is_empty()
                && text.trim() == text
                && !text.chars().any(|ch| {
                    matches!(
                        ch,
                        ':' | '#'
                            | '['
                            | ']'
                            | '{'
                            | '}'
                            | ','
                            | '&'
                            | '*'
                            | '!'
                            | '|'
                            | '>'
                            | '\''
                            | '"'
                            | '\n'
                    )
                })
                && !matches!(
                    text.to_ascii_lowercase().as_str(),
                    "null" | "true" | "false" | "~"
                )
                && text.parse::<f64>().is_err();
            if plain {
                text.clone()
            } else {
                format!("{text:?}")
            }
        }
        other => format!("{other:?}"),
    }
}

fn yaml_flow(value: &serde_yaml::Value) -> String {
    match value {
        serde_yaml::Value::Sequence(sequence) => format!(
            "[{}]",
            sequence
                .iter()
                .map(yaml_flow)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        serde_yaml::Value::Mapping(mapping) => format!(
            "{{{}}}",
            mapping
                .iter()
                .map(|(key, value)| format!("{}: {}", yaml_scalar(key), yaml_flow(value)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        serde_yaml::Value::Tagged(tagged) => {
            format!("!{} {}", tagged.tag, yaml_flow(&tagged.value))
        }
        other => yaml_scalar(other),
    }
}

/// 把 `serde_yaml` 输出中贴合父键的序列项缩进一层（qraft/YAML 库风格 `b:\n  - x`）。
fn indent_yaml_sequences(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        let is_sequence = trimmed.starts_with("- ") || trimmed == "-";
        if is_sequence && !trimmed.starts_with("---") {
            let parent_is_mapping = out.last().is_some_and(|previous| {
                let prev_trimmed = previous.trim_start();
                let prev_indent = previous.len() - prev_trimmed.len();
                prev_indent == indent && prev_trimmed.ends_with(':')
            });
            if parent_is_mapping {
                out.push(format!("  {line}"));
                index += 1;
                while index < lines.len() {
                    let line = lines[index];
                    let trimmed = line.trim_start();
                    let indent_now = line.len() - trimmed.len();
                    if trimmed.is_empty() {
                        out.push(line.to_owned());
                        index += 1;
                        continue;
                    }
                    let is_sequence_now = trimmed.starts_with("- ") || trimmed == "-";
                    if indent_now < indent || (indent_now == indent && !is_sequence_now) {
                        break;
                    }
                    out.push(format!("  {line}"));
                    index += 1;
                }
                continue;
            }
        }
        out.push(line.to_owned());
        index += 1;
    }
    out.join("\n")
}

fn is_yaml_block_scalar_header(trimmed: &str) -> bool {
    let code = trimmed.split(" #").next().unwrap_or(trimmed).trim_end();
    let mut chars = code.chars().rev();
    match chars.next() {
        Some('|' | '>') => true,
        Some('+' | '-' | '0'..='9') => matches!(chars.next(), Some('|' | '>')),
        _ => false,
    }
}

/// 4 空格模式：结构行缩进翻倍，块标量（`|` / `>`）内容保持原样。
fn indent_yaml_four_spaces(text: &str) -> String {
    let mut out = Vec::new();
    let mut block_parent: Option<usize> = None;
    for line in text.split('\n') {
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        if let Some(parent) = block_parent {
            if trimmed.is_empty() || indent > parent {
                out.push(line.to_owned());
                continue;
            }
            block_parent = None;
        }
        if is_yaml_block_scalar_header(trimmed) {
            block_parent = Some(indent);
        }
        out.push(format!("{}{}", " ".repeat(indent * 2), trimmed));
    }
    out.join("\n")
}

#[derive(Debug, Default)]
struct YamlCommentEntry {
    /// 行前的整行注释（已去掉行首空白）。
    lines: Vec<String>,
    /// 行尾注释（含 `#`）。
    inline: Option<String>,
}

#[derive(Debug)]
struct YamlCommentAnchor {
    key: Option<String>,
    entry: YamlCommentEntry,
}

/// 从 YAML 行提取用于对齐的键：映射键或序列项文本；纯注释/空行返回 `None`。
fn yaml_line_key(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let body = trimmed.strip_prefix("- ").unwrap_or(trimmed).trim_start();
    if body.starts_with('#') {
        return None;
    }
    if let Some((key, _)) = body.split_once(':') {
        let key = key.trim();
        if !key.is_empty() && !key.contains('#') {
            return Some(format!("key:{key}"));
        }
    }
    let (content, _) = split_yaml_inline_comment(body);
    let content = content.trim();
    if content.is_empty() {
        None
    } else {
        Some(format!("item:{content}"))
    }
}

/// 拆分行尾注释；引号内的 `#` 不算注释。
fn split_yaml_inline_comment(line: &str) -> (&str, Option<String>) {
    let mut single = false;
    let mut double = false;
    for (index, ch) in line.char_indices() {
        match ch {
            '\'' if !double => single = !single,
            '"' if !single => double = !double,
            '#' if !single && !double => {
                let before = &line[..index];
                if before.ends_with(char::is_whitespace) || before.trim().is_empty() {
                    return (before.trim_end(), Some(line[index..].trim_end().to_owned()));
                }
            }
            _ => {}
        }
    }
    (line.trim_end(), None)
}

fn collect_yaml_comments(document: &str) -> Vec<YamlCommentAnchor> {
    let mut anchors = Vec::new();
    let mut pending = Vec::new();
    let mut block_parent: Option<usize> = None;
    for line in document.lines() {
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        if let Some(parent) = block_parent {
            if trimmed.is_empty() || indent > parent {
                continue;
            }
            block_parent = None;
        }
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('#') {
            pending.push(trimmed.to_owned());
            continue;
        }
        if is_yaml_block_scalar_header(trimmed) {
            block_parent = Some(indent);
        }
        let (content, inline) = split_yaml_inline_comment(line);
        let key = yaml_line_key(content);
        anchors.push(YamlCommentAnchor {
            key,
            entry: YamlCommentEntry {
                lines: std::mem::take(&mut pending),
                inline,
            },
        });
    }
    if !pending.is_empty() {
        anchors.push(YamlCommentAnchor {
            key: None,
            entry: YamlCommentEntry {
                lines: pending,
                inline: None,
            },
        });
    }
    anchors
}

/// 把原始文档的注释按「键名 + 出现顺序」重挂到格式化输出上。
fn reattach_yaml_comments(document: &str, formatted: &str) -> String {
    let anchors = collect_yaml_comments(document);
    let mut used = vec![false; anchors.len()];
    let mut output = String::new();
    let mut emitted = 0usize;
    let mut block_parent: Option<usize> = None;
    for line in formatted.lines() {
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        if let Some(parent) = block_parent {
            if trimmed.is_empty() || indent > parent {
                output.push_str(line);
                output.push('\n');
                continue;
            }
            block_parent = None;
        }
        if is_yaml_block_scalar_header(trimmed) {
            block_parent = Some(indent);
        }
        let key = yaml_line_key(line);
        let (content, _) = split_yaml_inline_comment(line);
        let mut matched = None;
        if emitted < anchors.len()
            && let Some(key_name) = key.as_ref()
        {
            for (index, anchor) in anchors.iter().enumerate().skip(emitted) {
                if used[index] {
                    continue;
                }
                if anchor.key.as_ref() == Some(key_name) {
                    matched = Some(index);
                    break;
                }
            }
        }
        if let Some(index) = matched {
            used[index] = true;
            let anchor = &anchors[index];
            for comment in &anchor.entry.lines {
                output.push_str(&" ".repeat(indent));
                output.push_str(comment);
                output.push('\n');
            }
            output.push_str(content);
            if let Some(inline) = anchor.entry.inline.as_ref() {
                output.push(' ');
                output.push_str(inline);
            }
            output.push('\n');
            while emitted < used.len() && used[emitted] {
                emitted += 1;
            }
        } else {
            output.push_str(line);
            output.push('\n');
        }
    }
    let mut trailing = Vec::new();
    for (index, anchor) in anchors.iter().enumerate() {
        if !used[index] {
            trailing.extend(anchor.entry.lines.iter().cloned());
        }
    }
    for comment in trailing {
        output.push_str(&comment);
        output.push('\n');
    }
    output
}

/// 格式化 YAML（对齐 qraft：2/4 缩进或流式精简、递归键排序、多文档保留、注释重挂、行列错误）。
///
/// 块模式保留锚点/别名、引号与块标量样式、流式集合与指令；无法结构化的合法文档回退值级序列化。
///
/// # Errors
///
/// YAML 语法非法时返回错误。
pub fn yaml_format_with(indent: usize, sort_keys: bool, input: &str) -> Result<String, String> {
    yaml_format::format_yaml(indent, sort_keys, input)
}

fn sort_toml_table(table: &mut toml_edit::Table) {
    for (_, item) in table.iter_mut() {
        match item {
            toml_edit::Item::Table(sub) => sort_toml_table(sub),
            toml_edit::Item::ArrayOfTables(array) => {
                for sub in array.iter_mut() {
                    sort_toml_table(sub);
                }
            }
            _ => {}
        }
    }
    table.sort_values();
}

fn align_toml_entries(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = Vec::with_capacity(lines.len());
    let mut block_start = 0_usize;
    let flush = |block: &[&str], out: &mut Vec<String>| {
        let entries: Vec<usize> = block
            .iter()
            .enumerate()
            .filter(|(_, line)| {
                let trimmed = line.trim();
                !trimmed.is_empty()
                    && !trimmed.starts_with('#')
                    && !trimmed.starts_with('[')
                    && trimmed.contains(" = ")
            })
            .map(|(index, _)| index)
            .collect();
        let max_key = entries
            .iter()
            .filter_map(|index| block[*index].split_once(" = ").map(|(key, _)| key.len()))
            .max()
            .unwrap_or(0);
        for (index, line) in block.iter().enumerate() {
            if entries.contains(&index)
                && let Some((key, value)) = line.split_once(" = ")
            {
                out.push(format!(
                    "{key}{} = {value}",
                    " ".repeat(max_key - key.len())
                ));
                continue;
            }
            out.push((*line).to_owned());
        }
    };
    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        let separator = trimmed.is_empty() || trimmed.starts_with('[') || trimmed.starts_with('#');
        if separator {
            flush(&lines[block_start..index], &mut out);
            out.push((*line).to_owned());
            block_start = index + 1;
        }
    }
    if block_start < lines.len() {
        flush(&lines[block_start..], &mut out);
    }
    out.join("\n")
}

fn update_toml_multiline_state(line: &str, state: &mut Option<u8>) {
    let bytes = line.as_bytes();
    let mut index = 0;
    while index + 2 < bytes.len() {
        let quote = bytes[index];
        if quote != b'"' && quote != b'\'' {
            index += 1;
            continue;
        }
        if bytes[index + 1] != quote || bytes[index + 2] != quote {
            index += 1;
            continue;
        }
        match *state {
            Some(active) if active == quote => {
                *state = None;
                index += 3;
            }
            None => {
                if quote == b'"' {
                    let mut backslashes = 0;
                    let mut probe = index;
                    while probe > 0 && bytes[probe - 1] == b'\\' {
                        backslashes += 1;
                        probe -= 1;
                    }
                    if backslashes % 2 == 1 {
                        index += 1;
                        continue;
                    }
                }
                *state = Some(quote);
                index += 3;
            }
            Some(_) => index += 1,
        }
    }
}

/// 4 空格缩进只作用于结构行；多行字符串（`"""` / `'''`）内部保持原样，避免破坏内容。
fn indent_toml_four_spaces(output: &str) -> String {
    let mut multiline = None;
    output
        .split('\n')
        .map(|line| {
            let result = if multiline.is_none() {
                let spaces = line.chars().take_while(|ch| *ch == ' ').count();
                format!("{}{}", " ".repeat(spaces * 2), line.trim_start())
            } else {
                line.to_owned()
            };
            update_toml_multiline_state(line, &mut multiline);
            result
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 格式化 TOML（对齐 qraft：保留注释/布局、2/4 缩进、表项对齐、键排序、结构化行列错误）。
///
/// # Errors
///
/// TOML 语法非法时返回 `[offset=N] Lx:Cy` 形式的错误。
pub fn toml_format_with(
    indent: usize,
    align: bool,
    reorder: bool,
    input: &str,
) -> Result<String, String> {
    const MAX_INPUT_BYTES: usize = 10 * 1024 * 1024;
    if input.len() > MAX_INPUT_BYTES {
        return Err(format!(
            "input too large: {} bytes, max {MAX_INPUT_BYTES} bytes",
            input.len()
        ));
    }
    let mut document = input.parse::<toml_edit::DocumentMut>().map_err(|e| {
        let span = e.span();
        let offset = span.as_ref().map_or(0, |range| range.start);
        let (line, column) = input
            .char_indices()
            .take_while(|(index, _)| *index < offset)
            .fold((1_usize, 1_usize), |(line, column), (_, ch)| {
                if ch == '\n' {
                    (line + 1, 1)
                } else {
                    (line, column + 1)
                }
            });
        format!("[offset={offset}] L{line}:C{column} {}", e.message())
    })?;
    if reorder {
        sort_toml_table(document.as_table_mut());
    }
    document.as_table_mut().fmt();
    let mut output = document.to_string();
    if indent == 1 {
        output = indent_toml_four_spaces(&output);
    }
    if align {
        output = align_toml_entries(&output);
    }
    Ok(output)
}

/// 统计 YAML 文档数、键数与最大嵌套深度；空输入或解析失败返回零值。
#[must_use]
pub fn yaml_stats(input: &str) -> (usize, usize, usize) {
    if input.trim().is_empty() {
        return (0, 0, 0);
    }
    let mut documents = 0_usize;
    let mut keys = 0_usize;
    let mut depth = 0_usize;
    for document in serde_yaml::Deserializer::from_str(input) {
        let Ok(value) = serde_yaml::Value::deserialize(document) else {
            return (0, 0, 0);
        };
        documents += 1;
        yaml_walk_stats(&value, 0, &mut keys, &mut depth);
    }
    (documents, keys, depth)
}

fn yaml_walk_stats(value: &serde_yaml::Value, level: usize, keys: &mut usize, depth: &mut usize) {
    *depth = (*depth).max(level);
    match value {
        serde_yaml::Value::Mapping(mapping) => {
            *keys += mapping.len();
            for value in mapping.values() {
                yaml_walk_stats(value, level + 1, keys, depth);
            }
        }
        serde_yaml::Value::Sequence(sequence) => {
            for value in sequence {
                yaml_walk_stats(value, level + 1, keys, depth);
            }
        }
        serde_yaml::Value::Tagged(tagged) => {
            yaml_walk_stats(&tagged.value, level, keys, depth);
        }
        _ => {}
    }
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

const UNESCAPE_SIMPLE: &[(char, char)] = &[
    ('n', '\n'),
    ('r', '\r'),
    ('t', '\t'),
    ('f', '\u{c}'),
    ('b', '\u{8}'),
    ('v', '\u{b}'),
    ('0', '\0'),
    ('"', '"'),
    ('\'', '\''),
    ('\\', '\\'),
    ('/', '/'),
];

const CN_SYMBOLS: &[(char, &str)] = &[
    ('，', ","),
    ('。', "."),
    ('、', ","),
    ('；', ";"),
    ('：', ":"),
    ('！', "!"),
    ('？', "?"),
    ('（', "("),
    ('）', ")"),
    ('【', "["),
    ('】', "]"),
    ('「', "["),
    ('」', "]"),
    ('『', "["),
    ('』', "]"),
    ('《', "<"),
    ('》', ">"),
    ('〈', "<"),
    ('〉', ">"),
    ('“', "\""),
    ('”', "\""),
    ('‘', "'"),
    ('’', "'"),
    ('…', "..."),
    ('—', "-"),
    ('·', "."),
    ('～', "~"),
    ('\u{3000}', " "),
];

fn split_lines_keep_shape(text: &str) -> (Vec<String>, bool) {
    if text.is_empty() {
        return (Vec::new(), false);
    }
    let normalized = text.replace("\r\n", "\n");
    let mut lines: Vec<String> = normalized.split('\n').map(str::to_owned).collect();
    let ends_with_newline = lines.last().is_some_and(String::is_empty);
    if ends_with_newline {
        lines.pop();
    }
    (lines, ends_with_newline)
}

fn join_lines_keep_shape(lines: &[String], ends_with_newline: bool) -> String {
    let mut out = lines.join("\n");
    if ends_with_newline {
        out.push('\n');
    }
    out
}

fn split_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    for segment in text.split(|ch: char| ch.is_whitespace() || ch == '_' || ch == '-') {
        if segment.is_empty() {
            continue;
        }
        let chars: Vec<char> = segment.chars().collect();
        let mut current = String::new();
        for (index, ch) in chars.iter().enumerate() {
            let prev = index.checked_sub(1).and_then(|i| chars.get(i));
            let next = chars.get(index + 1);
            let boundary = if let Some(prev) = prev {
                (prev.is_lowercase() && ch.is_uppercase())
                    || (prev.is_uppercase()
                        && ch.is_uppercase()
                        && next.is_some_and(|next| next.is_lowercase()))
            } else {
                false
            };
            if boundary && !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            current.push(*ch);
        }
        if !current.is_empty() {
            words.push(current);
        }
    }
    words
}

fn capitalize_word(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase(),
        None => String::new(),
    }
}

fn naming_case(text: &str, kind: usize) -> String {
    let words = split_words(text);
    if words.is_empty() {
        return text.to_owned();
    }
    match kind {
        0 => {
            // camelCase
            let mut out = String::new();
            for (index, word) in words.iter().enumerate() {
                if index == 0 {
                    out.push_str(&word.to_lowercase());
                } else {
                    out.push_str(&capitalize_word(word));
                }
            }
            out
        }
        1 => words
            .iter()
            .map(|word| capitalize_word(word))
            .collect::<String>(),
        2 => words
            .iter()
            .map(|word| word.to_lowercase())
            .collect::<Vec<_>>()
            .join("_"),
        3 => words
            .iter()
            .map(|word| word.to_lowercase())
            .collect::<Vec<_>>()
            .join("-"),
        _ => words
            .iter()
            .map(|word| word.to_uppercase())
            .collect::<Vec<_>>()
            .join("_"),
    }
}

/// 文本处理变换（与 qraft `TextProcessor` 的 33 个 `TransformId` 顺序一致）。
///
/// # Errors
///
/// URL 解码输入非法时返回错误。
pub fn text_transform(operation: usize, input: &str) -> Result<String, String> {
    let result = match operation {
        0 => escape_text(input),
        1 => unescape_text(input)?,
        2 => input.chars().filter(|ch| !ch.is_whitespace()).collect(),
        3 => url_encode_component(input),
        4 => url_encode_uri(input),
        5 => url_decode_plus(input)?,
        6 => unicode_to_chinese(input),
        7 => chinese_to_unicode(input),
        8 => chinese_symbol_to_english(input),
        9 => input.to_uppercase(),
        10 => input.to_lowercase(),
        11 => capitalize_sentences(input),
        12 => capitalize_words(input),
        13 => input.chars().rev().collect(),
        14 => unique_lines(input),
        15 => sort_lines(input, false),
        16 => naming_case(input, 0),
        17 => naming_case(input, 1),
        18 => naming_case(input, 2),
        19 => naming_case(input, 3),
        20 => naming_case(input, 4),
        21 => {
            let (lines, end) = split_lines_keep_shape(input);
            let trimmed: Vec<String> = lines.iter().map(|line| line.trim().to_owned()).collect();
            join_lines_keep_shape(&trimmed, end)
        }
        22 => {
            let (lines, end) = split_lines_keep_shape(input);
            let kept: Vec<String> = lines
                .into_iter()
                .filter(|line| !line.trim().is_empty())
                .collect();
            join_lines_keep_shape(&kept, end)
        }
        23 => {
            // 与 qraft 一致：换行（含 CRLF）替换为空格，连续换行合并为一个空格后仅裁掉整串首尾空白。
            let mut collapsed = String::with_capacity(input.len());
            let mut newline_run = false;
            for ch in input.replace("\r\n", "\n").chars() {
                if ch == '\n' {
                    if !newline_run {
                        collapsed.push(' ');
                    }
                    newline_run = true;
                } else {
                    collapsed.push(ch);
                    newline_run = false;
                }
            }
            collapsed.trim().to_owned()
        }
        24 => input.replace("\r\n", "\n").replace('\n', "\r\n"),
        25 => input.replace("\r\n", "\n"),
        26 => sort_lines(input, true),
        27 => natural_sort_lines(input),
        28 => {
            let (mut lines, end) = split_lines_keep_shape(input);
            lines.reverse();
            join_lines_keep_shape(&lines, end)
        }
        29 => {
            let (mut lines, end) = split_lines_keep_shape(input);
            lines.shuffle(&mut rand::thread_rng());
            join_lines_keep_shape(&lines, end)
        }
        30 => input
            .chars()
            .map(|ch| {
                if ch.is_uppercase() {
                    ch.to_lowercase().collect::<String>()
                } else if ch.is_lowercase() {
                    ch.to_uppercase().collect::<String>()
                } else {
                    ch.to_string()
                }
            })
            .collect(),
        31 => full_width_to_ascii(input),
        32 => remove_consecutive_duplicates(input),
        _ => return Err(format!("unknown text transform: {operation}")),
    };
    Ok(result)
}

/// 全角转半角。
#[must_use]
pub fn full_width_to_ascii(input: &str) -> String {
    input
        .chars()
        .map(|ch| {
            if ch == '\u{3000}' {
                ' '
            } else if ('\u{FF01}'..='\u{FF5E}').contains(&ch) {
                char::from_u32(u32::from(ch) - 0xFEE0).unwrap_or(ch)
            } else {
                ch
            }
        })
        .collect()
}

/// 删除相邻重复行。
#[must_use]
pub fn remove_consecutive_duplicates(input: &str) -> String {
    let (lines, end) = split_lines_keep_shape(input);
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        if out.last() != Some(&line) {
            out.push(line);
        }
    }
    join_lines_keep_shape(&out, end)
}

fn unique_lines(input: &str) -> String {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for line in input.split('\n') {
        let key = line.trim();
        if key.is_empty() {
            out.push(line);
            continue;
        }
        if seen.insert(key.to_owned()) {
            out.push(line);
        }
    }
    out.join("\n")
}

fn sort_lines(input: &str, descending: bool) -> String {
    let (mut lines, end) = split_lines_keep_shape(input);
    lines.sort();
    if descending {
        lines.reverse();
    }
    join_lines_keep_shape(&lines, end)
}

fn natural_chunks(text: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut digits = false;
    for ch in text.chars() {
        let is_digit = ch.is_ascii_digit();
        if !current.is_empty() && is_digit != digits {
            chunks.push(std::mem::take(&mut current));
        }
        digits = is_digit;
        current.push(ch);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

fn natural_sort_lines(input: &str) -> String {
    let (mut lines, end) = split_lines_keep_shape(input);
    lines.sort_by(|a, b| {
        let left = natural_chunks(a);
        let right = natural_chunks(b);
        for (x, y) in left.iter().zip(&right) {
            let order = match (x.parse::<u128>(), y.parse::<u128>()) {
                (Ok(x), Ok(y)) => x.cmp(&y).then_with(|| x.to_string().cmp(&y.to_string())),
                _ => x.to_lowercase().cmp(&y.to_lowercase()),
            };
            if order != std::cmp::Ordering::Equal {
                return order;
            }
        }
        left.len().cmp(&right.len())
    });
    join_lines_keep_shape(&lines, end)
}

fn capitalize_sentences(input: &str) -> String {
    let regex = Regex::new(r"(^|[.!?。！？\n]\s*)([a-z])").expect("valid regex");
    regex
        .replace_all(input, |caps: &regex::Captures<'_>| {
            format!("{}{}", &caps[1], caps[2].to_uppercase())
        })
        .into_owned()
}

fn capitalize_words(input: &str) -> String {
    let regex = Regex::new(r"\b([a-z]+)\b").expect("valid regex");
    regex
        .replace_all(input, |caps: &regex::Captures<'_>| {
            let mut chars = caps[1].chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .into_owned()
}

fn chinese_symbol_to_english(input: &str) -> String {
    input
        .chars()
        .map(|ch| {
            CN_SYMBOLS
                .iter()
                .find(|(key, _)| *key == ch)
                .map_or_else(|| ch.to_string(), |(_, value)| (*value).to_owned())
        })
        .collect()
}

fn unicode_to_chinese(input: &str) -> String {
    let regex = Regex::new(r"\\u([0-9a-fA-F]{4})").expect("valid regex");
    regex
        .replace_all(input, |caps: &regex::Captures<'_>| {
            u32::from_str_radix(&caps[1], 16)
                .ok()
                .and_then(char::from_u32)
                .map_or_else(|| caps[0].to_owned(), |ch| ch.to_string())
        })
        .into_owned()
}

fn chinese_to_unicode(input: &str) -> String {
    let mut out = String::new();
    for ch in input.chars() {
        let code = u32::from(ch);
        if code <= 127 {
            out.push(ch);
        } else if code <= 0xFFFF {
            use std::fmt::Write as _;
            let _ = write!(out, "\\u{code:04x}");
        } else {
            let adjusted = code - 0x10000;
            let high = 0xD800 + (adjusted >> 10);
            let low = 0xDC00 + (adjusted & 0x3FF);
            use std::fmt::Write as _;
            let _ = write!(out, "\\u{high:04x}\\u{low:04x}");
        }
    }
    out
}

fn percent_encode_byte(out: &mut String, byte: u8) {
    use std::fmt::Write as _;
    let _ = write!(out, "%{byte:02X}");
}

fn percent_encode<F: Fn(u8) -> bool>(input: &str, keep: F) -> String {
    let mut out = String::new();
    for byte in input.bytes() {
        if keep(byte) {
            out.push(byte as char);
        } else {
            percent_encode_byte(&mut out, byte);
        }
    }
    out
}

fn url_encode_component(input: &str) -> String {
    percent_encode(input, |byte| {
        byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte)
    })
}

fn url_encode_uri(input: &str) -> String {
    percent_encode(input, |byte| {
        byte.is_ascii_alphanumeric() || b";,/?:@&=+$#-_.!~*'()".contains(&byte)
    })
}

fn percent_decode(input: &str) -> Result<String, String> {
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

fn url_decode_plus(input: &str) -> Result<String, String> {
    let (head, tail) = match input.split_once('?') {
        Some((head, tail)) => (format!("{head}?"), tail),
        None => (String::new(), input),
    };
    let tail = tail.replace('+', " ");
    percent_decode(&format!("{head}{tail}"))
}

/// 查找替换（与 qraft `TextProcessor` 一致：regex 模式支持 `$1` 捕获组模板）。
///
/// # Errors
///
/// `regex` 为真且模式非法时返回错误。
pub fn apply_find_replace(
    input: &str,
    pattern: &str,
    replacement: &str,
    regex: bool,
    case_sensitive: bool,
) -> Result<String, String> {
    if pattern.is_empty() {
        return Ok(input.to_owned());
    }
    let source = if regex {
        pattern.to_owned()
    } else {
        regex::escape(pattern)
    };
    let full = if case_sensitive {
        source
    } else {
        format!("(?i){source}")
    };
    let compiled = Regex::new(&full).map_err(|e| format!("invalid regex: {e}"))?;
    Ok(compiled.replace_all(input, replacement).into_owned())
}

/// 按预设提取（`preset` 0=url、1=email、2=ip、3=date、4=quoted），去重保持首次出现顺序。
#[must_use]
pub fn extract_pattern(input: &str, preset: usize) -> String {
    const SOURCES: [&str; 5] = [
        r"https?://[A-Za-z0-9._~:/?#@!$&()*+,;=%-]+[A-Za-z0-9_~:/?#@!$&*+,;=%-]",
        r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}",
        r"\b(?:\d{1,3}\.){3}\d{1,3}\b",
        r"\b\d{4}[-/]\d{2}[-/]\d{2}\b",
        r#""([^"\n]*)""#,
    ];
    let Some(source) = SOURCES.get(preset) else {
        return String::new();
    };
    let Ok(regex) = Regex::new(source) else {
        return String::new();
    };
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for caps in regex.captures_iter(input) {
        let value = if preset == 4 {
            caps.get(1).map_or("", |m| m.as_str())
        } else {
            caps.get(0).map_or("", |m| m.as_str())
        };
        if value.is_empty() || !seen.insert(value.to_owned()) {
            continue;
        }
        out.push(value.to_owned());
    }
    out.join("\n")
}

/// 词频统计：`value\tcount`，按次数降序、首次出现顺序排序。
#[must_use]
pub fn word_frequency(input: &str, delimiter: Option<&str>) -> String {
    let segments: Vec<String> = match delimiter {
        Some(delimiter) => input
            .split(delimiter)
            .map(|s| s.trim().to_owned())
            .collect(),
        None => input.split_whitespace().map(str::to_owned).collect(),
    };
    let mut counts: Vec<(String, usize)> = Vec::new();
    for segment in segments {
        if segment.is_empty() {
            continue;
        }
        if let Some(entry) = counts.iter_mut().find(|(value, _)| *value == segment) {
            entry.1 += 1;
        } else {
            counts.push((segment, 1));
        }
    }
    // 稳定排序：次数降序，首次出现顺序保持。
    counts.sort_by_key(|row| std::cmp::Reverse(row.1));
    counts
        .iter()
        .map(|(value, count)| format!("{value}\t{count}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// 删除包含关键字的行（大小写不敏感）。
#[must_use]
pub fn remove_lines_containing(input: &str, keyword: &str) -> String {
    if keyword.is_empty() {
        return input.to_owned();
    }
    let keyword = keyword.to_lowercase();
    let (lines, end) = split_lines_keep_shape(input);
    let kept: Vec<String> = lines
        .into_iter()
        .filter(|line| !line.to_lowercase().contains(&keyword))
        .collect();
    join_lines_keep_shape(&kept, end)
}

/// 给每行添加前缀与后缀。
#[must_use]
pub fn add_prefix_suffix(input: &str, prefix: &str, suffix: &str) -> String {
    if prefix.is_empty() && suffix.is_empty() {
        return input.to_owned();
    }
    let (lines, end) = split_lines_keep_shape(input);
    let out: Vec<String> = lines
        .into_iter()
        .map(|line| format!("{prefix}{line}{suffix}"))
        .collect();
    join_lines_keep_shape(&out, end)
}

/// 给每行加行号（`1. line`）。
#[must_use]
pub fn number_lines(input: &str) -> String {
    let (lines, end) = split_lines_keep_shape(input);
    let out: Vec<String> = lines
        .into_iter()
        .enumerate()
        .map(|(index, line)| format!("{}. {line}", index + 1))
        .collect();
    join_lines_keep_shape(&out, end)
}

/// 文本统计摘要（字符 / 去空白字符 / 单词 / 行 / 字节 / 句子 / 段落）。
#[must_use]
pub fn text_stats_summary(input: &str) -> String {
    let chars = input.chars().count();
    let chars_no_spaces = input.chars().filter(|ch| !ch.is_whitespace()).count();
    let words = input.split_whitespace().count();
    let lines = input.split('\n').count();
    let bytes = input.len();
    let sentences =
        Regex::new(r"[^.!?。！？]+[.!?。！？]+").map_or(0, |regex| regex.find_iter(input).count());
    let paragraphs = input
        .split("\n\n")
        .filter(|paragraph| !paragraph.trim().is_empty())
        .count();
    format!(
        "Chars: {chars}\nChars (no spaces): {chars_no_spaces}\nWords: {words}\nLines: {lines}\nBytes: {bytes}\nSentences: {sentences}\nParagraphs: {paragraphs}"
    )
}

/// 正则解析与测试（对齐 qraft RegexTester：标志位、字符索引匹配信息、分组/命名分组、
/// 替换模板、1MB 输入与 5000 条匹配上限）。
///
/// # Errors
///
/// 标志位未知或正则表达式非法时返回错误。
pub fn regex_lab(
    pattern: &str,
    flags: &str,
    input: &str,
    replacement: Option<&str>,
) -> Result<String, String> {
    let mut inline = String::new();
    for flag in flags.chars() {
        match flag {
            'g' => {}
            'i' | 'm' | 's' | 'x' | 'U' | 'R' => {
                if !inline.contains(flag) {
                    inline.push(flag);
                }
            }
            'u' | 'y' => {}
            other => return Err(format!("invalid regex flag: {other}")),
        }
    }
    let source = if inline.is_empty() {
        pattern.to_owned()
    } else {
        format!("(?{inline}){pattern}")
    };
    let regex = Regex::new(&source).map_err(|e| format!("regex compile error: {e}"))?;
    if let Some(replacement) = replacement {
        return Ok(regex.replace_all(input, replacement).into_owned());
    }
    const MAX_INPUT: usize = 1024 * 1024;
    const MAX_MATCHES: usize = 5000;
    let (text, truncated_input) = if input.len() > MAX_INPUT {
        let mut end = MAX_INPUT;
        while !input.is_char_boundary(end) {
            end -= 1;
        }
        (&input[..end], true)
    } else {
        (input, false)
    };
    let char_index = |byte: usize| -> usize { text[..byte].chars().count() };
    let mut out = String::new();
    let mut total = 0_usize;
    for captures in regex.captures_iter(text) {
        total += 1;
        if total > MAX_MATCHES {
            continue;
        }
        let Some(found) = captures.get(0) else {
            continue;
        };
        use std::fmt::Write as _;
        let _ = writeln!(
            out,
            "{total}. {}..{}: {}",
            char_index(found.start()),
            char_index(found.end()),
            found.as_str()
        );
        for (group_index, group) in captures.iter().enumerate().skip(1) {
            if let Some(group) = group {
                let _ = writeln!(
                    out,
                    "  ${group_index} {}..{}: {}",
                    char_index(group.start()),
                    char_index(group.end()),
                    group.as_str()
                );
            }
        }
        for name in regex.capture_names().flatten() {
            if let Some(group) = captures.name(name) {
                let _ = writeln!(
                    out,
                    "  {name} {}..{}: {}",
                    char_index(group.start()),
                    char_index(group.end()),
                    group.as_str()
                );
            }
        }
    }
    let mut header = format!("Matches: {total}");
    if total > MAX_MATCHES {
        header.push_str(&format!(" (showing first {MAX_MATCHES})"));
    }
    if truncated_input {
        header.push_str(" [input truncated to 1MB]");
    }
    if total == 0 {
        return Ok(format!("{header}\nno matches"));
    }
    Ok(format!("{header}\n{}", out.trim_end()))
}

/// 标识符/单词字符，用于判断前缀是否处于词边界。
fn is_sql_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

/// 匹配 ASCII 大小写不敏感的前缀。
fn sql_prefix_at(input: &str, start: usize, prefix: &str) -> bool {
    input
        .get(start..start + prefix.len())
        .is_some_and(|part| part.eq_ignore_ascii_case(prefix))
}

/// 带引号字符串/标识符的结束位置（不含结束位置本身）；`backslash` 表示支持反斜杠转义。
fn sql_quoted_end(input: &str, quote_start: usize, quote: u8, backslash: bool) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut index = quote_start + 1;
    while index < bytes.len() {
        if backslash && bytes[index] == b'\\' {
            index += 2;
            continue;
        }
        if bytes[index] == quote {
            if bytes.get(index + 1) == Some(&quote) {
                index += 2;
                continue;
            }
            return Some(index + 1);
        }
        index += 1;
    }
    None
}

/// 连续三个相同引号的字符串结束位置。
fn sql_triple_quoted_end(
    input: &str,
    content_start: usize,
    quote: u8,
    backslash: bool,
) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut index = content_start;
    while index + 2 < bytes.len() {
        if backslash && bytes[index] == b'\\' {
            index += 2;
            continue;
        }
        if bytes[index] == quote && bytes[index + 1] == quote && bytes[index + 2] == quote {
            return Some(index + 3);
        }
        index += 1;
    }
    None
}

/// PostgreSQL dollar-quoted 字符串（`$tag$...$tag$`）的结束位置。
fn sql_dollar_end(input: &str, start: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut tag_end = start + 1;
    while tag_end < bytes.len()
        && (bytes[tag_end].is_ascii_alphanumeric() || bytes[tag_end] == b'_')
    {
        tag_end += 1;
    }
    if bytes.get(tag_end) != Some(&b'$') {
        return None;
    }
    if tag_end > start + 1 && !bytes[start + 1].is_ascii_alphabetic() && bytes[start + 1] != b'_' {
        return None;
    }
    let delimiter = &input[start..=tag_end];
    input[tag_end + 1..]
        .find(delimiter)
        .map(|offset| tag_end + 1 + offset + delimiter.len())
}

/// Oracle PL/SQL `q'<delim>...<delim>'` 字符串的结束位置。
fn sql_q_quote_end(input: &str, quote_start: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let open = *bytes.get(quote_start + 1)?;
    let close = match open {
        b'[' => b']',
        b'(' => b')',
        b'{' => b'}',
        b'<' => b'>',
        other => other,
    };
    let mut index = quote_start + 2;
    while index + 1 < bytes.len() {
        if bytes[index] == close && bytes[index + 1] == b'\'' {
            return Some(index + 2);
        }
        index += 1;
    }
    None
}

/// 跳过 sqlformat 自己就能正确处理的注释、字符串与标识符。
fn skip_sql_comment_or_plain(input: &str, start: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let byte = *bytes.get(start)?;
    if (byte == b'-' && bytes.get(start + 1) == Some(&b'-')) || byte == b'#' {
        return Some(
            input[start..]
                .find('\n')
                .map_or(bytes.len(), |offset| start + offset + 1),
        );
    }
    if byte == b'/' && bytes.get(start + 1) == Some(&b'*') {
        return Some(
            input[start + 2..]
                .find("*/")
                .map_or(bytes.len(), |offset| start + 2 + offset + 2),
        );
    }
    if matches!(byte, b'\'' | b'"' | b'`') {
        return Some(sql_quoted_end(input, start, byte, byte != b'`').unwrap_or(bytes.len()));
    }
    None
}

/// `BigQuery` 前缀/三引号字符串的结束位置。
fn bigquery_literal_end(input: &str, start: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let boundary = start == 0 || !is_sql_word_byte(bytes[start - 1]);
    if !boundary {
        return None;
    }
    for prefix in ["rb", "br", "r", "b"] {
        if !sql_prefix_at(input, start, prefix) {
            continue;
        }
        let quote_pos = start + prefix.len();
        let Some(&quote) = bytes.get(quote_pos) else {
            continue;
        };
        if quote != b'"' && quote != b'\'' {
            continue;
        }
        let escapes = !prefix.contains('r');
        if bytes.get(quote_pos + 1) == Some(&quote) && bytes.get(quote_pos + 2) == Some(&quote) {
            return sql_triple_quoted_end(input, quote_pos + 3, quote, escapes);
        }
        return sql_quoted_end(input, quote_pos, quote, escapes);
    }
    None
}

/// 按方言检测 sqlformat tokenizer 未覆盖的字面量/标识符/变量，返回结束位置。
fn dialect_literal_end(dialect: usize, input: &str, start: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let byte = *bytes.get(start)?;
    let boundary = start == 0 || !is_sql_word_byte(bytes[start - 1]);
    match dialect {
        // Standard SQL：U&'...' / U&"..."。
        0 => {
            if boundary && sql_prefix_at(input, start, "U&") {
                let quote = *bytes.get(start + 2)?;
                if quote == b'\'' || quote == b'"' {
                    return sql_quoted_end(input, start + 2, quote, false);
                }
            }
        }
        // MySQL / MariaDB / SingleStoreDB：B'...'、X'...' 原始字符串。
        1 | 4 | 10 => {
            if boundary
                && (sql_prefix_at(input, start, "B") || sql_prefix_at(input, start, "X"))
                && bytes.get(start + 1) == Some(&b'\'')
            {
                return sql_quoted_end(input, start + 1, b'\'', false);
            }
        }
        // PostgreSQL：dollar quote、U&'...' / U&"..."、B'...'。
        2 => {
            if byte == b'$'
                && let Some(end) = sql_dollar_end(input, start)
            {
                return Some(end);
            }
            if boundary {
                if sql_prefix_at(input, start, "U&") {
                    let quote = *bytes.get(start + 2)?;
                    if quote == b'\'' || quote == b'"' {
                        return sql_quoted_end(input, start + 2, quote, false);
                    }
                }
                if sql_prefix_at(input, start, "B") && bytes.get(start + 1) == Some(&b'\'') {
                    return sql_quoted_end(input, start + 1, b'\'', false);
                }
            }
        }
        // SQLite：`[标识符]` 与 X'...'。
        3 => {
            if boundary && byte == b'[' {
                return input[start + 1..]
                    .find(']')
                    .map(|offset| start + 1 + offset + 1);
            }
            if boundary && sql_prefix_at(input, start, "X") && bytes.get(start + 1) == Some(&b'\'')
            {
                return sql_quoted_end(input, start + 1, b'\'', false);
            }
        }
        // Transact-SQL：sqlformat 已按 SQLServer tokenizer 处理方括号与 N''。
        5 => {}
        // Oracle PL/SQL：q'...' 字符串与 &变量。
        6 => {
            if boundary {
                let quote_pos = if matches!(byte, b'n' | b'N')
                    && bytes
                        .get(start + 1)
                        .is_some_and(|next| matches!(next, b'q' | b'Q'))
                {
                    start + 1
                } else {
                    start
                };
                if bytes
                    .get(quote_pos)
                    .is_some_and(|next| matches!(next, b'q' | b'Q'))
                    && bytes.get(quote_pos + 1) == Some(&b'\'')
                {
                    return sql_q_quote_end(input, quote_pos + 1);
                }
                if byte == b'&' {
                    let mut index = start;
                    while index < bytes.len() && bytes[index] == b'&' && index - start < 2 {
                        index += 1;
                    }
                    let ident_start = index;
                    if bytes
                        .get(index)
                        .is_some_and(|next| next.is_ascii_alphabetic())
                    {
                        while index < bytes.len()
                            && (bytes[index].is_ascii_alphanumeric()
                                || matches!(bytes[index], b'_' | b'$' | b'#'))
                        {
                            index += 1;
                        }
                        if index > ident_start {
                            return Some(index);
                        }
                    }
                }
            }
        }
        // BigQuery：前缀/三引号字符串与 @@变量。
        7 => {
            if let Some(end) = bigquery_literal_end(input, start) {
                return Some(end);
            }
            if boundary && byte == b'@' && bytes.get(start + 1) == Some(&b'@') {
                let mut index = start + 2;
                while index < bytes.len()
                    && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_')
                {
                    index += 1;
                }
                if index > start + 2 {
                    return Some(index);
                }
            }
        }
        // IBM DB2：G/N/U&/BX/GX/UX/X 前缀字符串。
        8 => {
            if boundary {
                if sql_prefix_at(input, start, "U&") {
                    let quote = *bytes.get(start + 2)?;
                    if quote == b'\'' || quote == b'"' {
                        return sql_quoted_end(input, start + 2, quote, false);
                    }
                }
                for prefix in ["BX", "GX", "UX", "G", "N", "X"] {
                    if sql_prefix_at(input, start, prefix)
                        && bytes.get(start + prefix.len()) == Some(&b'\'')
                    {
                        return sql_quoted_end(input, start + prefix.len(), b'\'', false);
                    }
                }
            }
        }
        // Apache Hive：${...} 变量。
        9 => {
            if byte == b'$'
                && bytes.get(start + 1) == Some(&b'{')
                && let Some(offset) = input[start + 2..].find('}')
            {
                return Some(start + 2 + offset + 1);
            }
        }
        // Trino / Presto：U&'...'、U&"..."、X'...'。
        11 if boundary => {
            if sql_prefix_at(input, start, "U&") {
                let quote = *bytes.get(start + 2)?;
                if quote == b'\'' || quote == b'"' {
                    return sql_quoted_end(input, start + 2, quote, false);
                }
            }
            if sql_prefix_at(input, start, "X") && bytes.get(start + 1) == Some(&b'\'') {
                return sql_quoted_end(input, start + 1, b'\'', false);
            }
        }
        _ => {}
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_transform_remove_line_breaks_matches_qraft() {
        assert_eq!(
            text_transform(23, "a\n\nb\r\nc").expect("collapse"),
            "a b c"
        );
        assert_eq!(
            text_transform(23, "  a \n b  ").expect("preserve inner spaces"),
            "a   b"
        );
    }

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
    fn yaml_stats_counts_documents_keys_and_depth() {
        assert_eq!(yaml_stats(""), (0, 0, 0));
        assert_eq!(yaml_stats("a: 1\nb:\n  c: 2\n"), (1, 3, 2));
        assert_eq!(yaml_stats("a: 1\n---\nb: [x, y]\n"), (2, 2, 2));
        assert_eq!(yaml_stats("a: ["), (0, 0, 0));
    }

    #[test]
    fn toml_format_rejects_inputs_over_ten_megabytes() {
        let big = "x".repeat(10 * 1024 * 1024 + 1);
        let error = toml_format_with(0, false, false, &big).expect_err("too large");
        assert!(error.starts_with("input too large: "), "{error}");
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

    #[test]
    fn text_processor_transforms_match_qraft() {
        assert_eq!(text_transform(0, "a\"b\n").expect("escape"), "a\\\"b\\n");
        assert_eq!(
            text_transform(1, "a\\x41\\u4f60").expect("unescape"),
            "aA你"
        );
        assert_eq!(text_transform(2, " a b\tc\n").expect("strip"), "abc");
        assert_eq!(text_transform(3, "a b!").expect("component"), "a%20b!");
        assert_eq!(
            text_transform(4, "https://x.com/a b?q=1").expect("uri"),
            "https://x.com/a%20b?q=1"
        );
        assert_eq!(text_transform(5, "a+b%20c").expect("decode"), "a b c");
        assert_eq!(text_transform(7, "a你").expect("to unicode"), "a\\u4f60");
        assert_eq!(text_transform(6, "\\u4f60").expect("from unicode"), "你");
        assert_eq!(
            text_transform(8, "你好，世界！").expect("cn symbols"),
            "你好,世界!"
        );
        assert_eq!(
            text_transform(11, "hello. world").expect("sentences"),
            "Hello. World"
        );
        assert_eq!(
            text_transform(12, "hello world").expect("words"),
            "Hello World"
        );
        assert_eq!(text_transform(13, "ab🎉").expect("reverse"), "🎉ba");
        assert_eq!(text_transform(14, "b\n\na\nb").expect("unique"), "b\n\na");
        assert_eq!(text_transform(15, "b\na\nb").expect("sort"), "a\nb\nb");
        assert_eq!(
            text_transform(16, "hello world").expect("camel"),
            "helloWorld"
        );
        assert_eq!(
            text_transform(17, "hello-world").expect("pascal"),
            "HelloWorld"
        );
        assert_eq!(
            text_transform(18, "Hello World").expect("snake"),
            "hello_world"
        );
        assert_eq!(
            text_transform(19, "Hello World").expect("kebab"),
            "hello-world"
        );
        assert_eq!(
            text_transform(20, "hello world").expect("constant"),
            "HELLO_WORLD"
        );
        assert_eq!(text_transform(23, "a\nb\n").expect("line breaks"), "a b");
        assert_eq!(text_transform(24, "a\nb").expect("crlf"), "a\r\nb");
        assert_eq!(text_transform(25, "a\r\nb").expect("lf"), "a\nb");
        assert_eq!(
            text_transform(27, "file10\nfile2").expect("natural"),
            "file2\nfile10"
        );
        assert_eq!(text_transform(30, "aBc").expect("swap"), "AbC");
        assert_eq!(text_transform(31, "ＡＢ　").expect("halfwidth"), "AB ");
        assert_eq!(
            text_transform(32, "a\na\nb\na").expect("adjacent"),
            "a\nb\na"
        );
        assert_eq!(
            apply_find_replace("a1 b22", r"(\d+)", "[$1]", true, true).expect("find"),
            "a[1] b[22]"
        );
        assert_eq!(extract_pattern("x https://a.com y", 0), "https://a.com");
        assert_eq!(extract_pattern("a@b.com a@b.com", 1), "a@b.com");
        assert_eq!(word_frequency("b a b", None), "b\t2\na\t1");
        assert_eq!(remove_lines_containing("a\nB\nc", "b"), "a\nc");
        assert_eq!(add_prefix_suffix("a\nb", "> ", ""), "> a\n> b");
        assert_eq!(number_lines("a\nb"), "1. a\n2. b");
    }

    #[test]
    fn sql_format_preserves_dialect_specific_literals_and_identifiers() {
        // PostgreSQL dollar-quoted 字符串。
        let pg = sql_format_with(
            2,
            0,
            0,
            false,
            "select $$hello 'world'$$ as x, $tag$a b$tag$ as y from t",
        )
        .expect("postgres");
        assert!(pg.contains("$$hello 'world'$$"), "{pg}");
        assert!(pg.contains("$tag$a b$tag$"), "{pg}");
        assert!(pg.contains("SELECT"), "{pg}");

        // Oracle PL/SQL q-quote 与 &变量。
        let plsql = sql_format_with(
            6,
            0,
            0,
            false,
            "select q'[it's ok]' as x, &my_var from dual",
        )
        .expect("plsql");
        assert!(plsql.contains("q'[it's ok]'"), "{plsql}");
        assert!(plsql.contains("&my_var"), "{plsql}");

        // BigQuery 三引号与前缀字符串。
        let bq = sql_format_with(
            7,
            0,
            0,
            false,
            r#"select r"""a 'b' c""" as x, b'bytes', r'raw\n' from t"#,
        )
        .expect("bigquery");
        assert!(bq.contains(r#"r"""a 'b' c""""#), "{bq}");
        assert!(bq.contains("b'bytes'"), "{bq}");
        assert!(bq.contains(r"r'raw\n'"), "{bq}");

        // MySQL / MariaDB / SingleStoreDB 的 B/X 原始字符串。
        for dialect in [1, 4, 10] {
            let mysql = sql_format_with(dialect, 0, 0, false, "select B'0101', X'ff', @var from t")
                .expect("mysql family");
            assert!(mysql.contains("B'0101'"), "{mysql}");
            assert!(mysql.contains("X'ff'"), "{mysql}");
            assert!(mysql.contains("@var"), "{mysql}");
        }

        // SQLite 方括号标识符。
        let sqlite =
            sql_format_with(3, 0, 0, false, "select [weird name] from [my table]").expect("sqlite");
        assert!(sqlite.contains("[weird name]"), "{sqlite}");
        assert!(sqlite.contains("[my table]"), "{sqlite}");

        // DB2 前缀字符串。
        let db2 = sql_format_with(8, 0, 0, false, "select G'abc', UX'00' from t").expect("db2");
        assert!(db2.contains("G'abc'"), "{db2}");
        assert!(db2.contains("UX'00'"), "{db2}");

        // Hive ${...} 变量。
        let hive = sql_format_with(9, 0, 0, false, "select ${hivevar:tbl} from t").expect("hive");
        assert!(hive.contains("${hivevar:tbl}"), "{hive}");

        // Standard SQL 与 Trino 的 U& 字符串、X 原始字符串。
        for dialect in [0, 11] {
            let standard = sql_format_with(dialect, 0, 0, false, "select U&'d0061t', X'ff' from t")
                .expect("standard family");
            assert!(standard.contains("U&'d0061t'"), "{standard}");
            assert!(standard.contains("X'ff'"), "{standard}");
        }

        // Transact-SQL 方括号标识符与 N 字符串。
        let tsql = sql_format_with(5, 0, 0, false, "select [a b], N'text' from [t]").expect("tsql");
        assert!(tsql.contains("[a b]"), "{tsql}");
        assert!(tsql.contains("N'text'"), "{tsql}");

        // 压缩时按 qraft 口径折叠空白（包括字符串内的连续空白被压成一个空格）。
        let minified = sql_format_with(2, 0, 0, true, "select $$a  b$$ from t").expect("minify");
        assert!(minified.contains("$$a b$$"), "{minified}");
        assert!(!minified.contains('\n'), "{minified}");
    }

    #[test]
    fn formatter_options_cover_qraft_modes() {
        let sql = sql_format_with(2, 0, 1, false, "SELECT * FROM users").expect("sql");
        assert!(sql.contains("select"));
        let minified = sql_format_with(0, 1, 0, true, "select *\nfrom users").expect("min");
        assert!(!minified.contains('\n'));
        let xml =
            xml_format_with(0, true, r#"<root a="1" b="2"><x>1</x><empty/></root>"#).expect("xml");
        assert!(xml.contains("a=\"1\"\n  b=\"2\""));
        assert!(xml.contains("<x>1</x>"));
        assert!(xml.contains("<empty />"));
        assert_eq!(
            xml_format_with(3, false, "<a><b></b><c> x </c></a>").expect("minify text"),
            "<a><b /><c>x</c></a>"
        );
        assert_eq!(
            xml_format_with(3, false, "<a><b/></a>").expect("minify"),
            "<a><b /></a>"
        );
        assert!(xml_format_with(0, false, "<a><b></a>").is_err());
        // 完整良构性校验：重复属性、多根、未定义实体都必须报错，而不是被静默规整。
        assert!(xml_format_with(0, false, r#"<a x="1" x="2"/>"#).is_err());
        assert!(xml_format_with(0, false, "<a/><b/>").is_err());
        assert!(xml_format_with(0, false, "<a>&bogus;</a>").is_err());
        let xml_doc = xml_format_with(
            0,
            false,
            "<?xml version=\"1.0\"?><!DOCTYPE root><root><!-- c --><x><![CDATA[1<2]]></x></root>",
        )
        .expect("preserve declarations");
        assert!(xml_doc.contains("<?xml version=\"1.0\"?>"));
        assert!(xml_doc.contains("<!DOCTYPE root>"));
        assert!(xml_doc.contains("<!-- c -->"));
        assert!(xml_doc.contains("<![CDATA[1<2]]>"));
        let yaml = yaml_format_with(0, true, "b: 1\na: 2").expect("yaml");
        assert!(yaml.find("a:").unwrap() < yaml.find("b:").unwrap());
        assert_eq!(
            yaml_format_with(2, false, "a: [1, 2]").expect("flow"),
            "{a: [1, 2]}\n"
        );
        let yaml_block = yaml_format_with(0, false, "b:\n  - x\n  - y\n").expect("block seq");
        assert_eq!(yaml_block, "b:\n  - x\n  - y\n");
        let yaml_indent4 = yaml_format_with(1, false, "b:\n  - x\n").expect("yaml 4 spaces");
        assert_eq!(yaml_indent4, "b:\n    - x\n");
        assert_eq!(
            yaml_format_with(0, false, "a: 1\n---\nb: 2\n").expect("multi doc"),
            "a: 1\n---\nb: 2\n"
        );
        let yaml_error = yaml_format_with(0, false, "a: [").expect_err("invalid yaml");
        assert!(yaml_error.starts_with('L'), "{yaml_error}");
        let toml = toml_format_with(0, true, true, "b=1\na=22").expect("toml");
        assert!(toml.find('a').unwrap() < toml.find('b').unwrap());
        assert!(toml.contains("a  = 22") || toml.contains("a = 22"));
        assert!(toml_format_with(0, false, false, "bad = [").is_err());
        let toml_multiline = toml_format_with(
            1,
            false,
            false,
            "text = \"\"\"\n  keep\n  lines\n\"\"\"\n[key]\n  value = 1\n",
        )
        .expect("toml multiline");
        assert!(
            toml_multiline.contains("\n  keep\n  lines\n"),
            "多行字符串内部缩进保持原样: {toml_multiline:?}"
        );
        let toml_error =
            toml_format_with(0, false, false, "key = \"值\"\nbad = [").expect_err("toml error");
        assert!(
            toml_error.contains("L2:C8"),
            "多字节字符后的列号应按字符计: {toml_error}"
        );
    }

    #[test]
    fn regex_lab_flags_groups_and_substitution() {
        let found = regex_lab(r"(?P<word>[a-z]+)", "g", "你a1b", None).expect("match");
        assert!(found.contains("Matches: 2"));
        assert!(found.contains("word 1..2: a"));
        let substituted = regex_lab(r"(\d+)", "g", "a1 b22", Some("[${1}]")).expect("substitute");
        assert_eq!(substituted, "a[1] b[22]");
        let insensitive = regex_lab("abc", "gi", "ABC abc", None).expect("i");
        assert!(insensitive.contains("Matches: 2"));
        assert!(
            regex_lab("a", "gyu", "a", None).is_ok(),
            "JS-only flags ignored"
        );
        assert!(regex_lab("x", "z", "x", None).is_err());
        assert!(regex_lab("(", "g", "x", None).is_err());
    }

    #[test]
    fn yaml_formatter_reattaches_comments_and_multidoc_boundaries() {
        let source = "# header\na: 1 # inline\n# before b\nb:\n  c: 2 # c-inline\n";
        let output = yaml_format_with(0, false, source).expect("yaml comments");
        assert!(output.contains("# header"), "missing header: {output}");
        assert!(output.contains("# inline"), "missing inline: {output}");
        assert!(output.contains("# before b"), "missing before b: {output}");
        assert!(output.contains("# c-inline"), "missing c-inline: {output}");
        assert!(
            output.contains("a: 1 # inline"),
            "inline not kept: {output}"
        );

        let sorted =
            yaml_format_with(0, true, "# about b\nb: 2\n# about a\na: 1\n").expect("sorted yaml");
        assert!(
            sorted.find("# about a").expect("a comment") < sorted.find("a:").expect("a key"),
            "sorted comments follow keys: {sorted}"
        );

        let docs = yaml_format_with(0, false, "# doc one\na: 1\n---\n# doc two\nb: 2\n")
            .expect("multi doc comments");
        assert!(docs.contains("---"), "{docs}");
        assert!(docs.contains("# doc one"), "{docs}");
        assert!(docs.contains("# doc two"), "{docs}");

        // 引号内的 # 不是注释，不应被拆走。
        let quoted = yaml_format_with(0, false, "a: \"x # y\"\n").expect("quoted hash");
        assert!(quoted.contains("x # y"), "{quoted}");
        assert_eq!(quoted.lines().count(), 1, "{quoted}");

        // 块标量内容里的 # 不是注释，不应被重复挂载。
        let block = yaml_format_with(0, false, "text: |\n  # keep\n  line\n").expect("block hash");
        assert_eq!(block, "text: |\n  # keep\n  line\n");
    }
}
