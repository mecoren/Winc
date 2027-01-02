//! 开发者工具箱的测试：展开面板、打开独立工具页、运行与结果、切回编辑器。

mod catalog;
mod clipboard;
mod history;
mod pdf_preview;
mod routing;
mod simple;

use winc_keymap::Action;
use winc_toolkit::ToolId;

use super::*;
use crate::app::toolkit::{BASE64_CONFIG_H, JsonMenu, TOOL_HEADER_H, ToolkitHit};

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

/// 点击当前窗口内提示框的第 `button` 个按钮（第一个是默认按钮，最后一个是取消）。
fn press_alert_button(app: &mut App, button: usize) {
    paint(app);
    let rect = app
        .overlays
        .alert
        .as_ref()
        .expect("应弹出确认提示框")
        .parts
        .buttons[button];
    click(app, (rect.x + 4.0, rect.y + 4.0));
    paint(app);
}

/// 点击当前确认框的默认（确认）按钮。
fn confirm_alert(app: &mut App) {
    press_alert_button(app, 0);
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
    if !has_hit(app, ToolkitHit::Tool(tool)) {
        app.toolkit_open_tool(tool);
        app.relayout();
        paint(app);
        return;
    }
    press(app, ToolkitHit::Tool(tool));
    paint(app);
}

