//! 开发者工具箱的测试：展开面板、打开独立工具页、运行与结果、切回编辑器。

use winc_toolkit::ToolId;

use super::*;
use crate::app::toolkit::{BASE64_CONFIG_H, TOOL_HEADER_H, ToolkitHit};

/// 启用工具箱并以工具箱视图打开侧栏，画出第一帧的界面。
fn toolkit_app() -> App {
    let mut app = blank_app(false);
    app.config.tools_enabled = Some(true);
    app.panels.sidebar.visible = true;
    app.panels.sidebar.view = winc_layout::SidebarView::Tools;
    paint(&mut app);
    app
}

/// 返回工具箱上 `target` 的中心坐标。
///
/// # Panics
///
/// 本帧没有画出该目标时 panic。
fn at(app: &App, target: ToolkitHit) -> (f32, f32) {
    let (rect, _) = app
        .hits
        .toolkit
        .iter()
        .find(|(_, hit)| *hit == target)
        .expect("工具箱上应有这个目标");
    (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)
}

/// 点击工具箱上 `target` 的中心。
fn press(app: &mut App, target: ToolkitHit) {
    let point = at(app, target);
    click(app, point);
}

/// 返回文档 `id` 的全文。
///
/// # Panics
///
/// 文档不存在时 panic。
fn text(app: &App, id: winc_editor::DocumentId) -> String {
    let doc = app
        .editor
        .documents
        .iter()
        .find(|d| d.id == id)
        .expect("文档应存在");
    doc.text().rope().expect("应有文本").to_string()
}

/// 启用工具箱，在侧栏工具列表中点开工具 `tool`。
fn open_tool(app: &mut App, tool: ToolId) {
    press(app, ToolkitHit::Tool(tool));
    paint(app);
}

#[test]
fn tools_sidebar_groups_and_editor_default() {
    let mut app = toolkit_app();
    assert!(
        app.sidebar_tabs()
            .any(|(_, view)| view == winc_layout::SidebarView::Tools)
    );
    assert!(app.layout.sidebar.w > 0.0);
    assert_eq!(app.toolkit_page(), None, "默认显示文本编辑器");
    for hit in [
        ToolkitHit::Editor,
        ToolkitHit::Group(0),
        ToolkitHit::Group(1),
        ToolkitHit::Group(2),
        ToolkitHit::Tool(ToolId::JsonFormatter),
        ToolkitHit::Tool(ToolId::Base64Codec),
        ToolkitHit::Tool(ToolId::TextCompare),
    ] {
        assert!(
            app.hits.toolkit.iter().any(|(_, h)| *h == hit),
            "侧栏应有 {hit:?}"
        );
    }

    // 折叠分类后子工具隐藏，再次展开恢复。
    press(&mut app, ToolkitHit::Group(0));
    paint(&mut app);
    assert!(
        !app.hits
            .toolkit
            .iter()
            .any(|(_, h)| *h == ToolkitHit::Tool(ToolId::JsonFormatter))
    );
    assert!(
        app.hits
            .toolkit
            .iter()
            .any(|(_, h)| *h == ToolkitHit::Tool(ToolId::Base64Codec))
    );
    press(&mut app, ToolkitHit::Group(0));
    paint(&mut app);
    assert!(
        app.hits
            .toolkit
            .iter()
            .any(|(_, h)| *h == ToolkitHit::Tool(ToolId::JsonFormatter))
    );

    // 打开工具页，再点「文本编辑器」回到编辑器。
    open_tool(&mut app, ToolId::JsonFormatter);
    assert_eq!(app.toolkit_page(), Some(ToolId::JsonFormatter));
    press(&mut app, ToolkitHit::Editor);
    paint(&mut app);
    assert_eq!(app.toolkit_page(), None);
    assert_eq!(app.toolkit.json.input, None);
}

#[test]
fn disabled_toolkit_takes_no_space() {
    let mut app = blank_app(false);
    paint(&mut app);
    assert!(
        !app.sidebar_tabs()
            .any(|(_, view)| view == winc_layout::SidebarView::Tools)
    );
    assert!(app.hits.toolkit.is_empty());
}

