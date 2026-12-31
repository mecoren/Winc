//! JSON 格式化、压缩、结构统计与转义：格式化复用 `winc-editor` 的流式格式化器，不改变数字精度与
//! 字符串转义；统计与语法检查由本模块单遍扫描完成。

use winc_editor::format::json::{JsonFormatOptions, JsonStreamFormatter};

/// 单层缩进的方式（空格数 1..=8 或制表符，与 qraft 一致）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Indent {
    /// 一个空格。
    One,
    /// 两个空格。
    #[default]
    Two,
    /// 三个空格。
    Three,
    /// 四个空格。
    Four,
    /// 五个空格。
    Five,
    /// 六个空格。
    Six,
    /// 七个空格。
    Seven,
    /// 八个空格。
    Eight,
    /// 一个制表符。
    Tab,
}

impl Indent {
    /// 全部缩进方式，顺序与工具箱面板中的顺序一致。
    pub const ALL: [Indent; 4] = [Indent::Two, Indent::Four, Indent::Eight, Indent::Tab];

    /// 返回单层缩进所用的字符串。
    pub const fn text(self) -> &'static str {
        match self {
            Indent::One => " ",
            Indent::Two => "  ",
            Indent::Three => "   ",
            Indent::Four => "    ",
            Indent::Five => "     ",
            Indent::Six => "      ",
            Indent::Seven => "       ",
            Indent::Eight => "        ",
            Indent::Tab => "\t",
        }
    }

    /// 是否使用制表符缩进。
    pub const fn is_tab(self) -> bool {
        matches!(self, Indent::Tab)
    }

    /// 缩进的空格数；制表符时返回 2。
    pub const fn spaces(self) -> usize {
        match self {
            Indent::One => 1,
            Indent::Two | Indent::Tab => 2,
            Indent::Three => 3,
            Indent::Four => 4,
            Indent::Five => 5,
            Indent::Six => 6,
            Indent::Seven => 7,
            Indent::Eight => 8,
        }
    }

    /// 按 `use_tabs` 与空格数（1..=8，越界回退 2）构造缩进。
    #[must_use]
    pub const fn from_choice(use_tabs: bool, size: u32) -> Self {
        if use_tabs {
            return Indent::Tab;
        }
        match size {
            1 => Indent::One,
            2 => Indent::Two,
            3 => Indent::Three,
            4 => Indent::Four,
            5 => Indent::Five,
            6 => Indent::Six,
            7 => Indent::Seven,
            8 => Indent::Eight,
            _ => Indent::Two,
        }
    }
}

/// 按 `indent` 格式化 `input`；`compact` 为真时压缩为单行。
///
/// 输入不是合法 JSON 时返回带行、列位置的说明（由 `winc-editor` 给出，已本地化）。
///
/// # Errors
///
/// 输入不是合法 JSON、嵌套过深或写出失败时返回说明文字。
pub fn format(input: &str, indent: Indent, compact: bool) -> Result<String, String> {
    let mut out = Vec::with_capacity(input.len() + 64);
    let options = JsonFormatOptions {
        indent: indent.text(),
        newline: "\n",
        compact,
    };
    let mut formatter = JsonStreamFormatter::new(&mut out, options);
    formatter
        .push(input.as_bytes())
        .map_err(|e| e.to_string())?;
    formatter.finish().map_err(|e| e.to_string())?;
    String::from_utf8(out).map_err(|e| e.to_string())
}

/// 顶层键最多记录的个数。
const MAX_TOP_LEVEL_KEYS: usize = 100;
/// 统计时的嵌套深度上限：超过后不再统计结构（仍可格式化）。
const MAX_DEPTH: usize = 512;

/// JSON 的结构统计，与 qraft 的统计口径一致。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stats {
    /// 对象节点总数（含根对象与嵌套对象）。
    pub objects: usize,
    /// 数组节点总数。
    pub arrays: usize,
    /// 对象键总数（所有层级）。
    pub keys: usize,
    /// 叶子值总数（标量，含 `null`；空容器不产叶）。
    pub leaves: usize,
    /// 最大嵌套深度（根算 1）。
    pub max_depth: usize,
    /// 根对象的键名，最多 100 个。
    pub top_level_keys: Vec<String>,
}