/// 打开 JSON 输入栏的下拉菜单（排序 / 转换 / 时间戳）并点击 `target`；
/// 条目在菜单下方不可见时先滚到底部。
fn pick_json_menu(app: &mut App, menu: JsonMenu, target: ToolkitHit) {
    press(app, ToolkitHit::JsonMenuOpen(menu));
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
    let max_scroll = (app.toolkit_sidebar_content_height() - app.layout.tree.h).max(0.0);
    assert!(max_scroll > 0.0, "工具目录超出视口时应可滚动");
    assert!(
        !has_hit(&app, ToolkitHit::Tool(ToolId::TextCompare)),
        "视口外的工具不应登记点击区域"
    );
    for hit in [
        ToolkitHit::Editor,
        ToolkitHit::Group(0),
        ToolkitHit::Group(1),
        ToolkitHit::Group(2),
        ToolkitHit::Group(3),
        ToolkitHit::Group(4),
        ToolkitHit::Group(5),
        ToolkitHit::Group(6),
        ToolkitHit::Group(7),
        ToolkitHit::Tool(ToolId::JsonFormatter),
        ToolkitHit::Tool(ToolId::Base64Codec),
        ToolkitHit::Tool(ToolId::TextCompare),
    ] {
        let mut found = false;
        for step in 0..=10 {
            app.panels.tree.scroll = max_scroll * step as f32 / 10.0;
            paint(&mut app);
            if has_hit(&app, hit) {
                found = true;
                break;
            }
        }
        assert!(found, "侧栏应有 {hit:?}");
    }
    app.panels.tree.scroll = 0.0;
    paint(&mut app);

    // 折叠 JSON 所在分类（编解码器、测试工具、格式化工具、生成器、文本处理）后子工具隐藏，再次展开恢复。
    press(&mut app, ToolkitHit::Group(2));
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
    press(&mut app, ToolkitHit::Group(2));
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
    open_tool(&mut app, ToolId::Base64Codec);
    let b64_input = app.toolkit.base64.input.expect("应有输入文档");
    let b64_output = app.toolkit.base64.output.expect("应有输出文档");
    // Base64 默认方向为解码。
    app.run(winc_editor::Command::Insert("aGk=".into()));
    assert!(app.toolkit_shortcut_key(&Key::Named(NamedKey::Enter), "", true, false));
    assert_eq!(text(&app, b64_output), "hi");
    assert!(app.toolkit_shortcut_key(&Key::Character("l".into()), "l", true, false));
    assert_eq!(text(&app, b64_input), "");
    assert_eq!(text(&app, b64_output), "");

    // 文本比较不注册 qraft 的这组快捷键。
    open_tool(&mut app, ToolId::TextCompare);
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

    // JSON 顶部是文档 Tab 栏：文档标签、关闭按钮、新建按钮，缩进选项在右侧。
    for hit in [
        ToolkitHit::JsonDocTab(0),
        ToolkitHit::JsonDocClose(0),
        ToolkitHit::JsonDocNew,
    ] {
        assert!(
            app.hits.toolkit.iter().any(|(_, h)| *h == hit),
            "JSON 文档 Tab 栏应有 {hit:?}"
        );
    }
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
fn json_document_tabs_create_switch_pin_close_and_history() {
    use std::time::{Duration, Instant};

    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    let input = app.toolkit.json.input.expect("应有输入文档");
    let output = app.toolkit.json.output.expect("应有输出文档");
    assert_eq!(app.toolkit.json_docs.len(), 1);
    assert_eq!(app.toolkit.json_docs[0].title, "json-1");

    // 第一个文档输入并格式化：自动标题按首行派生。
    app.run(winc_editor::Command::Insert("{\"b\":2}".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);
    assert_eq!(app.toolkit.json_docs[0].content, "{\"b\":2}");
    assert_eq!(app.toolkit.json_docs[0].title, "{\"b\":2}");

    // 「+」新建第二个空白文档并激活，原文档内容保留。
    press(&mut app, ToolkitHit::JsonDocNew);
    paint(&mut app);
    assert_eq!(app.toolkit.json_docs.len(), 2);
    assert_eq!(app.toolkit.json_docs[1].title, "json-2");
    assert_eq!(
        app.toolkit.json_active.as_deref(),
        Some(app.toolkit.json_docs[1].id.as_str())
    );
    assert_eq!(text(&app, input), "");
    assert_eq!(text(&app, output), "");
    app.run(winc_editor::Command::Insert("{\"a\":1}".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);
    assert_eq!(app.toolkit.json_docs[1].content, "{\"a\":1}");

    // 切回第一个文档：载入其内容并清空输出，400ms 后自动重新格式化。
    press(&mut app, ToolkitHit::JsonDocTab(0));
    paint(&mut app);
    assert_eq!(text(&app, input), "{\"b\":2}");
    assert_eq!(text(&app, output), "");
    let now = Instant::now();
    app.toolkit_tick(now + Duration::from_millis(450));
    paint(&mut app);
    assert_eq!(text(&app, output), "{\n  \"b\": 2\n}");

    // 固定第二个文档后排到 Tab 栏最前，但仍可精确切回各自文档。
    let second_tab = at(&app, ToolkitHit::JsonDocTab(1));
    right_click(&mut app, second_tab);
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::JsonTabMenuPin(1)));
    assert!(has_hit(&app, ToolkitHit::JsonTabMenuRename(1)));
    assert!(has_hit(&app, ToolkitHit::JsonTabMenuClose(1)));
    press(&mut app, ToolkitHit::JsonTabMenuPin(1));
    paint(&mut app);
    assert_eq!(app.json_sorted_doc_indices(), vec![1, 0]);
    assert!(app.toolkit.json_docs[1].pinned);
    let pinned_x = at(&app, ToolkitHit::JsonDocTab(1)).0;
    let other_x = at(&app, ToolkitHit::JsonDocTab(0)).0;
    assert!(pinned_x < other_x, "固定文档应排在前面");

    // 右键重命名：Tab 内联输入框提交后清除自动标题。
    let first_tab = at(&app, ToolkitHit::JsonDocTab(0));
    right_click(&mut app, first_tab);
    paint(&mut app);
    press(&mut app, ToolkitHit::JsonTabMenuRename(0));
    paint(&mut app);
    assert_eq!(app.focus, Focus::ToolkitTabRename);
    if let Some((_, field)) = app.toolkit.json_tab_rename.as_mut() {
        field.set_text("Custom");
    }
    app.json_finish_rename(true);
    paint(&mut app);
    assert_eq!(app.toolkit.json_docs[0].title, "Custom");
    assert!(app.toolkit.json_docs[0].auto_title.is_none());

    // 关闭当前（第一个）文档：先弹确认框，确认后非空内容快照进历史，激活态跳到相邻文档。
    press(&mut app, ToolkitHit::JsonDocClose(0));
    paint(&mut app);
    assert!(app.overlays.alert.is_some(), "关闭非空文档应先确认");
    confirm_alert(&mut app);
    assert_eq!(app.toolkit.json_docs.len(), 1);
    assert!(
        app.toolkit
            .json_history
            .iter()
            .any(|entry| entry.content == "{\"b\":2}")
    );
    assert_eq!(
        app.toolkit.json_active.as_deref(),
        Some(app.toolkit.json_docs[0].id.as_str())
    );
    assert_eq!(text(&app, input), "{\"a\":1}");

    // 关闭最后一个文档：确认后清空输入输出并保留工具页等待新建。
    press(&mut app, ToolkitHit::JsonDocClose(0));
    confirm_alert(&mut app);
    assert!(app.toolkit.json_docs.is_empty());
    assert!(app.toolkit.json_active.is_none());
    assert_eq!(text(&app, input), "");
    assert_eq!(text(&app, output), "");
    press(&mut app, ToolkitHit::JsonDocNew);
    paint(&mut app);
    assert_eq!(app.toolkit.json_docs.len(), 1);
    assert_eq!(app.toolkit_page(), Some(ToolId::JsonFormatter));
}

#[test]
fn json_auto_formats_after_400ms_debounce() {
    use std::time::{Duration, Instant};

    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    let output = app.toolkit.json.output.expect("应有输出文档");
    let now = Instant::now();
    app.run(winc_editor::Command::Insert("{\"a\":1}".into()));
    paint(&mut app);
    assert_eq!(text(&app, output), "", "输入变化后不立即输出");
    app.toolkit_tick(now);
    paint(&mut app);
    assert_eq!(text(&app, output), "", "防抖窗口内不格式化");
    app.toolkit_tick(now + Duration::from_millis(450));
    paint(&mut app);
    assert_eq!(text(&app, output), "{\n  \"a\": 1\n}");
    assert_eq!(app.toolkit.json_docs[0].title, "{\"a\":1}");

    // 修复写回输入后立即格式化，不再被自动任务重复触发。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("{\"a\":1,}".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Repair);
    paint(&mut app);
    assert_eq!(text(&app, output), "{\n  \"a\": 1\n}");
    assert!(
        app.toolkit
            .json_repair_report
            .as_ref()
            .is_some_and(|text| text.contains("已修复"))
    );
}

#[test]
fn json_document_tabs_and_history_persist_to_prefs_file() {
    use std::time::{Duration, Instant};

    let dir = tempfile::tempdir().expect("临时目录");
    let path = dir.path().join("tool_prefs.json");
    let mut app = toolkit_app();
    app.toolkit.prefs_path = Some(path.clone());
    open_tool(&mut app, ToolId::JsonFormatter);
    app.run(winc_editor::Command::Insert("{\"one\":1}".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);
    press(&mut app, ToolkitHit::JsonDocNew);
    paint(&mut app);
    app.run(winc_editor::Command::Insert("{\"two\":2}".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("{\"two\":2}".into()));
    paint(&mut app);
    // 缩进改为 4 空格：写入当前文档覆盖并立即重新格式化。
    press(
        &mut app,
        ToolkitHit::Indent(winc_toolkit::json::Indent::Four),
    );
    paint(&mut app);
    assert_eq!(
        text(&app, app.toolkit.json.output.expect("输出")),
        "{\n    \"two\": 2\n}"
    );
    app.toolkit_flush_prefs();
    assert!(path.is_file(), "偏好文件应已写出");

    // 新会话从文件还原：文档、激活文档、历史、缩进都在。
    let mut restored = toolkit_app();
    restored.toolkit.prefs_path = Some(path.clone());
    restored.toolkit_load_prefs();
    assert_eq!(restored.toolkit.json_docs.len(), 2);
    assert_eq!(restored.toolkit.json_docs[0].content, "{\"one\":1}");
    assert_eq!(restored.toolkit.json_docs[1].content, "{\"two\":2}");
    assert_eq!(
        restored.toolkit.json_docs[1]
            .indent_override
            .map(|indent| indent.size),
        Some(4)
    );
    assert!(!restored.toolkit.json_history.is_empty());
    assert_eq!(
        restored.toolkit.json_active.as_deref(),
        app.toolkit.json_active.as_deref()
    );
    assert_eq!(restored.toolkit.indent, winc_toolkit::json::Indent::Four);

    // 打开 JSON 工具恢复激活文档内容，并在防抖后按文档覆盖缩进自动格式化。
    open_tool(&mut restored, ToolId::JsonFormatter);
    let output = restored.toolkit.json.output.expect("输出");
    restored.toolkit_tick(Instant::now() + Duration::from_millis(450));
    paint(&mut restored);
    assert_eq!(text(&restored, output), "{\n    \"two\": 2\n}");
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

    // 压缩为单行（输入栏动作按钮）。
    press(&mut app, ToolkitHit::Minify);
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
            .any(|(_, hit)| matches!(hit, ToolkitHit::JsonDocTab(_))),
        "Base64 没有 JSON 文档 Tab"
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

    // 点击侧栏「文本编辑器」回到编辑器，原文件标签仍在。
    press(&mut app, ToolkitHit::Tool(ToolId::JsonFormatter));
    paint(&mut app);
    press(&mut app, ToolkitHit::Editor);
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
fn clicking_active_tool_again_keeps_it_open() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::Base64Codec);
    assert_eq!(app.toolkit_page(), Some(ToolId::Base64Codec));
    let input = app.toolkit.base64.input.expect("Base64 输入");
    press(&mut app, ToolkitHit::Tool(ToolId::Base64Codec));
    paint(&mut app);
    assert_eq!(app.toolkit_page(), Some(ToolId::Base64Codec));
    assert_eq!(app.toolkit.base64.input, Some(input));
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
    // 默认方向为解码（与 qraft 一致）。
    assert_eq!(app.toolkit.action, winc_toolkit::base64::Action::Decode);
    for hit in [
        ToolkitHit::Action(winc_toolkit::base64::Action::Encode),
        ToolkitHit::Action(winc_toolkit::base64::Action::Decode),
        ToolkitHit::UrlSafe,
        ToolkitHit::Strict,
        ToolkitHit::ModeMenu,
        ToolkitHit::Run,
        ToolkitHit::Copy,
    ] {
        assert!(
            app.hits.toolkit.iter().any(|(_, h)| *h == hit),
            "顶部配置与头部应有 {hit:?}"
        );
    }
    let input = app.toolkit.base64.input.expect("应有输入文档");
    let output = app.toolkit.base64.output.expect("应有输出文档");

    // 默认解码：宽松模式接受缺少填充的输入。
    app.run(winc_editor::Command::Insert("aGVsbG8".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(text(&app, output), "hello");
    assert!(app.toolkit.base64_error.is_none());

    // 严格模式：缺少填充的输入被拒绝，错误写入输出框并记录定位状态。
    press(&mut app, ToolkitHit::Strict);
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(app.toolkit.base64_error.is_some());
    assert!(text(&app, output).contains("解码失败"));

    // 补上填充后严格模式通过，错误状态清空。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("aGVsbG8=".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(app.toolkit.base64_error.is_none());
    assert_eq!(text(&app, output), "hello");

    // 解码 Hex 模式：非 UTF-8 字节按十六进制显示，可切换大小写。
    press(&mut app, ToolkitHit::ModeMenu);
    paint(&mut app);
    press(
        &mut app,
        ToolkitHit::ModePick(winc_toolkit::base64::Mode::Hex),
    );
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::HexUpper));
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("/w==".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(text(&app, output), "ff");
    press(&mut app, ToolkitHit::HexUpper);
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(text(&app, output), "FF");

    // 非法字符：错误写入输出框，错误定位 chip 可跳到出错位置，模式不变。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("*".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(app.toolkit.base64_error.is_some());
    assert!(app.toolkit.base64_error_offset.is_some());
    assert_eq!(app.base64_error_location(), Some((1, 1)));
    assert!(text(&app, output).contains("解码失败"));
    assert!(has_hit(&app, ToolkitHit::Base64ErrorChip));
    press(&mut app, ToolkitHit::Base64ErrorChip);
    paint(&mut app);
    assert_eq!(app.focus, Focus::Editor);
    let doc = app.editor.documents.iter().find(|d| d.id == input).unwrap();
    assert_eq!(doc.selection.head, 0);

    // 切到编码：严格模式开关隐藏，切换方向会清空输出与错误。
    press(
        &mut app,
        ToolkitHit::Action(winc_toolkit::base64::Action::Encode),
    );
    paint(&mut app);
    assert_eq!(app.toolkit.action, winc_toolkit::base64::Action::Encode);
    assert!(text(&app, output).is_empty());
    assert!(app.toolkit.base64_error.is_none());
    assert!(!has_hit(&app, ToolkitHit::Strict));
    assert!(has_hit(&app, ToolkitHit::UrlSafe));
    assert!(!has_hit(&app, ToolkitHit::HexUpper));

    // 文件编码模式：Data URL 开关出现，保留了编码后的文件选择入口。
    press(&mut app, ToolkitHit::ModeMenu);
    paint(&mut app);
    press(
        &mut app,
        ToolkitHit::ModePick(winc_toolkit::base64::Mode::File),
    );
    paint(&mut app);
    assert!(app.base64_is_file_encode());
    assert!(has_hit(&app, ToolkitHit::DataUrl));
    assert!(!has_hit(&app, ToolkitHit::UrlSafe));
    assert!(has_hit(&app, ToolkitHit::PickFile));
    assert!(
        app.hits
            .toolkit_overlay
            .iter()
            .any(|(_, h)| *h == ToolkitHit::Base64Pane),
        "文件编码应绘制拖放区并拦截落点"
    );

    // 切回编码 + Text 并留一张截图（设置 WINC_SNAPSHOT_DIR 时）。
    press(&mut app, ToolkitHit::ModeMenu);
    paint(&mut app);
    press(
        &mut app,
        ToolkitHit::ModePick(winc_toolkit::base64::Mode::Text),
    );
    paint(&mut app);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("hello".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert_eq!(text(&app, output), "aGVsbG8=");
    shoot_if_asked(&mut app, "toolkit-base64");
}

#[test]
fn base64_url_safe_and_strict_alphabet() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::Base64Codec);
    let output = app.toolkit.base64.output.expect("应有输出文档");
    // 默认解码方向先切到编码，启用 URL 安全字母表。
    press(
        &mut app,
        ToolkitHit::Action(winc_toolkit::base64::Action::Encode),
    );
    paint(&mut app);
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
    assert!(app.toolkit.base64_error.is_some());
    assert!(text(&app, output).contains("解码失败"));

    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("aGk_".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(app.toolkit.base64_error.is_none());
    assert_eq!(text(&app, output), "hi?");
}

#[test]
fn base64_auto_runs_after_debounce_but_not_for_file_encode() {
    use std::time::{Duration, Instant};

    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::Base64Codec);
    let output = app.toolkit.base64.output.expect("应有输出文档");
    let now = Instant::now();
    app.run(winc_editor::Command::Insert("aGk=".into()));
    paint(&mut app);
    assert_eq!(text(&app, output), "");
    app.toolkit_tick(now);
    paint(&mut app);
    assert_eq!(text(&app, output), "", "防抖窗口内不执行");
    app.toolkit_tick(now + Duration::from_millis(450));
    paint(&mut app);
    assert_eq!(text(&app, output), "hi");

    // 编码方向同样自动执行。
    press(
        &mut app,
        ToolkitHit::Action(winc_toolkit::base64::Action::Encode),
    );
    paint(&mut app);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("hi".into()));
    paint(&mut app);
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(450));
    paint(&mut app);
    assert_eq!(text(&app, output), "aGk=");

    // 文件编码不注册自动执行，靠选择 / 拖放文件触发。
    press(&mut app, ToolkitHit::ModeMenu);
    paint(&mut app);
    press(
        &mut app,
        ToolkitHit::ModePick(winc_toolkit::base64::Mode::File),
    );
    paint(&mut app);
    assert!(app.toolkit.base64_auto_due.is_none());
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("ignored".into()));
    paint(&mut app);
    let now = Instant::now();
    app.toolkit_tick(now + Duration::from_millis(450));
    assert!(app.toolkit.base64_auto_due.is_none());
}

