//! JSON 智能解析：严格 JSON 优先，其次嗅探并解析 XML / YAML / TOML / JSON5 / Properties / URL 参数。

use super::transform::{looks_like_escaped_json, unescape_json_string};
use serde::Deserialize as _;
use serde_json::Value;
/// 嗅探到的输入格式（与 Tauri `InputFormatId` 的非 JSON 部分对齐）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputFormat {
    Xml,
    UrlParams,
    Properties,
    Toml,
}

/// 输入格式提示：非严格 JSON 时返回可展示的格式名（Tauri 输入栏「识别为 …」）。
pub fn detected_format_label(input: &str) -> Option<&'static str> {
    let trimmed = input.trim();
    if trimmed.is_empty() || serde_json::from_str::<Value>(trimmed).is_ok() {
        return None;
    }
    match sniff_input_format(trimmed) {
        Some(InputFormat::Xml) => Some("XML"),
        Some(InputFormat::UrlParams) => Some("URL"),
        Some(InputFormat::Properties) => Some("Properties"),
        Some(InputFormat::Toml) => Some("TOML"),
        None if trimmed.starts_with('{') || trimmed.starts_with('[') => {
            parse_json5(trimmed).ok().map(|_| "JSON5")
        }
        None => {
            if parse_yaml(trimmed).is_ok() {
                Some("YAML")
            } else {
                parse_json5(trimmed).ok().map(|_| "JSON5")
            }
        }
    }
}

/// 是否为「JSON 输入」：XML / URL 参数 / Properties / TOML 视为其他格式，
/// 其余（含含 `{}` 的待修复 JSON5 形态）一律按 JSON 处理。
///
/// 与 Tauri `sniffInputFormat`（`isJsonLike = null | 'json'`）同口径：JSON 修复
/// 只对 JSON 语义的输入成立，其他格式的语法错误不归修复管。
#[must_use]
pub fn is_json_like(input: &str) -> bool {
    sniff_input_format(input).is_none()
}

/// 智能解析：任意支持格式（XML / YAML / TOML / JSON5 / Properties / URL 参数）
/// 自动转为 JSON 值；无法嗅探的按 JSON 解析，失败后回退 YAML / JSON5。
///
/// # Errors
/// 所有格式都解析失败时返回原始 JSON 错误，保证「破损 JSON」不会被静默吞掉。
pub fn parse_smart(input: &str) -> Result<Value, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Unexpected end of JSON input".to_string());
    }
    // 合法 JSON 优先按 JSON 解析：`[1,2,3]` 这类数组不能被误判成 TOML 表头，
    // 含 `=` 的 JSON 字符串也不能被误判成 URL 参数。
    let json_error = match serde_json::from_str::<Value>(trimmed) {
        Ok(value) => return Ok(value),
        Err(error) => error,
    };
    match sniff_input_format(trimmed) {
        Some(InputFormat::Xml) => return parse_xml_to_json(trimmed),
        Some(InputFormat::UrlParams) => return parse_url_params_to_json(trimmed),
        Some(InputFormat::Properties) => return parse_properties_to_json(trimmed),
        Some(InputFormat::Toml) => return parse_toml_to_json(trimmed),
        None => {}
    }
    // 类 JSON 轮廓只回退 JSON5：YAML 的流式语法会把 `{bad json}`
    // 静默吞成映射。
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        return parse_json5(trimmed).map_err(|_| json_error.to_string());
    }
    if let Ok(value) = parse_yaml(trimmed) {
        return Ok(value);
    }
    if let Ok(value) = parse_json5(trimmed) {
        return Ok(value);
    }
    if looks_like_escaped_json(trimmed)
        && let Ok(raw) = unescape_json_string(trimmed)
        && let Ok(value) = serde_json::from_str::<Value>(&raw)
    {
        return Ok(value);
    }
    Err(json_error.to_string())
}

