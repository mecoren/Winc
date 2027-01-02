//! JSON 剪贴板填充条的交互测试。

use super::*;

#[test]
fn json_clipboard_suggestion_fills_empty_document_and_dismisses() {
    let mut app = toolkit_app();
    app.config.tools_smart_detection = Some(true);
    app.set_clipboard("{\"a\":1}".into(), false);
    open_tool(&mut app, ToolId::JsonFormatter);
    app.toolkit_check_clipboard();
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
    assert!(app.toolkit.detect_tools.is_empty());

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

#[test]
fn global_clipboard_bar_opens_and_prefills_detected_tool() {
    let mut app = toolkit_app();
    app.config.tools_smart_detection = Some(true);
    app.set_clipboard("1700000000".into(), false);
    app.toolkit_check_clipboard();
    paint(&mut app);
    assert!(app.clipboard_bar_visible());
    assert!(has_hit(&app, ToolkitHit::ClipboardDetect(0)));
    assert!(has_hit(&app, ToolkitHit::ClipboardDismiss));

    press(&mut app, ToolkitHit::ClipboardDetect(0));
    paint(&mut app);
    let tool = ToolId::Generic("timestamp_converter");
    assert_eq!(app.toolkit.active, Some(tool));
    let input = app.toolkit.generic.input.expect("输入文档");
    assert_eq!(text(&app, input), "1700000000");
    let future = std::time::Instant::now() + std::time::Duration::from_secs(1);
    app.toolkit_tick(future);
    app.toolkit_tick(future + std::time::Duration::from_secs(1));
    let output = app.toolkit.generic.output.expect("输出文档");
    assert!(text(&app, output).contains("Unix (seconds): 1700000000"));
}

#[test]
fn smart_detection_setting_switch_reprobes_and_clears_bar() {
    let mut app = toolkit_app();
    app.set_clipboard("1700000000".into(), false);
    app.settings_toggle(winc_layout::Setting::ToolsSmartDetection);
    assert_eq!(app.config.tools_smart_detection, Some(true));
    paint(&mut app);
    assert!(app.clipboard_bar_visible());
    app.settings_toggle(winc_layout::Setting::ToolsSmartDetection);
    assert_eq!(app.config.tools_smart_detection, Some(false));
    paint(&mut app);
    assert!(!app.clipboard_bar_visible());

    // 关闭开发者工具箱模块也清除提示，重新开启后按当前剪贴板重新探测。
    app.config.tools_smart_detection = Some(true);
    app.settings_toggle(winc_layout::Setting::ToolsModule);
    assert_eq!(app.config.tools_enabled, Some(false));
    assert!(!app.clipboard_bar_visible());
    app.settings_toggle(winc_layout::Setting::ToolsModule);
    assert_eq!(app.config.tools_enabled, Some(true));
    paint(&mut app);
    assert!(app.clipboard_bar_visible());
}

#[test]
fn global_clipboard_bar_resets_on_reprobe_and_clears_when_disabled() {
    let mut app = toolkit_app();
    app.config.tools_smart_detection = Some(true);
    app.set_clipboard("{\"a\":1}".into(), false);
    app.toolkit_check_clipboard();
    paint(&mut app);
    assert!(app.clipboard_bar_visible());
    press(&mut app, ToolkitHit::ClipboardDismiss);
    paint(&mut app);
    assert!(!app.clipboard_bar_visible());
    assert!(!has_hit(&app, ToolkitHit::ClipboardDetect(0)));

    // 下一次窗口聚焦重新探测时提示重新出现。
    app.toolkit_check_clipboard();
    paint(&mut app);
    assert!(app.clipboard_bar_visible());

    app.config.tools_smart_detection = Some(false);
    app.toolkit_check_clipboard();
    paint(&mut app);
    assert!(!app.clipboard_bar_visible());
    assert!(app.toolkit.detect_tools.is_empty());
    assert!(app.toolkit.detect_text.is_empty());
}

#[test]
fn standalone_tool_window_does_not_show_clipboard_bar() {
    let mut app = toolkit_app();
    app.config.tools_smart_detection = Some(true);
    app.set_clipboard("1700000000".into(), false);
    app.toolkit_open_external(ToolId::JsonFormatter);
    app.toolkit_check_clipboard();
    paint(&mut app);
    assert!(app.toolkit.standalone);
    assert!(!app.clipboard_bar_visible());
    assert!(app.toolkit.detect_tools.is_empty());
    assert!(app.json_clipboard_candidate().is_none());
}

#[test]
fn json_clipboard_candidate_survives_until_json_tool_is_opened() {
    let mut app = toolkit_app();
    app.config.tools_smart_detection = Some(true);
    app.set_clipboard("{\"b\":2}".into(), false);
    open_tool(&mut app, ToolId::Base64Codec);
    app.toolkit_check_clipboard();
    assert!(
        app.toolkit
            .detect_tools
            .iter()
            .any(|item| item.tool_id == "json_formatter"),
        "在其他工具聚焦时也应检测到 JSON 剪贴板"
    );

    open_tool(&mut app, ToolId::JsonFormatter);
    paint(&mut app);
    assert_eq!(
        app.json_clipboard_candidate(),
        Some("{\"b\":2}"),
        "检测结果应保留到打开空的 JSON 文档"
    );
    assert!(has_hit(&app, ToolkitHit::JsonClipboardFill));

    app.toolkit.json_docs[0].content = "{\"x\":1}".into();
    assert!(
        app.json_clipboard_candidate().is_none(),
        "文档非空时不显示填充条"
    );
    app.toolkit.json_docs[0].content.clear();
    assert!(
        app.json_clipboard_candidate().is_some(),
        "文档重新为空时恢复候选"
    );
}