#[test]
fn base64_file_encode_drop_and_file_decode_preview() {
    let dir = tempfile::tempdir().expect("临时目录");
    let png_path = dir.path().join("dot.png");
    let (_, png_bytes) = winc_preview::image::decode_data_url(
        "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
    )
    .expect("有效 PNG");
    std::fs::write(&png_path, &png_bytes).expect("写入测试图片");

    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::Base64Codec);
    press(
        &mut app,
        ToolkitHit::Action(winc_toolkit::base64::Action::Encode),
    );
    paint(&mut app);
    press(&mut app, ToolkitHit::ModeMenu);
    paint(&mut app);
    press(
        &mut app,
        ToolkitHit::ModePick(winc_toolkit::base64::Mode::Image),
    );
    paint(&mut app);
    assert!(app.base64_is_file_encode());
    assert!(
        app.hits
            .toolkit_overlay
            .iter()
            .any(|(_, h)| *h == ToolkitHit::Base64Pane)
    );

    // 拖放文件到左侧拖放区：读入文件并立即按 Data URL 编码。
    let left = app
        .toolkit_tool_pane_rect(ToolId::Base64Codec, app.toolkit.base64.input, true)
        .expect("左侧窗格");
    app.drop_file_at(&png_path, left.x + left.w / 2.0, left.y + left.h / 2.0);
    paint(&mut app);
    let output = app.toolkit.base64.output.expect("输出文档");
    assert_eq!(app.toolkit.file_name.as_deref(), Some("dot.png"));
    assert_eq!(
        app.toolkit.file_bytes.as_deref(),
        Some(png_bytes.as_slice())
    );
    let encoded = text(&app, output);
    assert!(
        encoded.starts_with("data:image/png;base64,"),
        "文件编码应输出 Data URL: {encoded}"
    );
    assert!(app.toolkit.base64_alert.is_none());

    // 切到文件图片解码：输入同一份 Base64，输出二进制预览与图片位图。
    press(
        &mut app,
        ToolkitHit::Action(winc_toolkit::base64::Action::Decode),
    );
    paint(&mut app);
    press(&mut app, ToolkitHit::ModeMenu);
    paint(&mut app);
    press(
        &mut app,
        ToolkitHit::ModePick(winc_toolkit::base64::Mode::Image),
    );
    paint(&mut app);
    assert!(app.base64_is_file_decode());
    app.set_focus(Focus::Editor);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert(
        winc_toolkit::base64::encode_bytes(&png_bytes, false, false, "image/png"),
    ));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(app.toolkit.base64_error.is_none());
    let binary = app.toolkit.binary.as_ref().expect("应有二进制结果");
    assert_eq!(binary.mime, "image/png");
    assert_eq!(binary.bytes, png_bytes);
    assert!(app.toolkit.base64_image.is_some(), "图片应解码出位图供预览");
    assert!(has_hit(&app, ToolkitHit::SaveBinary));
    assert!(
        app.hits
            .toolkit_overlay
            .iter()
            .any(|(_, h)| *h == ToolkitHit::Base64Pane),
        "预览面板应覆盖输出窗格"
    );

    // 非法 Base64：二进制结果清空，预览面板显示错误。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("*".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(app.toolkit.binary.is_none());
    assert!(app.toolkit.base64_image.is_none());
    assert!(app.toolkit.base64_error.is_some());
    assert!(app.toolkit.base64_error_offset.is_some());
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
            .any(|(_, hit)| matches!(hit, ToolkitHit::JsonDocTab(_))),
        "文本比较没有 JSON 文档 Tab"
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
    press(&mut app, ToolkitHit::Repair);
    paint(&mut app);
    assert_eq!(text(&app, input), "{\"b\":2,\"a\":1}");
    assert_eq!(text(&app, output), "{\n  \"b\": 2,\n  \"a\": 1\n}");
    assert!(
        app.toolkit
            .json_repair_report
            .as_ref()
            .is_some_and(|text| text.contains("已修复")),
        "修复后应有报告条"
    );

    // 排序：按字母正序输出，不写回输入。
    pick_json_menu(
        &mut app,
        JsonMenu::Sort,
        ToolkitHit::SortPick(winc_toolkit::json_ops::SortMode::Alpha, false),
    );
    assert_eq!(text(&app, output), "{\n  \"a\": 1,\n  \"b\": 2\n}");

    // 转换为实体类与数据格式。
    pick_json_menu(
        &mut app,
        JsonMenu::Convert,
        ToolkitHit::ConvertPick(crate::app::toolkit::JsonConvert::Entity(
            winc_toolkit::json_entity::EntityLanguage::TypeScript,
        )),
    );
    assert!(text(&app, output).contains("export interface Root"));

    pick_json_menu(
        &mut app,
        JsonMenu::Convert,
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
    pick_json_menu(
        &mut app,
        JsonMenu::Timestamp,
        ToolkitHit::TimestampPick(true),
    );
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
    let active_input = app.toolkit.json.input.expect("活动输入文档");
    assert_eq!(text(&app, active_input), saved);
    assert_eq!(text(&app, output), "{\n  \"x\": 9\n}");
    press(&mut app, ToolkitHit::History);
    paint(&mut app);
    press(&mut app, ToolkitHit::HistoryPin(0));
    paint(&mut app);
    press(&mut app, ToolkitHit::HistoryClose);
    paint(&mut app);
    // 再格式化一份不同内容：产生未固定条目，固定条目显示在最前。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("{\"y\":2}".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);
    press(&mut app, ToolkitHit::History);
    paint(&mut app);
    press(&mut app, ToolkitHit::HistoryClear);
    paint(&mut app);
    assert!(
        has_hit(&app, ToolkitHit::HistoryConfirmOk),
        "清空历史应先弹出确认"
    );
    press(&mut app, ToolkitHit::HistoryConfirmOk);
    paint(&mut app);
    assert_eq!(app.toolkit.json_history.len(), 1);
    assert!(app.toolkit.json_history[0].pinned);
    assert_eq!(app.toolkit.json_history[0].content, "{\"x\":9}");
}