/// 轻量格式嗅探；特征不明确时返回 `None`（按 JSON 处理）。
fn sniff_input_format(text: &str) -> Option<InputFormat> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('<') {
        return Some(InputFormat::Xml);
    }
    if trimmed.starts_with('?') || trimmed.starts_with('#') {
        return Some(InputFormat::UrlParams);
    }
    if !trimmed.chars().any(char::is_whitespace)
        && (trimmed.contains('=') || trimmed.contains('&'))
        && !trimmed.starts_with('[')
        && !trimmed.starts_with('{')
    {
        return Some(InputFormat::UrlParams);
    }

    // {} 结构符、YAML 文档符、锚点/引用/标签都不进入 Properties / TOML 判定。
    let has_structure = trimmed.contains('{')
        || trimmed.contains('}')
        || trimmed.lines().any(|line| {
            line.trim_start().starts_with("---") || line.trim_start().starts_with("...")
        })
        || has_yaml_anchor_token(trimmed);
    if has_structure {
        return None;
    }

    let normalized = trimmed.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized
        .split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#') && !line.starts_with('!'))
        .collect();
    if lines.is_empty() {
        return None;
    }
    if lines
        .iter()
        .any(|line| line.starts_with("- ") || *line == "-")
    {
        return None;
    }

    let has_table_header = lines.iter().any(|line| is_table_header(line));
    let has_toml_kv = lines.iter().any(|line| has_spaced_eq(line));
    if has_table_header || has_toml_kv {
        let is_toml = lines
            .iter()
            .all(|line| is_table_header(line) || has_unescaped(line, '='));
        return is_toml.then_some(InputFormat::Toml);
    }

    let every_has_separator = lines.iter().all(|line| {
        has_unescaped(line, '=')
            || has_unescaped(line, ':')
            || line.chars().any(|ch| ch == ' ' || ch == '\t')
    });
    if every_has_separator && lines.iter().any(|line| has_unescaped(line, '=')) {
        return Some(InputFormat::Properties);
    }
    None
}

/// `[&*!]\S* `（YAML 锚点/引用/标签）：符号后跟非空白与一个字面空格。
fn has_yaml_anchor_token(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    for (index, ch) in chars.iter().enumerate() {
        if !matches!(ch, '&' | '*' | '!') {
            continue;
        }
        let mut end = index + 1;
        while end < chars.len() && !chars[end].is_whitespace() {
            end += 1;
        }
        if end < chars.len() && chars[end] == ' ' {
            return true;
        }
    }
    false
}

/// 行内是否存在未被反斜杠转义的指定字符。
fn has_unescaped(line: &str, needle: char) -> bool {
    let mut previous = '\0';
    for ch in line.chars() {
        if ch == needle && previous != '\\' {
            return true;
        }
        previous = ch;
    }
    false
}

/// TOML 惯例键值行：`key = value`（`=` 两侧留空）。
fn has_spaced_eq(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    if chars.len() < 3 {
        return false;
    }
    for index in 0..=chars.len() - 3 {
        if chars[index] != ' ' || chars[index + 1] != '=' || chars[index + 2] != ' ' {
            continue;
        }
        if index == 0 {
            return true;
        }
        let previous = chars[index - 1];
        if previous != '\\' && !previous.is_whitespace() {
            return true;
        }
    }
    false
}

/// `[table]` / `[[array of tables]]` 头；表名只允许键字符，避免把 `[1,2,3]` 误判成表头。
fn is_table_header(line: &str) -> bool {
    let inner = line
        .strip_prefix("[[")
        .and_then(|rest| rest.strip_suffix("]]"))
        .or_else(|| {
            line.strip_prefix('[')
                .and_then(|rest| rest.strip_suffix(']'))
        });
    let Some(inner) = inner else {
        return false;
    };
    !inner.is_empty()
        && inner.chars().all(|ch| {
            ch.is_alphanumeric() || matches!(ch, '_' | '-' | '.' | ' ' | '\t' | '"' | '\'')
        })
}