#[test]
fn json_formatter_is_a_separate_tool_tab() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    assert_eq!(app.toolkit_page(), Some(ToolId::JsonFormatter));
    assert!(app.hits.tabs.is_empty(), "工具页不显示编辑器的文件标签");

    // JSON 有自己的工具标签栏与关闭按钮，缩进选项在工具标签栏右侧。
    assert!(
        app.hits
            .toolkit
            .iter()
            .any(|(_, hit)| *hit == ToolkitHit::ToolTab(ToolId::JsonFormatter))
    );
    assert!(
        app.hits
            .toolkit
            .iter()
            .any(|(_, hit)| *hit == ToolkitHit::CloseTab)
    );
    assert!(
        app.hits
            .toolkit
            .iter()
            .any(|(_, hit)| matches!(hit, ToolkitHit::Indent(_)))
    );

    let input = app.toolkit.json.input.expect("应有输入文档");
    let output = app.toolkit.json.output.expect("应有输出文档");
    assert!(app.editor.panes.is_split(), "输入与输出左右并排");
    assert!(
        !app.editor
            .documents
            .iter()
            .find(|d| d.id == input)
            .unwrap()
            .readonly
    );
    assert!(
        app.editor
            .documents
            .iter()
            .find(|d| d.id == output)
            .unwrap()
            .readonly
    );
    assert!(
        app.layout.editor.y >= app.layout.top_bar.bottom() + TOOL_HEADER_H - 0.01,
        "编辑区让出头部"
    );
}

#[test]
fn json_formatter_formats_and_compacts() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    let input = app.toolkit.json.input.expect("应有输入文档");
    let output = app.toolkit.json.output.expect("应有输出文档");

    app.run(winc_editor::Command::Insert("{\"a\":1}".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);
    assert_eq!(text(&app, output), "{\n  \"a\": 1\n}\n");
    let stats = app.toolkit.json_report.stats.as_ref().expect("应有统计");
    assert_eq!((stats.objects, stats.keys, stats.max_depth), (1, 1, 2));
    assert!(app.toolkit.json_report.error.is_none());

    // 压缩为单行。
    press(&mut app, ToolkitHit::Minify);
    paint(&mut app);
    assert_eq!(text(&app, output), "{\"a\":1}");

    // 非法输入：错误信息写入输出框，头部记录错误位置。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("{".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);
    assert_eq!(
        app.toolkit.json_report.error,
        Some(winc_toolkit::json::JsonError::Syntax { line: 1, column: 2 })
    );
    assert!(app.toolkit.json_report.stats.is_none());
    assert_ne!(text(&app, output), "{\"a\":1}");

    // 错误定位按钮跳到输入文档的出错位置。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("{\n  \"a\": ,\n}".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);
    press(&mut app, ToolkitHit::ErrorChip);
    paint(&mut app);
    let doc = app.editor.documents.iter().find(|d| d.id == input).unwrap();
    assert_eq!(app.editor.active().map(|d| d.id), Some(input));
    assert_eq!(doc.selection.head, "{\n  \"a\": ".chars().count());

    // 转义 / 去除转义互为反操作。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("a\"b".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Escape);
    paint(&mut app);
    assert_eq!(text(&app, output), "\"a\\\"b\"");
    assert!(app.toolkit.json_report.stats.is_none());

    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("\"a\\\"b\"".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Unescape);
    paint(&mut app);
    assert_eq!(text(&app, output), "a\"b");

    // 正常输入格式化后留一张截图（设置 WINC_SNAPSHOT_DIR 时）。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert(
        "{\"name\":\"winc\",\"items\":[1,2,3],\"ok\":true}".into(),
    ));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    shoot_if_asked(&mut app, "toolkit-json");
}