#[test]
fn json_precision_panel_lists_issues_and_indent_follows_global() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    app.run(winc_editor::Command::Insert(
        "{\"n\":123456789012345678901234567890,\"m\":12345678901234567890}".into(),
    ));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);

    // 点击警示正文展开完整问题列表（最多 20 条），列表遮挡输出区，再次点击收起。
    assert!(has_hit(&app, ToolkitHit::PrecisionDetails));
    press(&mut app, ToolkitHit::PrecisionDetails);
    paint(&mut app);
    assert!(app.toolkit.json_precision_open);
    assert!(has_hit(&app, ToolkitHit::PrecisionPanelBlock));
    press(&mut app, ToolkitHit::PrecisionDetails);
    paint(&mut app);
    assert!(!app.toolkit.json_precision_open);
    assert!(!has_hit(&app, ToolkitHit::PrecisionPanelBlock));

    // 选择缩进后出现「跟随全局」按钮；点击清除当前文档缩进覆盖并重新格式化。
    press(
        &mut app,
        ToolkitHit::Indent(winc_toolkit::json::Indent::Four),
    );
    paint(&mut app);
    assert!(
        app.json_active_doc()
            .is_some_and(|doc| doc.indent_override.is_some())
    );
    assert!(has_hit(&app, ToolkitHit::IndentFollow));
    press(&mut app, ToolkitHit::IndentFollow);
    paint(&mut app);
    assert!(
        app.json_active_doc()
            .is_some_and(|doc| doc.indent_override.is_none())
    );
    assert!(!has_hit(&app, ToolkitHit::IndentFollow));
}

#[test]
fn json_formatter_shows_and_closes_report_and_precision_banners() {
    use std::time::Instant;

    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);

    // 大数字精度警示：格式化后出现条幅与关闭按钮，关闭后条幅消失。
    app.run(winc_editor::Command::Insert(
        "{\"n\":123456789012345678901234567890}".into(),
    ));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);
    assert!(!app.toolkit.json_precision.is_empty());
    assert!(app.toolkit_banner_h() > 0.0);
    assert!(has_hit(&app, ToolkitHit::PrecisionClose));
    press(&mut app, ToolkitHit::PrecisionClose);
    paint(&mut app);
    assert!(app.toolkit.json_precision.is_empty());
    assert_eq!(app.toolkit_banner_h(), 0.0);
    assert!(
        !app.hits
            .toolkit
            .iter()
            .any(|(_, hit)| *hit == ToolkitHit::PrecisionClose)
    );

    // 修复报告条：修复成功后出现，可单独关闭。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("{\"a\":1,}".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Repair);
    paint(&mut app);
    assert!(app.toolkit.json_repair_report.is_some());
    assert!(has_hit(&app, ToolkitHit::RepairReportClose));
    press(&mut app, ToolkitHit::RepairReportClose);
    paint(&mut app);
    assert!(app.toolkit.json_repair_report.is_none());

    // 转义文本提示：输入整体是带引号的转义字符串时显示一键去除转义提示。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("\"{\\\"a\\\":1}\"".to_owned()));
    paint(&mut app);
    app.toolkit_tick(Instant::now());
    paint(&mut app);
    assert!(app.toolkit.json_escaped_hint);
    press(&mut app, ToolkitHit::Unescape);
    paint(&mut app);
    let output = app.toolkit.json.output.expect("输出文档");
    assert_eq!(text(&app, output), "{\"a\":1}");
}

