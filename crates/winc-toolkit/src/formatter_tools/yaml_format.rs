//! YAML 块级格式化：保留锚点/别名、标量引号与块标量样式、流式集合、指令与文档标记。
//!
//! qraft 用 `yaml` 包的 Document 级往返保留上述结构；这里用一个小型块/流解析器还原
//! 同一语义，序列化时按 2/4 空格缩进重排，并沿用 [`super::reattach_yaml_comments`] 重挂注释。
//! 无法结构化的合法 YAML（显式键 `?` 等）回退到值级序列化。

use super::{
    indent_yaml_four_spaces, indent_yaml_sequences, reattach_yaml_comments, sort_yaml_value,
    yaml_flow,
};

/// 格式化 YAML；`indent` 与 qraft 选项下标一致：0=2 空格，1=4 空格，2=精简。
///
/// # Errors
///
/// YAML 语法非法时返回带 `L行:列` 的错误。
pub(super) fn format_yaml(indent: usize, sort_keys: bool, input: &str) -> Result<String, String> {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    if normalized.trim().is_empty() {
        return Ok(String::new());
    }
    let lines: Vec<&str> = normalized.split('\n').collect();
    let docs = split_documents(&lines);
    if indent == 2 {
        let mut bodies = Vec::new();
        for doc in &docs {
            if doc.lines.iter().all(|line| line.trim().is_empty()) {
                continue;
            }
            let text = doc.lines.join("\n");
            let value = serde_yaml::from_str::<serde_yaml::Value>(&text)
                .map_err(|error| offset_yaml_error(error, doc.content_line.saturating_sub(1)))?;
            let value = if sort_keys {
                sort_yaml_value(&value)
            } else {
                value
            };
            bodies.push(yaml_flow(&value));
        }
        if bodies.is_empty() {
            return Ok(String::new());
        }
        return Ok(format!("{}\n", bodies.join("\n---\n")));
    }
    let step = if indent == 1 { 4 } else { 2 };
    let mut rendered_docs = Vec::new();
    for doc in &docs {
        let has_content = doc
            .lines
            .iter()
            .any(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'));
        if !has_content && doc.directives.is_empty() {
            let text = doc.lines.join("\n");
            let text = text.trim_end();
            if !text.trim().is_empty() {
                rendered_docs.push(RenderedDoc {
                    directives: Vec::new(),
                    explicit_start: doc.explicit_start,
                    explicit_end: doc.explicit_end,
                    body: text.to_owned(),
                });
            }
            continue;
        }
        let content = doc.lines.join("\n");
        let value = serde_yaml::from_str::<serde_yaml::Value>(&content)
            .map_err(|error| offset_yaml_error(error, doc.content_line.saturating_sub(1)))?;
        let body = match Parser::new(&doc.lines).and_then(|mut parser| parser.parse()) {
            Ok(mut tree) => {
                if sort_keys {
                    sort_node(&mut tree);
                }
                let rendered = render_document(&tree, step);
                reattach_yaml_comments(&content, rendered.trim_end())
                    .trim_end()
                    .to_owned()
            }
            Err(_) => {
                let value = if sort_keys {
                    sort_yaml_value(&value)
                } else {
                    value
                };
                let mut text = serde_yaml::to_string(&value)
                    .map_err(|error| format!("YAML format failed: {error}"))?;
                text = indent_yaml_sequences(&text);
                if indent == 1 {
                    text = indent_yaml_four_spaces(&text);
                }
                reattach_yaml_comments(&content, text.trim_end())
                    .trim_end()
                    .to_owned()
            }
        };
        rendered_docs.push(RenderedDoc {
            directives: doc
                .directives
                .iter()
                .map(|directive| (*directive).to_owned())
                .collect(),
            explicit_start: doc.explicit_start || !doc.directives.is_empty(),
            explicit_end: doc.explicit_end,
            body,
        });
    }
    let mut out_lines: Vec<String> = Vec::new();
    for (index, doc) in rendered_docs.iter().enumerate() {
        if index > 0 || doc.explicit_start || !doc.directives.is_empty() {
            for directive in &doc.directives {
                out_lines.push((*directive).to_owned());
            }
            out_lines.push("---".to_owned());
        }
        let mut body_lines: Vec<&str> = doc.body.lines().collect();
        while body_lines.last().is_some_and(|line| line.is_empty()) {
            body_lines.pop();
        }
        out_lines.extend(body_lines.into_iter().map(str::to_owned));
        if doc.explicit_end {
            out_lines.push("...".to_owned());
        }
    }
    if out_lines.is_empty() {
        return Ok(String::new());
    }
    Ok(format!("{}\n", out_lines.join("\n")))
}

fn offset_yaml_error(error: serde_yaml::Error, offset: usize) -> String {
    match error.location() {
        Some(location) => format!(
            "L{}:{} invalid YAML: {error}",
            location.line() + offset,
            location.column()
        ),
        None => format!("invalid YAML: {error}"),
    }
}

struct RawDoc<'a> {
    directives: Vec<&'a str>,
    explicit_start: bool,
    explicit_end: bool,
    lines: Vec<&'a str>,
    content_line: usize,
}

struct RenderedDoc {
    directives: Vec<String>,
    explicit_start: bool,
    explicit_end: bool,
    body: String,
}

fn new_doc<'a>(content_line: usize) -> RawDoc<'a> {
    RawDoc {
        directives: Vec::new(),
        explicit_start: false,
        explicit_end: false,
        lines: Vec::new(),
        content_line,
    }
}

fn is_marker(line: &str, marker: &str) -> bool {
    if !line.starts_with(marker) {
        return false;
    }
    line[marker.len()..]
        .chars()
        .next()
        .is_none_or(|ch| ch == ' ' || ch == '\t' || ch == '#')
}

fn has_lines(doc: &RawDoc<'_>) -> bool {
    doc.lines.iter().any(|line| !line.trim().is_empty())
}

