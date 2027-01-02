//! 工具箱偏好的持久化数据结构与规整：与 qraft Tauri 壳 `config.json` 的
//! `tool_prefs.*` 槽位同形，Winc 写到用户状态目录下的 `tool_prefs.json`。
//!
//! JSON 格式化器的多文档、历史与缩进，以及文本比较的多文档、比较选项都在这里
//! 做字段级校验：损坏或缺字段的条目逐项回退默认，不让坏数据拖垮整个文件。

use serde::Serialize;
use serde_json::{Value, json};

use crate::compare::derive_title_from_content;
use crate::json_ops::{IndentChoice, JsonHistoryEntry};

/// JSON 格式化器的一个文档（Tab）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonDoc {
    /// 稳定唯一标识。
    pub id: String,
    /// Tab 显示名。
    pub title: String,
    /// 自动命名（`json-N`）：手工重命名后清除。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_title: Option<String>,
    /// 是否固定（固定 Tab 排在最前）。
    pub pinned: bool,
    /// 当前文档内容。
    pub content: String,
    /// 本文档的缩进覆盖；`None` 表示跟随全局缩进。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_override: Option<IndentChoice>,
}

impl JsonDoc {
    /// 由内容更新文档并维护自动标题（手工重命名后不再派生）。
    pub fn update_content(&mut self, content: &str) {
        self.content = content.to_string();
        if self.auto_title.is_some() || is_auto_title(&self.title, "json-") {
            let auto = self
                .auto_title
                .clone()
                .unwrap_or_else(|| self.title.clone());
            self.title = derive_title_from_content(content).unwrap_or_else(|| auto.clone());
            self.auto_title = Some(auto);
        }
    }

    /// 手工重命名：清空自动标题，后续内容变化不再改写标题。
    pub fn rename(&mut self, title: &str) {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return;
        }
        self.title = trimmed.to_string();
        self.auto_title = None;
    }
}

/// 标题是否为自动编号（`json-1` / `compare-2`）。
fn is_auto_title(title: &str, prefix: &str) -> bool {
    title
        .strip_prefix(prefix)
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_digit()))
}

/// 扫描已有名字中的 `{prefix}N`，返回下一个可用序号（至少从 1 开始）。
#[must_use]
pub fn next_auto_number<'a>(prefix: &str, names: impl IntoIterator<Item = &'a str>) -> u64 {
    names
        .into_iter()
        .filter_map(|name| name.strip_prefix(prefix)?.parse::<u64>().ok())
        .max()
        .map_or(1, |max| max + 1)
}

/// 规整一条 JSON 文档；结构非法时返回 `None`。
fn normalize_json_doc(raw: &Value) -> Option<JsonDoc> {
    let id = raw
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?;
    let title = raw
        .get("title")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?;
    let auto_title = raw
        .get("autoTitle")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let pinned = raw.get("pinned").and_then(Value::as_bool).unwrap_or(false);
    let content = raw
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let indent_override = raw
        .get("indentOverride")
        .and_then(normalize_indent_override);
    Some(JsonDoc {
        id: id.to_owned(),
        title: title.to_owned(),
        auto_title,
        pinned,
        content,
        indent_override,
    })
}

/// 规整文档级缩进覆盖：`useTabs` 必须是布尔值，`size` 必须是 1..=8 的整数。
#[must_use]
fn normalize_indent_override(raw: &Value) -> Option<IndentChoice> {
    let object = raw.as_object()?;
    let use_tabs = object.get("useTabs")?.as_bool()?;
    let size = object.get("size")?.as_u64()?;
    if !(1..=8).contains(&size) {
        return None;
    }
    Some(IndentChoice {
        size: u32::try_from(size).unwrap_or(2),
        use_tabs,
    })
}

