//! JSON 树形视图：把 JSON 值展开为可折叠的行，并推断字符串叶子的内容类型（URL / 颜色 / ISO 时间）。
//!
//! 语义与 qraft 的树形视图一致：容器默认只展开前两层，每个容器最多渲染
//! [`MAX_TREE_CHILDREN`] 个子节点，超出的部分用一行省略提示表示。

use std::collections::HashSet;

use serde_json::Value;

/// 每个容器最多渲染的子节点数。
pub const MAX_TREE_CHILDREN: usize = 1000;
/// 收集容器路径的条数上限，避免超大文档占满内存。
pub const MAX_EXPAND_PATHS: usize = 5000;

/// 树节点的值类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeKind {
    /// 对象。
    Object,
    /// 数组。
    Array,
    /// 字符串。
    String,
    /// 数字。
    Number,
    /// 布尔值。
    Bool,
    /// `null`。
    Null,
}

/// 字符串叶子推断出的内容类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InferredKind {
    /// HTTP(S) 链接。
    Url,
    /// `#RGB` / `#RGBA` / `#RRGGBB` / `#RRGGBBAA` 颜色。
    Color,
    /// ISO 8601 日期时间。
    Date,
}

/// 字符串叶子的推断标签：类型与原始值（点击复制）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InferredTag {
    /// 推断出的类型。
    pub kind: InferredKind,
    /// 原始字符串值。
    pub value: String,
}

/// 树形视图中的一行。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRow {
    /// 节点路径，例如 `$.store.book[0]`。
    pub path: String,
    /// 相对根节点的深度，根为 0。
    pub depth: usize,
    /// 键名；根节点与数组元素使用 `$` / `[index]`。
    pub key: String,
    /// 值的展示文本；省略提示行为 `None`。
    pub value: Option<String>,
    /// 完整 JSON 文本（复制值用；容器是完整子树）。
    pub raw: String,
    /// 是否可展开（非空对象或数组）。
    pub expandable: bool,
    /// 当前是否展开。
    pub expanded: bool,
    /// 值的类型。
    pub kind: TreeKind,
    /// 字符串叶子推断出的 URL / 颜色 / 日期标签。
    pub inferred: Option<InferredTag>,
    /// 该容器被截断的子节点数；大于 0 时本行是「其余 N 项」提示行。
    pub hidden: usize,
}

/// 展开后的树：可见行、全部容器路径与是否为标量。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TreeData {
    /// 当前可见的行（遵循折叠状态）。
    pub rows: Vec<TreeRow>,
    /// 全部容器节点的路径（展开全部 / 收起全部使用）。
    pub all_paths: Vec<String>,
    /// 根节点是否为标量（非对象、非数组）。
    pub primitive: bool,
}

impl TreeData {
    /// 展开 `value` 为树；`collapsed` 为 `None` 时默认只展开前两层。
    pub fn collect(value: &Value, collapsed: Option<&HashSet<String>>) -> Self {
        let mut containers = Vec::new();
        collect_container_paths(value, "$", 0, &mut containers);
        let all_paths: Vec<String> = containers.iter().map(|(path, _)| path.clone()).collect();
        let default_collapsed;
        let collapsed = match collapsed {
            Some(collapsed) => collapsed,
            None => {
                default_collapsed = containers
                    .iter()
                    .filter(|(_, depth)| *depth >= 2)
                    .map(|(path, _)| path.clone())
                    .collect();
                &default_collapsed
            }
        };
        let mut rows = Vec::new();
        collect_rows(value, "$", "$", 0, collapsed, &mut rows);
        let primitive = !matches!(value, Value::Object(_) | Value::Array(_));
        Self {
            rows,
            all_paths,
            primitive,
        }
    }

    /// 默认折叠的路径：深度大于等于 2 的容器。
    pub fn default_collapsed(value: &Value) -> HashSet<String> {
        let mut containers = Vec::new();
        collect_container_paths(value, "$", 0, &mut containers);
        containers
            .into_iter()
            .filter(|(_, depth)| *depth >= 2)
            .map(|(path, _)| path)
            .collect()
    }
}