fn split_documents<'a>(lines: &[&'a str]) -> Vec<RawDoc<'a>> {
    let mut docs: Vec<RawDoc<'a>> = Vec::new();
    let mut current: RawDoc<'a> = new_doc(1);
    let mut line_no = 1_usize;
    for &line in lines {
        let at_root = !line.starts_with(' ') && !line.starts_with('\t');
        let trimmed = line.trim();
        if at_root && is_marker(line, "---") {
            let rest = line[3..].trim();
            if rest.is_empty() || rest.starts_with('#') {
                if has_lines(&current) {
                    docs.push(std::mem::replace(&mut current, new_doc(line_no + 1)));
                } else {
                    let directives = std::mem::take(&mut current.directives);
                    current = new_doc(line_no + 1);
                    current.directives = directives;
                }
                current.explicit_start = true;
                line_no += 1;
                continue;
            }
        }
        if at_root && is_marker(line, "...") {
            let rest = line[3..].trim();
            if rest.is_empty() || rest.starts_with('#') {
                current.explicit_end = true;
                if has_lines(&current) || current.explicit_start || !current.directives.is_empty() {
                    docs.push(std::mem::replace(&mut current, new_doc(line_no + 1)));
                }
                line_no += 1;
                continue;
            }
        }
        if at_root
            && trimmed.starts_with('%')
            && current.lines.iter().all(|line| line.trim().is_empty())
        {
            current.directives.push(trimmed);
            line_no += 1;
            continue;
        }
        if current.lines.is_empty() {
            current.content_line = line_no;
        }
        current.lines.push(line);
        line_no += 1;
    }
    if has_lines(&current)
        || current.explicit_start
        || current.explicit_end
        || !current.directives.is_empty()
    {
        docs.push(current);
    }
    docs
}

// ============================================================
// 语法树
// ============================================================

#[derive(Debug, Clone)]
enum ScalarStyle {
    Plain,
    Single,
    Double,
    Block {
        indicator: char,
        suffix: String,
        lines: Vec<String>,
    },
}

#[derive(Debug, Clone)]
struct Scalar {
    style: ScalarStyle,
    value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    Block,
    Flow,
}

#[derive(Debug, Clone)]
struct Node {
    props: Vec<String>,
    kind: Kind,
}

#[derive(Debug, Clone)]
enum Kind {
    Null,
    Scalar(Scalar),
    Alias(String),
    Seq(Style, Vec<Node>),
    Map(Style, Vec<(Node, Node)>),
}

impl Node {
    fn new(kind: Kind) -> Self {
        Self {
            props: Vec::new(),
            kind,
        }
    }
}

fn sort_key(node: &Node) -> String {
    match &node.kind {
        Kind::Scalar(scalar) => scalar.value.clone(),
        _ => String::new(),
    }
}

fn compare_keys(left: &str, right: &str) -> std::cmp::Ordering {
    left.to_lowercase()
        .cmp(&right.to_lowercase())
        .then_with(|| left.cmp(right))
}

fn sort_node(node: &mut Node) {
    match &mut node.kind {
        Kind::Map(_, entries) => {
            for (_, value) in entries.iter_mut() {
                sort_node(value);
            }
            entries
                .sort_by(|(left, _), (right, _)| compare_keys(&sort_key(left), &sort_key(right)));
        }
        Kind::Seq(_, items) => {
            for item in items {
                sort_node(item);
            }
        }
        _ => {}
    }
}

// ============================================================
// 解析
// ============================================================

fn indent_of(line: &str) -> usize {
    line.chars().take_while(|ch| *ch == ' ').count()
}

fn content_of(line: &str) -> &str {
    line[indent_of(line)..].trim_end()
}

fn strip_comment(text: &str) -> &str {
    let bytes = text.as_bytes();
    let mut single = false;
    let mut double = false;
    let mut escaped = false;
    let mut previous_ws = true;
    let mut index = 0;
    while index < bytes.len() {
        let ch = bytes[index] as char;
        if double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                double = false;
            }
        } else if single {
            if ch == '\'' {
                if bytes.get(index + 1) == Some(&b'\'') {
                    index += 2;
                    previous_ws = false;
                    continue;
                }
                single = false;
            }
        } else {
            match ch {
                '"' => double = true,
                '\'' => single = true,
                '#' if previous_ws => return text[..index].trim_end(),
                _ => {}
            }
        }
        previous_ws = ch.is_whitespace();
        index += 1;
    }
    text.trim_end()
}

fn is_seq_start(content: &str) -> bool {
    content == "-" || content.starts_with("- ")
}

fn split_mapping(content: &str) -> Option<(String, String)> {
    if content.starts_with("? ") || content == "?" {
        return None;
    }
    let bytes = content.as_bytes();
    let mut single = false;
    let mut double = false;
    let mut escaped = false;
    let mut depth = 0_usize;
    let mut index = 0;
    while index < bytes.len() {
        let ch = bytes[index] as char;
        if double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                double = false;
            }
        } else if single {
            if ch == '\'' {
                if bytes.get(index + 1) == Some(&b'\'') {
                    index += 2;
                    continue;
                }
                single = false;
            }
        } else {
            match ch {
                '"' => double = true,
                '\'' => single = true,
                '[' | '{' => depth += 1,
                ']' | '}' => depth = depth.saturating_sub(1),
                ':' if depth == 0 => {
                    let next = bytes.get(index + 1).copied();
                    if next.is_none_or(|byte| byte.is_ascii_whitespace()) {
                        let key = content[..index].trim();
                        if key.is_empty() {
                            return None;
                        }
                        let value = content[index + 1..].trim_start();
                        return Some((key.to_owned(), value.to_owned()));
                    }
                }
                _ => {}
            }
        }
        index += 1;
    }
    None
}

