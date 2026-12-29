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
        .chain(app.hits.toolkit_overlay.iter())
        .find(|(_, hit)| *hit == target)
        .expect("工具箱上应有这个目标");
    (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)
}

/// 当前帧是否画出了 `target`（含浮层上的目标）。
fn has_hit(app: &App, target: ToolkitHit) -> bool {
    app.hits
        .toolkit
        .iter()
        .chain(app.hits.toolkit_overlay.iter())
        .any(|(_, hit)| *hit == target)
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

/// 打开 JSON 的「更多」菜单并点击 `target`；条目在菜单下方不可见时先滚到底部。
fn pick_more(app: &mut App, target: ToolkitHit) {
    press(app, ToolkitHit::MoreMenu);
    paint(app);
    if !has_hit(app, target) {
        app.toolkit.json_menu_scroll = app.toolkit.json_menu_max_scroll;
        paint(app);
    }
    press(app, target);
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

    // 折叠 JSON 所在分类（分组顺序与 qraft 目录一致：编解码器、格式化工具、文本处理）后子工具隐藏，再次展开恢复。
    press(&mut app, ToolkitHit::Group(1));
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
    press(&mut app, ToolkitHit::Group(1));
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
fn tools_sidebar_search_filters_flat_list_and_focuses_field() {
    let mut app = toolkit_app();
    // 点击侧栏搜索框获得焦点，输入后显示扁平结果。
    let header = app.layout.sidebar_header;
    click(
        &mut app,
        (header.x + header.w / 2.0, header.y + header.h / 2.0),
    );
    assert_eq!(app.focus, Focus::ToolkitSearch);
    app.toolkit.search.set_text("json");
    paint(&mut app);
    assert!(
        app.hits
            .toolkit
            .iter()
            .any(|(_, h)| *h == ToolkitHit::Tool(ToolId::JsonFormatter))
    );
    assert!(
        !app.hits
            .toolkit
            .iter()
            .any(|(_, h)| matches!(h, ToolkitHit::Group(_))),
        "搜索态不显示分类分组"
    );
    assert!(!app.hits.toolkit.iter().any(|(_, h)| matches!(
        h,
        ToolkitHit::Tool(ToolId::Base64Codec | ToolId::TextCompare)
    )));

    // 模糊匹配：jsf → JSON Formatter。
    app.toolkit.search.set_text("jsf");
    paint(&mut app);
    assert!(
        app.hits
            .toolkit
            .iter()
            .any(|(_, h)| *h == ToolkitHit::Tool(ToolId::JsonFormatter))
    );

    // 无匹配时只显示空态，不出现任何工具条目。
    app.toolkit.search.set_text("zzzz-no-tool");
    paint(&mut app);
    assert!(
        !app.hits
            .toolkit
            .iter()
            .any(|(_, h)| matches!(h, ToolkitHit::Tool(_) | ToolkitHit::Group(_)))
    );

    // Esc 清空搜索并回到编辑器焦点。
    app.toolkit_clear_search();
    paint(&mut app);
    assert_eq!(app.focus, Focus::Editor);
    assert_eq!(app.toolkit.search.text(), "");
    assert!(
        app.hits
            .toolkit
            .iter()
            .any(|(_, h)| *h == ToolkitHit::Tool(ToolId::JsonFormatter))
    );
}

#[test]
fn toolkit_shortcuts_run_clear_and_copy() {
    use winit::keyboard::{Key, NamedKey};

    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    let input = app.toolkit.json.input.expect("应有输入文档");
    let output = app.toolkit.json.output.expect("应有输出文档");
    app.run(winc_editor::Command::Insert("{\"a\":1}".into()));
    paint(&mut app);

    // Ctrl+Enter：立即格式化。
    assert!(app.toolkit_shortcut_key(&Key::Named(NamedKey::Enter), "", true, false));
    assert_eq!(text(&app, output), "{\n  \"a\": 1\n}");

    // Ctrl+Shift+C：复制输出。
    assert!(app.toolkit_shortcut_key(&Key::Character("c".into()), "c", true, true));
    assert_eq!(app.clipboard_text().as_deref(), Some("{\n  \"a\": 1\n}"));

    // Ctrl+L：清空当前 JSON 输入、输出与查询状态。
    assert!(app.toolkit_shortcut_key(&Key::Character("l".into()), "l", true, false));
    assert_eq!(text(&app, input), "");
    assert_eq!(text(&app, output), "");

    // Base64 同样支持 Ctrl+Enter 执行与 Ctrl+L 清空。
    press(&mut app, ToolkitHit::Tool(ToolId::Base64Codec));
    paint(&mut app);
    let b64_input = app.toolkit.base64.input.expect("应有输入文档");
    let b64_output = app.toolkit.base64.output.expect("应有输出文档");
    app.run(winc_editor::Command::Insert("hi".into()));
    assert!(app.toolkit_shortcut_key(&Key::Named(NamedKey::Enter), "", true, false));
    assert_eq!(text(&app, b64_output), "aGk=");
    assert!(app.toolkit_shortcut_key(&Key::Character("l".into()), "l", true, false));
    assert_eq!(text(&app, b64_input), "");
    assert_eq!(text(&app, b64_output), "");

    // 文本比较不注册 qraft 的这组快捷键。
    press(&mut app, ToolkitHit::Tool(ToolId::TextCompare));
    paint(&mut app);
    assert!(!app.toolkit_shortcut_key(&Key::Named(NamedKey::Enter), "", true, false));
    assert!(!app.toolkit_shortcut_key(&Key::Character("l".into()), "l", true, false));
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
    assert_eq!(text(&app, output), "{\n  \"a\": 1\n}");
    let stats = app.toolkit.json_report.stats.as_ref().expect("应有统计");
    assert_eq!((stats.objects, stats.keys, stats.max_depth), (1, 1, 2));
    assert!(app.toolkit.json_report.error.is_none());

    // 压缩为单行（「更多」菜单）。
    pick_more(&mut app, ToolkitHit::Minify);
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
    pick_more(&mut app, ToolkitHit::Escape);
    assert_eq!(text(&app, output), "\"a\\\"b\"");
    assert!(app.toolkit.json_report.stats.is_none());

    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("\"a\\\"b\"".into()));
    paint(&mut app);
    pick_more(&mut app, ToolkitHit::Unescape);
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

#[test]
fn json_formatter_repairs_sorts_converts_and_keeps_history() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    let input = app.toolkit.json.input.expect("应有输入文档");
    let output = app.toolkit.json.output.expect("应有输出文档");

    // 修复：尾逗号被移除并写回输入，随后格式化。
    app.run(winc_editor::Command::Insert("{\"b\":2,\"a\":1,}".into()));
    paint(&mut app);
    pick_more(&mut app, ToolkitHit::Repair);
    assert_eq!(text(&app, input), "{\"b\":2,\"a\":1}");
    assert_eq!(text(&app, output), "{\n  \"b\": 2,\n  \"a\": 1\n}");
    assert!(
        app.toolkit
            .message
            .as_ref()
            .is_some_and(|m| m.text.contains("已修复")),
        "修复后应有提示"
    );

    // 排序：按字母正序输出，不写回输入。
    pick_more(
        &mut app,
        ToolkitHit::SortPick(winc_toolkit::json_ops::SortMode::Alpha, false),
    );
    assert_eq!(text(&app, output), "{\n  \"a\": 1,\n  \"b\": 2\n}");

    // 转换为实体类与数据格式。
    pick_more(
        &mut app,
        ToolkitHit::ConvertPick(crate::app::toolkit::JsonConvert::Entity(
            winc_toolkit::json_entity::EntityLanguage::TypeScript,
        )),
    );
    assert!(text(&app, output).contains("export interface Root"));

    pick_more(
        &mut app,
        ToolkitHit::ConvertPick(crate::app::toolkit::JsonConvert::Data(
            winc_toolkit::json_formats::DataFormat::Yaml,
        )),
    );
    // 转换读取输入原文（未写回排序结果），键顺序与输入一致。
    assert_eq!(text(&app, output), "b: 2\na: 1\n");

    // 时间戳：秒级整数转换为可读时间并写回输入。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("{\"t\":1700000000}".into()));
    paint(&mut app);
    pick_more(&mut app, ToolkitHit::TimestampPick(true));
    let converted = text(&app, input);
    assert!(
        converted.contains("\"t\": \"20") && !converted.contains("1700000000"),
        "时间戳应转换为日期: {converted}"
    );

    // 历史：格式化后自动记录，可恢复；固定条目在清空时保留。
    assert!(!app.toolkit.json_history.is_empty(), "应有历史记录");
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("{\"x\":9}".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::History);
    paint(&mut app);
    press(&mut app, ToolkitHit::HistorySave);
    paint(&mut app);
    let saved = app.toolkit.json_history[0].content.clone();
    assert!(saved.contains("\"x\":9"));
    press(&mut app, ToolkitHit::HistoryRestore(0));
    paint(&mut app);
    assert_eq!(text(&app, input), saved);
    assert_eq!(text(&app, output), "{\n  \"x\": 9\n}");
    press(&mut app, ToolkitHit::History);
    paint(&mut app);
    press(&mut app, ToolkitHit::HistoryPin(0));
    paint(&mut app);
    press(&mut app, ToolkitHit::HistoryClear);
    paint(&mut app);
    assert_eq!(app.toolkit.json_history.len(), 1);
    assert!(app.toolkit.json_history[0].pinned);
}

#[test]
fn json_formatter_detects_other_formats_and_clears() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    let input = app.toolkit.json.input.expect("应有输入文档");
    let output = app.toolkit.json.output.expect("应有输出文档");

    app.run(winc_editor::Command::Insert("a: 1".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);
    assert_eq!(text(&app, output), "{\n  \"a\": 1\n}");
    assert!(
        app.toolkit
            .message
            .as_ref()
            .is_some_and(|m| m.text.contains("YAML")),
        "应提示识别为 YAML"
    );

    pick_more(&mut app, ToolkitHit::Clear);
    assert_eq!(text(&app, input), "");
    assert_eq!(text(&app, output), "");
    assert!(app.toolkit.json_report.stats.is_none());
}

#[test]
fn json_formatter_tree_view_collapses_copies_and_scrolls() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    app.run(winc_editor::Command::Insert(
        "{\"a\":{\"b\":{\"c\":1}},\"d\":[1,2]}".into(),
    ));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);
    press(
        &mut app,
        ToolkitHit::JsonView(crate::app::toolkit::JsonView::Tree),
    );
    paint(&mut app);

    let rows = app.toolkit.tree.as_ref().expect("应构建树").rows.clone();
    assert_eq!(rows.len(), 6, "默认展开前两层，b 折叠");
    for hit in [
        ToolkitHit::TreeExpandAll,
        ToolkitHit::TreeCollapseAll,
        ToolkitHit::TreeToggle(0),
    ] {
        assert!(
            app.hits.toolkit.iter().any(|(_, h)| *h == hit),
            "树形视图应有 {hit:?}"
        );
    }

    press(&mut app, ToolkitHit::TreeCollapseAll);
    paint(&mut app);
    assert_eq!(app.toolkit.tree.as_ref().unwrap().rows.len(), 1);
    press(&mut app, ToolkitHit::TreeExpandAll);
    paint(&mut app);
    assert_eq!(app.toolkit.tree.as_ref().unwrap().rows.len(), 7);

    // 折叠 a 节点（行 1）：b 与 c 隐藏。
    press(&mut app, ToolkitHit::TreeToggle(1));
    paint(&mut app);
    let keys: Vec<String> = app
        .toolkit
        .tree
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .map(|row| row.key.clone())
        .collect();
    assert_eq!(keys, ["$", "a", "d", "[0]", "[1]"]);

    // 复制路径与值。
    press(&mut app, ToolkitHit::TreeCopyPath(0));
    assert_eq!(app.clipboard_text().as_deref(), Some("$"));
    press(&mut app, ToolkitHit::TreeCopyValue(2));
    assert_eq!(app.clipboard_text().as_deref(), Some("[1,2]"));

    // 滚轮在输出窗格上滚动树形视图，而不是输出编辑器。
    let items: Vec<String> = (0..200).map(|index| index.to_string()).collect();
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert(format!(
        "[{}]",
        items.join(",")
    )));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);
    press(&mut app, ToolkitHit::TreeExpandAll);
    paint(&mut app);
    let rect = app.toolkit_json_output_rect().expect("输出窗格矩形");
    assert!(
        app.toolkit.tree_max_scroll > 0.0,
        "长列表应可滚动: rows={:?} max={} rect={rect:?}",
        app.toolkit.tree.as_ref().map(|tree| tree.rows.len()),
        app.toolkit.tree_max_scroll,
    );
    app.pointer.mouse = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    app.on_wheel_event(
        winit::event::MouseScrollDelta::LineDelta(0.0, -3.0),
        winit::event::TouchPhase::Moved,
    );
    assert!(app.toolkit.tree_scroll > 0.0, "滚轮应向下滚动树形视图");
}