/// XML → JSON：根元素作为键，属性以 `@` 前缀，文本为 `#text`。
fn parse_xml_to_json(input: &str) -> Result<Value, String> {
    let chars: Vec<char> = input
        .strip_prefix('\u{feff}')
        .unwrap_or(input)
        .chars()
        .collect();
    let mut parser = XmlParser { chars, pos: 0 };
    let mut stack: Vec<XmlNode> = Vec::new();
    let mut root: Option<XmlNode> = None;

    while parser.pos < parser.chars.len() {
        if parser.chars[parser.pos] != '<' {
            let text = parser.take_until('<');
            let decoded = decode_xml_entities(&text);
            if let Some(node) = stack.last_mut() {
                node.text.push_str(&decoded);
            }
            continue;
        }
        if parser.starts_with("<!--") {
            parser.pos += "<!--".len();
            parser.skip_until("-->", "XML parse failed: unterminated comment")?;
        } else if parser.starts_with("<![CDATA[") {
            parser.pos += "<![CDATA[".len();
            let data = parser.take_until_str("]]>")?;
            if let Some(node) = stack.last_mut() {
                node.text.push_str(&data);
            }
        } else if parser.starts_with("<?") {
            parser.pos += "<?".len();
            parser.skip_until(
                "?>",
                "XML parse failed: unterminated processing instruction",
            )?;
        } else if parser.starts_with("<!") {
            parser.skip_doctype()?;
        } else if parser.starts_with("</") {
            parser.pos += "</".len();
            let _name = parser.read_name();
            parser.skip_ws();
            if parser.peek() != Some('>') {
                return Err("XML parse failed: malformed closing tag".to_string());
            }
            parser.pos += 1;
            let Some(node) = stack.pop() else {
                return Err("XML parse failed: unmatched closing tag".to_string());
            };
            append_xml_node(&mut stack, &mut root, node)?;
        } else {
            parser.pos += 1;
            let name = parser.read_name();
            if name.is_empty() {
                return Err("XML parse failed: invalid tag".to_string());
            }
            let mut attributes = Vec::new();
            let mut self_closing = false;
            loop {
                parser.skip_ws();
                match parser.peek() {
                    Some('>') => {
                        parser.pos += 1;
                        break;
                    }
                    Some('/') => {
                        if parser.peek_at(1) == Some('>') {
                            parser.pos += 2;
                            self_closing = true;
                            break;
                        }
                        return Err("XML parse failed: malformed tag".to_string());
                    }
                    Some(_) => {
                        let key = parser.read_attr_name();
                        if key.is_empty() {
                            return Err("XML parse failed: malformed attribute".to_string());
                        }
                        parser.skip_ws();
                        if parser.peek() != Some('=') {
                            return Err("XML parse failed: malformed attribute".to_string());
                        }
                        parser.pos += 1;
                        parser.skip_ws();
                        let Some(quote) = parser.peek().filter(|ch| *ch == '"' || *ch == '\'')
                        else {
                            return Err("XML parse failed: malformed attribute".to_string());
                        };
                        parser.pos += 1;
                        let raw = parser.take_until(quote);
                        if parser.peek() != Some(quote) {
                            return Err("XML parse failed: unterminated attribute".to_string());
                        }
                        parser.pos += 1;
                        attributes.push((key, decode_xml_entities(&raw)));
                    }
                    None => return Err("XML parse failed: unterminated tag".to_string()),
                }
            }
            let node = XmlNode {
                name,
                attributes,
                children: Vec::new(),
                text: String::new(),
            };
            if self_closing {
                append_xml_node(&mut stack, &mut root, node)?;
            } else {
                stack.push(node);
            }
        }
    }

    if !stack.is_empty() {
        return Err("XML parse failed: unclosed element".to_string());
    }
    let root = root.ok_or_else(|| "XML parse failed".to_string())?;
    let mut object = serde_json::Map::new();
    object.insert(root.name.clone(), xml_node_to_json(root));
    Ok(Value::Object(object))
}

struct XmlParser {
    chars: Vec<char>,
    pos: usize,
}

impl XmlParser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn starts_with(&self, token: &str) -> bool {
        token
            .chars()
            .enumerate()
            .all(|(index, ch)| self.peek_at(index) == Some(ch))
    }

    fn skip_ws(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.pos += 1;
        }
    }

    fn take_until(&mut self, stop: char) -> String {
        let start = self.pos;
        while self.pos < self.chars.len() && self.chars[self.pos] != stop {
            self.pos += 1;
        }
        self.chars[start..self.pos].iter().collect()
    }

    fn take_until_str(&mut self, stop: &str) -> Result<String, String> {
        let start = self.pos;
        while self.pos < self.chars.len() && !self.starts_with(stop) {
            self.pos += 1;
        }
        if !self.starts_with(stop) {
            return Err("XML parse failed: unterminated CDATA".to_string());
        }
        let content: String = self.chars[start..self.pos].iter().collect();
        self.pos += stop.chars().count();
        Ok(content)
    }

    fn skip_until(&mut self, stop: &str, error: &str) -> Result<(), String> {
        while self.pos < self.chars.len() && !self.starts_with(stop) {
            self.pos += 1;
        }
        if !self.starts_with(stop) {
            return Err(error.to_string());
        }
        self.pos += stop.chars().count();
        Ok(())
    }

    fn skip_doctype(&mut self) -> Result<(), String> {
        let mut depth = 0usize;
        while let Some(ch) = self.peek() {
            self.pos += 1;
            match ch {
                '[' => depth += 1,
                ']' => depth = depth.saturating_sub(1),
                '>' if depth == 0 => return Ok(()),
                _ => {}
            }
        }
        Err("XML parse failed: unterminated declaration".to_string())
    }

    fn read_name(&mut self) -> String {
        let start = self.pos;
        while self
            .peek()
            .is_some_and(|ch| !ch.is_whitespace() && !matches!(ch, '/' | '>' | '='))
        {
            self.pos += 1;
        }
        self.chars[start..self.pos].iter().collect()
    }

    fn read_attr_name(&mut self) -> String {
        self.read_name()
    }
}

