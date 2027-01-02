//! 统一执行历史的记录与持久化测试。

use super::*;
use winit::keyboard::{Key, NamedKey};

#[test]
fn successful_json_run_records_history_and_persists() {
    let dir = tempfile::tempdir().expect("临时目录");
    let prefs = dir.path().join("tool_prefs.json");
    let mut app = toolkit_app();
    app.toolkit.prefs_path = Some(prefs.clone());
    open_tool(&mut app, ToolId::JsonFormatter);
    app.run(winc_editor::Command::Insert("{\"a\":1}".into()));
    paint(&mut app);
    assert!(app.toolkit_shortcut_key(&Key::Named(NamedKey::Enter), "", true, false));
    paint(&mut app);
    assert_eq!(app.toolkit.history.len(), 1, "成功执行应记录一条历史");
    assert_eq!(app.toolkit.history[0].tool_id, "json_formatter");
    assert!(app.toolkit.history[0].output_summary.starts_with("{\n"));

    app.toolkit_flush_prefs();
    let mut reloaded = toolkit_app();
    reloaded.toolkit.prefs_path = Some(prefs);
    reloaded.toolkit_load_prefs();
    assert_eq!(reloaded.toolkit.history.len(), 1, "历史应随偏好文件恢复");
    assert_eq!(reloaded.toolkit.history[0].tool_id, "json_formatter");

    reloaded.toolkit_clear_history();
    assert!(reloaded.toolkit.history.is_empty());
}

#[test]
fn history_respects_configured_limit_and_trims_when_lowered() {
    let mut app = toolkit_app();
    app.config.tools_history_max = Some(2);
    for index in 0..4 {
        app.toolkit_record_execution_history(
            ToolId::JsonFormatter,
            &index.to_string(),
            "out",
            std::time::Duration::from_millis(1),
        );
    }
    assert_eq!(app.toolkit.history.len(), 2);
    assert_eq!(app.toolkit.history[0].input_summary, "3");
    app.config.tools_history_max = Some(0);
    for index in 0..3 {
        app.toolkit_record_execution_history(
            ToolId::JsonFormatter,
            &index.to_string(),
            "out",
            std::time::Duration::from_millis(1),
        );
    }
    assert_eq!(app.toolkit.history.len(), 5, "0 表示不限制");
    app.config.tools_history_max = Some(1);
    app.trim_toolkit_history();
    assert_eq!(app.toolkit.history.len(), 1);
    assert_eq!(app.toolkit.history[0].input_summary, "2");
}

#[test]
fn history_is_trimmed_to_configured_limit_on_load() {
    let dir = tempfile::tempdir().expect("临时目录");
    let prefs = dir.path().join("tool_prefs.json");
    let mut app = toolkit_app();
    app.config.tools_history_max = Some(0);
    app.toolkit.prefs_path = Some(prefs.clone());
    for index in 0..6 {
        app.toolkit_record_execution_history(
            ToolId::JsonFormatter,
            &index.to_string(),
            "out",
            std::time::Duration::from_millis(1),
        );
    }
    app.toolkit_flush_prefs();

    let mut reloaded = toolkit_app();
    reloaded.config.tools_history_max = Some(3);
    reloaded.toolkit.prefs_path = Some(prefs);
    reloaded.toolkit_load_prefs();
    assert_eq!(reloaded.toolkit.history.len(), 3);
    assert_eq!(reloaded.toolkit.history[0].input_summary, "5");
}

#[test]
fn palette_searches_and_opens_toolkit_tools() {
    let mut app = toolkit_app();
    app.open_palette();
    app.overlays.picker.input.set_text(">base64");
    app.palette_refresh();
    let hits = app.overlays.picker.hits.clone();
    let (position, _) = hits
        .iter()
        .enumerate()
        .find(|(_, index)| {
            app.palette_plugin_row(**index)
                .is_some_and(|(title, _)| title.contains("Base64"))
        })
        .expect("命令面板应列出 Base64 工具");
    app.overlays.picker.selected = position;
    app.palette_accept();
    paint(&mut app);
    assert_eq!(app.toolkit.active, Some(ToolId::Base64Codec));
}

#[test]
fn palette_opens_unified_history_and_selecting_entry_opens_tool() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    app.run(winc_editor::Command::Insert("{\"a\":1}".into()));
    paint(&mut app);
    assert!(app.toolkit_shortcut_key(&Key::Named(NamedKey::Enter), "", true, false));
    paint(&mut app);
    assert_eq!(app.toolkit.history.len(), 1);
    press(&mut app, ToolkitHit::Editor);
    paint(&mut app);
    assert_eq!(app.toolkit_page(), None);

    app.open_palette();
    app.overlays.picker.input.set_text(">history");
    app.palette_refresh();
    let hits = app.overlays.picker.hits.clone();
    let (position, _) = hits
        .iter()
        .enumerate()
        .find(|(_, index)| {
            app.palette_plugin_row(**index)
                .is_some_and(|(_, subtitle)| subtitle == "Tool History")
        })
        .expect("命令面板应列出执行历史动作");
    app.overlays.picker.selected = position;
    app.palette_accept();
    paint(&mut app);

    assert!(app.overlays.picker.open);
    assert!(app.overlays.picker.tool_history());
    assert_eq!(app.overlays.picker.hits.len(), 1);
    app.overlays.picker.input.set_text("json");
    app.picker_refresh();
    assert_eq!(app.overlays.picker.hits, [0]);
    app.tool_history_accept();
    paint(&mut app);
    assert_eq!(app.toolkit.active, Some(ToolId::JsonFormatter));
}