/// 把 JSON 值展开成可见行（遵循折叠状态）。
fn collect_rows(
    value: &Value,
    path: &str,
    key: &str,
    depth: usize,
    collapsed: &HashSet<String>,
    rows: &mut Vec<TreeRow>,
) {
    let expandable = matches!(value, Value::Object(map) if !map.is_empty())
        || matches!(value, Value::Array(list) if !list.is_empty());
    let expanded = expandable && !collapsed.contains(path);
    let (preview, kind, inferred) = match value {
        Value::Object(map) => (Some(format!("{{{}}}", map.len())), TreeKind::Object, None),
        Value::Array(list) => (Some(format!("[{}]", list.len())), TreeKind::Array, None),
        Value::String(text) => {
            let inferred = infer_content_kind(text).map(|kind| InferredTag {
                kind,
                value: text.clone(),
            });
            (Some(format!("\"{text}\"")), TreeKind::String, inferred)
        }
        Value::Number(number) => (Some(number.to_string()), TreeKind::Number, None),
        Value::Bool(flag) => (Some(flag.to_string()), TreeKind::Bool, None),
        Value::Null => (Some("null".to_owned()), TreeKind::Null, None),
    };
    rows.push(TreeRow {
        path: path.to_owned(),
        depth,
        key: key.to_owned(),
        value: preview,
        raw: serde_json::to_string(value).unwrap_or_default(),
        expandable,
        expanded,
        kind,
        inferred,
        hidden: 0,
    });
    if !expanded {
        return;
    }
    match value {
        Value::Object(map) => {
            let hidden = map.len().saturating_sub(MAX_TREE_CHILDREN);
            for (child_key, child) in map.iter().take(MAX_TREE_CHILDREN) {
                collect_rows(
                    child,
                    &format!("{path}.{child_key}"),
                    child_key,
                    depth + 1,
                    collapsed,
                    rows,
                );
            }
            if hidden > 0 {
                rows.push(hidden_children_row(path, depth + 1, hidden));
            }
        }
        Value::Array(list) => {
            let hidden = list.len().saturating_sub(MAX_TREE_CHILDREN);
            for (index, child) in list.iter().take(MAX_TREE_CHILDREN).enumerate() {
                collect_rows(
                    child,
                    &format!("{path}[{index}]"),
                    &format!("[{index}]"),
                    depth + 1,
                    collapsed,
                    rows,
                );
            }
            if hidden > 0 {
                rows.push(hidden_children_row(path, depth + 1, hidden));
            }
        }
        _ => {}
    }
}

/// 「已省略其余 N 个子节点」占位行；不可折叠、不提供复制动作。
fn hidden_children_row(path: &str, depth: usize, hidden: usize) -> TreeRow {
    TreeRow {
        path: format!("{path}.__hidden"),
        depth,
        key: String::new(),
        value: None,
        raw: String::new(),
        expandable: false,
        expanded: false,
        kind: TreeKind::Null,
        inferred: None,
        hidden,
    }
}

/// 收集容器（对象 / 数组）路径与深度：默认折叠、展开全部与收起全部都使用它。
fn collect_container_paths(
    value: &Value,
    path: &str,
    depth: usize,
    out: &mut Vec<(String, usize)>,
) {
    if out.len() >= MAX_EXPAND_PATHS {
        return;
    }
    match value {
        Value::Array(items) => {
            out.push((path.to_owned(), depth));
            for (index, item) in items.iter().enumerate() {
                collect_container_paths(item, &format!("{path}[{index}]"), depth + 1, out);
            }
        }
        Value::Object(map) => {
            out.push((path.to_owned(), depth));
            for (key, item) in map {
                collect_container_paths(item, &format!("{path}.{key}"), depth + 1, out);
            }
        }
        _ => {}
    }
}