fn decode_xml_entities(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut output = String::with_capacity(text.len());
    let mut index = 0usize;
    while index < chars.len() {
        if chars[index] != '&' {
            output.push(chars[index]);
            index += 1;
            continue;
        }
        let Some(offset) = chars[index + 1..].iter().position(|ch| *ch == ';') else {
            output.push('&');
            index += 1;
            continue;
        };
        let end = index + 1 + offset;
        let name: String = chars[index + 1..end].iter().collect();
        if name.is_empty()
            || name
                .chars()
                .any(|ch| ch.is_whitespace() || ch == '&' || ch == '<')
        {
            output.push('&');
            index += 1;
            continue;
        }
        output.push_str(&resolve_xml_reference(&name));
        index = end + 1;
    }
    output
}

struct XmlNode {
    name: String,
    attributes: Vec<(String, String)>,
    children: Vec<Self>,
    text: String,
}

fn append_xml_node(
    stack: &mut [XmlNode],
    root: &mut Option<XmlNode>,
    node: XmlNode,
) -> Result<(), String> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
        return Ok(());
    }
    if root.is_some() {
        return Err("XML parse failed: multiple root elements".to_string());
    }
    *root = Some(node);
    Ok(())
}

fn resolve_xml_reference(name: &str) -> String {
    if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
        return u32::from_str_radix(hex, 16)
            .ok()
            .and_then(char::from_u32)
            .map_or_else(|| format!("&{name};"), String::from);
    }
    if let Some(decimal) = name.strip_prefix('#') {
        return decimal
            .parse::<u32>()
            .ok()
            .and_then(char::from_u32)
            .map_or_else(|| format!("&{name};"), String::from);
    }
    match name {
        "amp" => String::from("&"),
        "lt" => String::from("<"),
        "gt" => String::from(">"),
        "quot" => String::from("\""),
        "apos" => String::from("'"),
        _ => format!("&{name};"),
    }
}

fn xml_node_to_json(node: XmlNode) -> Value {
    let text = node.text.trim().to_string();
    let mut object = serde_json::Map::new();
    for (key, value) in node.attributes {
        object.insert(format!("@{key}"), Value::String(value));
    }
    if node.children.is_empty() {
        if object.is_empty() {
            return Value::String(text);
        }
        if !text.is_empty() {
            object.insert("#text".to_string(), Value::String(text));
        }
        return Value::Object(object);
    }
    for child in node.children {
        let name = child.name.clone();
        let converted = xml_node_to_json(child);
        match object.get_mut(&name) {
            None => {
                object.insert(name, converted);
            }
            Some(Value::Array(items)) => items.push(converted),
            Some(existing) => {
                let first = std::mem::replace(existing, Value::Null);
                *existing = Value::Array(vec![first, converted]);
            }
        }
    }
    if !text.is_empty() {
        object.insert("#text".to_string(), Value::String(text));
    }
    Value::Object(object)
}

/// YAML → JSON；多文档按数组返回，空文档为 null。
fn parse_yaml(input: &str) -> Result<Value, String> {
    let mut documents = Vec::new();
    for document in serde_yaml::Deserializer::from_str(input) {
        let value = serde_yaml::Value::deserialize(document).map_err(|error| error.to_string())?;
        documents.push(yaml_to_json(value)?);
    }
    if documents.len() <= 1 {
        Ok(documents.pop().unwrap_or(Value::Null))
    } else {
        Ok(Value::Array(documents))
    }
}

#[allow(clippy::option_if_let_else)] // 先 i64 再 u64 再 f64 的保真顺序比链式 map_or_else 更直观
fn yaml_to_json(value: serde_yaml::Value) -> Result<Value, String> {
    Ok(match value {
        serde_yaml::Value::Null => Value::Null,
        serde_yaml::Value::Bool(value) => Value::Bool(value),
        serde_yaml::Value::Number(number) => {
            if let Some(value) = number.as_i64() {
                Value::Number(value.into())
            } else if let Some(value) = number.as_u64() {
                Value::Number(value.into())
            } else {
                number
                    .as_f64()
                    .and_then(serde_json::Number::from_f64)
                    .map_or(Value::Null, Value::Number)
            }
        }
        serde_yaml::Value::String(value) => Value::String(value),
        serde_yaml::Value::Sequence(items) => Value::Array(
            items
                .into_iter()
                .map(yaml_to_json)
                .collect::<Result<Vec<_>, _>>()?,
        ),
        serde_yaml::Value::Mapping(mapping) => {
            let mut object = serde_json::Map::new();
            for (key, value) in mapping {
                object.insert(yaml_key_to_string(key)?, yaml_to_json(value)?);
            }
            Value::Object(object)
        }
        serde_yaml::Value::Tagged(tagged) => yaml_to_json(tagged.value)?,
    })
}

