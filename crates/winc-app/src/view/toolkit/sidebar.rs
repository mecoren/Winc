//! 开发者工具箱：侧边栏中的工具列表与右键菜单。

use super::*;
use crate::app::Focus;
use crate::app::toolkit::TOOL_GROUP_COUNT;

/// 侧栏工具行的名称与图标。
struct SidebarRow<'a> {
    label: &'a str,
    icon: HeaderIcon,
}

/// 搜索框的高度（逻辑像素）。
const SEARCH_FIELD_H: f32 = 24.0;

/// 返回工具在列表与标签中显示的名称。
pub(super) fn tool_label(tool: ToolId) -> &'static str {
    match tool {
        ToolId::JsonFormatter => t!("tools-json_formatter"),
        ToolId::Base64Codec => t!("tools-base64_codec"),
        ToolId::TextCompare => t!("tools-text_compare"),
    }
}

/// 返回工具分类中的描述（当前界面语言）。
fn tool_description(tool: ToolId) -> &'static str {
    match tool {
        ToolId::JsonFormatter => t!("tools-desc-json_formatter"),
        ToolId::Base64Codec => t!("tools-desc-base64_codec"),
        ToolId::TextCompare => t!("tools-desc-text_compare"),
    }
}

/// 返回工具用于搜索的英文名、英文描述与关键词，与名称和当前语言的描述一起匹配。
fn tool_search_extra(tool: ToolId) -> &'static str {
    match tool {
        ToolId::JsonFormatter => {
            "JSON Formatter format validate minify repair sort tree jsonpath jmespath convert xml yaml toml csv \
             json jsonpath 格式化 压缩 修复 排序 树形 查询 转换"
        }
        ToolId::Base64Codec => {
            "Base64 Codec encode decode url css html hex ascii basic auth data url file image audio video pdf \
             base64 编码 解码 文件 图片 图片 音频 视频 pdf url 安全 严格"
        }
        ToolId::TextCompare => {
            "Text Compare compare diff patch ignore whitespace case eol inline compare 比较 差异 文本 补丁 忽略空白"
        }
    }
}

/// 在已选工具中按模糊匹配返回搜索结果（得分高的在前，同分保持目录顺序）。
fn search_tools(query: &str) -> Vec<ToolId> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(i32, ToolId)> = ToolId::ALL
        .into_iter()
        .filter_map(|tool| {
            let target = format!(
                "{} {} {} {}",
                tool_label(tool),
                tool_description(tool),
                tool_search_extra(tool),
                tool.id().replace('_', " "),
            )
            .to_lowercase();
            winc_toolkit::fuzzy::fuzzy_score(&query, &target).map(|score| (score, tool))
        })
        .collect();
    scored.sort_by_key(|a| std::cmp::Reverse(a.0));
    scored.into_iter().map(|(_, tool)| tool).collect()
}

/// 返回侧栏工具箱的分类（主）及其子工具，顺序即显示顺序（与 qraft 的目录分类顺序一致）。
fn tool_groups() -> [(&'static str, HeaderIcon, &'static [ToolId]); TOOL_GROUP_COUNT] {
    [
        (
            t!("tools-category-encode"),
            icons::binary,
            &[ToolId::Base64Codec],
        ),
        (
            t!("tools-category-format"),
            icons::file_code,
            &[ToolId::JsonFormatter],
        ),
        (
            t!("tools-category-text"),
            icons::file_text,
            &[ToolId::TextCompare],
        ),
    ]
}

/// 返回工具在列表与标签中的图标绘制函数。
pub(super) fn tool_icon(tool: ToolId) -> HeaderIcon {
    match tool {
        ToolId::JsonFormatter => icons::braces,
        ToolId::Base64Codec => icons::binary,
        ToolId::TextCompare => icons::compare,
    }
}