fn split_props(text: &str) -> (Vec<String>, &str) {
    let mut props = Vec::new();
    let mut rest = text.trim_start();
    while let Some(first) = rest.chars().next() {
        if first != '&' && first != '!' {
            break;
        }
        let mut end = rest.len();
        if first == '!' && rest.starts_with("!<") {
            if let Some(close) = rest.find('>') {
                end = close + 1;
            }
        } else {
            for (index, ch) in rest.char_indices() {
                if index > 0 && ch.is_whitespace() {
                    end = index;
                    break;
                }
            }
        }
        props.push(rest[..end].to_owned());
        rest = rest[end..].trim_start();
    }
    (props, rest)
}

fn flow_balanced(text: &str) -> bool {
    let mut single = false;
    let mut double = false;
    let mut escaped = false;
    let mut depth = 0_i32;
    for ch in text.chars() {
        if double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                double = false;
            }
        } else if single {
            if ch == '\'' {
                single = false;
            }
        } else {
            match ch {
                '"' => double = true,
                '\'' => single = true,
                '[' | '{' => depth += 1,
                ']' | '}' => depth -= 1,
                _ => {}
            }
        }
    }
    depth <= 0 && !single && !double
}

fn find_quote_end(text: &str, quote: char) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut index = 1;
    if quote == '"' {
        let mut escaped = false;
        while index < bytes.len() {
            let ch = bytes[index] as char;
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                return Some(index + 1);
            }
            index += 1;
        }
        None
    } else {
        while index < bytes.len() {
            if bytes[index] == b'\'' {
                if bytes.get(index + 1) == Some(&b'\'') {
                    index += 2;
                    continue;
                }
                return Some(index + 1);
            }
            index += 1;
        }
        None
    }
}

fn decode_single(raw: &str) -> String {
    raw.replace("''", "'")
}

fn decode_double(raw: &str) -> String {
    let mut out = String::new();
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        let Some(next) = chars.next() else {
            out.push('\\');
            break;
        };
        match next {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            '0' => out.push('\0'),
            'a' => out.push('\u{7}'),
            'b' => out.push('\u{8}'),
            'e' => out.push('\u{1b}'),
            'f' => out.push('\u{c}'),
            'v' => out.push('\u{b}'),
            '"' => out.push('"'),
            '/' => out.push('/'),
            '\\' => out.push('\\'),
            ' ' => out.push(' '),
            'N' => out.push('\u{85}'),
            '_' => out.push('\u{a0}'),
            'L' => out.push('\u{2028}'),
            'P' => out.push('\u{2029}'),
            'x' => push_hex_escape(&mut out, &mut chars, 2),
            'u' => push_hex_escape(&mut out, &mut chars, 4),
            'U' => push_hex_escape(&mut out, &mut chars, 8),
            other => out.push(other),
        }
    }
    out
}

fn push_hex_escape(
    out: &mut String,
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    digits: usize,
) {
    let mut hex = String::new();
    for _ in 0..digits {
        let Some(ch) = chars.next() else {
            break;
        };
        hex.push(ch);
    }
    if let Ok(code) = u32::from_str_radix(&hex, 16)
        && let Some(ch) = char::from_u32(code)
    {
        out.push(ch);
    } else {
        out.push_str(&hex);
    }
}

fn escape_double(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            ch if ch.is_control() => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", ch as u32);
            }
            ch => out.push(ch),
        }
    }
    out
}

struct FlowParser<'a> {
    chars: Vec<char>,
    pos: usize,
    _marker: std::marker::PhantomData<&'a ()>,
}

