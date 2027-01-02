//! 工具箱统一执行历史：只记录成功执行，预览截断到固定字符数。
//!
//! 字段与 qraft 后端历史条目一致，便于后续导出和历史面板展示。

use serde::Serialize;
use serde_json::{Value, json};

/// 内存与持久化中保留的最大历史条数。
pub const MAX_HISTORY_ENTRIES: usize = 200;
/// 输入、输出预览最多保留的字符数（按 Unicode 码点计）。
pub const PREVIEW_CHARS: usize = 200;

/// 一条工具执行历史。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryEntry {
    /// 工具标识。
    pub tool_id: String,
    /// 输入文本的前 [`PREVIEW_CHARS`] 个字符。
    pub input_summary: String,
    /// 输出文本的前 [`PREVIEW_CHARS`] 个字符。
    pub output_summary: String,
    /// 执行完成时的 Unix 毫秒时间戳。
    pub timestamp: u64,
    /// 执行耗时（毫秒）。
    pub duration_ms: u64,
}

impl HistoryEntry {
    /// 由完整输入、输出创建历史条目；预览按字符截断。
    #[must_use]
    pub fn new(tool_id: &str, input: &str, output: &str, timestamp: u64, duration_ms: u64) -> Self {
        Self {
            tool_id: tool_id.to_owned(),
            input_summary: preview(input),
            output_summary: preview(output),
            timestamp,
            duration_ms,
        }
    }
}

/// 返回文本的前 [`PREVIEW_CHARS`] 个字符。
#[must_use]
pub fn preview(text: &str) -> String {
    text.chars().take(PREVIEW_CHARS).collect()
}

/// 记录一次成功执行：新条目置顶，超出 `limit` 时丢弃最旧的条目；`limit` 为 0 表示不限制。
pub fn record_with_limit(entries: &mut Vec<HistoryEntry>, entry: HistoryEntry, limit: usize) {
    entries.insert(0, entry);
    if limit > 0 {
        entries.truncate(limit);
    }
}

/// 记录一次成功执行：新条目置顶，超出默认上限时丢弃最旧的条目。
pub fn record(entries: &mut Vec<HistoryEntry>, entry: HistoryEntry) {
    record_with_limit(entries, entry, MAX_HISTORY_ENTRIES);
}

/// 把历史数组序列化为 JSON 值。
#[must_use]
pub fn to_value(entries: &[HistoryEntry]) -> Value {
    serde_json::to_value(entries).unwrap_or_else(|_| Value::Array(Vec::new()))
}

/// 从持久化值还原历史数组；非法条目丢弃，保留顺序，最多保留 `limit` 条（0 表示不限制）。
#[must_use]
pub fn normalize_with_limit(raw: Option<&Value>, limit: usize) -> Vec<HistoryEntry> {
    let Some(items) = raw.and_then(Value::as_array) else {
        return Vec::new();
    };
    let cap = if limit == 0 { usize::MAX } else { limit };
    items
        .iter()
        .filter_map(|item| {
            let object = item.as_object()?;
            let tool_id = object
                .get("tool_id")
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty())?
                .to_owned();
            let input_summary = object
                .get("input_summary")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .chars()
                .take(PREVIEW_CHARS)
                .collect();
            let output_summary = object
                .get("output_summary")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .chars()
                .take(PREVIEW_CHARS)
                .collect();
            let timestamp = object.get("timestamp").and_then(Value::as_u64).unwrap_or(0);
            let duration_ms = object
                .get("duration_ms")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            Some(HistoryEntry {
                tool_id,
                input_summary,
                output_summary,
                timestamp,
                duration_ms,
            })
        })
        .take(cap)
        .collect()
}

/// 从持久化值还原历史数组；非法条目丢弃，保留顺序。
#[must_use]
pub fn normalize(raw: Option<&Value>) -> Vec<HistoryEntry> {
    normalize_with_limit(raw, MAX_HISTORY_ENTRIES)
}