/// 绘制侧栏工具箱视图顶部的搜索框：圆角输入框 + 放大镜与占位文字。
fn draw_search_field(app: &mut App, frame: &mut Frame<'_>) -> Rect {
    let l = &app.layout;
    let header = l.sidebar_header;
    let area = Rect::new(
        header.x + 10.0,
        header.y + (header.h - SEARCH_FIELD_H) / 2.0,
        (header.w - 20.0).max(0.0),
        SEARCH_FIELD_H,
    );
    let focused = app.focus == Focus::ToolkitSearch;
    {
        let p = &*app.palette;
        frame.rect_clipped(area, RADIUS_ROW, p.editor_bg, area);
        let border = Stroke::rounded_rect(area, RADIUS_ROW);
        frame.stroke(
            &border,
            1.0,
            if focused { p.accent } else { p.border },
            area,
        );
        icons::search(
            frame,
            (area.x + 10.0, center(area).1),
            6.0,
            p.text_muted,
            area,
        );
    }
    let inner = Rect::new(area.x + 22.0, area.y, (area.w - 30.0).max(0.0), area.h);
    let mut field = std::mem::take(&mut app.toolkit.search);
    let caret = draw_bar_field(
        app,
        frame,
        inner,
        &mut field,
        t!("tools-search-placeholder"),
        focused,
    );
    app.toolkit.search = field;
    if let Some(caret) = caret {
        app.ime.cursor = Some(caret);
    }
    area
}

/// 绘制侧栏中的工具箱视图：搜索框、文本编辑器入口与按分类分组的工具。
pub(in crate::view) fn draw_sidebar(app: &mut App, frame: &mut Frame<'_>) {
    let query = app.toolkit.search.text().trim().to_owned();
    draw_search_field(app, frame);
    if !query.is_empty() {
        draw_search_results(app, frame, &query);
        return;
    }
    let l = app.layout;
    let clip = l.sidebar;
    let list = l.tree;
    let clip = list.intersect(clip);
    let x = list.x + SIDEBAR_PAD;
    let w = (list.w - 2.0 * SIDEBAR_PAD).max(0.0);
    let mut y = list.y + 6.0;

    // 第一项：文本编辑器，默认选中（没有打开工具页时）。
    let row = Rect::new(x, y, w, SIDEBAR_ROW_H);
    draw_sidebar_leaf(
        app,
        frame,
        row,
        SidebarRow {
            label: t!("tools-editor"),
            icon: icons::file_text,
        },
        app.toolkit_page().is_none(),
        ToolkitHit::Editor,
        clip,
    );
    y += SIDEBAR_ROW_H + 2.0;

    // 与工具分类之间留一条分隔线的距离。
    frame.rect(Rect::new(x, y + 5.0, w, 1.0), app.palette.border);
    y += 16.0;

    // 收藏的工具：与 qraft 一致，平铺在文本编辑器下方，不另设分组标题。
    for tool in app.toolkit_favorites() {
        let row = Rect::new(x, y, w, SIDEBAR_ROW_H);
        draw_sidebar_leaf(
            app,
            frame,
            row,
            SidebarRow {
                label: tool_label(tool),
                icon: tool_icon(tool),
            },
            app.toolkit.active == Some(tool),
            ToolkitHit::Tool(tool),
            clip,
        );
        y += SIDEBAR_ROW_H + 2.0;
    }

    for (index, (label, icon, tools)) in tool_groups().into_iter().enumerate() {
        let row = Rect::new(x, y, w, SIDEBAR_ROW_H);
        let collapsed = app.toolkit.collapsed.get(index).copied().unwrap_or(false);
        draw_sidebar_group(
            app,
            frame,
            row,
            SidebarRow { label, icon },
            collapsed,
            ToolkitHit::Group(index),
            clip,
        );
        y += SIDEBAR_ROW_H + 2.0;
        if !collapsed {
            for &tool in tools {
                let row = Rect::new(
                    x + SIDEBAR_INDENT,
                    y,
                    (w - SIDEBAR_INDENT).max(0.0),
                    SIDEBAR_ROW_H,
                );
                draw_sidebar_leaf(
                    app,
                    frame,
                    row,
                    SidebarRow {
                        label: tool_label(tool),
                        icon: tool_icon(tool),
                    },
                    app.toolkit.active == Some(tool),
                    ToolkitHit::Tool(tool),
                    clip,
                );
                y += SIDEBAR_ROW_H + 2.0;
            }
        }
        y += 4.0;
    }
    if let Some(message) = app.toolkit.message.clone() {
        let p = &*app.palette;
        let color = if message.error { p.error } else { p.text_muted };
        let text = ellipsize(frame, &message.text, app.fonts.ui_small, w);
        let row = Rect::new(x, (list.bottom() - 28.0).max(y), w, 20.0);
        ui_text_small(frame, app, x, row, &text, color, clip);
    }
}

