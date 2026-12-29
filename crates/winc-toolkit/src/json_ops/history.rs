//! JSON 历史记录与缩进偏好。

use serde::{Deserialize, Serialize};
use serde_json::Value;
// ============================================================
// 文档历史（tool_prefs.json_formatter_history_v1）
// ============================================================

/// 历史最大条数（与 Tauri `MAX_HISTORY_ITEMS` 一致，超出淘汰最旧未固定条目）。
pub const MAX_HISTORY_ITEMS: usize = 50;

/// 单条历史最大字符数（与 Tauri `MAX_HISTORY_ITEM_CHARS` 一致，避免配置文件膨胀）。
pub const MAX_HISTORY_ITEM_CHARS: usize = 256 * 1024;

/// 同一编辑会话的合并窗口（毫秒，与 Tauri `COALESCE_WINDOW_MS` 一致）。
pub const HISTORY_COALESCE_WINDOW_MS: i64 = 8000;

/// 历史标题最大显示长度（等价 Tauri `TITLE_MAX`）。
const HISTORY_TITLE_MAX: usize = 32;

/// 内容派生标题的门槛（首个非空行需超过该字符数才派生）。
const HISTORY_TITLE_MIN: usize = 3;

/// 一条工具本地历史（完整输入快照，可还原）。
///
/// 字段名与 `config.json` 的 `tool_prefs.json_formatter_history_v1` 对齐：
/// 毫秒时间戳字段名沿用 Tauri 端的 `timestamp`（GPUI 内部名为 `saved_at_ms`），
/// 旧 GPUI 构建写下的 `savedAtMs` 经 `alias` 仍可读；两个壳共用同一槽位，
/// 写侧必须保持 Tauri 可读。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonHistoryEntry {
    /// 唯一标识。
    pub id: String,
    /// 展示标题。
    pub title: String,
    /// 完整输入快照。
    pub content: String,
    /// 保存时间（毫秒时间戳）。
    #[serde(default, rename = "timestamp", alias = "savedAtMs")]
    pub saved_at_ms: i64,
    /// 是否固定（固定条目不会被裁剪）。
    #[serde(default)]
    pub pinned: bool,
}

/// 由内容推导标题：取首个非空行并去除首尾空白，超长截断加省略号。
///
/// 首个非空行未超过 3 个字符时返回 `None`，避免输入一个 `{` 就把标题
/// 换成碎片文本（与 Tauri `deriveTitleFromContent` 同口径）。
#[must_use]
pub fn derive_title_from_content(content: &str) -> Option<String> {
    for line in content.split('\n') {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let count = trimmed.chars().count();
        if count <= HISTORY_TITLE_MIN {
            return None;
        }
        return Some(if count > HISTORY_TITLE_MAX {
            let mut title: String = trimmed.chars().take(HISTORY_TITLE_MAX).collect();
            title.push('…');
            title
        } else {
            trimmed.to_string()
        });
    }
    None
}

/// 记录一条历史：空内容 / 超大内容跳过。
///
/// 顺序与 Tauri 一致——先按完整内容去重（命中提升到最前并刷新时间），
/// 再把最新一条未固定且处于 8s 合并窗口内的记录原位覆盖，最后追加新条目
/// 并按条数上限淘汰最旧未固定条目（全固定时淘汰最旧）。
///
/// 返回是否真的写入了历史（供调用方决定是否触发持久化）。
pub fn record_history(
    entries: &mut Vec<JsonHistoryEntry>,
    content: &str,
    now_ms: i64,
    new_id: String,
) -> bool {
    if content.trim().is_empty() || content.chars().count() > MAX_HISTORY_ITEM_CHARS {
        return false;
    }

    if let Some(index) = entries.iter().position(|entry| entry.content == content) {
        let mut entry = entries.remove(index);
        entry.saved_at_ms = now_ms;
        entries.insert(0, entry);
        return true;
    }

    if let Some(newest) = entries.first_mut()
        && !newest.pinned
        && now_ms.saturating_sub(newest.saved_at_ms) <= HISTORY_COALESCE_WINDOW_MS
    {
        if let Some(title) = derive_title_from_content(content) {
            newest.title = title;
        }
        newest.content = content.to_string();
        newest.saved_at_ms = now_ms;
        return true;
    }

    entries.insert(
        0,
        JsonHistoryEntry {
            id: new_id,
            title: derive_title_from_content(content).unwrap_or_else(|| String::from("json")),
            content: content.to_string(),
            saved_at_ms: now_ms,
            pinned: false,
        },
    );
    cap_history(entries);
    true
}