fn yaml_key_to_string(value: serde_yaml::Value) -> Result<String, String> {
    Ok(match value {
        serde_yaml::Value::String(value) => value,
        serde_yaml::Value::Bool(value) => value.to_string(),
        serde_yaml::Value::Number(value) => value.to_string(),
        serde_yaml::Value::Null => "null".to_string(),
        other => serde_yaml::to_string(&other)
            .map_err(|error| error.to_string())?
            .trim()
            .to_string(),
    })
}

/// TOML → JSON；日期时间按 RFC 3339 字符串输出。
fn parse_toml_to_json(input: &str) -> Result<Value, String> {
    let value: toml::Value = toml::from_str(input).map_err(|error| error.to_string())?;
    Ok(toml_to_json(&value))
}

fn toml_to_json(value: &toml::Value) -> Value {
    match value {
        toml::Value::String(value) => Value::String(value.clone()),
        toml::Value::Integer(value) => Value::Number((*value).into()),
        toml::Value::Float(value) => {
            serde_json::Number::from_f64(*value).map_or(Value::Null, Value::Number)
        }
        toml::Value::Boolean(value) => Value::Bool(*value),
        toml::Value::Datetime(value) => Value::String(value.to_string()),
        toml::Value::Array(items) => Value::Array(items.iter().map(toml_to_json).collect()),
        toml::Value::Table(table) => Value::Object(
            table
                .iter()
                .map(|(key, value)| (key.clone(), toml_to_json(value)))
                .collect(),
        ),
    }
}

/// JSON5 → JSON 的轻量递归下降解析器（非 eval）。
pub(super) fn parse_json5(input: &str) -> Result<Value, String> {
    let mut parser = Json5Parser {
        chars: input.chars().collect(),
        pos: 0,
    };
    let value = parser.parse_value()?;
    parser.skip_whitespace()?;
    if parser.pos < parser.chars.len() {
        return Err(format!(
            "JSON5: unexpected trailing content at offset {}",
            parser.pos
        ));
    }
    Ok(value)
}