/// 从持久化值还原 JSON 文档工作区：返回文档列表与合法（或 `None`）的活动标识。
#[must_use]
pub fn normalize_json_docs(raw: Option<&Value>) -> (Vec<JsonDoc>, Option<String>) {
    let Some(root) = raw.and_then(Value::as_object) else {
        return (Vec::new(), None);
    };
    let docs: Vec<JsonDoc> = root
        .get("docs")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(normalize_json_doc).collect())
        .unwrap_or_default();
    let active = root
        .get("activeDocId")
        .and_then(Value::as_str)
        .filter(|id| docs.iter().any(|doc| doc.id == *id))
        .map(str::to_owned);
    (docs, active)
}

/// 序列化 JSON 文档工作区，字段名与 qraft 的 `FormatterDocs` 一致。
#[must_use]
pub fn json_docs_value(docs: &[JsonDoc], active_doc_id: Option<&str>) -> Value {
    json!({
        "docs": docs,
        "activeDocId": active_doc_id,
    })
}

/// 序列化 JSON 历史记录数组。
#[must_use]
pub fn json_history_value(history: &[JsonHistoryEntry]) -> Value {
    serde_json::to_value(history).unwrap_or_else(|_| Value::Array(Vec::new()))
}

/// 摘要：Markdown 文档标题从首行标题或正文派生（与 qraft 的 `deriveMdTitle` 同口径）。
#[must_use]
pub fn derive_markdown_title(content: &str) -> Option<String> {
    for line in content.split('\n') {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let heading = trimmed.trim_start_matches('#').trim();
        let text = if trimmed.starts_with('#') && !heading.is_empty() {
            heading
        } else {
            trimmed
        };
        let chars: Vec<char> = text.chars().collect();
        if chars.len() <= 3 {
            return None;
        }
        if chars.len() > 32 {
            let mut title: String = chars[..32].iter().collect();
            title.push('…');
            return Some(title);
        }
        return Some(text.to_string());
    }
    None
}

/// Markdown 工具的一个文档（Tab）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkdownDoc {
    /// 稳定唯一标识。
    pub id: String,
    /// Tab 显示名。
    pub title: String,
    /// 自动命名（`md-N`）：手工重命名或绑定路径后清除。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_title: Option<String>,
    /// 是否固定（固定 Tab 排在最前）。
    pub pinned: bool,
    /// 当前文档内容。
    pub content: String,
    /// 绑定的磁盘路径（打开/另存为后写入）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// 与磁盘一致的最近一次内容快照。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_content: Option<String>,
}

impl MarkdownDoc {
    /// 更新文档内容：未绑定路径且仍处于自动命名时按首个标题/非空行派生标题。
    pub fn update_content(&mut self, content: &str) {
        self.content = content.to_string();
        if self.path.is_none() && (self.auto_title.is_some() || is_auto_title(&self.title, "md-")) {
            let auto = self
                .auto_title
                .clone()
                .unwrap_or_else(|| self.title.clone());
            self.title = derive_markdown_title(content).unwrap_or_else(|| auto.clone());
            self.auto_title = Some(auto);
        }
    }

    /// 是否相对上次保存/打开存在未保存改动。
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.content != self.saved_content.clone().unwrap_or_default()
    }

    /// 标记内容已保存到 `path`，并把 Tab 名称更新为文件名。
    pub fn mark_saved(&mut self, path: &str, content: &str) {
        let name = std::path::Path::new(path)
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .unwrap_or(path);
        self.path = Some(path.to_string());
        self.title = name.to_string();
        self.auto_title = None;
        self.saved_content = Some(content.to_string());
    }

    /// 手工重命名：清空自动标题，后续内容变化不再改写标题。
    pub fn rename(&mut self, title: &str) {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return;
        }
        self.title = trimmed.to_string();
        self.auto_title = None;
    }
}