/// 条数上限裁剪：从最旧端淘汰首个未固定条目；全固定时淘汰最旧条目。
fn cap_history(entries: &mut Vec<JsonHistoryEntry>) {
    while entries.len() > MAX_HISTORY_ITEMS {
        let victim = entries
            .iter()
            .rposition(|entry| !entry.pinned)
            .unwrap_or(entries.len() - 1);
        entries.remove(victim);
    }
}

/// 把持久化读出的任意形状规整为合法历史数组；坏条目逐条丢弃。
#[must_use]
pub fn normalize_history(raw: Option<&Value>) -> Vec<JsonHistoryEntry> {
    let Some(Value::Array(items)) = raw else {
        return Vec::new();
    };
    items.iter().filter_map(normalize_history_item).collect()
}

fn normalize_history_item(value: &Value) -> Option<JsonHistoryEntry> {
    let id = value.get("id").and_then(Value::as_str)?;
    if id.is_empty() {
        return None;
    }
    let content = value.get("content").and_then(Value::as_str)?.to_string();
    let title = value
        .get("title")
        .and_then(Value::as_str)
        .filter(|title| !title.is_empty())
        .map_or_else(
            || derive_title_from_content(&content).unwrap_or_else(|| String::from("json")),
            ToString::to_string,
        );
    let saved_at_ms = value
        .get("savedAtMs")
        .or_else(|| value.get("timestamp"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let pinned = value
        .get("pinned")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Some(JsonHistoryEntry {
        id: id.to_string(),
        title,
        content,
        saved_at_ms,
        pinned,
    })
}

/// 相对时间短标签（`12s` / `3m` / `2h` / `4d`）。
///
/// 不引入新 i18n 文案：单位后缀与仓库既有的 `L:C` / `ms` 一样属于
/// 技术性只读展示，不随语言翻译。
#[must_use]
pub fn relative_time_label(saved_at_ms: i64, now_ms: i64) -> String {
    let seconds = now_ms.saturating_sub(saved_at_ms).max(0) / 1000;
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3_600 {
        format!("{}m", seconds / 60)
    } else if seconds < 86_400 {
        format!("{}h", seconds / 3_600)
    } else {
        format!("{}d", seconds / 86_400)
    }
}

// ============================================================
// 缩进档位（tool_prefs.json_formatter）
// ============================================================

/// 缩进选择：空格数 + 是否使用 Tab（与 Tauri `JsonIndent` 同形）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndentChoice {
    /// 每层缩进的空格数。
    pub size: u32,
    /// 是否使用制表符缩进。
    pub use_tabs: bool,
}

impl Default for IndentChoice {
    fn default() -> Self {
        Self {
            size: 2,
            use_tabs: false,
        }
    }
}

/// 合法空格数档位 1..=8；越界回退 2（与设置页读侧上限一致）。
fn sanitize_indent_size(value: u64) -> u32 {
    if (1..=8).contains(&value) {
        u32::try_from(value).unwrap_or(2)
    } else {
        2
    }
}

/// 从 `tool_prefs.json_formatter` 整槽解析缩进。
///
/// 兼容两种历史形状：数字（旧版只存空格数）与 `{ useTabs, size }` 对象；
/// 缺失或非法一律回退 2 空格。
#[must_use]
pub fn indent_choice_from_prefs(slot: Option<&Value>) -> IndentChoice {
    let Some(indent) = slot
        .and_then(|slot| slot.get("values"))
        .and_then(|values| values.get("indent"))
    else {
        return IndentChoice::default();
    };
    match indent {
        Value::Number(number) => IndentChoice {
            size: sanitize_indent_size(number.as_u64().unwrap_or(2)),
            use_tabs: false,
        },
        Value::Object(map) => IndentChoice {
            size: sanitize_indent_size(map.get("size").and_then(Value::as_u64).unwrap_or(2)),
            use_tabs: map.get("useTabs").and_then(Value::as_bool).unwrap_or(false),
        },
        _ => IndentChoice::default(),
    }
}

/// 解析配置栏缩进选项（`2` / `4` / `8` / `Tab`）；未知识别回退 2 空格。
#[must_use]
pub fn parse_indent_option(option: Option<&str>) -> IndentChoice {
    match option {
        Some("4") => IndentChoice {
            size: 4,
            use_tabs: false,
        },
        Some("8") => IndentChoice {
            size: 8,
            use_tabs: false,
        },
        Some("Tab") => IndentChoice {
            size: 2,
            use_tabs: true,
        },
        _ => IndentChoice::default(),
    }
}

/// 缩进选项在 `["2", "4", "8", "Tab"]` 中的下标。
#[must_use]
pub const fn indent_option_index(choice: IndentChoice) -> usize {
    if choice.use_tabs {
        3
    } else {
        match choice.size {
            4 => 1,
            8 => 2,
            _ => 0,
        }
    }
}