/// 分析输入时发现的问题。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonError {
    /// 语法错误，位置为行、列（都从 1 起）。
    Syntax {
        /// 行号（从 1 起）。
        line: usize,
        /// 列号（按字符计，从 1 起）。
        column: usize,
    },
    /// 嵌套深度超过统计上限。
    TooDeep,
}

impl std::fmt::Display for JsonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JsonError::Syntax { line, column } => write!(f, "L{line}:C{column}"),
            JsonError::TooDeep => f.write_str("nesting too deep"),
        }
    }
}

/// 单遍扫描 `input`，检查 JSON 语法并统计结构。
///
/// # Errors
///
/// 输入不是合法 JSON 时返回 [`JsonError::Syntax`]（带行列位置）；嵌套超过统计上限时返回
/// [`JsonError::TooDeep`]。
pub fn analyze(input: &str) -> Result<Stats, JsonError> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut scanner = Scanner {
        bytes: input.as_bytes(),
        pos: 0,
        line: 1,
        column: 1,
        stats: Stats::default(),
    };
    scanner.skip_ws();
    if scanner.pos >= scanner.bytes.len() {
        return Err(scanner.error());
    }
    scanner.value(1)?;
    scanner.skip_ws();
    if scanner.pos < scanner.bytes.len() {
        return Err(scanner.error());
    }
    Ok(scanner.stats)
}

/// 把 `input` 转义为 JSON 字符串字面量（两端带双引号）。
pub fn escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 2);
    out.push('"');
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 去除转义失败：输入不是有效的 JSON 字符串字面量。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnescapeError;

impl std::fmt::Display for UnescapeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("invalid JSON string literal")
    }
}

impl std::error::Error for UnescapeError {}

/// 去除转义：`input` 整体是带首尾引号的字符串字面量时直接解析，否则补上首尾引号再解析。
///
/// # Errors
///
/// 输入不是有效的 JSON 字符串字面量时返回 [`UnescapeError`]。
pub fn unescape(input: &str) -> Result<String, UnescapeError> {
    let trimmed = input.trim();
    let literal = if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        trimmed.to_owned()
    } else {
        format!("\"{trimmed}\"")
    };
    let mut scanner = Scanner {
        bytes: literal.as_bytes(),
        pos: 0,
        line: 1,
        column: 1,
        stats: Stats::default(),
    };
    let text = scanner.string(true).map_err(|_| UnescapeError)?;
    scanner.skip_ws();
    if scanner.pos < scanner.bytes.len() {
        return Err(UnescapeError);
    }
    Ok(text.unwrap_or_default())
}

/// 扫描 JSON 的位置、行列与统计。
struct Scanner<'a> {
    bytes: &'a [u8],
    pos: usize,
    line: usize,
    column: usize,
    stats: Stats,
}

