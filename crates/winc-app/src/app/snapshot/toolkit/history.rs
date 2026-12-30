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
fn failed_run_is_not_recorded_in_history() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    app.run(winc_editor::Command::Insert("{bad".into()));
    paint(&mut app);
    assert!(app.toolkit_shortcut_key(&Key::Named(NamedKey::Enter), "", true, false));
    paint(&mut app);
    assert!(app.toolkit.history.is_empty(), "失败执行不入历史");
}