#[test]
fn json_formatter_query_view_runs_jsonpath_and_jmespath() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    app.run(winc_editor::Command::Insert(
        "{\"a\":{\"b\":1},\"list\":[1,2]}".into(),
    ));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);
    press(
        &mut app,
        ToolkitHit::JsonView(crate::app::toolkit::JsonView::JsonPath),
    );
    paint(&mut app);
    assert_eq!(app.focus, Focus::Toolkit, "切到查询视图后输入框获得焦点");
    assert!(
        app.hits
            .toolkit
            .iter()
            .any(|(_, h)| *h == ToolkitHit::QueryRun)
    );
    assert!(
        app.hits
            .toolkit
            .iter()
            .any(|(_, h)| matches!(h, ToolkitHit::QueryEnginePick(_)))
    );

    app.toolkit.query_field.set_text("$.list[*]");
    press(&mut app, ToolkitHit::QueryRun);
    paint(&mut app);
    assert_eq!(app.toolkit.query_count, 2);
    assert_eq!(app.toolkit.query_result, "[\n  1,\n  2\n]");
    assert!(app.toolkit.query_error.is_none());

    // 切到 JMESPath 引擎：清空上次结果后重新执行。
    press(
        &mut app,
        ToolkitHit::QueryEnginePick(winc_toolkit::json_query::QueryEngine::JmesPath),
    );
    paint(&mut app);
    assert!(app.toolkit.query_result.is_empty());
    app.toolkit.query_field.set_text("list[0]");
    press(&mut app, ToolkitHit::QueryRun);
    paint(&mut app);
    assert_eq!(app.toolkit.query_count, 1);
    assert_eq!(app.toolkit.query_result, "1");

    // 非法表达式显示错误。
    app.toolkit.query_field.set_text("list[");
    press(&mut app, ToolkitHit::QueryRun);
    paint(&mut app);
    assert!(
        app.toolkit
            .query_error
            .as_ref()
            .is_some_and(|e| e.contains("表达式错误")),
        "{:?}",
        app.toolkit.query_error
    );

    // 复制查询结果。
    app.toolkit.query_field.set_text("list[*]");
    press(&mut app, ToolkitHit::QueryRun);
    paint(&mut app);
    press(&mut app, ToolkitHit::Copy);
    assert_eq!(app.clipboard_text().as_deref(), Some("[\n  1,\n  2\n]"));

    // 切回文本视图后焦点回到编辑区。
    press(
        &mut app,
        ToolkitHit::JsonView(crate::app::toolkit::JsonView::Text),
    );
    paint(&mut app);
    assert_eq!(app.focus, Focus::Editor);
}

