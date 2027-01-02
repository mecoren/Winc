//! 工具箱偏好的读取与写回：用户状态目录下的 `tool_prefs.json`。
//!
//! 文件格式与 qraft Tauri 壳的 `tool_prefs.*` 槽位一一对应：JSON 文档、历史、
//! 缩进，文本比较的文档与选项，以及侧栏分类折叠状态。写入采用原子替换，读不
//! 出来或格式损坏时回退默认，不阻塞启动。

use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use super::*;
use winc_toolkit::json_ops::IndentChoice;

/// 偏好写回的防抖窗口（毫秒），与自动格式的 400ms 错开。
const PREFS_SAVE_DELAY: Duration = Duration::from_millis(500);

/// 把界面缩进档位转为持久化用的 `IndentChoice`；`size` 为切回空格时使用的空格数。
pub(super) fn indent_to_choice(indent: json::Indent, size: u32) -> IndentChoice {
    if indent.is_tab() {
        IndentChoice {
            size: if (1..=8).contains(&size) { size } else { 2 },
            use_tabs: true,
        }
    } else {
        IndentChoice {
            size: u32::try_from(indent.spaces()).unwrap_or(2),
            use_tabs: false,
        }
    }
}

/// 从持久化的 `IndentChoice` 还原界面缩进档位；非法档位回退 2 空格。
pub(super) fn indent_from_choice(choice: IndentChoice) -> json::Indent {
    json::Indent::from_choice(choice.use_tabs, choice.size)
}

/// 安排一次偏好写回（500ms 后由 `toolkit_tick` 落盘，合并连续修改）。
pub(super) fn schedule_save(app: &mut App) {
    app.toolkit.prefs_due = Some(Instant::now() + PREFS_SAVE_DELAY);
}

/// 从 `tool_prefs.json` 还原工具箱状态；文件不存在或损坏时保持默认。
#[allow(
    clippy::disallowed_methods,
    reason = "只访问本机：工具偏好文件位于用户状态目录"
)]
pub(crate) fn load_prefs(app: &mut App) {
    let Some(path) = app.toolkit.prefs_path.clone() else {
        return;
    };
    // 文件不存在或损坏时也记下默认状态快照，之后保存不会把其他窗口先写入的槽位当成自己的修改。
    app.toolkit.prefs_baseline = Some(managed_values(app));
    let Some(text) = read_file(&path) else {
        return;
    };
    let Ok(root) = serde_json::from_str::<Value>(&text) else {
        return;
    };
    let Some(root) = root.as_object() else {
        return;
    };
    let (docs, active) =
        winc_toolkit::prefs::normalize_json_docs(root.get("json_formatter_docs_v1"));
    app.toolkit.json_docs = docs;
    app.toolkit.json_active = active;
    app.toolkit.json_history =
        winc_toolkit::json_ops::normalize_history(root.get("json_formatter_history_v1"));
    let (docs, active) =
        winc_toolkit::prefs::normalize_compare_docs(root.get("text_compare_docs_v1"));
    app.toolkit.compare_docs = docs;
    app.toolkit.compare_active = active;
    let (docs, active) = winc_toolkit::prefs::normalize_markdown_docs(
        root.get("markdown_preview_docs_v1")
            .or_else(|| root.get("markdown_docs_v1")),
    );
    app.toolkit.markdown_docs = docs;
    app.toolkit.markdown_active = active;
    let options =
        winc_toolkit::prefs::normalize_compare_options(root.get("text_compare_options_v1"));
    app.compare_apply_options(options);
    app.toolkit.regex_session =
        winc_toolkit::prefs::normalize_regex_session(root.get("regex_lab_session_v1"));
    let choice = winc_toolkit::json_ops::indent_choice_from_prefs(root.get("json_formatter"));
    app.toolkit.indent = indent_from_choice(choice);
    app.toolkit.indent_size = if (1..=8).contains(&choice.size) {
        choice.size
    } else {
        2
    };
    let limit = app.tools_history_limit();
    app.toolkit.history =
        winc_toolkit::history::normalize_with_limit(root.get("tool_history_v1"), limit);
    // 旧版按 3 个分组保存折叠状态，迁移到按 8 个分类槽位保存的 v2。
    let mut collapsed = if root.contains_key("sidebar_collapsed_v2") {
        winc_toolkit::prefs::normalize_collapsed(root.get("sidebar_collapsed_v2"), TOOL_GROUP_COUNT)
    } else {
        let mut migrated = vec![false; TOOL_GROUP_COUNT];
        if let Some(items) = root.get("sidebar_collapsed_v1").and_then(Value::as_array) {
            for (slot, value) in [0, 2, 6].into_iter().zip(items) {
                migrated[slot] = value.as_bool().unwrap_or(false);
            }
        }
        migrated
    };
    collapsed.resize(TOOL_GROUP_COUNT, false);
    for (slot, value) in app.toolkit.collapsed.iter_mut().zip(collapsed) {
        *slot = value;
    }
    app.toolkit.prefs_baseline = Some(managed_values(app));
}