/// 规整一条 Markdown 文档；结构非法时返回 `None`。
fn normalize_markdown_doc(raw: &Value) -> Option<MarkdownDoc> {
    let id = raw
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?;
    let title = raw
        .get("title")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?;
    let optional = |key: &str| {
        raw.get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    Some(MarkdownDoc {
        id: id.to_owned(),
        title: title.to_owned(),
        auto_title: optional("autoTitle"),
        pinned: raw.get("pinned").and_then(Value::as_bool).unwrap_or(false),
        content: raw
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        path: optional("path"),
        saved_content: optional("savedContent"),
    })
}

/// 从持久化值还原 Markdown 文档工作区。
#[must_use]
pub fn normalize_markdown_docs(raw: Option<&Value>) -> (Vec<MarkdownDoc>, Option<String>) {
    let Some(root) = raw.and_then(Value::as_object) else {
        return (Vec::new(), None);
    };
    let docs: Vec<MarkdownDoc> = root
        .get("docs")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(normalize_markdown_doc).collect())
        .unwrap_or_default();
    let active = root
        .get("activeDocId")
        .and_then(Value::as_str)
        .filter(|id| docs.iter().any(|doc| doc.id == *id))
        .map(str::to_owned);
    (docs, active)
}

/// 序列化 Markdown 文档工作区。
#[must_use]
pub fn markdown_docs_value(docs: &[MarkdownDoc], active_doc_id: Option<&str>) -> Value {
    json!({
        "docs": docs,
        "activeDocId": active_doc_id,
    })
}

/// 文本比较的一个对比文档（Tab）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareDoc {
    /// 稳定唯一标识。
    pub id: String,
    /// Tab 显示名。
    pub title: String,
    /// 自动命名（`compare-N`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_title: Option<String>,
    /// 是否固定。
    pub pinned: bool,
    /// 原始侧文本。
    pub original: String,
    /// 修改侧文本。
    pub modified: String,
    /// 原始侧来源文件名（语言推断与补丁头使用）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_file_name: Option<String>,
    /// 修改侧来源文件名。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modified_file_name: Option<String>,
}

impl CompareDoc {
    /// 更新某一侧内容并维护自动标题（原始侧首行派生）。
    pub fn set_side(&mut self, original: bool, text: &str) {
        if original {
            self.original = text.to_string();
            if self.auto_title.is_some() || is_auto_title(&self.title, "compare-") {
                let auto = self
                    .auto_title
                    .clone()
                    .unwrap_or_else(|| self.title.clone());
                self.title = derive_title_from_content(text).unwrap_or_else(|| auto.clone());
                self.auto_title = Some(auto);
            }
        } else {
            self.modified = text.to_string();
        }
    }

    /// 装入文件：写入内容与文件名；原始侧自动标题优先采用文件名。
    pub fn set_side_file(&mut self, original: bool, text: &str, file_name: Option<&str>) {
        if original {
            self.original = text.to_string();
            self.original_file_name = file_name.map(str::to_owned);
            if self.auto_title.is_some() || is_auto_title(&self.title, "compare-") {
                let auto = self
                    .auto_title
                    .clone()
                    .unwrap_or_else(|| self.title.clone());
                self.title = file_name
                    .map(str::to_owned)
                    .or_else(|| derive_title_from_content(text))
                    .unwrap_or_else(|| auto.clone());
                self.auto_title = Some(auto);
            }
        } else {
            self.modified = text.to_string();
            self.modified_file_name = file_name.map(str::to_owned);
        }
    }

    /// 交换两侧内容与来源文件名。
    pub fn swap(&mut self) {
        std::mem::swap(&mut self.original, &mut self.modified);
        std::mem::swap(&mut self.original_file_name, &mut self.modified_file_name);
    }

    /// 手工重命名。
    pub fn rename(&mut self, title: &str) {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return;
        }
        self.title = trimmed.to_string();
        self.auto_title = None;
    }
}

