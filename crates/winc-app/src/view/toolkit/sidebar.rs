//! 开发者工具箱：侧边栏中的工具列表与右键菜单。

use super::*;
use crate::app::toolkit::TOOL_GROUP_COUNT;

/// 侧栏工具行的名称与图标。
struct SidebarRow<'a> {
    label: &'a str,
    icon: HeaderIcon,
}

/// 返回工具在列表与标签中显示的名称。
pub(super) fn tool_label(tool: ToolId) -> &'static str {
    match tool {
        ToolId::JsonFormatter => t!("tools-json_formatter"),
        ToolId::Base64Codec => t!("tools-base64_codec"),
        ToolId::TextCompare => t!("tools-text_compare"),
    }
}

/// 返回侧栏工具箱的分类（主）及其子工具，顺序即显示顺序。
fn tool_groups() -> [(&'static str, HeaderIcon, &'static [ToolId]); TOOL_GROUP_COUNT] {
    [
        (
            t!("tools-category-format"),
            icons::file_code,
            &[ToolId::JsonFormatter],
        ),
        (
            t!("tools-category-encode"),
            icons::binary,
            &[ToolId::Base64Codec],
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

/// 绘制侧边栏中的工具箱视图：文本编辑器入口与按分类分组的工具。
pub(in crate::view) fn draw_sidebar(app: &mut App, frame: &mut Frame<'_>) {
    let l = app.layout;
    let header = l.sidebar_header;
    let clip = l.sidebar;
    {
        let p = &*app.palette;
        let row = Rect::new(
            header.x + 12.0,
            header.y,
            (header.w - 24.0).max(0.0),
            header.h,
        );
        ui_text_small(
            frame,
            app,
            row.x,
            row,
            t!("tools-title"),
            p.text_muted,
            clip,
        );
    }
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

    // 收藏区：分组小标题 + 平铺的收藏工具行。
    let favorites = app.toolkit_favorites();
    if !favorites.is_empty() {
        draw_sidebar_heading(
            app,
            frame,
            Rect::new(x, y, w, SIDEBAR_ROW_H),
            t!("tools-favorites"),
            clip,
        );
        y += SIDEBAR_ROW_H + 2.0;
        for tool in favorites {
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
        y += 4.0;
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

/// 绘制侧栏工具箱的分组小标题（带星形图标）。
fn draw_sidebar_heading(app: &mut App, frame: &mut Frame<'_>, row: Rect, label: &str, clip: Rect) {
    let p = &*app.palette;
    icons::star(
        frame,
        (row.x + 16.0, center(row).1),
        false,
        p.text_muted,
        clip,
    );
    ui_text_small(frame, app, row.x + 32.0, row, label, p.text_muted, clip);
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