#[test]
fn json_formatter_send_to_switches_tool_or_editor() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    app.run(winc_editor::Command::Insert("{\"a\":1}".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);

    // 发送到文本比较 · 文本 A：切到比较页并填入文本。
    press(&mut app, ToolkitHit::SendMenu);
    paint(&mut app);
    assert!(has_hit(
        &app,
        ToolkitHit::SendPick(crate::app::toolkit::SendTarget::CompareA)
    ));
    press(
        &mut app,
        ToolkitHit::SendPick(crate::app::toolkit::SendTarget::CompareA),
    );
    paint(&mut app);
    assert_eq!(app.toolkit_page(), Some(ToolId::TextCompare));
    let left = app.toolkit.compare.input.expect("应有文本 A");
    assert_eq!(text(&app, left), "{\n  \"a\": 1\n}");

    // 发送到 Base64：输入填入并自动编码。
    open_tool(&mut app, ToolId::JsonFormatter);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("{\"a\":1}".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);
    press(&mut app, ToolkitHit::SendMenu);
    paint(&mut app);
    press(
        &mut app,
        ToolkitHit::SendPick(crate::app::toolkit::SendTarget::Base64Codec),
    );
    paint(&mut app);
    assert_eq!(app.toolkit_page(), Some(ToolId::Base64Codec));
    let base64_input = app.toolkit.base64.input.expect("应有 Base64 输入");
    assert_eq!(text(&app, base64_input), "{\n  \"a\": 1\n}");
    let base64_output = app.toolkit.base64.output.expect("应有 Base64 输出");
    assert_eq!(
        text(&app, base64_output),
        winc_toolkit::base64::encode("{\n  \"a\": 1\n}", false)
    );

    // 发送到文本编辑器：退出工具页并以新文档打开输出。
    press(&mut app, ToolkitHit::SendMenu);
    paint(&mut app);
    press(
        &mut app,
        ToolkitHit::SendPick(crate::app::toolkit::SendTarget::Editor),
    );
    paint(&mut app);
    assert_eq!(app.toolkit_page(), None);
    let active = app.editor.active().expect("应有活动文档");
    let content = active.text().rope().expect("应有文本").to_string();
    assert_eq!(
        content,
        winc_toolkit::base64::encode("{\n  \"a\": 1\n}", false)
    );
}