/// 规整一条对比文档；结构非法时返回 `None`。
fn normalize_compare_doc(raw: &Value) -> Option<CompareDoc> {
    let id = raw
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?;
    let title = raw
        .get("title")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?;
    let optional = |key: &str| {
        raw.get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    Some(CompareDoc {
        id: id.to_owned(),
        title: title.to_owned(),
        auto_title: optional("autoTitle"),
        pinned: raw.get("pinned").and_then(Value::as_bool).unwrap_or(false),
        original: raw
            .get("original")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        modified: raw
            .get("modified")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        original_file_name: optional("originalFileName"),
        modified_file_name: optional("modifiedFileName"),
    })
}

/// 从持久化值还原文本比较文档工作区。
#[must_use]
pub fn normalize_compare_docs(raw: Option<&Value>) -> (Vec<CompareDoc>, Option<String>) {
    let Some(root) = raw.and_then(Value::as_object) else {
        return (Vec::new(), None);
    };
    let docs: Vec<CompareDoc> = root
        .get("docs")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(normalize_compare_doc).collect())
        .unwrap_or_default();
    let active = root
        .get("activeDocId")
        .and_then(Value::as_str)
        .filter(|id| docs.iter().any(|doc| doc.id == *id))
        .map(str::to_owned);
    (docs, active)
}

/// 序列化文本比较文档工作区。
#[must_use]
pub fn compare_docs_value(docs: &[CompareDoc], active_doc_id: Option<&str>) -> Value {
    json!({
        "docs": docs,
        "activeDocId": active_doc_id,
    })
}

/// 文本比较的三个忽略选项（默认忽略行尾空白，与 qraft 一致）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareOptions {
    /// 忽略空白差异（每行行尾空白）。
    pub ignore_whitespace: bool,
    /// 忽略大小写差异。
    pub ignore_case: bool,
    /// 忽略换行符差异（CRLF/LF）。
    pub ignore_eol: bool,
}

impl Default for CompareOptions {
    fn default() -> Self {
        Self {
            ignore_whitespace: true,
            ignore_case: false,
            ignore_eol: false,
        }
    }
}

/// 规整比较选项：缺字段或类型错误逐项回退默认。
#[must_use]
pub fn normalize_compare_options(raw: Option<&Value>) -> CompareOptions {
    let defaults = CompareOptions::default();
    let Some(root) = raw.and_then(Value::as_object) else {
        return defaults;
    };
    CompareOptions {
        ignore_whitespace: root
            .get("ignoreWhitespace")
            .and_then(Value::as_bool)
            .unwrap_or(defaults.ignore_whitespace),
        ignore_case: root
            .get("ignoreCase")
            .and_then(Value::as_bool)
            .unwrap_or(defaults.ignore_case),
        ignore_eol: root
            .get("ignoreEol")
            .and_then(Value::as_bool)
            .unwrap_or(defaults.ignore_eol),
    }
}

/// 序列化比较选项。
#[must_use]
pub fn compare_options_value(options: CompareOptions) -> Value {
    json!({
        "ignoreWhitespace": options.ignore_whitespace,
        "ignoreCase": options.ignore_case,
        "ignoreEol": options.ignore_eol,
    })
}