/// 清空历史（由调用方决定是否保留固定条目；当前结构与 qraft 相同时全部清空）。
pub fn clear(entries: &mut Vec<HistoryEntry>) {
    entries.clear();
}

/// 判断一个 JSON 对象是否是合法的历史条目，供持久化测试与后续筛选使用。
#[must_use]
pub fn is_valid_entry(value: &Value) -> bool {
    value
        .as_object()
        .and_then(|object| object.get("tool_id"))
        .and_then(Value::as_str)
        .is_some_and(|id| !id.is_empty())
}

/// 构造持久化槽位的值，保持与 qraft 历史的字段名一致。
#[must_use]
pub fn slot_value(entries: &[HistoryEntry]) -> Value {
    json!({ "entries": to_value(entries) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_truncates_by_unicode_characters() {
        let long = "中".repeat(PREVIEW_CHARS + 10);
        let preview = preview(&long);
        assert_eq!(preview.chars().count(), PREVIEW_CHARS);
    }

    #[test]
    fn record_keeps_newest_and_caps_length() {
        let mut entries = Vec::new();
        for index in 0..(MAX_HISTORY_ENTRIES + 5) {
            record(
                &mut entries,
                HistoryEntry::new("json_formatter", &index.to_string(), "out", index as u64, 1),
            );
        }
        assert_eq!(entries.len(), MAX_HISTORY_ENTRIES);
        assert_eq!(
            entries[0].input_summary,
            (MAX_HISTORY_ENTRIES + 4).to_string()
        );
        assert_eq!(entries[MAX_HISTORY_ENTRIES - 1].input_summary, "5");
    }

    #[test]
    fn configurable_limit_caps_recording_and_normalization() {
        let mut entries = Vec::new();
        for index in 0..5 {
            record_with_limit(
                &mut entries,
                HistoryEntry::new("json_formatter", &index.to_string(), "out", index, 1),
                2,
            );
        }
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].input_summary, "4");
        assert_eq!(entries[1].input_summary, "3");
        // 0 表示不限制。
        for index in 5..8 {
            record_with_limit(
                &mut entries,
                HistoryEntry::new("json_formatter", &index.to_string(), "out", index, 1),
                0,
            );
        }
        assert_eq!(entries.len(), 5);
        let raw = to_value(&entries);
        assert_eq!(normalize_with_limit(Some(&raw), 3).len(), 3);
        assert_eq!(normalize_with_limit(Some(&raw), 0).len(), 5);
    }

    #[test]
    fn normalize_drops_invalid_entries_and_truncates_previews() {
        let long = "x".repeat(PREVIEW_CHARS + 1);
        let raw = json!([
            {"tool_id": "json_formatter", "input_summary": long, "output_summary": "", "timestamp": 10, "duration_ms": 2},
            {"tool_id": "", "input_summary": "bad"},
            {"input_summary": "missing id"},
            "not an object"
        ]);
        let entries = normalize(Some(&raw));
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].tool_id, "json_formatter");
        assert_eq!(entries[0].input_summary.chars().count(), PREVIEW_CHARS);
        assert_eq!(entries[0].timestamp, 10);
        assert_eq!(entries[0].duration_ms, 2);
        assert!(normalize(None).is_empty());
    }

    #[test]
    fn slot_value_roundtrip() {
        let entries = vec![HistoryEntry::new("base64_codec", "a", "YQ==", 7, 1)];
        let value = slot_value(&entries);
        let normalized = normalize(value.get("entries"));
        assert_eq!(normalized, entries);
        assert!(is_valid_entry(&json!({"tool_id": "text_compare"})));
        assert!(!is_valid_entry(&json!({})));
    }

    #[test]
    fn clear_removes_all_entries() {
        let mut entries = vec![HistoryEntry::new("json_formatter", "a", "b", 0, 0)];
        clear(&mut entries);
        assert!(entries.is_empty());
    }
}
