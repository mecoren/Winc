//! JSON 剪贴板填充条的交互测试。

use super::*;

#[test]
fn json_clipboard_suggestion_fills_empty_document_and_dismisses() {
    let mut app = toolkit_app();
    app.config.tools_smart_detection = Some(true);
    app.set_clipboard("{\"a\":1}".into(), false);
    open_tool(&mut app, ToolId::JsonFormatter);
    paint(&mut app);
    assert_eq!(
        app.json_clipboard_candidate(),
        Some("{\"a\":1}"),
        "空文档应出现剪贴板 JSON 候选"
    );
    assert!(has_hit(&app, ToolkitHit::JsonClipboardFill));
    assert!(has_hit(&app, ToolkitHit::JsonClipboardDismiss));

    press(&mut app, ToolkitHit::JsonClipboardFill);
    paint(&mut app);
    let input = app.toolkit.json.input.expect("输入文档");
    assert_eq!(text(&app, input), "{\"a\":1}");
    assert!(app.toolkit.json_clipboard_fill.is_none());

    // 新空白文档中再次出现同一剪贴板内容时，本会话已忽略，不再提示。
    press(&mut app, ToolkitHit::JsonDocNew);
    paint(&mut app);
    assert!(app.toolkit.json_clipboard_fill.is_none());
}

#[test]
fn json_clipboard_detection_requires_toggle_and_json_container() {
    let mut app = toolkit_app();
    app.set_clipboard("{\"a\":1}".into(), false);
    open_tool(&mut app, ToolId::JsonFormatter);
    paint(&mut app);
    assert!(
        app.json_clipboard_candidate().is_none(),
        "智能检测默认关闭时不读取剪贴板"
    );

    app.config.tools_smart_detection = Some(true);
    app.toolkit_check_clipboard();
    paint(&mut app);
    assert!(app.json_clipboard_candidate().is_some());

    // 非容器内容（标量/纯文本）不提示。
    press(&mut app, ToolkitHit::JsonClipboardDismiss);
    paint(&mut app);
    app.set_clipboard("plain text".into(), false);
    app.toolkit_check_clipboard();
    paint(&mut app);
    assert!(app.json_clipboard_candidate().is_none());
}