struct Json5Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Json5Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        Some(ch)
    }

    fn skip_whitespace(&mut self) -> Result<(), String> {
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\n' | '\r') => self.pos += 1,
                Some('/') if self.peek_at(1) == Some('/') => {
                    self.pos += 2;
                    while let Some(ch) = self.bump() {
                        if ch == '\n' {
                            break;
                        }
                    }
                }
                Some('/') if self.peek_at(1) == Some('*') => {
                    self.pos += 2;
                    let mut closed = false;
                    while let Some(ch) = self.bump() {
                        if ch == '*' && self.peek() == Some('/') {
                            self.pos += 1;
                            closed = true;
                            break;
                        }
                    }
                    if !closed {
                        return Err("JSON5: unterminated comment".to_string());
                    }
                }
                _ => return Ok(()),
            }
        }
    }

    fn parse_value(&mut self) -> Result<Value, String> {
        self.skip_whitespace()?;
        let Some(ch) = self.peek() else {
            return Err("JSON5: unexpected end of input".to_string());
        };
        match ch {
            '"' | '\'' => Ok(Value::String(self.parse_string(ch)?)),
            '[' => self.parse_array(),
            '{' => self.parse_object(),
            _ => self.parse_literal_or_number(),
        }
    }

    fn parse_string(&mut self, quote: char) -> Result<String, String> {
        self.pos += 1;
        let mut output = String::new();
        while let Some(ch) = self.bump() {
            if ch == quote {
                return Ok(output);
            }
            if ch == '\n' {
                output.push('\n');
                continue;
            }
            if ch != '\\' {
                output.push(ch);
                continue;
            }
            let Some(escaped) = self.bump() else {
                return Err("JSON5: unterminated escape".to_string());
            };
            match escaped {
                'n' | '\n' => output.push('\n'),
                't' => output.push('\t'),
                'r' => output.push('\r'),
                'b' => output.push('\u{0008}'),
                'f' => output.push('\u{000C}'),
                'v' => output.push('\u{000B}'),
                '0' => output.push('\0'),
                '\r' => {
                    if self.peek() == Some('\n') {
                        self.pos += 1;
                    }
                    output.push('\r');
                }
                'x' => {
                    let code = self.parse_hex(2)?;
                    output.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                }
                'u' => output.push(self.parse_unicode_escape()?),
                other => output.push(other),
            }
        }
        Err("JSON5: unterminated string".to_string())
    }

    fn parse_hex(&mut self, digits: usize) -> Result<u32, String> {
        let mut value = 0u32;
        for _ in 0..digits {
            let Some(ch) = self.bump() else {
                return Err("JSON5: invalid hex escape".to_string());
            };
            let Some(digit) = ch.to_digit(16) else {
                return Err("JSON5: invalid hex escape".to_string());
            };
            value = value * 16 + digit;
        }
        Ok(value)
    }

    fn parse_unicode_escape(&mut self) -> Result<char, String> {
        if self.peek() == Some('{') {
            self.pos += 1;
            let mut value = 0u32;
            let mut digits = 0usize;
            while let Some(ch) = self.bump() {
                if ch == '}' {
                    if digits == 0 {
                        return Err("JSON5: invalid \\u{...} escape".to_string());
                    }
                    return char::from_u32(value)
                        .ok_or_else(|| "JSON5: invalid code point".to_string());
                }
                let Some(digit) = ch.to_digit(16) else {
                    return Err("JSON5: invalid \\u{...} escape".to_string());
                };
                value = value.saturating_mul(16).saturating_add(digit);
                digits += 1;
            }
            return Err("JSON5: invalid \\u{...} escape".to_string());
        }
        let first = self.parse_hex(4)?;
        // 代理对：\uD83D\uDE00 → 单个码点。
        if (0xD800..=0xDBFF).contains(&first)
            && self.peek() == Some('\\')
            && self.peek_at(1) == Some('u')
        {
            let saved = self.pos;
            self.pos += 2;
            if let Ok(second) = self.parse_hex(4)
                && (0xDC00..=0xDFFF).contains(&second)
            {
                let code = 0x1_0000 + ((first - 0xD800) << 10) + (second - 0xDC00);
                return char::from_u32(code)
                    .ok_or_else(|| "JSON5: invalid surrogate pair".to_string());
            }
            self.pos = saved;
        }
        char::from_u32(first).ok_or_else(|| "JSON5: invalid \\u escape".to_string())
    }

    fn parse_array(&mut self) -> Result<Value, String> {
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_whitespace()?;
        if self.peek() == Some(']') {
            self.pos += 1;
            return Ok(Value::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_whitespace()?;
            match self.peek() {
                Some(',') => {
                    self.pos += 1;
                    self.skip_whitespace()?;
                    if self.peek() == Some(']') {
                        self.pos += 1;
                        return Ok(Value::Array(items));
                    }
                }
                Some(']') => {
                    self.pos += 1;
                    return Ok(Value::Array(items));
                }
                _ => return Err("JSON5: invalid array".to_string()),
            }
        }
    }

    fn parse_object(&mut self) -> Result<Value, String> {
        self.pos += 1;
        let mut object = serde_json::Map::new();
        self.skip_whitespace()?;
        if self.peek() == Some('}') {
            self.pos += 1;
            return Ok(Value::Object(object));
        }
        loop {
            self.skip_whitespace()?;
            let key = match self.peek() {
                Some(quote @ ('"' | '\'')) => self.parse_string(quote)?,
                Some(ch) if is_json5_id_start(ch) => {
                    let start = self.pos;
                    self.pos += 1;
                    while self.peek().is_some_and(is_json5_id_continue) {
                        self.pos += 1;
                    }
                    self.chars[start..self.pos].iter().collect()
                }
                _ => return Err("JSON5: invalid object key".to_string()),
            };
            self.skip_whitespace()?;
            if self.bump() != Some(':') {
                return Err("JSON5: expected ':'".to_string());
            }
            object.insert(key, self.parse_value()?);
            self.skip_whitespace()?;
            match self.peek() {
                Some(',') => {
                    self.pos += 1;
                    self.skip_whitespace()?;
                    if self.peek() == Some('}') {
                        self.pos += 1;
                        return Ok(Value::Object(object));
                    }
                }
                Some('}') => {
                    self.pos += 1;
                    return Ok(Value::Object(object));
                }
                _ => return Err("JSON5: invalid object".to_string()),
            }
        }
    }

    /// 零分配判断当前位置是否以 ASCII 字面量开头（避免为每个字面量复制余下全文）。
    fn starts_with_ascii(&self, token: &str) -> bool {
        let bytes = token.as_bytes();
        let Some(slice) = self.chars.get(self.pos..self.pos + bytes.len()) else {
            return false;
        };
        slice
            .iter()
            .zip(bytes)
            .all(|(ch, byte)| *ch == char::from(*byte))
    }

    fn parse_literal_or_number(&mut self) -> Result<Value, String> {
        for (token, value) in [
            ("Infinity", Value::Null),
            ("NaN", Value::Null),
            ("-Infinity", Value::Null),
            ("-NaN", Value::Null),
            ("true", Value::Bool(true)),
            ("false", Value::Bool(false)),
            ("null", Value::Null),
        ] {
            if self.starts_with_ascii(token) {
                self.pos += token.len();
                return Ok(value);
            }
        }
        self.parse_number()
    }

    #[allow(clippy::cast_precision_loss)] // 超出 i64 的十六进制字面量按 JS Number 语义降精度
    fn parse_number(&mut self) -> Result<Value, String> {
        let start = self.pos;
        if matches!(self.peek(), Some('+' | '-')) {
            self.pos += 1;
        }
        let mut is_hex = false;
        if self.peek() == Some('0') && matches!(self.peek_at(1), Some('x' | 'X')) {
            is_hex = true;
            self.pos += 2;
            let digits_start = self.pos;
            while self.peek().is_some_and(|ch| ch.is_ascii_hexdigit()) {
                self.pos += 1;
            }
            if self.pos == digits_start {
                self.pos = start;
                return Err("JSON5: invalid number".to_string());
            }
        } else {
            let mut has_digits = false;
            while self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                self.pos += 1;
                has_digits = true;
            }
            if self.peek() == Some('.') {
                self.pos += 1;
                while self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                    self.pos += 1;
                    has_digits = true;
                }
            }
            if !has_digits {
                self.pos = start;
                return Err("JSON5: invalid number".to_string());
            }
            if matches!(self.peek(), Some('e' | 'E')) {
                let exponent_start = self.pos;
                self.pos += 1;
                if matches!(self.peek(), Some('+' | '-')) {
                    self.pos += 1;
                }
                let digits_start = self.pos;
                while self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                    self.pos += 1;
                }
                if self.pos == digits_start {
                    self.pos = exponent_start;
                    return Err("JSON5: invalid number".to_string());
                }
            }
        }
        if self.peek().is_some_and(is_json5_id_continue) {
            return Err("JSON5: invalid number".to_string());
        }
        let token: String = self.chars[start..self.pos].iter().collect();
        if is_hex {
            let unsigned = token
                .strip_prefix('-')
                .or_else(|| token.strip_prefix('+'))
                .unwrap_or(&token);
            let digits = unsigned
                .strip_prefix("0x")
                .or_else(|| unsigned.strip_prefix("0X"))
                .unwrap_or(unsigned);
            let magnitude = u64::from_str_radix(digits, 16).map_err(|error| error.to_string())?;
            if let Ok(magnitude) = i64::try_from(magnitude) {
                let value = if token.starts_with('-') {
                    -magnitude
                } else {
                    magnitude
                };
                return Ok(Value::Number(value.into()));
            }
            let value = if token.starts_with('-') {
                -(magnitude as f64)
            } else {
                magnitude as f64
            };
            return Ok(serde_json::Number::from_f64(value).map_or(Value::Null, Value::Number));
        }
        let integer = !token.contains('.') && !token.contains('e') && !token.contains('E');
        if integer && let Ok(value) = token.parse::<i64>() {
            return Ok(Value::Number(value.into()));
        }
        let value = token.parse::<f64>().map_err(|error| error.to_string())?;
        Ok(serde_json::Number::from_f64(value).map_or(Value::Null, Value::Number))
    }
}