#[test]
fn closing_tool_page_returns_to_editor_and_restores_text() {
    let mut app = toolkit_app();
    // 先放一个普通文档，模拟编辑器里已打开的文件。
    app.editor.open_untitled_with("note", "abc");
    app.relayout();
    paint(&mut app);
    let note = app.editor.active().expect("应有编辑器文档").id;

    open_tool(&mut app, ToolId::Base64Codec);
    assert_eq!(app.toolkit_page(), Some(ToolId::Base64Codec));
    assert!(
        !app.hits
            .toolkit
            .iter()
            .any(|(_, hit)| matches!(hit, ToolkitHit::ToolTab(_))),
        "Base64 不需要工具标签"
    );
    let input = app.toolkit.base64.input.expect("应有输入文档");
    app.run(winc_editor::Command::Insert("saved text".into()));
    paint(&mut app);
    assert_eq!(text(&app, input), "saved text");

    // 切到 JSON：Base64 的文档关闭，文本留在状态里。
    press(&mut app, ToolkitHit::Tool(ToolId::JsonFormatter));
    paint(&mut app);
    assert_eq!(app.toolkit_page(), Some(ToolId::JsonFormatter));
    assert_eq!(app.toolkit.base64.input, None);
    assert_eq!(app.toolkit.base64.saved_input, "saved text");
    assert_eq!(
        app.editor.active().map(|d| d.id),
        app.toolkit.json.input,
        "JSON 输入文档成为活动标签"
    );

    // 切回 Base64：恢复上次的输入文本。
    press(&mut app, ToolkitHit::Tool(ToolId::Base64Codec));
    paint(&mut app);
    let input = app.toolkit.base64.input.expect("应重新创建输入文档");
    assert_eq!(text(&app, input), "saved text");

    // 点击任务标签的关闭按钮回到编辑器，原文件标签仍在。
    press(&mut app, ToolkitHit::Tool(ToolId::JsonFormatter));
    paint(&mut app);
    press(&mut app, ToolkitHit::CloseTab);
    paint(&mut app);
    assert_eq!(app.toolkit_page(), None);
    assert_eq!(app.editor.active().map(|d| d.id), Some(note));
    assert!(!app.editor.panes.is_split(), "关闭工具页后恢复单窗格");
    assert!(
        app.editor.documents.iter().any(|d| d.id == note),
        "原编辑器文档仍在"
    );
}

#[test]
fn clicking_active_tool_again_returns_to_editor() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::Base64Codec);
    assert_eq!(app.toolkit_page(), Some(ToolId::Base64Codec));
    press(&mut app, ToolkitHit::Tool(ToolId::Base64Codec));
    paint(&mut app);
    assert_eq!(app.toolkit_page(), None);
    assert_eq!(app.toolkit.base64.input, None);
}

#[test]
fn opening_an_editor_tab_leaves_the_tool_page() {
    let mut app = toolkit_app();
    app.editor.open_untitled_with("note", "abc");
    app.relayout();
    paint(&mut app);
    let note_index = app.editor.active.expect("应有编辑器文档");
    let note = app.editor.documents[note_index].id;

    open_tool(&mut app, ToolId::JsonFormatter);
    assert_eq!(app.toolkit_page(), Some(ToolId::JsonFormatter));

    // 用户切回编辑器文档（例如点文件树或关闭工具文档）：工具页退出。
    app.activate_tab(note_index);
    paint(&mut app);
    assert_eq!(app.toolkit_page(), None);
    assert_eq!(app.editor.active().map(|d| d.id), Some(note));
    assert_eq!(app.toolkit.json.input, None);
    assert!(!app.editor.panes.is_split());
}