impl<'a> FlowParser<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            chars: text.chars().collect(),
            pos: 0,
            _marker: std::marker::PhantomData,
        }
    }

    fn skip_ws(&mut self) {
        while self
            .chars
            .get(self.pos)
            .is_some_and(|ch| ch.is_whitespace())
        {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn parse_root(&mut self) -> Result<Node, String> {
        let node = self.parse_node(false)?;
        self.skip_ws();
        if self.pos != self.chars.len() {
            return Err("trailing flow content".into());
        }
        Ok(node)
    }

    fn parse_node(&mut self, is_key: bool) -> Result<Node, String> {
        self.skip_ws();
        let mut props = Vec::new();
        loop {
            let Some(first) = self.peek() else {
                return Err("unexpected end of flow".into());
            };
            if first != '&' && first != '!' {
                break;
            }
            let start = self.pos;
            if first == '!' && self.chars.get(self.pos + 1) == Some(&'<') {
                while let Some(ch) = self.peek() {
                    self.pos += 1;
                    if ch == '>' {
                        break;
                    }
                }
            } else {
                while let Some(ch) = self.peek() {
                    if ch.is_whitespace() || matches!(ch, ',' | ']' | '}') {
                        break;
                    }
                    if ch == ':' && (is_key || self.flow_colon_ends_value()) {
                        break;
                    }
                    self.pos += 1;
                }
            }
            let token: String = self.chars[start..self.pos].iter().collect();
            if token.len() <= 1 && first == '&' {
                return Err("empty anchor".into());
            }
            props.push(token);
            self.skip_ws();
        }
        let mut node = match self.peek() {
            Some('[') => self.parse_seq()?,
            Some('{') => self.parse_map()?,
            Some('*') => {
                self.pos += 1;
                let start = self.pos;
                while let Some(ch) = self.peek() {
                    if ch.is_whitespace() || matches!(ch, ',' | ']' | '}' | ':') {
                        break;
                    }
                    self.pos += 1;
                }
                if self.pos == start {
                    return Err("empty alias".into());
                }
                Node::new(Kind::Alias(self.chars[start..self.pos].iter().collect()))
            }
            Some(quote @ ('\'' | '"')) => {
                let start = self.pos;
                let mut end = None;
                let mut index = start + 1;
                if quote == '"' {
                    let mut escaped = false;
                    while index < self.chars.len() {
                        let ch = self.chars[index];
                        if escaped {
                            escaped = false;
                        } else if ch == '\\' {
                            escaped = true;
                        } else if ch == '"' {
                            end = Some(index + 1);
                            break;
                        }
                        index += 1;
                    }
                } else {
                    while index < self.chars.len() {
                        if self.chars[index] == '\'' {
                            if self.chars.get(index + 1) == Some(&'\'') {
                                index += 2;
                                continue;
                            }
                            end = Some(index + 1);
                            break;
                        }
                        index += 1;
                    }
                }
                let Some(end) = end else {
                    return Err("unterminated quote".into());
                };
                let raw: String = self.chars[start + 1..end - 1].iter().collect();
                self.pos = end;
                let value = if quote == '"' {
                    decode_double(&raw)
                } else {
                    decode_single(&raw)
                };
                Node::new(Kind::Scalar(Scalar {
                    style: if quote == '"' {
                        ScalarStyle::Double
                    } else {
                        ScalarStyle::Single
                    },
                    value,
                }))
            }
            Some(_) => {
                let start = self.pos;
                while let Some(ch) = self.peek() {
                    if matches!(ch, ',' | ']' | '}') {
                        break;
                    }
                    if ch == ':' {
                        if is_key {
                            break;
                        }
                        let next = self.chars.get(self.pos + 1).copied();
                        if next.is_none_or(|next| {
                            next.is_whitespace() || matches!(next, ',' | ']' | '}')
                        }) {
                            break;
                        }
                    }
                    if ch.is_whitespace() && !is_key && self.looks_like_colon_ahead() {
                        break;
                    }
                    self.pos += 1;
                }
                let text: String = self.chars[start..self.pos].iter().collect();
                let text = text.trim();
                if text.is_empty() {
                    return Err("empty flow scalar".into());
                }
                Node::new(Kind::Scalar(Scalar {
                    style: ScalarStyle::Plain,
                    value: text.to_owned(),
                }))
            }
            None => return Err("unexpected end of flow".into()),
        };
        if !props.is_empty() {
            props.extend(node.props);
            node.props = props;
        }
        Ok(node)
    }

    fn flow_colon_ends_value(&self) -> bool {
        let next = self.chars.get(self.pos + 1).copied();
        next.is_none_or(|next| next.is_whitespace() || matches!(next, ',' | ']' | '}'))
    }

    fn looks_like_colon_ahead(&self) -> bool {
        let mut index = self.pos;
        while self.chars.get(index).is_some_and(|ch| ch.is_whitespace()) {
            index += 1;
        }
        self.chars.get(index) == Some(&':')
    }

    fn parse_seq(&mut self) -> Result<Node, String> {
        self.pos += 1;
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            match self.peek() {
                Some(']') => {
                    self.pos += 1;
                    break;
                }
                None => return Err("unterminated flow sequence".into()),
                _ => {}
            }
            items.push(self.parse_node(false)?);
            self.skip_ws();
            match self.peek() {
                Some(',') => self.pos += 1,
                Some(']') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err("invalid flow sequence".into()),
            }
        }
        Ok(Node::new(Kind::Seq(Style::Flow, items)))
    }

    fn parse_map(&mut self) -> Result<Node, String> {
        self.pos += 1;
        let mut entries = Vec::new();
        loop {
            self.skip_ws();
            match self.peek() {
                Some('}') => {
                    self.pos += 1;
                    break;
                }
                None => return Err("unterminated flow mapping".into()),
                _ => {}
            }
            let key = self.parse_node(true)?;
            self.skip_ws();
            if self.peek() != Some(':') {
                return Err("missing flow mapping colon".into());
            }
            self.pos += 1;
            self.skip_ws();
            let value = if matches!(self.peek(), Some(',' | '}')) {
                Node::new(Kind::Null)
            } else {
                self.parse_node(false)?
            };
            entries.push((key, value));
            self.skip_ws();
            match self.peek() {
                Some(',') => self.pos += 1,
                Some('}') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err("invalid flow mapping".into()),
            }
        }
        Ok(Node::new(Kind::Map(Style::Flow, entries)))
    }
}

fn parse_flow(text: &str) -> Result<Node, String> {
    FlowParser::new(text).parse_root()
}