#[test]
fn json_query_updates_live_when_input_or_expression_changes() {
    use std::time::Instant;

    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    app.run(winc_editor::Command::Insert("{\"list\":[1,2]}".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);
    press(
        &mut app,
        ToolkitHit::JsonView(crate::app::toolkit::JsonView::JsonPath),
    );
    paint(&mut app);
    app.toolkit.query_field.set_text("$.list[*]");
    app.toolkit_refresh_query();
    paint(&mut app);
    assert_eq!(app.toolkit.query_result, "[\n  1,\n  2\n]");

    // 输入文档变化后，下一次 tick 自动重算查询结果。
    app.set_focus(Focus::Editor);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("{\"list\":[3]}".into()));
    paint(&mut app);
    app.toolkit_tick(Instant::now());
    paint(&mut app);
    assert_eq!(app.toolkit.query_result, "[\n  3\n]");
    app.toolkit_tick(Instant::now());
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
            .json_format_hint
            .as_deref()
            .is_some_and(|hint| hint.contains("YAML")),
        "应提示识别为 YAML"
    );

    // Ctrl+L 清空输入与输出。
    assert!(app.toolkit_shortcut_key(
        &winit::keyboard::Key::Character("l".into()),
        "l",
        true,
        false
    ));
    paint(&mut app);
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
    assert_eq!(
        app.toolkit.query_field.text(),
        "$.",
        "进入查询视图默认表达式"
    );
    assert!(
        app.hits
            .toolkit
            .iter()
            .any(|(_, h)| matches!(h, ToolkitHit::QueryEnginePick(_)))
    );

    app.toolkit.query_field.set_text("$.list[*]");
    app.toolkit_refresh_query();
    paint(&mut app);
    assert_eq!(app.toolkit.query_count, 2);
    assert_eq!(app.toolkit.query_result, "[\n  1,\n  2\n]");
    assert!(app.toolkit.query_error.is_none());

    // 切到 JMESPath 引擎后按新引擎重新计算；表达式变化再实时刷新。
    press(
        &mut app,
        ToolkitHit::QueryEnginePick(winc_toolkit::json_query::QueryEngine::JmesPath),
    );
    paint(&mut app);
    app.toolkit.query_field.set_text("list[0]");
    app.toolkit_refresh_query();
    paint(&mut app);
    assert_eq!(app.toolkit.query_count, 1);
    assert_eq!(app.toolkit.query_result, "1");

    // 非法表达式把错误文本写入结果区。
    app.toolkit.query_field.set_text("list[");
    app.toolkit_refresh_query();
    paint(&mut app);
    assert!(
        app.toolkit.query_result.contains("JMESPath 表达式错误"),
        "{}",
        app.toolkit.query_result
    );

    // 复制查询结果。
    app.toolkit.query_field.set_text("list[*]");
    app.toolkit_refresh_query();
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

    // 发送到 Base64：保留当前方向与模式；预先选好「编码」时输入填入并自动编码。
    app.toolkit.action = winc_toolkit::base64::Action::Encode;
    app.toolkit.mode_encode = winc_toolkit::base64::Mode::Text;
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
    press(
        &mut app,
        ToolkitHit::Action(winc_toolkit::base64::Action::Encode),
    );
    paint(&mut app);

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
    assert!(app.toolkit.base64_error.is_none());
}

#[test]
fn text_compare_document_tabs_options_and_persistence() {
    use std::time::{Duration, Instant};

    let dir = tempfile::tempdir().expect("临时目录");
    let prefs = dir.path().join("tool_prefs.json");
    let mut app = toolkit_app();
    app.toolkit.prefs_path = Some(prefs.clone());
    open_tool(&mut app, ToolId::TextCompare);
    assert_eq!(app.toolkit.compare_docs.len(), 1);
    assert_eq!(app.toolkit.compare_docs[0].title, "compare-1");
    assert!(
        app.toolkit.compare_options.ignore_whitespace,
        "默认忽略行尾空白差异"
    );
    for hit in [
        ToolkitHit::CompareDocTab(0),
        ToolkitHit::CompareDocClose(0),
        ToolkitHit::CompareDocNew,
        ToolkitHit::CompareWhitespace,
        ToolkitHit::CompareCase,
        ToolkitHit::CompareEol,
        ToolkitHit::CompareSwap,
        ToolkitHit::ComparePatch,
        ToolkitHit::CompareClearA,
        ToolkitHit::CompareClearB,
    ] {
        assert!(has_hit(&app, hit), "比较顶栏 / 头部应有 {hit:?}");
    }
    let left = app.toolkit.compare.input.expect("左侧输入");
    let right = app.toolkit.compare.output.expect("右侧输入");
    let focus_doc = |app: &mut App, doc: winc_editor::DocumentId| {
        if app
            .editor
            .pane_tabs(app.editor.panes.focused)
            .0
            .contains(&doc)
        {
            return;
        }
        if let Some(pane) = app
            .editor
            .panes
            .others
            .iter()
            .find(|pane| pane.tabs.contains(&doc))
        {
            let id = pane.id;
            app.focus_pane(id);
        }
    };

    // 行尾空白差异默认被忽略；输入变化后经过防抖刷新统计。
    app.run(winc_editor::Command::Insert("Hello  ".into()));
    paint(&mut app);
    focus_doc(&mut app, right);
    paint(&mut app);
    app.run(winc_editor::Command::Insert("Hello".into()));
    paint(&mut app);
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(350));
    paint(&mut app);
    let stats = app.toolkit.compare_stats.expect("应有统计");
    assert_eq!(
        (stats.added, stats.removed, stats.modified),
        (0, 0, 0),
        "默认忽略行尾空白"
    );
    assert_eq!(stats.unchanged, 1);

    // 关闭忽略空白后，行尾空白差异计入修改行。
    press(&mut app, ToolkitHit::CompareWhitespace);
    paint(&mut app);
    let stats = app.toolkit.compare_stats.expect("应有统计");
    assert_eq!((stats.added, stats.removed, stats.modified), (0, 0, 1));
    press(&mut app, ToolkitHit::CompareWhitespace);
    paint(&mut app);

    // 新建对比文档并录入修改行。
    press(&mut app, ToolkitHit::CompareDocNew);
    paint(&mut app);
    assert_eq!(app.toolkit.compare_docs.len(), 2);
    assert_eq!(app.toolkit.compare_docs[1].title, "compare-2");
    assert_eq!(text(&app, left), "");
    assert_eq!(text(&app, right), "");
    focus_doc(&mut app, left);
    paint(&mut app);
    app.run(winc_editor::Command::Insert("alpha\nbeta".into()));
    paint(&mut app);
    focus_doc(&mut app, right);
    paint(&mut app);
    app.run(winc_editor::Command::Insert("alpha\nBETA".into()));
    paint(&mut app);
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(350));
    paint(&mut app);
    let stats = app.toolkit.compare_stats.expect("应有统计");
    assert_eq!(
        (stats.added, stats.removed, stats.modified, stats.unchanged),
        (0, 0, 1, 1),
        "left={:?} right={:?}",
        text(&app, left),
        text(&app, right)
    );

    // 固定第二个文档后排到最前；右键重命名第一个文档。
    let second_tab = at(&app, ToolkitHit::CompareDocTab(1));
    right_click(&mut app, second_tab);
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::CompareTabMenuPin(1)));
    press(&mut app, ToolkitHit::CompareTabMenuPin(1));
    paint(&mut app);
    assert_eq!(app.compare_sorted_doc_indices(), vec![1, 0]);
    let first_tab = at(&app, ToolkitHit::CompareDocTab(0));
    right_click(&mut app, first_tab);
    paint(&mut app);
    press(&mut app, ToolkitHit::CompareTabMenuRename(0));
    paint(&mut app);
    assert_eq!(app.focus, Focus::ToolkitTabRename);
    if let Some((_, field)) = app.toolkit.compare_tab_rename.as_mut() {
        field.set_text("Renamed");
    }
    app.finish_toolkit_tab_rename(true);
    paint(&mut app);
    assert_eq!(app.toolkit.compare_docs[0].title, "Renamed");

    // 切回第一个文档恢复内容；清空文本 A 更新文档与统计。
    press(&mut app, ToolkitHit::CompareDocTab(0));
    paint(&mut app);
    assert_eq!(text(&app, left), "Hello  ");
    assert_eq!(text(&app, right), "Hello");
    press(&mut app, ToolkitHit::CompareClearA);
    paint(&mut app);
    assert_eq!(text(&app, left), "");
    assert_eq!(app.toolkit.compare_docs[0].original, "");

    // 带来源文件名的补丁头。
    app.compare_set_side(true, "a\nb", Some("old.txt"));
    app.compare_set_side(false, "a\nc", Some("new.txt"));
    press(&mut app, ToolkitHit::ComparePatch);
    paint(&mut app);
    let patch = app.toolkit.compare_patch.clone().expect("应生成补丁文本");
    assert!(patch.contains("--- old.txt"), "{patch}");
    assert!(patch.contains("+++ new.txt"), "{patch}");

    // 拖放文本文件到右侧窗格：记录文件名并按自动标题派生 Tab 名。
    let dropped_path = dir.path().join("dropped.txt");
    std::fs::write(&dropped_path, "dropped").expect("写入拖放文件");
    press(&mut app, ToolkitHit::CompareDocNew);
    paint(&mut app);
    let right_rect = app
        .toolkit_tool_pane_rect(ToolId::TextCompare, app.toolkit.compare.output, false)
        .expect("右侧窗格");
    app.drop_file_at(
        &dropped_path,
        right_rect.x + right_rect.w / 2.0,
        right_rect.y + right_rect.h / 2.0,
    );
    paint(&mut app);
    let active = app.compare_active_doc().expect("当前比较文档");
    assert_eq!(active.modified, "dropped");
    assert_eq!(active.modified_file_name.as_deref(), Some("dropped.txt"));

    // 偏好写回后在新会话恢复文档、激活项与比较选项。
    app.toolkit_flush_prefs();
    let mut restored = toolkit_app();
    restored.toolkit.prefs_path = Some(prefs);
    restored.toolkit_load_prefs();
    assert_eq!(restored.toolkit.compare_docs.len(), 3);
    assert_eq!(
        restored.toolkit.compare_docs, app.toolkit.compare_docs,
        "比较文档应原样恢复"
    );
    assert_eq!(restored.toolkit.compare_active, app.toolkit.compare_active);
    assert!(restored.toolkit.compare_options.ignore_whitespace);
}