#[test]
fn base64_modes_and_status_report() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::Base64Codec);
    let output = app.toolkit.base64.output.expect("应有输出文档");

    app.run(winc_editor::Command::Insert("hi".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(text(&app, output), "aGk=");
    assert_eq!(app.toolkit.base64_report.input_bytes, 2);
    assert_eq!(app.toolkit.base64_report.output_bytes, 4);

    // 编码 Hex 模式：输入十六进制字节串。
    press(&mut app, ToolkitHit::ModeMenu);
    paint(&mut app);
    press(
        &mut app,
        ToolkitHit::ModePick(winc_toolkit::base64::Mode::Hex),
    );
    paint(&mut app);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("6869".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(text(&app, output), "aGk=");

    // 解码 Basic Auth：剥离 Basic 前缀并解码为 UTF-8。
    press(
        &mut app,
        ToolkitHit::Action(winc_toolkit::base64::Action::Decode),
    );
    paint(&mut app);
    press(&mut app, ToolkitHit::ModeMenu);
    paint(&mut app);
    press(
        &mut app,
        ToolkitHit::ModePick(winc_toolkit::base64::Mode::BasicAuth),
    );
    paint(&mut app);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("Basic aGk=".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(text(&app, output), "hi");
    assert!(app.toolkit.message.is_none());
}

#[test]
fn text_compare_ignore_options_and_swap() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::TextCompare);
    let left = app.toolkit.compare.input.expect("应有文本 A");
    let right = app.toolkit.compare.output.expect("应有文本 B");
    app.run(winc_editor::Command::Insert("Hello".into()));
    paint(&mut app);
    let right_index = app
        .editor
        .documents
        .iter()
        .position(|d| d.id == right)
        .unwrap();
    app.activate_tab(right_index);
    paint(&mut app);
    app.run(winc_editor::Command::Insert("hello".into()));
    paint(&mut app);

    press(&mut app, ToolkitHit::CompareCase);
    paint(&mut app);
    let stats = app.toolkit.compare_stats.expect("应有统计");
    assert_eq!((stats.added, stats.removed), (0, 0), "忽略大小写后无差异");
    assert_eq!(stats.unchanged, 1);

    press(&mut app, ToolkitHit::CompareSwap);
    paint(&mut app);
    assert_eq!(text(&app, left), "hello");
    assert_eq!(text(&app, right), "Hello");

    // 忽略空白：行尾空格差异被忽略。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("hello ".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::CompareWhitespace);
    paint(&mut app);
    let stats = app.toolkit.compare_stats.expect("应有统计");
    assert_eq!((stats.added, stats.removed), (0, 0));
}

#[test]
fn favorites_toggle_reorder_and_persist_in_config() {
    let mut app = toolkit_app();
    let json_at = at(&app, ToolkitHit::Tool(ToolId::JsonFormatter));
    right_click(&mut app, json_at);
    assert!(app.toolkit.menu.is_some(), "右键工具行应弹出菜单");
    paint(&mut app);
    for hit in [ToolkitHit::MenuOpenWindow, ToolkitHit::MenuFavorite] {
        assert!(has_hit(&app, hit), "右键菜单应有 {hit:?}");
    }
    press(&mut app, ToolkitHit::MenuFavorite);
    paint(&mut app);
    assert_eq!(app.toolkit_favorites(), [ToolId::JsonFormatter]);
    assert_eq!(app.config.tools_favorites, ["json_formatter"]);
    assert_eq!(
        app.hits
            .toolkit
            .iter()
            .filter(|(_, h)| *h == ToolkitHit::Tool(ToolId::JsonFormatter))
            .count(),
        2,
        "收藏区与分类区各显示一行"
    );

    // 再收藏 Base64：顺序为 [JSON, Base64]。
    let base64_at = at(&app, ToolkitHit::Tool(ToolId::Base64Codec));
    right_click(&mut app, base64_at);
    paint(&mut app);
    press(&mut app, ToolkitHit::MenuFavorite);
    paint(&mut app);
    assert_eq!(
        app.toolkit_favorites(),
        [ToolId::JsonFormatter, ToolId::Base64Codec]
    );
    // 已收藏的工具行右键菜单提供上移 / 下移（边界项禁用）。
    let base64_at = at(&app, ToolkitHit::Tool(ToolId::Base64Codec));
    right_click(&mut app, base64_at);
    paint(&mut app);
    assert!(
        has_hit(&app, ToolkitHit::MenuMoveUp),
        "第二个收藏项应有可用的上移"
    );
    assert!(
        !has_hit(&app, ToolkitHit::MenuMoveDown),
        "最后一个收藏项的下移应禁用"
    );
    press(&mut app, ToolkitHit::MenuDismiss);
    paint(&mut app);

    // 下移 JSON → [Base64, JSON]；再上移恢复。
    let json_at = at(&app, ToolkitHit::Tool(ToolId::JsonFormatter));
    right_click(&mut app, json_at);
    paint(&mut app);
    press(&mut app, ToolkitHit::MenuMoveDown);
    paint(&mut app);
    assert_eq!(
        app.toolkit_favorites(),
        [ToolId::Base64Codec, ToolId::JsonFormatter]
    );
    let json_at = at(&app, ToolkitHit::Tool(ToolId::JsonFormatter));
    right_click(&mut app, json_at);
    paint(&mut app);
    press(&mut app, ToolkitHit::MenuMoveUp);
    paint(&mut app);
    assert_eq!(
        app.toolkit_favorites(),
        [ToolId::JsonFormatter, ToolId::Base64Codec]
    );

    // 取消收藏 JSON。
    let json_at = at(&app, ToolkitHit::Tool(ToolId::JsonFormatter));
    right_click(&mut app, json_at);
    paint(&mut app);
    press(&mut app, ToolkitHit::MenuFavorite);
    paint(&mut app);
    assert_eq!(app.toolkit_favorites(), [ToolId::Base64Codec]);
    assert_eq!(app.config.tools_favorites, ["base64_codec"]);
}