struct Parser<'a> {
    lines: &'a [&'a str],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(lines: &'a [&'a str]) -> Result<Self, String> {
        Ok(Self { lines, pos: 0 })
    }

    fn skip_ignorable(&mut self) {
        while let Some(line) = self.lines.get(self.pos) {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse(&mut self) -> Result<Node, String> {
        self.skip_ignorable();
        let Some(line) = self.lines.get(self.pos) else {
            return Err("empty document".into());
        };
        let indent = indent_of(line);
        let node = self.parse_block(indent)?;
        self.skip_ignorable();
        if self.pos < self.lines.len() {
            return Err("unparsed YAML content".into());
        }
        Ok(node)
    }

    fn parse_block(&mut self, indent: usize) -> Result<Node, String> {
        let Some(line) = self.lines.get(self.pos) else {
            return Ok(Node::new(Kind::Null));
        };
        if indent_of(line) != indent {
            return Err("unexpected indentation".into());
        }
        let content = strip_comment(content_of(line));
        if is_seq_start(content) {
            self.parse_sequence_entries(indent, None)
        } else if split_mapping(content).is_some() {
            self.parse_mapping_entries(indent, None)
        } else {
            self.pos += 1;
            self.parse_value(content, indent)
        }
    }

    fn parse_mapping_entries(
        &mut self,
        indent: usize,
        first: Option<&str>,
    ) -> Result<Node, String> {
        let mut entries = Vec::new();
        if let Some(first) = first {
            self.parse_mapping_entry(first, indent, &mut entries)?;
        }
        loop {
            self.skip_ignorable();
            let Some(line) = self.lines.get(self.pos) else {
                break;
            };
            let line_indent = indent_of(line);
            if line_indent < indent {
                break;
            }
            if line_indent > indent {
                return Err("unexpected mapping indentation".into());
            }
            let content = strip_comment(content_of(line));
            if is_seq_start(content) {
                break;
            }
            let Some(_) = split_mapping(content) else {
                return Err("expected mapping entry".into());
            };
            let content = content.to_owned();
            self.pos += 1;
            self.parse_mapping_entry(&content, indent, &mut entries)?;
        }
        Ok(Node::new(Kind::Map(Style::Block, entries)))
    }

    fn parse_mapping_entry(
        &mut self,
        content: &str,
        indent: usize,
        entries: &mut Vec<(Node, Node)>,
    ) -> Result<(), String> {
        let Some((key_text, rest)) = split_mapping(content) else {
            return Err("invalid mapping entry".into());
        };
        let key = parse_key(&key_text)?;
        let value = self.parse_value(&rest, indent)?;
        entries.push((key, value));
        Ok(())
    }

    fn parse_sequence_entries(
        &mut self,
        indent: usize,
        first: Option<&str>,
    ) -> Result<Node, String> {
        let mut items = Vec::new();
        if let Some(first) = first {
            self.parse_sequence_item(first, indent, &mut items)?;
        }
        loop {
            self.skip_ignorable();
            let Some(line) = self.lines.get(self.pos) else {
                break;
            };
            let line_indent = indent_of(line);
            if line_indent < indent {
                break;
            }
            if line_indent > indent {
                return Err("unexpected sequence indentation".into());
            }
            let content = strip_comment(content_of(line));
            if !is_seq_start(content) {
                break;
            }
            let rest = content
                .strip_prefix('-')
                .map_or("", str::trim_start)
                .to_owned();
            self.pos += 1;
            self.parse_sequence_item(&rest, indent, &mut items)?;
        }
        Ok(Node::new(Kind::Seq(Style::Block, items)))
    }

    fn parse_sequence_item(
        &mut self,
        rest: &str,
        indent: usize,
        items: &mut Vec<Node>,
    ) -> Result<(), String> {
        let item = if rest.is_empty() {
            self.parse_nested(indent, false)?
        } else if is_seq_start(rest) {
            let inner = rest
                .strip_prefix('-')
                .map_or("", str::trim_start)
                .to_owned();
            self.parse_sequence_entries(indent + 2, Some(&inner))?
        } else if split_mapping(rest).is_some() {
            self.parse_mapping_entries(indent + 2, Some(rest))?
        } else {
            self.parse_value(rest, indent)?
        };
        items.push(item);
        Ok(())
    }

    fn parse_nested(&mut self, parent_col: usize, allow_same_seq: bool) -> Result<Node, String> {
        self.skip_ignorable();
        let Some(line) = self.lines.get(self.pos) else {
            return Ok(Node::new(Kind::Null));
        };
        let indent = indent_of(line);
        if indent > parent_col {
            return self.parse_block(indent);
        }
        if allow_same_seq && indent == parent_col && is_seq_start(strip_comment(content_of(line))) {
            return self.parse_block(indent);
        }
        Ok(Node::new(Kind::Null))
    }

    fn parse_value(&mut self, rest: &str, parent_col: usize) -> Result<Node, String> {
        let rest = rest.trim();
        let (props, body) = split_props(rest);
        let body = body.trim_end();
        if body.is_empty() {
            let mut child = self.parse_nested(parent_col, true)?;
            if !props.is_empty() {
                let mut merged = props;
                merged.extend(child.props);
                child.props = merged;
            }
            return Ok(child);
        }
        let mut node = if body.starts_with("| ") || body.starts_with('|') || body.starts_with('>') {
            self.parse_block_scalar(body, parent_col)?
        } else if body.starts_with('[') || body.starts_with('{') {
            let mut text = body.to_owned();
            while !flow_balanced(&text) {
                let Some(line) = self.lines.get(self.pos) else {
                    return Err("unterminated flow collection".into());
                };
                let content = strip_comment(content_of(line));
                self.pos += 1;
                if !content.is_empty() {
                    text.push(' ');
                    text.push_str(content);
                }
            }
            parse_flow(&text)?
        } else if let Some(alias) = body.strip_prefix('*') {
            Node::new(Kind::Alias(alias.trim().to_owned()))
        } else if body.starts_with('\'') || body.starts_with('"') {
            self.parse_quoted(body)?
        } else {
            self.parse_plain(body, parent_col)?
        };
        if !props.is_empty() {
            let mut merged = props;
            merged.extend(node.props);
            node.props = merged;
        }
        Ok(node)
    }

    fn parse_block_scalar(&mut self, body: &str, parent_col: usize) -> Result<Node, String> {
        let indicator = body.chars().next().ok_or("empty block scalar")?;
        let suffix = body[1..].trim().to_owned();
        if !suffix
            .chars()
            .all(|ch| ch == '+' || ch == '-' || ch.is_ascii_digit())
        {
            return Err("invalid block scalar header".into());
        }
        let explicit_indent = suffix
            .chars()
            .find(|ch| ch.is_ascii_digit())
            .and_then(|ch| ch.to_digit(10))
            .map(|digit| parent_col + digit as usize);
        let mut raw_lines: Vec<&str> = Vec::new();
        let mut pending_blanks = 0_usize;
        while let Some(&line) = self.lines.get(self.pos) {
            if line.trim().is_empty() {
                pending_blanks += 1;
                self.pos += 1;
                continue;
            }
            let indent = indent_of(line);
            if indent <= parent_col {
                break;
            }
            raw_lines.resize(raw_lines.len() + pending_blanks, "");
            pending_blanks = 0;
            raw_lines.push(line);
            self.pos += 1;
        }
        self.pos -= pending_blanks;
        let content_indent = explicit_indent.unwrap_or_else(|| {
            raw_lines
                .iter()
                .filter(|line| !line.trim().is_empty())
                .map(|line| indent_of(line))
                .min()
                .unwrap_or(parent_col + 1)
        });
        let lines: Vec<String> = raw_lines
            .iter()
            .map(|line| {
                if line.trim().is_empty() {
                    String::new()
                } else {
                    let indent = indent_of(line);
                    let relative = indent.saturating_sub(content_indent);
                    format!("{}{}", " ".repeat(relative), content_of(line))
                }
            })
            .collect();
        Ok(Node::new(Kind::Scalar(Scalar {
            style: ScalarStyle::Block {
                indicator,
                suffix,
                lines,
            },
            value: String::new(),
        })))
    }

    fn parse_quoted(&mut self, body: &str) -> Result<Node, String> {
        let quote = body.chars().next().ok_or("empty quote")?;
        let mut text = body.to_owned();
        loop {
            if let Some(end) = find_quote_end(&text, quote) {
                if !text[end..].trim().is_empty() {
                    return Err("trailing quoted content".into());
                }
                let raw = &text[1..end - 1];
                let value = if quote == '"' {
                    decode_double(raw)
                } else {
                    decode_single(raw)
                };
                return Ok(Node::new(Kind::Scalar(Scalar {
                    style: if quote == '"' {
                        ScalarStyle::Double
                    } else {
                        ScalarStyle::Single
                    },
                    value,
                })));
            }
            let Some(line) = self.lines.get(self.pos) else {
                return Err("unterminated quoted scalar".into());
            };
            let trimmed = line.trim();
            self.pos += 1;
            if !trimmed.is_empty() {
                text.push(' ');
                text.push_str(trimmed);
            }
        }
    }

    fn parse_plain(&mut self, body: &str, parent_col: usize) -> Result<Node, String> {
        let mut value = body.trim().to_owned();
        while let Some(&line) = self.lines.get(self.pos) {
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                break;
            }
            let indent = indent_of(line);
            if indent <= parent_col {
                break;
            }
            let content = strip_comment(content_of(line)).trim();
            if content.is_empty() || split_mapping(content).is_some() || is_seq_start(content) {
                break;
            }
            value.push(' ');
            value.push_str(content);
            self.pos += 1;
        }
        Ok(Node::new(Kind::Scalar(Scalar {
            style: ScalarStyle::Plain,
            value,
        })))
    }
}