/// 解析 `sidebar.collapsed` 组折叠状态（只保留固定长度的布尔值）。
#[must_use]
pub fn normalize_collapsed(raw: Option<&Value>, count: usize) -> Vec<bool> {
    let mut collapsed = vec![false; count];
    if let Some(items) = raw.and_then(Value::as_array) {
        for (slot, value) in collapsed.iter_mut().zip(items) {
            *slot = value.as_bool().unwrap_or(false);
        }
    }
    collapsed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_docs_roundtrip_including_indent_override() {
        let mut doc = JsonDoc {
            id: "a".into(),
            title: "json-1".into(),
            auto_title: Some("json-1".into()),
            pinned: true,
            content: "{\"hello\":\"world\"}".into(),
            indent_override: Some(IndentChoice {
                size: 4,
                use_tabs: false,
            }),
        };
        doc.update_content("first line");
        assert_eq!(doc.title, "first line");
        assert_eq!(doc.auto_title.as_deref(), Some("json-1"));
        doc.rename("Renamed");
        doc.update_content("second line");
        assert_eq!(doc.title, "Renamed");
        assert!(doc.auto_title.is_none());

        let value = json_docs_value(std::slice::from_ref(&doc), Some("a"));
        let (docs, active) = normalize_json_docs(Some(&value));
        assert_eq!(docs, vec![doc]);
        assert_eq!(active.as_deref(), Some("a"));
    }

    #[test]
    fn json_docs_drop_invalid_items_and_active_id() {
        let raw = json!({
            "docs": [
                {"id": "ok", "title": "json-1", "content": 5},
                {"id": "no-title"},
                "not-an-object",
                {"id": "b", "title": "B", "pinned": "yes", "indentOverride": {"useTabs": false, "size": 99}}
            ],
            "activeDocId": "missing"
        });
        let (docs, active) = normalize_json_docs(Some(&raw));
        assert_eq!(docs.len(), 2);
        assert_eq!(docs[0].content, "");
        assert!(!docs[1].pinned);
        assert!(docs[1].indent_override.is_none());
        assert!(active.is_none());
    }

    #[test]
    fn markdown_docs_roundtrip_titles_and_dirty_state() {
        let mut doc = MarkdownDoc {
            id: "m1".into(),
            title: "md-1".into(),
            auto_title: Some("md-1".into()),
            pinned: false,
            content: String::new(),
            path: None,
            saved_content: None,
        };
        doc.update_content("# Hello Markdown\nbody");
        assert_eq!(doc.title, "Hello Markdown");
        assert!(doc.is_dirty());
        doc.mark_saved("C:/docs/note.md", "# Hello Markdown\nbody");
        assert_eq!(doc.title, "note.md");
        assert!(!doc.is_dirty());
        doc.update_content("# Changed\nbody");
        assert!(doc.is_dirty());
        assert_eq!(doc.title, "note.md");
        let value = markdown_docs_value(std::slice::from_ref(&doc), Some("m1"));
        let (docs, active) = normalize_markdown_docs(Some(&value));
        assert_eq!(docs, vec![doc]);
        assert_eq!(active.as_deref(), Some("m1"));
        assert_eq!(
            derive_markdown_title("## 中文标题"),
            Some("中文标题".to_owned())
        );
        assert_eq!(derive_markdown_title("ab"), None);
    }

    #[test]
    fn compare_docs_roundtrip_and_swap() {
        let mut doc = CompareDoc {
            id: "c1".into(),
            title: "compare-1".into(),
            auto_title: Some("compare-1".into()),
            pinned: false,
            original: "old".into(),
            modified: "new".into(),
            original_file_name: Some("a.txt".into()),
            modified_file_name: Some("b.txt".into()),
        };
        doc.swap();
        assert_eq!(doc.original, "new");
        assert_eq!(doc.original_file_name.as_deref(), Some("b.txt"));
        doc.set_side_file(true, "content", Some("source.rs"));
        assert_eq!(doc.title, "source.rs");
        assert_eq!(doc.original_file_name.as_deref(), Some("source.rs"));
        let value = compare_docs_value(std::slice::from_ref(&doc), Some("c1"));
        let (docs, active) = normalize_compare_docs(Some(&value));
        assert_eq!(docs, vec![doc]);
        assert_eq!(active.as_deref(), Some("c1"));
    }

    #[test]
    fn compare_options_defaults_ignore_whitespace() {
        let options = normalize_compare_options(None);
        assert!(options.ignore_whitespace);
        assert!(!options.ignore_case);
        assert!(!options.ignore_eol);
        let custom = normalize_compare_options(Some(&json!({
            "ignoreWhitespace": false,
            "ignoreCase": "nope"
        })));
        assert!(!custom.ignore_whitespace);
        assert!(!custom.ignore_case);
    }

    #[test]
    fn auto_number_uses_max_existing() {
        assert_eq!(
            next_auto_number("json-", ["json-1", "json-10", "other"]),
            11
        );
        assert_eq!(next_auto_number("json-", std::iter::empty()), 1);
    }

    #[test]
    fn collapsed_groups_normalize_length() {
        assert_eq!(
            normalize_collapsed(Some(&json!([true, "x", true])), 2),
            vec![true, false]
        );
        assert_eq!(normalize_collapsed(None, 3), vec![false; 3]);
    }
}

