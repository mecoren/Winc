//! 工具箱目录、最近使用与侧栏分类迁移的测试。

use super::*;

#[test]
fn catalog_sidebar_groups_and_visible_categories_match_implemented_tools() {
    let mut app = toolkit_app();
    let categories: Vec<winc_toolkit::catalog::Category> =
        crate::app::toolkit::toolkit_visible_categories();
    assert_eq!(
        categories,
        [
            winc_toolkit::catalog::Category::Encoder,
            winc_toolkit::catalog::Category::Tester,
            winc_toolkit::catalog::Category::Formatter,
            winc_toolkit::catalog::Category::Generator,
            winc_toolkit::catalog::Category::Graphic,
            winc_toolkit::catalog::Category::Editor,
            winc_toolkit::catalog::Category::Text,
            winc_toolkit::catalog::Category::Converter,
        ],
        "迁移期间只显示已有工具的分类，顺序与 qraft 目录一致"
    );
    let max_scroll = (app.toolkit_sidebar_content_height() - app.layout.tree.h).max(0.0);
    for (index, category) in categories.into_iter().enumerate() {
        let mut found = false;
        for step in 0..=10 {
            app.panels.tree.scroll = max_scroll * step as f32 / 10.0;
            paint(&mut app);
            if app
                .hits
                .toolkit
                .iter()
                .any(|(_, hit)| *hit == ToolkitHit::Group(index))
            {
                found = true;
                break;
            }
        }
        assert!(found, "分类 {category:?} 应有分组行");
    }
}

#[test]
fn recents_record_latest_first_dedupe_and_persist_in_config() {
    let mut app = toolkit_app();
    assert!(app.toolkit_recents().is_empty());

    open_tool(&mut app, ToolId::JsonFormatter);
    assert_eq!(app.toolkit_recents(), [ToolId::JsonFormatter]);
    assert_eq!(app.config.tools_recents, ["json_formatter"]);

    press(&mut app, ToolkitHit::Editor);
    paint(&mut app);
    open_tool(&mut app, ToolId::Base64Codec);
    assert_eq!(
        app.toolkit_recents(),
        [ToolId::Base64Codec, ToolId::JsonFormatter]
    );

    press(&mut app, ToolkitHit::Editor);
    paint(&mut app);
    open_tool(&mut app, ToolId::JsonFormatter);
    assert_eq!(
        app.toolkit_recents(),
        [ToolId::JsonFormatter, ToolId::Base64Codec],
        "重新打开应置顶并去重"
    );
    assert_eq!(
        app.config.tools_recents,
        ["json_formatter", "base64_codec"],
        "最近使用写回配置"
    );
}

#[test]
fn standalone_tool_window_hides_sidebar_and_keeps_tool_active() {
    let mut app = toolkit_app();
    app.toolkit_open_external(ToolId::Base64Codec);
    paint(&mut app);
    assert_eq!(app.toolkit_page(), Some(ToolId::Base64Codec));
    assert!(app.is_tool_window(ToolId::Base64Codec));
    assert!(!app.panels.sidebar.visible, "独立工具窗口不显示侧栏");
    assert!(!has_hit(&app, ToolkitHit::PopOutTool));
    assert_eq!(app.layout.rail.w, 0.0, "独立工具窗口不保留侧栏图标轨");

    // 独立窗口不能被命令面板/快速打开/侧栏开关导航离开当前工具。
    app.toolkit_open_tool(ToolId::JsonFormatter);
    assert_eq!(app.toolkit.active, Some(ToolId::Base64Codec));
    app.toolkit_click(ToolkitHit::Editor);
    assert_eq!(app.toolkit.active, Some(ToolId::Base64Codec));
    app.toggle_sidebar();
    assert!(!app.panels.sidebar.visible);
    app.open_picker();
    assert!(!app.overlays.picker.open);
}

#[test]
fn tool_page_shows_tool_identity_and_popout_button() {
    let mut app = toolkit_app();
    open_tool(&mut app, ToolId::Base64Codec);
    paint(&mut app);
    assert!(has_hit(&app, ToolkitHit::PopOutTool));
    assert!(has_hit(&app, ToolkitHit::ToolIdentity));
    let point = at(&app, ToolkitHit::ToolIdentity);
    app.on_mouse_move(point.0, point.1);
    paint(&mut app);
    assert_eq!(app.pointer.hover, Hover::Toolkit(ToolkitHit::ToolIdentity));
    assert!(
        Hover::Toolkit(ToolkitHit::ToolIdentity).has_tooltip(),
        "工具标识悬停应显示工具说明提示"
    );
}

#[test]
fn collapsed_sidebar_v1_migrates_into_eight_category_slots() {
    let dir = tempfile::tempdir().expect("临时目录");
    let path = dir.path().join("tool_prefs.json");
    std::fs::write(&path, r#"{"sidebar_collapsed_v1":[true,false,true]}"#).expect("写入旧偏好");
    let mut app = toolkit_app();
    app.toolkit.prefs_path = Some(path);
    app.toolkit_load_prefs();
    assert!(app.toolkit.collapsed[0], "编解码器沿用旧第 0 项");
    assert!(!app.toolkit.collapsed[2], "格式化工具沿用旧第 1 项");
    assert!(app.toolkit.collapsed[6], "文本处理沿用旧第 2 项");
    assert!(!app.toolkit.collapsed[1]);
    assert!(!app.toolkit.collapsed[3]);
    assert!(!app.toolkit.collapsed[4]);
    assert!(!app.toolkit.collapsed[5]);
    assert!(!app.toolkit.collapsed[7]);
}