fn parse_key(text: &str) -> Result<Node, String> {
    let text = text.trim();
    if text.starts_with('\'') || text.starts_with('"') {
        let quote = text.chars().next().ok_or("empty key")?;
        let Some(end) = find_quote_end(text, quote) else {
            return Err("unterminated key".into());
        };
        if !text[end..].trim().is_empty() {
            return Err("invalid key".into());
        }
        let raw = &text[1..end - 1];
        let value = if quote == '"' {
            decode_double(raw)
        } else {
            decode_single(raw)
        };
        return Ok(Node::new(Kind::Scalar(Scalar {
            style: if quote == '"' {
                ScalarStyle::Double
            } else {
                ScalarStyle::Single
            },
            value,
        })));
    }
    if text.starts_with('[') || text.starts_with('{') {
        return parse_flow(text);
    }
    if text.is_empty() {
        return Err("empty key".into());
    }
    Ok(Node::new(Kind::Scalar(Scalar {
        style: ScalarStyle::Plain,
        value: text.to_owned(),
    })))
}

// ============================================================
// 渲染
// ============================================================

struct Renderer {
    step: usize,
    out: Vec<String>,
}

fn render_document(node: &Node, step: usize) -> String {
    let mut renderer = Renderer {
        step,
        out: Vec::new(),
    };
    renderer.render_block(node, 0);
    renderer.out.join("\n")
}

impl Renderer {
    fn render_block(&mut self, node: &Node, col: usize) {
        match &node.kind {
            Kind::Map(Style::Block, entries) if !entries.is_empty() => {
                self.render_map_entries(entries, col);
            }
            Kind::Seq(Style::Block, items) if !items.is_empty() => {
                self.render_seq_items(items, col);
            }
            Kind::Scalar(Scalar {
                style:
                    ScalarStyle::Block {
                        indicator,
                        suffix,
                        lines,
                    },
                ..
            }) => {
                let mut head = " ".repeat(col);
                for prop in &node.props {
                    head.push_str(prop);
                    head.push(' ');
                }
                head.push(*indicator);
                head.push_str(suffix);
                self.out.push(head);
                self.render_block_scalar_lines(lines, col + self.step);
            }
            Kind::Map(_, _) => {
                let inline = self.render_inline_node(node);
                self.out.push(format!("{}{}", " ".repeat(col), inline));
            }
            Kind::Seq(_, _) => {
                let inline = self.render_inline_node(node);
                self.out.push(format!("{}{}", " ".repeat(col), inline));
            }
            _ => {
                let inline = self.render_inline_node(node);
                let trimmed = inline.trim_end();
                if !trimmed.is_empty() {
                    self.out.push(format!("{}{}", " ".repeat(col), trimmed));
                }
            }
        }
    }

    fn render_map_entries(&mut self, entries: &[(Node, Node)], col: usize) {
        for (key, value) in entries {
            let key_text = self.render_key(key);
            let prefix = format!("{}{}:", " ".repeat(col), key_text);
            self.render_value(prefix, value, col);
        }
    }