#[test]
fn text_compare_closes_documents_and_clears_after_last() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::TextCompare);
    let left = app.toolkit.compare.input.expect("左侧输入");
    let right = app.toolkit.compare.output.expect("右侧输入");
    app.compare_set_side(true, "a", None);
    app.compare_set_side(false, "b", None);
    assert!(app.toolkit.compare_stats.is_some());

    press(&mut app, ToolkitHit::CompareDocNew);
    paint(&mut app);
    assert_eq!(app.toolkit.compare_docs.len(), 2);
    assert_eq!(text(&app, left), "");
    assert_eq!(text(&app, right), "");

    // 关闭当前（新建的）文档：先弹确认框，确认后回到相邻文档并恢复内容。
    press(&mut app, ToolkitHit::CompareDocClose(1));
    paint(&mut app);
    assert!(app.overlays.alert.is_some(), "关闭比较文档应先确认");
    confirm_alert(&mut app);
    assert_eq!(app.toolkit.compare_docs.len(), 1);
    assert_eq!(text(&app, left), "a");
    assert_eq!(text(&app, right), "b");
    assert!(app.toolkit.compare_stats.is_some());

    // 关闭最后一个文档：确认后清空输入输出与统计，保留工具页可继续新建。
    press(&mut app, ToolkitHit::CompareDocClose(0));
    confirm_alert(&mut app);
    assert!(app.toolkit.compare_docs.is_empty());
    assert!(app.toolkit.compare_active.is_none());
    assert_eq!(text(&app, left), "");
    assert_eq!(text(&app, right), "");
    assert!(app.toolkit.compare_stats.is_none());
    press(&mut app, ToolkitHit::CompareDocNew);
    paint(&mut app);
    assert_eq!(app.toolkit.compare_docs.len(), 1);
    assert_eq!(app.toolkit.compare_docs[0].title, "compare-1");
}

#[test]
fn text_compare_drop_decodes_utf16_text_file() {
    let dir = tempfile::tempdir().expect("临时目录");
    let path = dir.path().join("utf16.txt");
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend("hello".encode_utf16().flat_map(u16::to_le_bytes));
    std::fs::write(&path, bytes).expect("写入 UTF-16 文件");
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::TextCompare);
    let left_rect = app
        .toolkit_tool_pane_rect(ToolId::TextCompare, app.toolkit.compare.input, true)
        .expect("左侧窗格");
    app.drop_file_at(
        &path,
        left_rect.x + left_rect.w / 2.0,
        left_rect.y + left_rect.h / 2.0,
    );
    paint(&mut app);
    let left = app.toolkit.compare.input.expect("左侧输入");
    assert_eq!(text(&app, left), "hello");
    let active = app.compare_active_doc().expect("当前文档");
    assert_eq!(active.original_file_name.as_deref(), Some("utf16.txt"));
    assert_eq!(active.title, "utf16.txt");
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

    // 粘贴剪贴板内容到右侧（覆盖当前文本并刷新文档状态）。
    app.set_clipboard("pasted".into(), false);
    press(&mut app, ToolkitHit::ComparePasteB);
    paint(&mut app);
    assert_eq!(text(&app, right), "pasted");
    assert_eq!(
        app.compare_active_doc()
            .expect("当前文档")
            .modified
            .as_str(),
        "pasted"
    );

    // 无来源文件名的新文档：补丁头回退为 original / modified。
    press(&mut app, ToolkitHit::CompareDocNew);
    paint(&mut app);
    assert!(
        has_hit(&app, ToolkitHit::ComparePasteA),
        "比较头部应有粘贴 A 按钮"
    );
    assert!(
        has_hit(&app, ToolkitHit::ComparePasteB),
        "比较头部应有粘贴 B 按钮"
    );
    app.compare_set_side(true, "a\nb", None);
    app.compare_set_side(false, "a\nc", None);
    press(&mut app, ToolkitHit::ComparePatch);
    paint(&mut app);
    let patch = app.toolkit.compare_patch.clone().expect("应生成补丁");
    assert!(patch.contains("--- original"), "{patch}");
    assert!(patch.contains("+++ modified"), "{patch}");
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

#[test]
fn tools_sidebar_blank_area_does_not_fall_through_to_file_tree() {
    let mut app = toolkit_app();
    let sidebar = app.layout.sidebar;
    let blank = (sidebar.x + 12.0, sidebar.bottom() - 12.0);
    assert!(
        !app.hits
            .toolkit
            .iter()
            .any(|(r, _)| r.contains(blank.0, blank.1)),
        "测试点应位于工具箱行之外的空白区"
    );

    click(&mut app, blank);
    assert_ne!(
        app.focus,
        Focus::Tree,
        "点击工具箱空白处不应把焦点交给文件树"
    );
    assert_eq!(app.panels.sidebar.view, winc_layout::SidebarView::Tools);

    // 行按钮本身仍可正常点击。
    press(&mut app, ToolkitHit::Tool(ToolId::JsonFormatter));
    paint(&mut app);
    assert_eq!(app.toolkit.active, Some(ToolId::JsonFormatter));

    // 运行中关闭工具箱：即使侧栏 view 仍是 Tools，也回退文件树绘制与命中。
    app.config.tools_enabled = Some(false);
    paint(&mut app);
    assert!(app.layout.tree.w > 0.0);
}

#[test]
fn flush_prefs_does_not_create_file_unless_toolkit_used() {
    let dir = tempfile::tempdir().expect("临时目录");
    let path = dir.path().join("tool_prefs.json");

    let mut app = blank_app(false);
    app.toolkit.prefs_path = Some(path.clone());
    app.toolkit_flush_prefs();
    assert!(!path.exists(), "工具箱未启用时退出不应写出偏好文件");

    app.config.tools_enabled = Some(true);
    app.toolkit_flush_prefs();
    assert!(!path.exists(), "启用但未使用任何工具时不应写出偏好文件");

    app.panels.sidebar.visible = true;
    app.panels.sidebar.view = winc_layout::SidebarView::Tools;
    paint(&mut app);
    press(&mut app, ToolkitHit::Tool(ToolId::JsonFormatter));
    paint(&mut app);
    app.toolkit_flush_prefs();
    assert!(path.is_file(), "打开并使用过工具后退出应保存偏好");
}