const fn is_json5_id_start(ch: char) -> bool {
    let code = ch as u32;
    matches!(
        code,
        0x41..=0x5A
            | 0x61..=0x7A
            | 0x24
            | 0x5F
            | 0xC0..=0x2FF
            | 0x370..=0x1FFF
            | 0x3040..=0xD7FF
            | 0xF900..=0xFDCF
            | 0xFDF0..=0xFFFD
    )
}

const fn is_json5_id_continue(ch: char) -> bool {
    let code = ch as u32;
    matches!(code, 0x30..=0x39 | 0x300..=0x36F | 0x203F..=0x2040) || is_json5_id_start(ch)
}

/// Properties → JSON：`=` / `:` / 空白分隔，支持续行、转义与点号嵌套。
fn parse_properties_to_json(input: &str) -> Result<Value, String> {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let physical: Vec<&str> = normalized.split('\n').collect();
    let mut entries: Vec<(String, String)> = Vec::new();
    let mut index = 0usize;
    while index < physical.len() {
        let mut raw = physical[index].to_string();
        index += 1;
        while has_line_continuation(&raw) && index < physical.len() {
            raw.pop();
            raw.push_str(physical[index].trim_start_matches([' ', '\t']));
            index += 1;
        }
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        let Some((key, value)) = split_property_entry(line) else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        entries.push((key.to_string(), unescape_properties(value.trim())));
    }
    if entries.is_empty() {
        return Err("properties: no entries found".to_string());
    }
    let mut result = serde_json::Map::new();
    for (key, value) in entries {
        let path = split_properties_path(&key);
        insert_nested_property(&mut result, &path, Value::String(value));
    }
    Ok(Value::Object(result))
}

fn has_line_continuation(line: &str) -> bool {
    if !line.ends_with('\\') {
        return false;
    }
    let mut chars = line.chars().rev();
    chars.next();
    chars.next().is_none_or(|previous| previous != '\\')
}