    fn render_value(&mut self, prefix: String, value: &Node, key_col: usize) {
        match &value.kind {
            Kind::Map(Style::Block, entries) if !entries.is_empty() => {
                let mut head = prefix;
                for prop in &value.props {
                    head.push(' ');
                    head.push_str(prop);
                }
                self.out.push(head);
                self.render_map_entries(entries, key_col + self.step);
            }
            Kind::Seq(Style::Block, items) if !items.is_empty() => {
                let mut head = prefix;
                for prop in &value.props {
                    head.push(' ');
                    head.push_str(prop);
                }
                self.out.push(head);
                self.render_seq_items(items, key_col + self.step);
            }
            Kind::Scalar(Scalar {
                style:
                    ScalarStyle::Block {
                        indicator,
                        suffix,
                        lines,
                    },
                ..
            }) => {
                let mut head = prefix;
                for prop in &value.props {
                    head.push(' ');
                    head.push_str(prop);
                }
                head.push(' ');
                head.push(*indicator);
                head.push_str(suffix);
                self.out.push(head);
                self.render_block_scalar_lines(lines, key_col + self.step);
            }
            Kind::Null if value.props.is_empty() => self.out.push(prefix),
            Kind::Null => {
                let inline = self.render_inline_node(value);
                self.out.push(format!("{prefix} {inline}"));
            }
            _ => {
                let inline = self.render_inline_node(value);
                self.out.push(format!("{prefix} {inline}"));
            }
        }
    }

    fn render_seq_items(&mut self, items: &[Node], col: usize) {
        for item in items {
            match &item.kind {
                Kind::Map(Style::Block, entries)
                    if !entries.is_empty() && item.props.is_empty() =>
                {
                    let start = self.out.len();
                    self.render_map_entries(entries, col + 2);
                    self.replace_first_with_dash(start, col);
                }
                Kind::Seq(Style::Block, inner) if !inner.is_empty() && item.props.is_empty() => {
                    let start = self.out.len();
                    self.render_seq_items(inner, col + 2);
                    self.replace_first_with_dash(start, col);
                }
                Kind::Scalar(Scalar {
                    style:
                        ScalarStyle::Block {
                            indicator,
                            suffix,
                            lines,
                        },
                    ..
                }) => {
                    let mut head = format!("{}-", " ".repeat(col));
                    for prop in &item.props {
                        head.push(' ');
                        head.push_str(prop);
                    }
                    head.push(' ');
                    head.push(*indicator);
                    head.push_str(suffix);
                    self.out.push(head);
                    self.render_block_scalar_lines(lines, col + self.step);
                }
                Kind::Map(Style::Block, entries) if !entries.is_empty() => {
                    let mut head = format!("{}-", " ".repeat(col));
                    for prop in &item.props {
                        head.push(' ');
                        head.push_str(prop);
                    }
                    self.out.push(head);
                    self.render_map_entries(entries, col + self.step);
                }
                Kind::Seq(Style::Block, inner) if !inner.is_empty() => {
                    let mut head = format!("{}-", " ".repeat(col));
                    for prop in &item.props {
                        head.push(' ');
                        head.push_str(prop);
                    }
                    self.out.push(head);
                    self.render_seq_items(inner, col + self.step);
                }
                _ => {
                    let inline = self.render_inline_node(item);
                    let line = format!("{}- {}", " ".repeat(col), inline);
                    self.out.push(line.trim_end().to_owned());
                }
            }
        }
    }

    fn replace_first_with_dash(&mut self, start: usize, col: usize) {
        let first = std::mem::take(&mut self.out[start]);
        let prefix = " ".repeat(col + 2);
        let stripped = first.strip_prefix(&prefix).unwrap_or(&first);
        self.out[start] = format!("{}- {stripped}", " ".repeat(col));
    }

    fn render_block_scalar_lines(&mut self, lines: &[String], indent: usize) {
        for line in lines {
            if line.is_empty() {
                self.out.push(String::new());
            } else {
                self.out.push(format!("{}{}", " ".repeat(indent), line));
            }
        }
    }

    fn render_inline_node(&self, node: &Node) -> String {
        let mut out = String::new();
        for prop in &node.props {
            out.push_str(prop);
            out.push(' ');
        }
        match &node.kind {
            Kind::Null => out.push_str("null"),
            Kind::Scalar(scalar) => out.push_str(&render_scalar(scalar)),
            Kind::Alias(name) => {
                out.push('*');
                out.push_str(name);
            }
            Kind::Seq(style, items) => out.push_str(&self.render_flow_seq(*style, items)),
            Kind::Map(style, entries) => out.push_str(&self.render_flow_map(*style, entries)),
        }
        out
    }

    fn render_key(&self, node: &Node) -> String {
        match &node.kind {
            Kind::Scalar(scalar) => render_scalar(scalar),
            _ => self.render_inline_node(node),
        }
    }

    fn render_flow_seq(&self, style: Style, items: &[Node]) -> String {
        if items.is_empty() {
            return "[]".to_owned();
        }
        if style == Style::Block {
            // 块集合出现在流上下文（极少见）时按块条目转写。
            let rendered: Vec<String> = items
                .iter()
                .map(|item| self.render_inline_node(item))
                .collect();
            return format!("[{}]", rendered.join(", "));
        }
        let rendered: Vec<String> = items
            .iter()
            .map(|item| self.render_inline_node(item))
            .collect();
        format!("[ {} ]", rendered.join(", "))
    }

    fn render_flow_map(&self, style: Style, entries: &[(Node, Node)]) -> String {
        if entries.is_empty() {
            return "{}".to_owned();
        }
        let rendered: Vec<String> = entries
            .iter()
            .map(|(key, value)| {
                format!(
                    "{}: {}",
                    self.render_key(key),
                    self.render_inline_node(value)
                )
            })
            .collect();
        if style == Style::Block {
            return format!("{{{}}}", rendered.join(", "));
        }
        format!("{{ {} }}", rendered.join(", "))
    }
}