/// 推断字符串叶子的内容类型；只对确凿形态返回，避免把普通字符串误标。
pub fn infer_content_kind(value: &str) -> Option<InferredKind> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if (lower.starts_with("http://") || lower.starts_with("https://"))
        && !trimmed.chars().any(char::is_whitespace)
    {
        return Some(InferredKind::Url);
    }
    if trimmed.starts_with('#')
        && matches!(trimmed.len(), 4 | 5 | 7 | 9)
        && trimmed[1..].chars().all(|ch| ch.is_ascii_hexdigit())
    {
        return Some(InferredKind::Color);
    }
    if is_iso_datetime(trimmed) {
        return Some(InferredKind::Date);
    }
    None
}

/// 严格 ISO 8601 日期时间：`YYYY-MM-DDTHH:MM[:SS[.fff]][Z|±HH:MM]`（仅日期不推断）。
pub fn is_iso_datetime(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() < 16
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
    {
        return false;
    }
    let digits = |mut range: std::ops::Range<usize>| {
        range.clone().count() > 0 && range.all(|i| bytes[i].is_ascii_digit())
    };
    if !(digits(0..4) && digits(5..7) && digits(8..10) && digits(11..13) && digits(14..16)) {
        return false;
    }
    let mut index = 16;
    if bytes.get(index) == Some(&b':') {
        if !digits(index + 1..index + 3) {
            return false;
        }
        index += 3;
        if bytes.get(index) == Some(&b'.') {
            index += 1;
            let start = index;
            while bytes.get(index).is_some_and(u8::is_ascii_digit) {
                index += 1;
            }
            let count = index - start;
            if !(1..=9).contains(&count) {
                return false;
            }
        }
    }
    match bytes.get(index) {
        None => true,
        Some(b'Z' | b'z') => index + 1 == bytes.len(),
        Some(b'+' | b'-') => {
            index + 6 == bytes.len()
                && bytes[index + 3] == b':'
                && digits(index + 1..index + 3)
                && digits(index + 4..index + 6)
        }
        _ => false,
    }
}