/// 构造本窗口当前管理的全部偏好槽位（不读写文件、不触发文档同步）。
fn managed_values(app: &App) -> Map<String, Value> {
    let compare_docs: Vec<winc_toolkit::prefs::CompareDoc> = app
        .toolkit
        .compare_docs
        .iter()
        .cloned()
        .map(|mut doc| {
            doc.original = truncate_persisted(&doc.original);
            doc.modified = truncate_persisted(&doc.modified);
            doc
        })
        .collect();
    let mut values = Map::new();
    values.insert(
        "text_compare_docs_v1".into(),
        winc_toolkit::prefs::compare_docs_value(
            &compare_docs,
            app.toolkit.compare_active.as_deref(),
        ),
    );
    values.insert(
        "text_compare_options_v1".into(),
        winc_toolkit::prefs::compare_options_value(app.compare_options_value()),
    );
    values.insert(
        "json_formatter_docs_v1".into(),
        winc_toolkit::prefs::json_docs_value(
            &app.toolkit.json_docs,
            app.toolkit.json_active.as_deref(),
        ),
    );
    values.insert(
        "markdown_preview_docs_v1".into(),
        winc_toolkit::prefs::markdown_docs_value(
            &app.toolkit.markdown_docs,
            app.toolkit.markdown_active.as_deref(),
        ),
    );
    values.insert(
        "json_formatter_history_v1".into(),
        winc_toolkit::prefs::json_history_value(&app.toolkit.json_history),
    );
    values.insert(
        "tool_history_v1".into(),
        winc_toolkit::history::to_value(&app.toolkit.history),
    );
    values.insert(
        "regex_lab_session_v1".into(),
        winc_toolkit::prefs::regex_session_value(&app.toolkit.regex_session),
    );
    let choice = indent_to_choice(app.toolkit.indent, app.json_indent_size());
    values.insert(
        "json_formatter".into(),
        json!({ "values": { "indent": choice } }),
    );
    values.insert("sidebar_collapsed_v2".into(), json!(app.toolkit.collapsed));
    values
}

/// 把当前工具箱状态写回 `tool_prefs.json`；没有路径时只保留在内存中。
pub(crate) fn save_prefs(app: &mut App) {
    app.toolkit.prefs_due = None;
    let Some(path) = app.toolkit.prefs_path.clone() else {
        return;
    };
    if app.toolkit.json_active.is_some() && app.toolkit.json.input.is_some() {
        app.json_sync_active_content();
    }
    if app.toolkit.compare_active.is_some() && app.toolkit.compare.input.is_some() {
        app.compare_sync_active_content();
    }
    if app.toolkit.active == Some(ToolId::Generic("markdown_editor"))
        && app.toolkit.markdown_active.is_some()
        && app.toolkit.generic.input.is_some()
    {
        app.markdown_sync_active_content();
    }
    let mut root = read_root(&path);
    let values = managed_values(app);
    let mut baseline = Map::new();
    for (key, value) in values {
        let unchanged = app
            .toolkit
            .prefs_baseline
            .as_ref()
            .and_then(|known| known.get(&key))
            .is_some_and(|known| known == &value);
        if !unchanged || !root.contains_key(&key) {
            // `json_formatter` 槽位与 qraft 共用：只更新本窗口管理的缩进，保留槽内其他设置。
            let value = if key == "json_formatter" {
                merge_json_formatter_slot(&root, value)
            } else {
                value
            };
            root.insert(key.clone(), value.clone());
            baseline.insert(key, value);
        } else {
            baseline.insert(key, value);
        }
    }
    root.remove("markdown_docs_v1");
    root.remove("sidebar_collapsed_v1");
    let Ok(text) = serde_json::to_string_pretty(&Value::Object(root)) else {
        return;
    };
    if winc_config::files::write_private(&path, text).is_ok() {
        app.toolkit.prefs_baseline = Some(baseline);
    }
}

/// 合并 `tool_prefs.json_formatter` 槽位：保留现有对象及 `values` 中的其他键，只用新值覆盖缩进。
fn merge_json_formatter_slot(root: &Map<String, Value>, value: Value) -> Value {
    let Some(existing) = root.get("json_formatter").and_then(Value::as_object) else {
        return value;
    };
    let mut merged = existing.clone();
    if let Some(update) = value.as_object() {
        for (key, next) in update {
            if key == "values"
                && let (Some(old_values), Some(new_values)) = (
                    merged.get_mut(key).and_then(Value::as_object_mut),
                    next.as_object(),
                )
            {
                for (inner_key, inner_value) in new_values {
                    old_values.insert(inner_key.clone(), inner_value.clone());
                }
            } else {
                merged.insert(key.clone(), next.clone());
            }
        }
    }
    Value::Object(merged)
}

/// 读取偏好文件文本；不存在、为空或读取失败时返回 `None`。
#[allow(
    clippy::disallowed_methods,
    reason = "只访问本机：工具偏好文件位于用户状态目录"
)]
fn read_file(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    (!text.trim().is_empty()).then_some(text)
}

/// 持久化的比较文档单侧内容上限（字节），与 qraft 的 512KB 限制一致。
const COMPARE_PERSIST_LIMIT: usize = 512 * 1024;

fn truncate_persisted(text: &str) -> String {
    if text.len() <= COMPARE_PERSIST_LIMIT {
        return text.to_owned();
    }
    let mut end = COMPARE_PERSIST_LIMIT;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

/// 读入现有偏好对象以保留本模块暂不管理的键；读不到或损坏时返回空对象。
#[allow(
    clippy::disallowed_methods,
    reason = "只访问本机：工具偏好文件位于用户状态目录"
)]
fn read_root(path: &Path) -> Map<String, Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default()
}