#[test]
fn base64_config_top_and_strict_and_hex_output() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::Base64Codec);
    assert_eq!(app.toolkit_page(), Some(ToolId::Base64Codec));
    assert!(
        app.layout.editor.y >= app.layout.top_bar.y + BASE64_CONFIG_H + TOOL_HEADER_H - 0.01,
        "编辑区让出顶部配置与输入输出头部"
    );
    for hit in [
        ToolkitHit::Action(winc_toolkit::base64::Action::Encode),
        ToolkitHit::Action(winc_toolkit::base64::Action::Decode),
        ToolkitHit::UrlSafe,
        ToolkitHit::Strict,
        ToolkitHit::FormatMenu,
        ToolkitHit::Run,
        ToolkitHit::Copy,
    ] {
        assert!(
            app.hits.toolkit.iter().any(|(_, h)| *h == hit),
            "顶部配置与头部应有 {hit:?}"
        );
    }
    let output = app.toolkit.base64.output.expect("应有输出文档");

    app.run(winc_editor::Command::Insert("hi".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(text(&app, output), "aGk=");

    // 切到解码，输入编码后的文本。
    press(
        &mut app,
        ToolkitHit::Action(winc_toolkit::base64::Action::Decode),
    );
    paint(&mut app);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("aGVsbG8".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(text(&app, output), "hello");

    // 严格模式：缺少填充的输入被拒绝。
    press(&mut app, ToolkitHit::Strict);
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(app.toolkit.message.as_ref().is_some_and(|m| m.error));
    assert_eq!(text(&app, output), "hello");

    // 补上填充后严格模式通过。
    app.run(winc_editor::Command::Insert("=".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(app.toolkit.message.is_none());
    assert_eq!(text(&app, output), "hello");

    // 输出格式切到 Hex：非 UTF-8 字节也能显示。
    press(&mut app, ToolkitHit::FormatMenu);
    paint(&mut app);
    press(
        &mut app,
        ToolkitHit::FormatPick(winc_toolkit::base64::OutputFormat::Hex),
    );
    paint(&mut app);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("/w==".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(text(&app, output), "ff");

    // 非法字符：面板显示错误，输出保持上一次结果。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("*".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(app.toolkit.message.as_ref().is_some_and(|m| m.error));
    assert_eq!(text(&app, output), "ff");

    // 切回编码并留一张截图（设置 WINC_SNAPSHOT_DIR 时）。
    press(
        &mut app,
        ToolkitHit::Action(winc_toolkit::base64::Action::Encode),
    );
    paint(&mut app);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("hello".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    shoot_if_asked(&mut app, "toolkit-base64");
}

#[test]
fn base64_url_safe_and_strict_alphabet() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::Base64Codec);
    let output = app.toolkit.base64.output.expect("应有输出文档");
    press(&mut app, ToolkitHit::UrlSafe);
    paint(&mut app);
    app.run(winc_editor::Command::Insert("hi?".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(text(&app, output), "aGk_");

    // 严格模式下 URL 安全字母表拒绝标准字母表字符。
    press(
        &mut app,
        ToolkitHit::Action(winc_toolkit::base64::Action::Decode),
    );
    paint(&mut app);
    press(&mut app, ToolkitHit::Strict);
    paint(&mut app);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("aGk/".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(app.toolkit.message.as_ref().is_some_and(|m| m.error));

    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("aGk_".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(app.toolkit.message.is_none());
    assert_eq!(text(&app, output), "hi?");
}

#[test]
fn text_compare_is_a_standalone_page_and_opens_diff() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::TextCompare);
    assert_eq!(app.toolkit_page(), Some(ToolId::TextCompare));
    assert!(
        !app.hits
            .toolkit
            .iter()
            .any(|(_, hit)| matches!(hit, ToolkitHit::ToolTab(_))),
        "文本比较没有工具标签"
    );
    let left = app.toolkit.compare.input.expect("应有文本 A");
    let right = app.toolkit.compare.output.expect("应有文本 B");
    assert!(app.editor.panes.is_split(), "文本 A 与 B 左右并排");
    assert_ne!(left, right);

    // 两段文本相同：只提示，不打开差异标签。
    app.run(winc_editor::Command::Insert("same".into()));
    paint(&mut app);
    let right_index = app
        .editor
        .documents
        .iter()
        .position(|d| d.id == right)
        .unwrap();
    app.activate_tab(right_index);
    paint(&mut app);
    app.run(winc_editor::Command::Insert("same".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(app.toolkit.message.as_ref().is_some_and(|m| !m.error));
    assert!(app.editor.documents.iter().all(|d| d.diff.is_none()));

    // 改成不同的文本：关闭工具页并在差异标签中打开。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("other".into()));
    paint(&mut app);
    shoot_if_asked(&mut app, "toolkit-compare");
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(app.toolkit_page(), None);
    assert_eq!(app.toolkit.compare.saved_input, "same");
    assert_eq!(app.toolkit.compare.saved_output, "other");
    assert!(app.editor.active().is_some_and(|d| d.diff.is_some()));
    assert!(app.toolkit.message.is_none());
}