/// 正则测试工具跨重启保留的会话（对应 qraft `qraft.regex_lab.session.v1`）。
#[derive(Debug, Clone, PartialEq)]
pub struct RegexSession {
    /// 正则表达式。
    pub pattern: String,
    /// 标志字符串（含 `g`）。
    pub flags: String,
    /// 待匹配文本。
    pub test_text: String,
    /// 替换模板。
    pub substitution: String,
    /// 当前模式：`match` / `substitution` / `tests` / `tools`。
    pub mode: String,
    /// 单元测试用例数组（与 qraft 的 `cases` 同形）。
    pub cases: Value,
}

impl Default for RegexSession {
    fn default() -> Self {
        Self {
            pattern: String::new(),
            flags: "g".into(),
            test_text: String::new(),
            substitution: String::new(),
            mode: "match".into(),
            cases: Value::Array(Vec::new()),
        }
    }
}

/// 只允许 qraft 已知的正则标志字符。
fn sanitize_regex_flags(raw: &str) -> String {
    let mut flags = String::new();
    for ch in raw.chars() {
        if "gimsxURuy".contains(ch) && !flags.contains(ch) {
            flags.push(ch);
        }
    }
    if flags.is_empty() { "g".into() } else { flags }
}

/// 从持久化值还原正则测试会话；缺字段或类型错误时逐项回退默认值。
#[must_use]
pub fn normalize_regex_session(raw: Option<&Value>) -> RegexSession {
    let Some(root) = raw.and_then(Value::as_object) else {
        return RegexSession::default();
    };
    let string = |key: &str| {
        root.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let mode = match string("mode").as_str() {
        "substitution" => "substitution",
        "tests" => "tests",
        "tools" => "tools",
        _ => "match",
    };
    let cases = root
        .get("cases")
        .filter(|value| value.is_array())
        .cloned()
        .unwrap_or_else(|| Value::Array(Vec::new()));
    RegexSession {
        pattern: string("pattern"),
        flags: sanitize_regex_flags(&string("flags")),
        test_text: string("testText"),
        substitution: string("substitution"),
        mode: mode.to_owned(),
        cases,
    }
}

/// 序列化正则测试会话，字段名与 qraft 的 `RegexSession` 一致。
#[must_use]
pub fn regex_session_value(session: &RegexSession) -> Value {
    json!({
        "pattern": session.pattern,
        "flags": session.flags,
        "testText": session.test_text,
        "substitution": session.substitution,
        "mode": session.mode,
        "cases": session.cases,
    })
}

#[cfg(test)]
mod regex_session_tests {
    use super::*;

    #[test]
    fn regex_session_roundtrips_and_defaults_missing_fields() {
        let session = RegexSession {
            pattern: r"\d+".into(),
            flags: "gim".into(),
            test_text: "abc 123".into(),
            substitution: "N".into(),
            mode: "substitution".into(),
            cases: json!([{"description": "digits", "text": "42", "shouldMatch": true}]),
        };
        let value = regex_session_value(&session);
        assert_eq!(normalize_regex_session(Some(&value)), session);

        let restored = normalize_regex_session(Some(&json!({
            "pattern": "x",
            "flags": "gqz",
            "mode": "unknown",
            "cases": "bad"
        })));
        assert_eq!(restored.pattern, "x");
        assert_eq!(restored.flags, "g");
        assert_eq!(restored.test_text, "");
        assert_eq!(restored.substitution, "");
        assert_eq!(restored.mode, "match");
        assert_eq!(restored.cases, json!([]));

        assert_eq!(normalize_regex_session(None), RegexSession::default());
        assert_eq!(
            normalize_regex_session(Some(&json!({"mode": "tests", "cases": []}))).mode,
            "tests"
        );
    }
}