/// 绘制搜索结果：扁平列表（与 qraft 搜索态一致），无结果时显示提示。
fn draw_search_results(app: &mut App, frame: &mut Frame<'_>, query: &str) {
    let l = app.layout;
    let list = l.tree;
    let clip = list.intersect(l.sidebar);
    let x = list.x + SIDEBAR_PAD;
    let w = (list.w - 2.0 * SIDEBAR_PAD).max(0.0);
    let results = search_tools(query);
    if results.is_empty() {
        let p = &*app.palette;
        let text = t!("tools-search-empty", query = query);
        let text = ellipsize(frame, &text, app.fonts.ui_small, w - 16.0);
        let row = Rect::new(x + 8.0, list.y + 24.0, (w - 16.0).max(0.0), 20.0);
        ui_text_small(frame, app, row.x, row, &text, p.text_muted, clip);
        return;
    }
    let mut y = list.y + 6.0;
    for tool in results {
        let row = Rect::new(x, y, w, SIDEBAR_ROW_H);
        draw_sidebar_leaf(
            app,
            frame,
            row,
            SidebarRow {
                label: tool_label(tool),
                icon: tool_icon(tool),
            },
            app.toolkit.active == Some(tool),
            ToolkitHit::Tool(tool),
            clip,
        );
        y += SIDEBAR_ROW_H + 2.0;
    }
}

/// 绘制一个分类（主）行：图标、名称与右端展开 / 折叠箭头。
fn draw_sidebar_group(
    app: &mut App,
    frame: &mut Frame<'_>,
    row: Rect,
    content: SidebarRow<'_>,
    collapsed: bool,
    hit: ToolkitHit,
    clip: Rect,
) {
    let p = &*app.palette;
    let hovered = app.pointer.hover == Hover::Toolkit(hit);
    if hovered {
        frame.rect_clipped(row, RADIUS_ROW, p.hover, clip);
    }
    let color = p.text;
    (content.icon)(frame, (row.x + 18.0, center(row).1), color, clip);
    ui_text(frame, app, row.x + 34.0, row, content.label, color, clip);
    icons::chevron(
        frame,
        (row.right() - 14.0, center(row).1),
        6.0,
        if collapsed {
            icons::Direction::Right
        } else {
            icons::Direction::Down
        },
        p.text_muted,
        clip,
    );
    app.hits.toolkit.push((row, hit));
}

/// 绘制一个工具（子）行：左侧强调条、图标与名称；选中时铺选中底色，悬停时铺悬停色。
fn draw_sidebar_leaf(
    app: &mut App,
    frame: &mut Frame<'_>,
    row: Rect,
    content: SidebarRow<'_>,
    selected: bool,
    hit: ToolkitHit,
    clip: Rect,
) {
    let p = &*app.palette;
    let hovered = app.pointer.hover == Hover::Toolkit(hit);
    if selected {
        frame.rect_clipped(row, RADIUS_ROW, p.selected, clip);
        let bar = Rect::new(row.x, row.y + (row.h - 16.0) / 2.0, 2.0, 16.0);
        frame.rect_clipped(bar, 1.0, p.accent, clip);
    } else if hovered {
        frame.rect_clipped(row, RADIUS_ROW, p.hover, clip);
    }
    let color = if selected || hovered {
        p.text
    } else {
        p.text_muted
    };
    (content.icon)(frame, (row.x + 16.0, center(row).1), color, clip);
    ui_text(frame, app, row.x + 32.0, row, content.label, color, clip);
    app.hits.toolkit.push((row, hit));
}