fn render_scalar(scalar: &Scalar) -> String {
    match &scalar.style {
        ScalarStyle::Plain => scalar.value.clone(),
        ScalarStyle::Single => format!("'{}'", scalar.value.replace('\'', "''")),
        ScalarStyle::Double => format!("\"{}\"", escape_double(&scalar.value)),
        ScalarStyle::Block { indicator, .. } => indicator.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::format_yaml;

    #[test]
    fn preserves_anchors_aliases_and_scalar_styles() {
        assert_eq!(
            format_yaml(0, false, "base: &b\n  x: 1\nuse: *b\n").expect("anchor"),
            "base: &b\n  x: 1\nuse: *b\n"
        );
        assert_eq!(
            format_yaml(0, false, "text: |\n  line1\n  line2\n").expect("literal"),
            "text: |\n  line1\n  line2\n"
        );
        assert_eq!(
            format_yaml(0, false, "k: |-\n  a\n").expect("strip"),
            "k: |-\n  a\n"
        );
        assert_eq!(
            format_yaml(0, false, "k: >\n  folded line\n").expect("folded"),
            "k: >\n  folded line\n"
        );
        assert_eq!(
            format_yaml(0, false, "a: &x 1\nb: *x\n").expect("anchor scalar"),
            "a: &x 1\nb: *x\n"
        );
        assert_eq!(
            format_yaml(0, false, "a: &x !tag {b: 1}\nc: *x\n").expect("tag anchor"),
            "a: &x !tag { b: 1 }\nc: *x\n"
        );
        assert_eq!(
            format_yaml(0, false, "- k: |\n    line\n").expect("block in seq"),
            "- k: |\n    line\n"
        );
    }

    #[test]
    fn normalizes_layout_like_qraft_document_roundtrip() {
        assert_eq!(
            format_yaml(0, false, "a:    1\nb:\n  -   x\n  -  y\nc: \"quoted\"\n")
                .expect("spacing"),
            "a: 1\nb:\n  - x\n  - y\nc: \"quoted\"\n"
        );
        assert_eq!(
            format_yaml(1, false, "b:\n  - x\n").expect("indent4"),
            "b:\n    - x\n"
        );
        assert_eq!(
            format_yaml(0, false, "a: [1, {b: 2}, [3]]\n").expect("flow"),
            "a: [ 1, { b: 2 }, [ 3 ] ]\n"
        );
        assert_eq!(
            format_yaml(0, false, "a: [\n  1,\n  2\n]\n").expect("flow multiline"),
            "a: [ 1, 2 ]\n"
        );
        assert_eq!(
            format_yaml(0, false, "a: hello\n  world\nb: 1\n").expect("plain multiline"),
            "a: hello world\nb: 1\n"
        );
        assert_eq!(
            format_yaml(0, false, "a: \"hello\n  world\"\n").expect("quoted multiline"),
            "a: \"hello world\"\n"
        );
        assert_eq!(
            format_yaml(0, false, "a: \"x\\ny\\u4f60\"\nb: 'it''s'\n").expect("escapes"),
            "a: \"x\\ny你\"\nb: 'it''s'\n"
        );
        assert_eq!(
            format_yaml(1, false, "list:\n  - z:\n      q: 1\n    a: 2\n").expect("seq map"),
            "list:\n    - z:\n          q: 1\n      a: 2\n"
        );
        assert_eq!(
            format_yaml(0, false, "a:\n- x\n- y\n").expect("same indent seq"),
            "a:\n  - x\n  - y\n"
        );
        assert_eq!(
            format_yaml(0, false, "- - a\n  - b\n").expect("seq seq"),
            "- - a\n  - b\n"
        );
        assert_eq!(
            format_yaml(0, false, "a: []\nb: {}\n").expect("empty flow"),
            "a: []\nb: {}\n"
        );
    }

    #[test]
    fn preserves_documents_directives_and_end_markers() {
        assert_eq!(
            format_yaml(0, false, "a: 1\n---\nb: 2\n").expect("multi"),
            "a: 1\n---\nb: 2\n"
        );
        assert_eq!(
            format_yaml(0, false, "a: 1\n---\nb: 2\n...\n").expect("end marker"),
            "a: 1\n---\nb: 2\n...\n"
        );
        assert_eq!(
            format_yaml(0, false, "%YAML 1.2\n---\na: 1\n").expect("directive"),
            "%YAML 1.2\n---\na: 1\n"
        );
        assert_eq!(
            format_yaml(0, false, "---\na: 1\n").expect("explicit start"),
            "---\na: 1\n"
        );
    }

    #[test]
    fn sorts_keys_preserving_anchors_and_numeric_keys() {
        assert_eq!(
            format_yaml(
                0,
                true,
                "b:\n  z: 1\n  a: 2\na: 3\nlist:\n  - z: 1\n    a: 2\n"
            )
            .expect("sort"),
            "a: 3\nb:\n  a: 2\n  z: 1\nlist:\n  - a: 2\n    z: 1\n"
        );
        assert_eq!(
            format_yaml(0, true, "10: a\n2: b\n").expect("numeric"),
            "10: a\n2: b\n"
        );
        assert_eq!(
            format_yaml(0, true, "b: &b\n  z: 1\n  a: 2\na: 3\n").expect("anchored sort"),
            "a: 3\nb: &b\n  a: 2\n  z: 1\n"
        );
    }

    #[test]
    fn minify_and_errors_match_qraft() {
        assert_eq!(
            format_yaml(2, false, "map:\n  a: 1\n  b:\n    - x\n    - y\n").expect("minify"),
            "{map: {a: 1, b: [x, y]}}\n"
        );
        assert_eq!(
            format_yaml(2, false, "n: \"123\"\nt: \"true\"\n").expect("minify quote"),
            "{n: \"123\", t: \"true\"}\n"
        );
        assert_eq!(
            format_yaml(2, false, "a: 1\n---\nb: 2\n").expect("minify multi"),
            "{a: 1}\n---\n{b: 2}\n"
        );
        let error = format_yaml(0, false, "a: 1\n  b: [unclosed\n").expect_err("invalid");
        assert!(error.starts_with('L'), "{error}");
    }
}