fn split_property_entry(line: &str) -> Option<(&str, &str)> {
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    for (position, (byte, ch)) in chars.iter().enumerate() {
        if (*ch == '=' || *ch == ':') && (position == 0 || chars[position - 1].1 != '\\') {
            let separator = *byte + ch.len_utf8();
            return Some((&line[..*byte], &line[separator..]));
        }
    }
    for (position, (byte, ch)) in chars.iter().enumerate() {
        if (*ch == ' ' || *ch == '\t') && (position == 0 || chars[position - 1].1 != '\\') {
            let mut end = *byte;
            while end < line.len() && line.as_bytes()[end].is_ascii_whitespace() {
                end += 1;
            }
            return Some((&line[..*byte], &line[end..]));
        }
    }
    None
}

fn unescape_properties(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut output = String::new();
    let mut index = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch != '\\' || index + 1 >= chars.len() {
            output.push(ch);
            index += 1;
            continue;
        }
        let next = chars[index + 1];
        index += 2;
        match next {
            'n' => output.push('\n'),
            't' => output.push('\t'),
            'r' => output.push('\r'),
            'f' => output.push('\u{000C}'),
            'u' => {
                if index + 4 <= chars.len() {
                    let hex: String = chars[index..index + 4].iter().collect();
                    if let Ok(code) = u32::from_str_radix(&hex, 16) {
                        output.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                        index += 4;
                        continue;
                    }
                }
                output.push(next);
            }
            other => output.push(other),
        }
    }
    output
}

fn split_properties_path(key: &str) -> Vec<String> {
    let chars: Vec<char> = key.chars().collect();
    let mut segments = Vec::new();
    let mut current = String::new();
    let mut index = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch == '\\' && index + 1 < chars.len() {
            let pair: String = chars[index..index + 2].iter().collect();
            current.push_str(&unescape_properties(&pair));
            index += 2;
            continue;
        }
        if ch == '.' {
            segments.push(std::mem::take(&mut current));
            index += 1;
            continue;
        }
        current.push(ch);
        index += 1;
    }
    segments.push(current);
    segments
}

/// URL 查询串 → JSON；同名键变数组，点号键还原嵌套对象。
fn parse_url_params_to_json(input: &str) -> Result<Value, String> {
    let mut query = input.trim();
    if let Some(hash) = query.find('#') {
        query = &query[..hash];
    }
    if let Some(question) = query.find('?') {
        query = &query[question + 1..];
    }
    if query.is_empty() {
        return Err("urlparams: no query string found".to_string());
    }

    let mut result = serde_json::Map::new();
    let mut count = 0usize;
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (raw_key, raw_value) = pair.split_once('=').unwrap_or((pair, ""));
        let key = decode_url_component(raw_key);
        if key.is_empty() {
            continue;
        }
        count += 1;
        let value = decode_url_component(raw_value);
        let path: Vec<String> = key.split('.').map(ToString::to_string).collect();
        insert_nested_value(&mut result, &path, Value::String(value), true);
    }
    if count == 0 {
        return Err("urlparams: no query parameters found".to_string());
    }
    Ok(Value::Object(result))
}

fn decode_url_component(value: &str) -> String {
    let mut bytes = Vec::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch == '+' {
            bytes.push(b' ');
            continue;
        }
        if ch != '%' {
            let mut buffer = [0u8; 4];
            bytes.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
            continue;
        }
        let Some(high) = chars.next().and_then(|ch| ch.to_digit(16)) else {
            return value.to_string();
        };
        let Some(low) = chars.next().and_then(|ch| ch.to_digit(16)) else {
            return value.to_string();
        };
        let byte = u8::try_from(high * 16 + low).unwrap_or(0);
        bytes.push(byte);
    }
    String::from_utf8(bytes).unwrap_or_else(|_| value.to_string())
}

fn insert_nested_value(
    root: &mut serde_json::Map<String, Value>,
    path: &[String],
    value: Value,
    merge_arrays: bool,
) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let mut node = root;
    for segment in parents {
        let next = node
            .entry(segment.clone())
            .or_insert_with(|| Value::Object(serde_json::Map::new()));
        if !next.is_object() {
            *next = Value::Object(serde_json::Map::new());
        }
        let Value::Object(map) = next else {
            return;
        };
        node = map;
    }
    match node.get_mut(last) {
        None => {
            node.insert(last.clone(), value);
        }
        Some(Value::Array(items)) if merge_arrays => items.push(value),
        Some(existing) if merge_arrays => {
            let first = std::mem::replace(existing, Value::Null);
            *existing = Value::Array(vec![first, value]);
        }
        Some(existing) => {
            *existing = value;
        }
    }
}

fn insert_nested_property(
    root: &mut serde_json::Map<String, Value>,
    path: &[String],
    value: Value,
) {
    insert_nested_value(root, path, value, false);
}