impl Scanner<'_> {
    fn error(&self) -> JsonError {
        JsonError::Syntax {
            line: self.line,
            column: self.column,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    /// 前进一个字节，同时更新行、列（列按字符计，UTF-8 续字节不增加列）。
    fn bump(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.pos += 1;
        if byte == b'\n' {
            self.line += 1;
            self.column = 1;
        } else if byte & 0xC0 != 0x80 {
            self.column += 1;
        }
        Some(byte)
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.bump();
        }
    }

    fn expect(&mut self, byte: u8) -> Result<(), JsonError> {
        if self.peek() == Some(byte) {
            self.bump();
            Ok(())
        } else {
            Err(self.error())
        }
    }

    fn value(&mut self, depth: usize) -> Result<(), JsonError> {
        if depth > MAX_DEPTH {
            return Err(JsonError::TooDeep);
        }
        self.stats.max_depth = self.stats.max_depth.max(depth);
        match self.peek() {
            Some(b'{') => self.object(depth),
            Some(b'[') => self.array(depth),
            Some(b'"') => {
                self.string(false)?;
                self.stats.leaves += 1;
                Ok(())
            }
            Some(b't') => {
                self.literal(b"true")?;
                self.stats.leaves += 1;
                Ok(())
            }
            Some(b'f') => {
                self.literal(b"false")?;
                self.stats.leaves += 1;
                Ok(())
            }
            Some(b'n') => {
                self.literal(b"null")?;
                self.stats.leaves += 1;
                Ok(())
            }
            Some(b'-' | b'0'..=b'9') => {
                self.number()?;
                self.stats.leaves += 1;
                Ok(())
            }
            _ => Err(self.error()),
        }
    }

    fn object(&mut self, depth: usize) -> Result<(), JsonError> {
        self.bump();
        self.stats.objects += 1;
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.bump();
            return Ok(());
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(self.error());
            }
            let key = self.string(true)?.unwrap_or_default();
            self.stats.keys += 1;
            if depth == 1 && self.stats.top_level_keys.len() < MAX_TOP_LEVEL_KEYS {
                self.stats.top_level_keys.push(key);
            }
            self.skip_ws();
            self.expect(b':')?;
            self.skip_ws();
            self.value(depth + 1)?;
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.bump();
                }
                Some(b'}') => {
                    self.bump();
                    return Ok(());
                }
                _ => return Err(self.error()),
            }
        }
    }

    fn array(&mut self, depth: usize) -> Result<(), JsonError> {
        self.bump();
        self.stats.arrays += 1;
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.bump();
            return Ok(());
        }
        loop {
            self.skip_ws();
            self.value(depth + 1)?;
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.bump();
                }
                Some(b']') => {
                    self.bump();
                    return Ok(());
                }
                _ => return Err(self.error()),
            }
        }
    }

    fn literal(&mut self, word: &[u8]) -> Result<(), JsonError> {
        for &byte in word {
            self.expect(byte)?;
        }
        Ok(())
    }

    fn number(&mut self) -> Result<(), JsonError> {
        if self.peek() == Some(b'-') {
            self.bump();
        }
        match self.peek() {
            Some(b'0') => {
                self.bump();
            }
            Some(b'1'..=b'9') => {
                self.bump();
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.bump();
                }
            }
            _ => return Err(self.error()),
        }
        if self.peek() == Some(b'.') {
            self.bump();
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.error());
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.bump();
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.bump();
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.bump();
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.error());
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.bump();
            }
        }
        Ok(())
    }

    /// 扫描字符串（当前位置是开头的双引号）；`keep` 为真时返回解码后的文本。
    fn string(&mut self, keep: bool) -> Result<Option<String>, JsonError> {
        self.expect(b'"')?;
        let mut out = keep.then(String::new);
        loop {
            let Some(byte) = self.peek() else {
                return Err(self.error());
            };
            match byte {
                b'"' => {
                    self.bump();
                    return Ok(out);
                }
                b'\\' => {
                    self.bump();
                    let Some(escape) = self.bump() else {
                        return Err(self.error());
                    };
                    let ch = match escape {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let high = self.hex4()?;
                            if (0xD800..0xDC00).contains(&high) {
                                if self.peek() != Some(b'\\') {
                                    return Err(self.error());
                                }
                                self.bump();
                                if self.peek() != Some(b'u') {
                                    return Err(self.error());
                                }
                                self.bump();
                                let low = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&low) {
                                    return Err(self.error());
                                }
                                char::from_u32(0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00))
                                    .unwrap_or('\u{FFFD}')
                            } else {
                                char::from_u32(high).ok_or_else(|| self.error())?
                            }
                        }
                        _ => return Err(self.error()),
                    };
                    if let Some(out) = &mut out {
                        out.push(ch);
                    }
                }
                0x00..=0x1F => return Err(self.error()),
                b if b < 0x80 => {
                    self.bump();
                    if let Some(out) = &mut out {
                        out.push(b as char);
                    }
                }
                b => {
                    let len = match b {
                        0xC0..=0xDF => 2,
                        0xE0..=0xEF => 3,
                        0xF0..=0xF7 => 4,
                        _ => return Err(self.error()),
                    };
                    let end = self.pos + len;
                    if end > self.bytes.len() {
                        return Err(self.error());
                    }
                    let text = std::str::from_utf8(&self.bytes[self.pos..end])
                        .map_err(|_| self.error())?;
                    let ch = text.chars().next().ok_or_else(|| self.error())?;
                    for _ in 0..len {
                        self.bump();
                    }
                    if let Some(out) = &mut out {
                        out.push(ch);
                    }
                }
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, JsonError> {
        let mut value = 0u32;
        for _ in 0..4 {
            let byte = self.bump().ok_or_else(|| self.error())?;
            let digit = match byte {
                b'0'..=b'9' => byte - b'0',
                b'a'..=b'f' => byte - b'a' + 10,
                b'A'..=b'F' => byte - b'A' + 10,
                _ => return Err(self.error()),
            };
            value = value * 16 + u32::from(digit);
        }
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_with_two_spaces() {
        let out = format(r#"{"a":1,"b":[1,2]}"#, Indent::Two, false).unwrap();
        assert_eq!(out, "{\n  \"a\": 1,\n  \"b\": [\n    1,\n    2\n  ]\n}\n");
    }

    #[test]
    fn formats_with_tab() {
        let out = format("{\"a\":1}", Indent::Tab, false).unwrap();
        assert_eq!(out, "{\n\t\"a\": 1\n}\n");
    }

    #[test]
    fn compacts_to_one_line() {
        let out = format("{\n  \"a\": [1, 2]\n}", Indent::Four, true).unwrap();
        assert_eq!(out, "{\"a\":[1,2]}");
    }

    #[test]
    fn reports_invalid_json() {
        let err = format("{\"a\": }", Indent::Two, false).unwrap_err();
        assert!(!err.is_empty());
        assert!(format("", Indent::Two, false).is_err());
    }

    #[test]
    fn counts_scalar_and_container_stats() {
        let scalar = analyze("123123123123").unwrap();
        assert_eq!(scalar.objects, 0);
        assert_eq!(scalar.arrays, 0);
        assert_eq!(scalar.keys, 0);
        assert_eq!(scalar.leaves, 1);
        assert_eq!(scalar.max_depth, 1);

        let stats = analyze(r#"{"a":1,"b":[1,{"c":null}],"d":{}}"#).unwrap();
        assert_eq!(stats.objects, 3);
        assert_eq!(stats.arrays, 1);
        assert_eq!(stats.keys, 4);
        assert_eq!(stats.leaves, 3);
        assert_eq!(stats.max_depth, 4);
        assert_eq!(stats.top_level_keys, ["a", "b", "d"]);

        let empty = analyze("{}").unwrap();
        assert_eq!(
            (empty.objects, empty.keys, empty.leaves, empty.max_depth),
            (1, 0, 0, 1)
        );
        let empty = analyze("[]").unwrap();
        assert_eq!((empty.arrays, empty.leaves, empty.max_depth), (1, 0, 1));
    }

    #[test]
    fn reports_syntax_position() {
        assert_eq!(analyze("{"), Err(JsonError::Syntax { line: 1, column: 2 }));
        assert_eq!(
            analyze("{\n  \"a\": ,\n}"),
            Err(JsonError::Syntax { line: 2, column: 8 })
        );
        assert_eq!(
            analyze("{} x"),
            Err(JsonError::Syntax { line: 1, column: 4 })
        );
        assert_eq!(analyze(""), Err(JsonError::Syntax { line: 1, column: 1 }));
        assert_eq!(
            analyze("{\"a\":1,}"),
            Err(JsonError::Syntax { line: 1, column: 8 })
        );
        assert!(analyze("\u{feff}{\"a\":1}").is_ok());
    }

    #[test]
    fn escapes_and_unescapes_string_literals() {
        assert_eq!(escape("a\"b\n"), "\"a\\\"b\\n\"");
        assert_eq!(escape("hi"), "\"hi\"");
        assert_eq!(unescape("\"a\\\"b\\n\"").unwrap(), "a\"b\n");
        assert_eq!(unescape("hi").unwrap(), "hi");
        assert_eq!(unescape("\"\\u4f60\\u597d\"").unwrap(), "你好");
        assert_eq!(unescape("\"\\ud83d\\ude00\"").unwrap(), "😀");
        assert_eq!(unescape("\"a\" b").ok(), None);
        assert!(unescape("\"\\q\"").is_err());
    }
}