#[test]
fn concurrent_window_prefs_preserve_slots_changed_by_other_window() {
    let dir = tempfile::tempdir().expect("临时目录");
    let prefs = dir.path().join("tool_prefs.json");
    let mut first = toolkit_app();
    first.toolkit.prefs_path = Some(prefs.clone());
    first.toolkit_load_prefs();
    let mut second = toolkit_app();
    second.toolkit.prefs_path = Some(prefs.clone());
    second.toolkit_load_prefs();

    first
        .toolkit
        .history
        .push(winc_toolkit::history::HistoryEntry::new(
            "json_formatter",
            "in",
            "out",
            1,
            2,
        ));
    first.toolkit_flush_prefs();

    // 第二个窗口仍持有加载时的旧快照，只改侧栏折叠；保存时不应抹掉另一个窗口写入的历史。
    second.toolkit.collapsed[0] = true;
    second.toolkit.prefs_due = Some(std::time::Instant::now());
    second.toolkit_flush_prefs();

    let root: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&prefs).expect("read prefs"))
            .expect("prefs json");
    assert_eq!(
        root.get("tool_history_v1")
            .and_then(|value| value.as_array())
            .map_or(0, Vec::len),
        1,
        "另一个窗口的历史应保留"
    );
    assert_eq!(
        root.get("sidebar_collapsed_v2")
            .and_then(|value| value.get(0))
            .and_then(serde_json::Value::as_bool),
        Some(true),
        "本窗口修改的折叠状态应写入"
    );
}

#[test]
fn tool_history_picker_has_clear_button() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    app.run(winc_editor::Command::Insert("{\"a\":1}".into()));
    paint(&mut app);
    assert!(app.toolkit_shortcut_key(&Key::Named(NamedKey::Enter), "", true, false));
    paint(&mut app);
    assert_eq!(app.toolkit.history.len(), 1);
    app.open_tool_history();
    paint(&mut app);
    assert!(
        app.hits
            .picker_parts
            .iter()
            .any(|(_, part)| *part == crate::app::PickerPart::ToolHistoryClear),
        "执行历史面板应提供清空按钮"
    );
    app.press_picker_part(crate::app::PickerPart::ToolHistoryClear);
    assert!(app.toolkit.history.is_empty());
}

#[test]
fn palette_clear_history_action_empties_stored_entries() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    app.run(winc_editor::Command::Insert("{\"a\":1}".into()));
    paint(&mut app);
    assert!(app.toolkit_shortcut_key(&Key::Named(NamedKey::Enter), "", true, false));
    paint(&mut app);
    assert_eq!(app.toolkit.history.len(), 1);

    app.open_palette();
    app.overlays.picker.input.set_text(">clear tool history");
    app.palette_refresh();
    let hits = app.overlays.picker.hits.clone();
    let (position, _) = hits
        .iter()
        .enumerate()
        .find(|(_, index)| {
            app.palette_plugin_row(**index)
                .is_some_and(|(_, subtitle)| subtitle == "Clear Tool History")
        })
        .expect("命令面板应列出清空历史动作");
    app.overlays.picker.selected = position;
    app.palette_accept();
    paint(&mut app);
    assert!(app.toolkit.history.is_empty());
}

#[test]
fn failed_run_is_not_recorded_in_history() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    app.run(winc_editor::Command::Insert("{bad".into()));
    paint(&mut app);
    assert!(app.toolkit_shortcut_key(&Key::Named(NamedKey::Enter), "", true, false));
    paint(&mut app);
    assert!(app.toolkit.history.is_empty(), "失败执行不入历史");
}

#[test]
fn auto_run_executions_are_recorded_in_history() {
    use std::time::{Duration, Instant};

    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::Generic("color_converter"));
    app.run(winc_editor::Command::Insert("#ff0000".into()));
    paint(&mut app);
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(450));
    paint(&mut app);
    assert!(
        app.toolkit
            .history
            .iter()
            .any(|entry| entry.tool_id == "color_converter"),
        "防抖自动执行也应写入统一历史"
    );
}

#[test]
fn palette_lists_clipboard_detection_and_popout_current() {
    let mut app = toolkit_app();
    app.config.tools_smart_detection = Some(true);
    app.set_clipboard("1700000000".into(), false);
    app.toolkit_check_clipboard();
    app.open_palette();
    app.palette_refresh();
    let reason = winc_i18n::t!("tools-detect-reason-timestamp");
    let hits = app.overlays.picker.hits.clone();
    let (position, _) = hits
        .iter()
        .enumerate()
        .find(|(_, index)| {
            app.palette_plugin_row(**index)
                .is_some_and(|(_, subtitle)| subtitle == reason)
        })
        .expect("命令面板应列出剪贴板检测建议");
    app.overlays.picker.selected = position;
    app.palette_accept();
    paint(&mut app);
    let tool = ToolId::Generic("timestamp_converter");
    assert_eq!(app.toolkit.active, Some(tool));
    let input = app.toolkit.generic.input.expect("时间戳输入");
    assert_eq!(text(&app, input), "1700000000");

    app.open_palette();
    app.overlays.picker.input.set_text(">popout");
    app.palette_refresh();
    let hits = app.overlays.picker.hits.clone();
    let (position, _) = hits
        .iter()
        .enumerate()
        .find(|(_, index)| {
            app.palette_plugin_row(**index)
                .is_some_and(|(_, subtitle)| subtitle == "Open Current Tool in New Window")
        })
        .expect("命令面板应列出新窗口打开当前工具");
    app.overlays.picker.selected = position;
    app.palette_accept();
    assert!(!app.overlays.picker.open);
    assert_eq!(app.toolkit.active, Some(tool));
}