#[test]
fn closing_toolkit_documents_can_be_cancelled() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    app.run(winc_editor::Command::Insert("{\"a\":1}".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::JsonDocClose(0));
    paint(&mut app);
    assert!(app.overlays.alert.is_some());
    press_alert_button(&mut app, 1);
    assert!(app.overlays.alert.is_none());
    assert_eq!(app.toolkit.json_docs.len(), 1, "取消后文档保留");

    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::TextCompare);
    app.compare_set_side(true, "a", None);
    paint(&mut app);
    let tab = at(&app, ToolkitHit::CompareDocTab(0));
    right_click(&mut app, tab);
    paint(&mut app);
    press(&mut app, ToolkitHit::CompareTabMenuClose(0));
    paint(&mut app);
    assert!(app.overlays.alert.is_some(), "Tab 右键关闭也先确认");
    press_alert_button(&mut app, 1);
    assert_eq!(app.toolkit.compare_docs.len(), 1);
}

#[test]
fn text_compare_inline_diff_panel_updates_with_edits() {
    use std::time::{Duration, Instant};

    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::TextCompare);
    app.compare_set_side(true, "a\nb", None);
    app.compare_set_side(false, "a\nc", None);
    paint(&mut app);
    assert!(
        !app.toolkit.compare_inline,
        "默认不遮挡编辑区，由工具栏切换"
    );
    press(&mut app, ToolkitHit::CompareInline);
    paint(&mut app);
    assert!(app.toolkit.compare_inline);
    assert!(has_hit(&app, ToolkitHit::CompareInlinePanel));
    let text = app.toolkit.compare_inline_text.clone();
    assert!(text.contains("~ b -> c"), "{text}");

    // 编辑后自动刷新（300ms 防抖）同步更新页内差异。
    app.compare_set_side(false, "a\nc\nd", None);
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(350));
    paint(&mut app);
    assert!(app.toolkit.compare_inline_text.contains("+ d"));

    press(&mut app, ToolkitHit::CompareInline);
    paint(&mut app);
    assert!(!app.toolkit.compare_inline);
    assert!(!has_hit(&app, ToolkitHit::CompareInlinePanel));
}

#[test]
fn text_compare_inline_panel_copies_diff_blocks_to_the_other_side() {
    use winc_toolkit::compare::BlockSide;

    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::TextCompare);
    app.compare_set_side(
        true, "a
old
c
", None,
    );
    app.compare_set_side(
        false, "a
new
c
", None,
    );
    paint(&mut app);
    press(&mut app, ToolkitHit::CompareInline);
    paint(&mut app);
    assert!(has_hit(
        &app,
        ToolkitHit::CompareBlockCopy(0, BlockSide::Original)
    ));
    assert!(has_hit(
        &app,
        ToolkitHit::CompareBlockCopy(0, BlockSide::Modified)
    ));

    // 取左侧块写入右侧。
    press(
        &mut app,
        ToolkitHit::CompareBlockCopy(0, BlockSide::Original),
    );
    paint(&mut app);
    assert_eq!(
        app.compare_active_doc().expect("激活比较文档").modified,
        "a
old
c
"
    );

    // 再把右侧改回后取右侧块写入左侧。
    app.compare_set_side(
        false, "a
new
c
", None,
    );
    paint(&mut app);
    press(
        &mut app,
        ToolkitHit::CompareBlockCopy(0, BlockSide::Modified),
    );
    paint(&mut app);
    assert_eq!(
        app.compare_active_doc().expect("激活比较文档").original,
        "a
new
c
"
    );
}

#[test]
fn base64_media_preview_supports_embedded_audio_and_video_playback() {
    use std::time::{Duration, Instant};

    let wav = b"RIFF\x24\x00\x00\x00WAVEfmt \x10\x00\x00\x00";
    let encoded = winc_toolkit::base64::encode_bytes(wav, false, false, "audio/wav");
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::Base64Codec);
    press(&mut app, ToolkitHit::ModeMenu);
    paint(&mut app);
    press(
        &mut app,
        ToolkitHit::ModePick(winc_toolkit::base64::Mode::File),
    );
    paint(&mut app);
    app.set_focus(Focus::Editor);
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert(encoded));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    let binary = app.toolkit.binary.as_ref().expect("WAV 二进制结果");
    assert_eq!(binary.mime, "audio/wav");
    assert!(
        app.toolkit
            .base64_media
            .as_ref()
            .is_some_and(|media| !media.is_video),
        "音频解码结果应创建内嵌播放状态"
    );
    assert!(has_hit(&app, ToolkitHit::Base64MediaToggle), "播放按钮");
    assert!(
        has_hit(&app, ToolkitHit::Base64MediaOpen),
        "系统播放入口保留"
    );

    // 视频：注入两帧，验证播放切换与定时推进。
    let pixel = winc_preview::image::Pixels {
        width: 2,
        height: 2,
        rgba: vec![0_u8; 16],
    };
    app.toolkit.base64_media = Some(crate::app::toolkit::media::MediaPreview {
        is_video: true,
        frames: vec![pixel.clone(), pixel],
        frame_delay: Duration::from_millis(100),
        frame_index: 0,
        playing: false,
        next_frame: None,
        audio_playing: false,
        audio_opened: false,
        temp_path: std::env::temp_dir().join("test.mp4"),
    });
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::Base64MediaToggle));
    press(&mut app, ToolkitHit::Base64MediaToggle);
    paint(&mut app);
    assert!(
        app.toolkit
            .base64_media
            .as_ref()
            .is_some_and(|media| media.playing),
        "点击播放后进入播放态"
    );
    let now = Instant::now();
    app.toolkit_tick(now + Duration::from_millis(150));
    paint(&mut app);
    assert_eq!(
        app.toolkit
            .base64_media
            .as_ref()
            .expect("media")
            .frame_index,
        1,
        "定时器推进到下一帧"
    );
    press(&mut app, ToolkitHit::Base64MediaToggle);
    paint(&mut app);
    assert!(
        !app.toolkit
            .base64_media
            .as_ref()
            .is_some_and(|media| media.playing)
    );
}

#[test]
fn text_compare_skips_live_stats_and_rejects_huge_input() {
    use std::time::{Duration, Instant};

    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::TextCompare);
    app.run(winc_editor::Command::Insert("a".repeat(100_001)));
    paint(&mut app);
    let now = Instant::now();
    app.toolkit_tick(now);
    app.toolkit_tick(now + Duration::from_millis(400));
    paint(&mut app);
    assert!(app.toolkit.compare_stats.is_none());
    assert!(
        app.toolkit.compare_inline_text.contains("100,000"),
        "inline: {}",
        app.toolkit.compare_inline_text
    );

    // 显式比较超过 1MB 给出错误提示而不是进入差异计算。
    app.run(winc_editor::Command::SelectAll);
    app.run(winc_editor::Command::Insert("b".repeat(1024 * 1024 + 1)));
    paint(&mut app);
    press(&mut app, ToolkitHit::Run);
    paint(&mut app);
    assert!(
        app.toolkit
            .message
            .as_ref()
            .is_some_and(|message| message.error && message.text.contains("1 MB"))
    );
}

#[test]
fn fixed_editor_row_has_popout_only_context_menu() {
    let mut app = toolkit_app();
    let editor = at(&app, ToolkitHit::Editor);
    right_click(&mut app, editor);
    paint(&mut app);
    let menu = app.toolkit.menu.as_ref().expect("固定编辑器行应弹出菜单");
    assert_eq!(menu.tool, None, "固定编辑器不是通用工具");
    assert!(has_hit(&app, ToolkitHit::MenuOpenWindow));
    assert!(
        !has_hit(&app, ToolkitHit::MenuFavorite),
        "固定编辑器不可收藏"
    );
    assert!(!has_hit(&app, ToolkitHit::MenuMoveUp));
}