/// 解析 `#RGB` / `#RGBA` / `#RRGGBB` / `#RRGGBBAA` 为 (0xRRGGBB, alpha)。
pub fn parse_inferred_color(value: &str) -> Option<(u32, f32)> {
    let hex = value.trim().strip_prefix('#')?;
    let expand = |byte: u8| -> u8 {
        (byte as char)
            .to_digit(16)
            .and_then(|digit| u8::try_from(digit * 17).ok())
            .unwrap_or(0)
    };
    let bytes = hex.as_bytes();
    let (rgb, alpha) = match bytes.len() {
        3 => {
            let (r, g, b) = (expand(bytes[0]), expand(bytes[1]), expand(bytes[2]));
            (
                (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b),
                1.0,
            )
        }
        4 => {
            let (r, g, b, a) = (
                expand(bytes[0]),
                expand(bytes[1]),
                expand(bytes[2]),
                expand(bytes[3]),
            );
            (
                (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b),
                f32::from(a) / 255.0,
            )
        }
        6 => (u32::from_str_radix(hex, 16).ok()?, 1.0),
        8 => {
            let rgb = u32::from_str_radix(&hex[..6], 16).ok()?;
            let alpha = u8::try_from(u32::from_str_radix(&hex[6..], 16).ok()?).ok()?;
            (rgb, f32::from(alpha) / 255.0)
        }
        _ => return None,
    };
    Some((rgb, alpha))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn infers_url_color_and_iso_datetime_without_false_positives() {
        assert_eq!(
            infer_content_kind("https://example.com/a?b=1"),
            Some(InferredKind::Url)
        );
        assert_eq!(infer_content_kind("ftp://example.com"), None);
        assert_eq!(infer_content_kind("https://example.com/a b"), None);
        assert_eq!(infer_content_kind("#3B82F6"), Some(InferredKind::Color));
        assert_eq!(infer_content_kind("#abc"), Some(InferredKind::Color));
        assert_eq!(infer_content_kind("#abcd"), Some(InferredKind::Color));
        assert_eq!(infer_content_kind("#11223344"), Some(InferredKind::Color));
        assert_eq!(infer_content_kind("#12345"), None);
        assert_eq!(infer_content_kind("#xyz"), None);
        assert_eq!(
            infer_content_kind("2026-12-24T06:30:00Z"),
            Some(InferredKind::Date)
        );
        assert_eq!(
            infer_content_kind("2026-12-24T06:30"),
            Some(InferredKind::Date)
        );
        assert_eq!(
            infer_content_kind("2026-12-24T06:30:00.123+08:00"),
            Some(InferredKind::Date)
        );
        assert_eq!(infer_content_kind("2026-12-24"), None);
        assert_eq!(infer_content_kind("notepad.exe"), None);
        assert_eq!(infer_content_kind(""), None);
        assert_eq!(parse_inferred_color("#3B82F6"), Some((0x003B_82F6, 1.0)));
        assert_eq!(parse_inferred_color("#fff"), Some((0x00FF_FFFF, 1.0)));
        let (rgb, alpha) = parse_inferred_color("#11223380").expect("rgba color");
        assert_eq!(rgb, 0x0011_2233);
        assert!((alpha - 128.0 / 255.0).abs() < f32::EPSILON);
    }

    #[test]
    fn default_collapse_expands_only_first_two_levels() {
        let value = json!({"a": {"b": {"c": 1}}, "d": [1, 2]});
        let data = TreeData::collect(&value, None);
        let keys: Vec<&str> = data.rows.iter().map(|row| row.key.as_str()).collect();
        // 根（0）→ a（1）→ b（2，已折叠）→ d（1）→ 数组元素（2）。
        assert_eq!(keys, ["$", "a", "b", "d", "[0]", "[1]"]);
        assert!(!data.primitive);
        assert_eq!(data.all_paths, ["$", "$.a", "$.a.b", "$.d"]);
        assert!(
            data.rows
                .iter()
                .any(|row| row.path == "$.a.b" && !row.expanded)
        );
    }

    #[test]
    fn explicit_collapsed_set_controls_expansion() {
        let value = json!({"a": {"b": 1}, "c": 2});
        let collapsed: HashSet<String> = ["$".to_owned()].into_iter().collect();
        let data = TreeData::collect(&value, Some(&collapsed));
        assert_eq!(data.rows.len(), 1, "根折叠后只显示根一行");
        assert!(!data.rows[0].expanded);
    }

    #[test]
    fn collect_tree_caps_children_and_marks_hidden_count() {
        let value = json!((0..1005).collect::<Vec<_>>());
        let data = TreeData::collect(&value, Some(&HashSet::new()));
        // 根 + 1000 个子节点 + 1 条省略提示。
        assert_eq!(data.rows.len(), 1002);
        let last = data.rows.last().expect("hidden row");
        assert_eq!(last.hidden, 5);
        assert!(!last.expandable);
        assert!(last.value.is_none());
    }

    #[test]
    fn scalar_root_is_primitive() {
        let data = TreeData::collect(&json!(42), None);
        assert!(data.primitive);
        assert_eq!(data.rows.len(), 1);
        assert_eq!(data.rows[0].value.as_deref(), Some("42"));
        assert_eq!(data.rows[0].kind, TreeKind::Number);
        assert!(data.all_paths.is_empty());
    }

    #[test]
    fn rows_carry_raw_json_and_inferred_tags() {
        let value =
            json!({"url": "https://example.com", "color": "#3B82F6", "at": "2026-12-24T06:30:00Z"});
        let data = TreeData::collect(&value, Some(&HashSet::new()));
        let url = data
            .rows
            .iter()
            .find(|row| row.key == "url")
            .expect("url row");
        assert_eq!(url.raw, "\"https://example.com\"");
        assert_eq!(
            url.inferred.as_ref().map(|tag| tag.kind),
            Some(InferredKind::Url)
        );
        let color = data
            .rows
            .iter()
            .find(|row| row.key == "color")
            .expect("color row");
        assert_eq!(
            color.inferred.as_ref().map(|tag| tag.kind),
            Some(InferredKind::Color)
        );
        let at = data
            .rows
            .iter()
            .find(|row| row.key == "at")
            .expect("date row");
        assert_eq!(
            at.inferred.as_ref().map(|tag| tag.kind),
            Some(InferredKind::Date)
        );
    }
}