#[test]
fn tool_switch_preserves_json_view_and_regex_panel() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::JsonFormatter);
    app.run(winc_editor::Command::Insert("{\"a\":{\"b\":1}}".into()));
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);
    press(
        &mut app,
        ToolkitHit::JsonView(crate::app::toolkit::JsonView::Tree),
    );
    paint(&mut app);
    assert!(app.toolkit.tree.is_some());

    // 切到其他工具再回来：树形视图与折叠状态保留，文档内容仍可恢复。
    open_tool(&mut app, ToolId::Base64Codec);
    open_tool(&mut app, ToolId::JsonFormatter);
    paint(&mut app);
    press(&mut app, ToolkitHit::Format);
    paint(&mut app);
    assert_eq!(
        app.toolkit.json_view,
        crate::app::toolkit::JsonView::Tree,
        "切回 JSON 应保留树形视图"
    );
    assert!(app.toolkit.tree.is_some(), "格式化后应重建树");

    // Regex 右侧参考面板在切换工具后保留。
    open_tool(&mut app, ToolId::Generic("regex_tester"));
    paint(&mut app);
    press(&mut app, ToolkitHit::SimpleAction(0));
    paint(&mut app);
    let panel = app.toolkit.regex_panel;
    assert!(panel.is_some());
    open_tool(&mut app, ToolId::Base64Codec);
    open_tool(&mut app, ToolId::Generic("regex_tester"));
    paint(&mut app);
    assert_eq!(app.toolkit.regex_panel, panel, "切回正则应保留侧面板");
}

#[test]
fn recent_tools_are_shown_in_toolkit_sidebar() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::Generic("video_to_gif"));
    assert_eq!(app.toolkit_recent_rows(), [ToolId::Generic("video_to_gif")]);
    press(&mut app, ToolkitHit::Editor);
    app.panels.tree.scroll = 0.0;
    paint(&mut app);
    assert!(
        has_hit(&app, ToolkitHit::Tool(ToolId::Generic("video_to_gif"))),
        "最近使用的末尾工具应在侧栏顶部直接可见"
    );
}

#[test]
fn compare_tabs_scroll_and_reveal_active_document() {
    use winit::event::MouseScrollDelta;

    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::TextCompare);
    for _ in 0..10 {
        press(&mut app, ToolkitHit::CompareDocNew);
        paint(&mut app);
    }
    assert_eq!(app.toolkit.compare_docs.len(), 11);
    assert!(
        app.toolkit.compare_tab_max_scroll > 0.0,
        "多个比较文档应产生横向滚动量"
    );
    assert!(
        app.toolkit.compare_tab_scroll > 0.0,
        "激活标签应自动滚入视野"
    );
    let active = app.compare_active_index().expect("激活比较文档");
    assert!(
        has_hit(&app, ToolkitHit::CompareDocTab(active)),
        "激活标签应可见"
    );
    let rect = app.toolkit.compare_tab_rect.expect("标签条矩形");
    let point = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    let before = app.toolkit.compare_tab_scroll;
    assert!(app.toolkit_scroll_wheel(point.0, point.1, MouseScrollDelta::LineDelta(0.0, 2.0)));
    assert!(
        app.toolkit.compare_tab_scroll < before,
        "滚轮应横向滚动标签条"
    );
}

#[test]
fn markdown_tool_titlebar_file_menu_runs_actions() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::Generic("markdown_editor"));
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::MarkdownFileMenu));
    press(&mut app, ToolkitHit::MarkdownFileMenu);
    paint(&mut app);
    let commands = menu_commands(&app);
    let has = |command| commands.iter().any(|(c, _)| *c == command);
    assert!(has(MenuCommand::MarkdownNew));
    assert!(has(MenuCommand::MarkdownOpen));
    assert!(has(MenuCommand::MarkdownSave));
    assert!(has(MenuCommand::MarkdownSaveAs));
    assert!(has(MenuCommand::MarkdownClose));

    let before = app.toolkit.markdown_docs.len();
    app.run_menu_command(MenuCommand::MarkdownNew);
    paint(&mut app);
    assert_eq!(app.toolkit.markdown_docs.len(), before + 1);
    let active_doc = app.markdown_active_index().expect("激活的新文档");
    assert_eq!(active_doc, app.toolkit.markdown_docs.len() - 1);

    press(&mut app, ToolkitHit::MarkdownFileMenu);
    paint(&mut app);
    app.run_menu_command(MenuCommand::MarkdownClose);
    paint(&mut app);
    assert!(app.toolkit.markdown_docs.len() <= before + 1);
}

#[test]
fn editor_titlebar_menus_show_file_and_view_commands() {
    let mut app = blank_app(false);
    // 开始页没有编辑器标签时不显示菜单栏。
    paint(&mut app);
    assert_eq!(app.layout.tool_menus.w, 0.0);
    app.new_file();
    paint(&mut app);
    assert!(app.layout.tool_menus.w > 0.0);
    assert!(has_hit(&app, ToolkitHit::EditorFileMenu));
    assert!(has_hit(&app, ToolkitHit::EditorViewMenu));

    press(&mut app, ToolkitHit::EditorFileMenu);
    paint(&mut app);
    let commands = menu_commands(&app);
    let enabled = |command| {
        commands
            .iter()
            .find_map(|(c, enabled)| (*c == command).then_some(*enabled))
    };
    assert_eq!(enabled(MenuCommand::GitAction(Action::NewFile)), Some(true));
    assert_eq!(
        enabled(MenuCommand::GitAction(Action::OpenFile)),
        Some(true)
    );
    assert_eq!(
        enabled(MenuCommand::GitAction(Action::OpenFolder)),
        Some(true)
    );
    assert_eq!(enabled(MenuCommand::GitAction(Action::Save)), Some(true));
    assert_eq!(
        enabled(MenuCommand::GitAction(Action::SaveAll)),
        Some(false)
    );
    assert_eq!(
        enabled(MenuCommand::GitAction(Action::CloseTab)),
        Some(true)
    );
    assert_eq!(
        enabled(MenuCommand::GitAction(Action::CloseAllTabs)),
        Some(true)
    );
    app.overlays.context_menu = None;
    // 文档有未保存修改后「全部保存」可用。
    app.run(winc_editor::Command::Insert("x".into()));
    press(&mut app, ToolkitHit::EditorFileMenu);
    paint(&mut app);
    assert!(
        menu_commands(&app)
            .iter()
            .any(|(c, enabled)| { *c == MenuCommand::GitAction(Action::SaveAll) && *enabled })
    );

    app.overlays.context_menu = None;
    let visible = app.panels.sidebar.visible;
    press(&mut app, ToolkitHit::EditorViewMenu);
    paint(&mut app);
    assert!(
        menu_commands(&app)
            .iter()
            .any(|(c, enabled)| *c == MenuCommand::GitAction(Action::ToggleSidebar) && *enabled)
    );
    app.run_menu_command(MenuCommand::GitAction(Action::ToggleSidebar));
    paint(&mut app);
    assert_ne!(app.panels.sidebar.visible, visible);

    // 切到工具页后编辑器菜单栏让出，工具页有自己的 Markdown 菜单。
    app.config.tools_enabled = Some(true);
    app.toolkit_open_tool(ToolId::Generic("markdown_editor"));
    paint(&mut app);
    assert_eq!(app.layout.tool_menus.w, 0.0);
    assert!(!has_hit(&app, ToolkitHit::EditorFileMenu));
    assert!(has_hit(&app, ToolkitHit::MarkdownFileMenu));
}
