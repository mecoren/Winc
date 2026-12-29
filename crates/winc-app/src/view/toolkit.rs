//! 开发者工具箱：侧边栏中的工具列表与工具页顶部。
//!
//! 工具箱作为侧边栏的一个视图（与文件、搜索并列），列表第一项是文本编辑器，默认选中；其余工具
//! 参考 Arke 的侧边栏分为可折叠的分类（主）和工具（子）。工具页是独立页面：JSON 格式化器在顶部
//! 有单独的工具标签栏，Base64 转换器顶部是配置面板，文本比较顶部是运行按钮；它们都不显示编辑器
//! 的文件标签栏，输入、输出头部与窗格分隔线由这里绘制。

use winc_theme::{
    RADIUS_ROW, SETTINGS_SWITCH_H, SETTINGS_SWITCH_W, TAB_HEIGHT, TAB_INSET, TAB_WIDTH_MIN,
};
use winc_toolkit::{ToolId, base64, json};

use super::workspace::top_bar::{TAB_TAIL, draw_tab_close, draw_tab_fill, tab_close};
use super::*;
use crate::app::toolkit::{BASE64_CONFIG_H, TOOL_GROUP_COUNT, TOOL_HEADER_H, ToolkitHit};

/// 侧栏工具行的左右留白（逻辑像素）。
const SIDEBAR_PAD: f32 = 8.0;
/// 侧栏工具行的高度（逻辑像素），与 Arke 侧栏的行高一致。
const SIDEBAR_ROW_H: f32 = 30.0;
/// 子工具行相对父分类行的缩进（逻辑像素）。
const SIDEBAR_INDENT: f32 = 16.0;
/// Base64 配置面板中标签列到控件的水平距离（逻辑像素）。
const CONFIG_LABEL_GAP: f32 = 96.0;
/// 分段选择控件的高度（逻辑像素）。
const SEGMENT_H: f32 = 24.0;

/// 绘制工具页的顶部：工具标签栏、配置面板与输入、输出头部。模块关闭时没有工具页。
pub(in crate::view) fn draw_page_chrome(app: &mut App, frame: &mut Frame<'_>) {
    match app.toolkit_page() {
        Some(ToolId::JsonFormatter) => {
            draw_tool_tabs(app, frame);
            draw_json_header(app, frame);
        }
        Some(ToolId::Base64Codec) => {
            draw_base64_config(app, frame);
            draw_base64_header(app, frame);
        }
        Some(ToolId::TextCompare) => {
            draw_compare_toolbar(app, frame);
            draw_compare_header(app, frame);
        }
        None => {}
    }
}

/// 绘制工具页上的浮层（Base64 输出格式菜单），在窗格与分隔线之后绘制。
pub(in crate::view) fn draw_page_overlay(app: &mut App, frame: &mut Frame<'_>) {
    if app.toolkit_page() == Some(ToolId::Base64Codec) && app.toolkit.format_open {
        draw_format_menu(app, frame);
    }
}

/// 侧栏工具行的名称与图标。
struct SidebarRow<'a> {
    label: &'a str,
    icon: HeaderIcon,
}

/// 返回工具在列表与标签中显示的名称。
fn tool_label(tool: ToolId) -> &'static str {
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
fn tool_icon(tool: ToolId) -> HeaderIcon {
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

/// 返回工具页顶栏可用的右边界（逻辑像素）：避开右上角的窗口控制按钮。
fn toolbar_right(app: &App) -> f32 {
    let l = &app.layout;
    if l.controls.w > 0.0 {
        l.controls.x - TAB_GAP
    } else {
        l.top_bar.right() - 8.0
    }
}

/// 绘制工具页顶部的工具标签栏（只放带标签的工具，目前是 JSON 格式化器）与缩进选项。
fn draw_tool_tabs(app: &mut App, frame: &mut Frame<'_>) {
    let l = app.layout;
    let right = toolbar_right(app);
    let clip = Rect::new(
        l.top_bar.x,
        l.top_bar.y,
        (right - l.top_bar.x).max(0.0),
        l.top_bar.h,
    );
    let p = &*app.palette;
    let mut x = (l.top_bar.x + TAB_INSET).max(l.sidebar_button.right() + TAB_GAP);
    let y = l.top_bar.y + (l.top_bar.h - TAB_HEIGHT) / 2.0;
    for tool in ToolId::ALL.into_iter().filter(|&t| App::tool_has_tab(t)) {
        let label = tool_label(tool);
        let text_w = frame.measure(Font::ui(app.fonts.ui), label);
        let width = (10.0 + 14.0 + 7.0 + text_w + TAB_TAIL).max(TAB_WIDTH_MIN);
        let tab = Rect::new(x, y, width, TAB_HEIGHT);
        let active = app.toolkit.active == Some(tool);
        let tab_hovered = app.pointer.hover == Hover::Toolkit(ToolkitHit::ToolTab(tool));
        let close = tab_close(tab);
        let close_hovered = app.pointer.hover == Hover::Toolkit(ToolkitHit::CloseTab);
        draw_tab_fill(frame, p, tab, active, tab_hovered, clip);
        let cy = center(tab).1;
        icons::braces(frame, (tab.x + 10.0 + 7.0, cy), p.text, clip);
        let text_x = tab.x + 10.0 + 14.0 + 7.0;
        let row = Rect::new(text_x, tab.y, tab.w, tab.h);
        ui_text(frame, app, text_x, row, label, p.text, clip);
        draw_tab_close(frame, p, close, close_hovered, clip);
        // 关闭按钮先登记，命中时优先于整个标签。
        let close_hit = close.intersect(clip);
        if close_hit.w > 0.0 && close_hit.h > 0.0 {
            app.hits.toolkit.push((close_hit, ToolkitHit::CloseTab));
        }
        let tab_hit = Rect::new(tab.x, tab.y, (close.x - tab.x).max(0.0), tab.h).intersect(clip);
        if tab_hit.w > 0.0 && tab_hit.h > 0.0 {
            app.hits.toolkit.push((tab_hit, ToolkitHit::ToolTab(tool)));
        }
        x += width + TAB_GAP;
    }

    // JSON 缩进是工具页顶部的配置项，右对齐在标签后空出的区域里。
    if app.toolkit_page() == Some(ToolId::JsonFormatter) {
        let indent = app.toolkit.indent;
        let options = [
            (
                t!("tools-indent-two"),
                indent == json::Indent::Two,
                ToolkitHit::Indent(json::Indent::Two),
            ),
            (
                t!("tools-indent-four"),
                indent == json::Indent::Four,
                ToolkitHit::Indent(json::Indent::Four),
            ),
            (
                t!("tools-indent-tab"),
                indent == json::Indent::Tab,
                ToolkitHit::Indent(json::Indent::Tab),
            ),
        ];
        let label = t!("tools-indent");
        let label_w = frame.measure(Font::ui(app.fonts.ui_small), label);
        let (_, segment_w) = segment_metrics(app, frame, &options);
        let group_w = label_w + 8.0 + segment_w;
        let start = right - 8.0 - group_w;
        if start >= x + 8.0 {
            let row = Rect::new(start, l.top_bar.y, label_w, l.top_bar.h);
            {
                let p = &*app.palette;
                ui_text_small(frame, app, start, row, label, p.text_muted, clip);
            }
            draw_segments_at(
                app,
                frame,
                start + label_w + 8.0,
                l.top_bar.y + (l.top_bar.h - SEGMENT_H) / 2.0,
                &options,
                clip,
            );
        }
    }
}

/// 返回 Base64 配置面板中标签列与控件列的起始 x 坐标，避开顶栏左侧的侧栏开关。
fn base64_origin(app: &App) -> (f32, f32) {
    let l = app.layout;
    let label_x = (l.top_bar.x + 20.0).max(l.sidebar_button.right() + 10.0);
    let ctrl_x = (label_x + CONFIG_LABEL_GAP)
        .min(l.top_bar.right() - 8.0)
        .max(label_x);
    (label_x, ctrl_x)
}

/// 绘制 Base64 工具页顶部的配置面板：标题、方向、模式（URL 安全、严格模式）与输出格式。
fn draw_base64_config(app: &mut App, frame: &mut Frame<'_>) {
    let l = app.layout;
    let area = Rect::new(l.top_bar.x, l.top_bar.y, l.top_bar.w, BASE64_CONFIG_H);
    let clip = area;
    {
        let p = &*app.palette;
        frame.rect(area, p.editor_bg);
        frame.rect(
            Rect::new(area.x, area.bottom() - 1.0, area.w, 1.0),
            p.border,
        );
    }
    let (label_x, ctrl_x) = base64_origin(app);
    let title_row = Rect::new(
        label_x,
        area.y + 10.0,
        (area.right() - label_x - 16.0).max(0.0),
        22.0,
    );
    {
        let p = &*app.palette;
        let end = ui_text(
            frame,
            app,
            label_x,
            title_row,
            t!("tools-base64-config"),
            p.text,
            clip,
        );
        ui_text_small(
            frame,
            app,
            end + 10.0,
            title_row,
            t!("tools-base64-config-desc"),
            p.text_muted,
            clip,
        );
    }

    let row1_y = area.y + 40.0;
    let row2_y = row1_y + 34.0;
    {
        let p = &*app.palette;
        ui_text_small(
            frame,
            app,
            label_x,
            Rect::new(label_x, row1_y, CONFIG_LABEL_GAP, SEGMENT_H),
            t!("tools-base64-direction"),
            p.text_muted,
            clip,
        );
        ui_text_small(
            frame,
            app,
            label_x,
            Rect::new(label_x, row2_y, CONFIG_LABEL_GAP, 26.0),
            t!("tools-base64-mode"),
            p.text_muted,
            clip,
        );
    }

    let action = app.toolkit.action;
    let options = [
        (
            t!("tools-base64-encode"),
            action == base64::Action::Encode,
            ToolkitHit::Action(base64::Action::Encode),
        ),
        (
            t!("tools-base64-decode"),
            action == base64::Action::Decode,
            ToolkitHit::Action(base64::Action::Decode),
        ),
    ];
    draw_segments_at(app, frame, ctrl_x, row1_y, &options, clip);

    let mut cx = ctrl_x;
    cx += draw_switch_option(
        app,
        frame,
        (cx, row2_y),
        t!("tools-base64-url-safe"),
        app.toolkit.url_safe,
        ToolkitHit::UrlSafe,
        clip,
    ) + 18.0;
    cx += draw_switch_option(
        app,
        frame,
        (cx, row2_y),
        t!("tools-base64-strict"),
        app.toolkit.strict,
        ToolkitHit::Strict,
        clip,
    ) + 18.0;
    let label = format_label(app.toolkit.format);
    let button = Rect::new(cx, row2_y + 1.0, dropdown_width(app, frame, label), 26.0);
    draw_dropdown(app, frame, button, label, ToolkitHit::FormatMenu, clip);
}

/// 返回 Base64 输出格式按钮的矩形，绘制与弹出菜单共用。
fn base64_format_button(app: &App, frame: &mut Frame<'_>) -> Rect {
    let l = app.layout;
    let (_, ctrl_x) = base64_origin(app);
    let row2_y = l.top_bar.y + 40.0 + 34.0 + 1.0;
    let url_w = switch_option_width(app, frame, t!("tools-base64-url-safe"));
    let strict_w = switch_option_width(app, frame, t!("tools-base64-strict"));
    let x = ctrl_x + url_w + 18.0 + strict_w + 18.0;
    let label = format_label(app.toolkit.format);
    Rect::new(x, row2_y, dropdown_width(app, frame, label), 26.0)
}

/// 绘制输出格式菜单：展开在按钮下方。
fn draw_format_menu(app: &mut App, frame: &mut Frame<'_>) {
    let button = base64_format_button(app, frame);
    let labels = base64::OutputFormat::ALL.map(format_label);
    let p = &*app.palette;
    let widest = labels
        .iter()
        .map(|label| frame.measure(Font::ui(app.fonts.ui_small), label))
        .fold(0.0_f32, f32::max);
    let item_h = 26.0;
    let w = (widest + 24.0).max(button.w);
    let menu = Rect::new(
        button.x,
        button.bottom() + 4.0,
        w,
        item_h * labels.len() as f32 + 6.0,
    );
    let clip = app.layout.top_bar;
    let clip = Rect::new(
        clip.x,
        clip.y,
        clip.w,
        (app.layout.status.y - clip.y).max(0.0),
    );
    frame.rect_clipped(menu, RADIUS_ROW, p.sidebar_bg, clip);
    let border = Stroke::rounded_rect(menu, RADIUS_ROW);
    frame.stroke(&border, 1.0, p.border, clip);
    for (index, format) in base64::OutputFormat::ALL.into_iter().enumerate() {
        let label = labels[index];
        let row = Rect::new(
            menu.x + 3.0,
            menu.y + 3.0 + index as f32 * item_h,
            menu.w - 6.0,
            item_h,
        );
        let selected = app.toolkit.format == format;
        let hovered = app.pointer.hover == Hover::Toolkit(ToolkitHit::FormatPick(format));
        if selected || hovered {
            frame.rect_clipped(
                row,
                RADIUS_ROW - 2.0,
                if selected { p.selected } else { p.hover },
                clip,
            );
        }
        let color = if selected || hovered {
            p.text
        } else {
            p.text_muted
        };
        let text_w = frame.measure(Font::ui(app.fonts.ui_small), label);
        let text_x = row.x + (row.w - text_w) / 2.0;
        ui_text_small(frame, app, text_x, row, label, color, clip);
        let hit_rect = row.intersect(clip);
        if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
            app.hits
                .toolkit
                .push((hit_rect, ToolkitHit::FormatPick(format)));
        }
    }
}

/// 返回解码输出格式的显示名称。
fn format_label(format: base64::OutputFormat) -> &'static str {
    match format {
        base64::OutputFormat::Text => t!("tools-base64-format-text"),
        base64::OutputFormat::Hex => t!("tools-base64-format-hex"),
    }
}

/// 绘制 Base64 工具页的输入、输出头部：左「输入」+「执行」，右「输出」+「复制」。
fn draw_base64_header(app: &mut App, frame: &mut Frame<'_>) {
    let l = app.layout;
    let strip = Rect::new(
        l.top_bar.x,
        l.top_bar.y + BASE64_CONFIG_H,
        l.top_bar.w,
        TOOL_HEADER_H,
    );
    draw_chrome_strip(app, frame, strip);
    let mid = pane_mid(app);
    let left = Rect::new(strip.x, strip.y, (mid - strip.x).max(0.0), strip.h);
    let right = Rect::new(mid, strip.y, (strip.right() - mid).max(0.0), strip.h);
    draw_header_title(app, frame, left, t!("tools-input"));
    draw_header_title(app, frame, right, t!("tools-output"));
    let run = HeaderAction::new(t!("tools-execute"), icons::sparkle, Some(ToolkitHit::Run));
    let copy = HeaderAction::new(t!("tools-copy-text"), icons::copy, Some(ToolkitHit::Copy));
    draw_header_action_right(app, frame, left, &run);
    draw_header_action_right(app, frame, right, &copy);
}

/// 绘制文本比较工具页顶部的工具栏：标题与运行按钮。
fn draw_compare_toolbar(app: &mut App, frame: &mut Frame<'_>) {
    let l = app.layout;
    let strip = Rect::new(l.top_bar.x, l.top_bar.y, l.top_bar.w, l.top_bar.h);
    draw_chrome_strip(app, frame, strip);
    let right = toolbar_right(app);
    let clip = Rect::new(strip.x, strip.y, (right - strip.x).max(0.0), strip.h);
    let x = (strip.x + TAB_INSET).max(l.sidebar_button.right() + TAB_GAP);
    let cy = strip.y + strip.h / 2.0;
    {
        let p = &*app.palette;
        icons::compare(frame, (x + 7.0, cy), p.text_muted, clip);
    }
    let row = Rect::new(x + 22.0, strip.y, clip.w, strip.h);
    let title_end = {
        let p = &*app.palette;
        ui_text(
            frame,
            app,
            row.x,
            row,
            tool_label(ToolId::TextCompare),
            p.text,
            clip,
        )
    };
    let run = HeaderAction::new(t!("tools-run"), icons::sparkle, Some(ToolkitHit::Run));
    let run_w = header_action_width(app, frame, &run.label, false);
    let run_x = (right - 6.0 - run_w).max(title_end + 8.0);
    let hint_x = title_end + 12.0;
    let hint_clip = Rect::new(hint_x, strip.y, (run_x - 8.0 - hint_x).max(0.0), strip.h);
    if hint_clip.w > 24.0 {
        let p = &*app.palette;
        let hint_row = Rect::new(hint_x, strip.y, hint_clip.w, strip.h);
        ui_text_small(
            frame,
            app,
            hint_x,
            hint_row,
            t!("tools-compare-hint"),
            p.text_muted,
            hint_clip,
        );
    }
    let y = strip.y + (strip.h - 1.0 - HEADER_ACTION_H) / 2.0;
    let run_rect = Rect::new(run_x, y, run_w, HEADER_ACTION_H);
    draw_header_action(app, frame, run_rect, &run, clip);
}

/// 绘制文本比较工具页的输入头部：「文本 A」与「文本 B」。
fn draw_compare_header(app: &mut App, frame: &mut Frame<'_>) {
    let l = app.layout;
    let strip = Rect::new(l.top_bar.x, l.top_bar.bottom(), l.top_bar.w, TOOL_HEADER_H);
    draw_chrome_strip(app, frame, strip);
    let mid = pane_mid(app);
    let left = Rect::new(strip.x, strip.y, (mid - strip.x).max(0.0), strip.h);
    let right = Rect::new(mid, strip.y, (strip.right() - mid).max(0.0), strip.h);
    draw_header_title(app, frame, left, t!("tools-compare-a-title"));
    draw_header_title(app, frame, right, t!("tools-compare-b-title"));
}

/// 绘制工具页头部行的底色与底部细线。
fn draw_chrome_strip(app: &App, frame: &mut Frame<'_>, strip: Rect) {
    let p = &*app.palette;
    frame.rect(strip, p.editor_bg);
    frame.rect(
        Rect::new(strip.x, strip.bottom() - 1.0, strip.w, 1.0),
        p.border,
    );
}

/// 在头部行左端绘制标题。
fn draw_header_title(app: &mut App, frame: &mut Frame<'_>, rect: Rect, title: &str) {
    let p = &*app.palette;
    ui_text_small(frame, app, rect.x + 12.0, rect, title, p.text, rect);
}

/// 在头部行右端绘制一个动作按钮。
fn draw_header_action_right(
    app: &mut App,
    frame: &mut Frame<'_>,
    rect: Rect,
    action: &HeaderAction,
) {
    let w = header_action_width(app, frame, &action.label, action.chevron);
    let y = rect.y + (rect.h - 1.0 - HEADER_ACTION_H) / 2.0;
    let x = if rect.right() - 6.0 - w >= rect.x + 40.0 {
        rect.right() - 6.0 - w
    } else {
        rect.x + 40.0
    };
    let button = Rect::new(x, y, w, HEADER_ACTION_H);
    draw_header_action(app, frame, button, action, rect);
}

/// 返回输入 / 输出两半的中间位置（窗格分隔线所在处）。
fn pane_mid(app: &App) -> f32 {
    let l = app.layout;
    app.panes
        .rects
        .first()
        .map_or(l.top_bar.x + l.top_bar.w / 2.0, |r| r.whole.right())
}

/// 返回分段控件中每段的宽度与总宽度。
fn segment_metrics(
    app: &App,
    frame: &mut Frame<'_>,
    options: &[(&str, bool, ToolkitHit)],
) -> (f32, f32) {
    let size = app.fonts.ui_small;
    let widest = options
        .iter()
        .map(|(label, ..)| frame.measure(Font::ui(size), label))
        .fold(0.0_f32, f32::max);
    let segment_w = (widest + 14.0).round();
    let width = segment_w * options.len() as f32 + 4.0;
    (segment_w, width)
}

/// 在 `x`、`y` 处从左到右绘制分段选择，登记每段的点击区域，返回总宽度。
fn draw_segments_at(
    app: &mut App,
    frame: &mut Frame<'_>,
    x: f32,
    y: f32,
    options: &[(&str, bool, ToolkitHit)],
    clip: Rect,
) -> f32 {
    let (segment_w, width) = segment_metrics(app, frame, options);
    let track = Rect::new(x, y, width, SEGMENT_H);
    let segment = |index: usize| {
        Rect::new(
            track.x + 2.0 + index as f32 * segment_w,
            track.y + 2.0,
            segment_w,
            track.h - 4.0,
        )
    };
    let selected = options.iter().position(|(_, selected, _)| *selected);
    let slot = selected.map(segment);
    crate::view::controls::segment_track(
        frame,
        &app.palette,
        track,
        app.palette.sidebar_bg,
        slot,
        clip,
    );
    for (index, &(label, selected, hit)) in options.iter().enumerate() {
        let rect = segment(index);
        let hovered = app.pointer.hover == Hover::Toolkit(hit);
        let p = &*app.palette;
        if hovered && !selected {
            frame.rect_clipped(rect, RADIUS_ROW, p.hover, clip);
        }
        let color = if selected || hovered {
            p.text
        } else {
            p.text_muted
        };
        let size = app.fonts.ui_small;
        let text_w = frame.measure(Font::ui(size), label);
        let at = (rect.x + (rect.w - text_w) / 2.0).round();
        ui_text_small(frame, app, at, rect, label, color, clip);
        app.hits.toolkit.push((rect, hit));
    }
    width
}

/// 返回开关项（标签 + 开关）的宽度。
fn switch_option_width(app: &App, frame: &mut Frame<'_>, label: &str) -> f32 {
    frame.measure(Font::ui(app.fonts.ui_small), label) + 8.0 + SETTINGS_SWITCH_W
}

/// 绘制一个开关项（标签 + 右端开关），整项可点击，返回宽度。
fn draw_switch_option(
    app: &mut App,
    frame: &mut Frame<'_>,
    (x, y): (f32, f32),
    label: &str,
    on: bool,
    hit: ToolkitHit,
    clip: Rect,
) -> f32 {
    let p = &*app.palette;
    let label_w = frame.measure(Font::ui(app.fonts.ui_small), label);
    let width = label_w + 8.0 + SETTINGS_SWITCH_W;
    let row = Rect::new(x, y, width, 26.0);
    let hovered = app.pointer.hover == Hover::Toolkit(hit);
    if hovered {
        frame.rect_clipped(row.inset(2.0, 1.0), RADIUS_ROW, p.hover, clip);
    }
    let color = if hovered { p.text } else { p.text_muted };
    ui_text_small(frame, app, x + 2.0, row, label, color, clip);
    let track = Rect::new(
        row.right() - SETTINGS_SWITCH_W,
        (row.y + (row.h - SETTINGS_SWITCH_H) / 2.0).round(),
        SETTINGS_SWITCH_W,
        SETTINGS_SWITCH_H,
    );
    let t = if on { 1.0 } else { 0.0 };
    crate::view::controls::switch(frame, p, track, t, clip);
    app.hits.toolkit.push((row, hit));
    width
}

/// 返回下拉按钮的宽度。
fn dropdown_width(app: &App, frame: &mut Frame<'_>, label: &str) -> f32 {
    10.0 + frame.measure(Font::ui(app.fonts.ui_small), label) + 16.0
}

/// 绘制一个下拉按钮（当前值与向下箭头）。
fn draw_dropdown(
    app: &mut App,
    frame: &mut Frame<'_>,
    rect: Rect,
    label: &str,
    hit: ToolkitHit,
    clip: Rect,
) {
    let p = &*app.palette;
    let hovered = app.pointer.hover == Hover::Toolkit(hit);
    let open = app.toolkit.format_open;
    frame.rect_clipped(rect, RADIUS_ROW, p.sidebar_bg, clip);
    if hovered || open {
        frame.rect_clipped(rect, RADIUS_ROW, p.hover, clip);
        frame.rect_clipped(rect, RADIUS_ROW, p.sidebar_bg.alpha(0.5), clip);
    }
    let border = Stroke::rounded_rect(rect, RADIUS_ROW);
    frame.stroke(&border, 1.0, if open { p.accent } else { p.border }, clip);
    let color = if hovered || open {
        p.text
    } else {
        p.text_muted
    };
    ui_text_small(frame, app, rect.x + 10.0, rect, label, color, clip);
    icons::chevron(
        frame,
        (rect.right() - 9.0, center(rect).1),
        6.0,
        icons::Direction::Down,
        color,
        clip,
    );
    app.hits.toolkit.push((rect, hit));
}

/// 头部图标的绘制函数。
type HeaderIcon = fn(&mut Frame<'_>, (f32, f32), Color, Rect);

/// 工具页头部里一个动作按钮。
struct HeaderAction {
    /// 按钮文字。
    label: String,
    /// 图标绘制函数。
    icon: HeaderIcon,
    /// 点击目标；`None` 表示该动作尚未接入，按钮画成禁用色。
    hit: Option<ToolkitHit>,
    /// 文字后是否带下拉小箭头。
    chevron: bool,
    /// 是否为错误定位（文字用错误色）。
    danger: bool,
}

impl HeaderAction {
    /// 一个普通动作按钮。
    fn new(label: &str, icon: HeaderIcon, hit: Option<ToolkitHit>) -> Self {
        Self {
            label: label.to_owned(),
            icon,
            hit,
            chevron: false,
            danger: false,
        }
    }

    /// 一个带下拉箭头的动作按钮。
    fn with_chevron(label: &str, icon: HeaderIcon, hit: Option<ToolkitHit>) -> Self {
        Self {
            chevron: true,
            ..Self::new(label, icon, hit)
        }
    }
}

/// 头部动作按钮的高度（逻辑像素），与 qraft 的工具栏按钮相同。
const HEADER_ACTION_H: f32 = 26.0;
/// 动作按钮左右内边距（逻辑像素）。
const HEADER_ACTION_PAD: f32 = 4.0;
/// 头部图标的边长（逻辑像素）。
const HEADER_ICON: f32 = 14.0;
/// 图标与文字之间的间隔（逻辑像素）。
const HEADER_ICON_GAP: f32 = 4.0;
/// 相邻动作按钮之间的间隔（逻辑像素）。
const HEADER_ACTION_GAP: f32 = 2.0;
/// 视图切换控件的高度（逻辑像素）。
const VIEW_TOGGLE_H: f32 = 22.0;
/// 视图切换每段左右的内边距（逻辑像素）。
const VIEW_TOGGLE_PAD: f32 = 8.0;

/// 绘制 JSON 格式化器的工具页头部：输入、输出两栏各自的标题、动作与统计。
///
/// 头部位于工具标签栏之下、两个窗格的编辑区之上；左半是输入栏，右半是输出栏。
fn draw_json_header(app: &mut App, frame: &mut Frame<'_>) {
    let l = app.layout;
    let strip = Rect::new(l.top_bar.x, l.top_bar.bottom(), l.top_bar.w, TOOL_HEADER_H);
    let mid = pane_mid(app);
    let left = Rect::new(strip.x, strip.y, (mid - strip.x).max(0.0), strip.h);
    let right = Rect::new(mid, strip.y, (strip.right() - mid).max(0.0), strip.h);
    draw_chrome_strip(app, frame, strip);
    draw_json_input_header(app, frame, left);
    draw_json_output_header(app, frame, right);
}

/// 绘制输入栏头部：标题「输入」与右对齐的动作按钮。
fn draw_json_input_header(app: &mut App, frame: &mut Frame<'_>, rect: Rect) {
    {
        let p = &*app.palette;
        ui_text_small(
            frame,
            app,
            rect.x + 12.0,
            rect,
            t!("tools-input"),
            p.text,
            rect,
        );
    }
    let actions = json_input_actions(app);
    let y = rect.y + (rect.h - 1.0 - HEADER_ACTION_H) / 2.0;
    let widths: Vec<f32> = actions
        .iter()
        .map(|action| header_action_width(app, frame, &action.label, action.chevron))
        .collect();
    let gaps = HEADER_ACTION_GAP * actions.len().saturating_sub(1) as f32;
    let total: f32 = widths.iter().sum::<f32>() + gaps;
    // 放得下时右对齐；放不下时从标题右侧依次排开，超出右边缘的部分被裁掉（与 qraft 一致）。
    let mut x = if rect.right() - 6.0 - total >= rect.x + 40.0 {
        rect.right() - 6.0 - total
    } else {
        rect.x + 40.0
    };
    for (action, w) in actions.iter().zip(widths) {
        if x >= rect.right() {
            break;
        }
        let button = Rect::new(x, y, w, HEADER_ACTION_H);
        x += w + HEADER_ACTION_GAP;
        draw_header_action(app, frame, button, action, rect);
    }
}

/// 返回输入栏的动作按钮，顺序与 qraft 的工具栏一致。
fn json_input_actions(app: &App) -> Vec<HeaderAction> {
    let mut actions = vec![
        HeaderAction::new(
            t!("tools-json-format"),
            icons::sparkle,
            Some(ToolkitHit::Format),
        ),
        HeaderAction::new(t!("tools-json-repair"), icons::wrench, None),
    ];
    if let Some(json::JsonError::Syntax { line, column }) = app.toolkit.json_report.error {
        actions.push(HeaderAction {
            label: t!(
                "tools-json-error-chip",
                line = line as u64,
                column = column as u64,
            ),
            icon: icons::warning,
            hit: Some(ToolkitHit::ErrorChip),
            chevron: false,
            danger: true,
        });
    }
    actions.extend([
        HeaderAction::new(
            t!("tools-json-minify"),
            icons::minify,
            Some(ToolkitHit::Minify),
        ),
        HeaderAction::new(
            t!("tools-json-escape"),
            icons::quote,
            Some(ToolkitHit::Escape),
        ),
        HeaderAction::new(
            t!("tools-json-unescape"),
            icons::eraser,
            Some(ToolkitHit::Unescape),
        ),
        HeaderAction::new(t!("tools-json-expand-nested"), icons::unfold, None),
        HeaderAction::with_chevron(t!("tools-json-sort"), icons::sort, None),
        HeaderAction::with_chevron(t!("tools-json-convert-to"), icons::file_code, None),
        HeaderAction::with_chevron(t!("tools-json-timestamp"), icons::clock, None),
        HeaderAction::new(t!("tools-json-history"), icons::history, None),
    ]);
    actions
}

/// 绘制输出栏头部：标题「输出」、统计文字、视图切换与右对齐的「复制」「发送到」。
fn draw_json_output_header(app: &mut App, frame: &mut Frame<'_>, rect: Rect) {
    {
        let p = &*app.palette;
        ui_text_small(
            frame,
            app,
            rect.x + 12.0,
            rect,
            t!("tools-output"),
            p.text,
            rect,
        );
    }
    let y = rect.y + (rect.h - 1.0 - HEADER_ACTION_H) / 2.0;
    let send = HeaderAction::new(t!("tools-send-to"), icons::send, None);
    let copy = HeaderAction::new(t!("tools-copy-text"), icons::copy, Some(ToolkitHit::Copy));
    let send_w = header_action_width(app, frame, &send.label, false);
    let copy_w = header_action_width(app, frame, &copy.label, false);
    let toggle_w = view_toggle_width(app, frame);
    let toggle_y = rect.y + (rect.h - 1.0 - VIEW_TOGGLE_H) / 2.0;
    let group_w = toggle_w + HEADER_ACTION_GAP + copy_w + HEADER_ACTION_GAP + send_w;
    let stats = json_stats_text(app);
    let stats_w = stats
        .as_ref()
        .map_or(0.0, |s| frame.measure(Font::ui(app.fonts.ui_small), s));
    let stats_gap = if stats.is_some() { 8.0 } else { 0.0 };
    let total = group_w + stats_gap + stats_w;
    // 放得下时整体右对齐；放不下时去掉统计文字，再放不下时从标题右侧排开并裁掉右侧。
    let (group_x, show_stats) = if rect.right() - 6.0 - total >= rect.x + 40.0 {
        (rect.right() - 6.0 - total + stats_gap + stats_w, true)
    } else if rect.right() - 6.0 - group_w >= rect.x + 40.0 {
        (rect.right() - 6.0 - group_w, false)
    } else {
        (rect.x + 40.0, false)
    };
    if show_stats && let Some(stats) = &stats {
        let p = &*app.palette;
        let row = Rect::new(group_x - stats_gap - stats_w, rect.y, stats_w, rect.h);
        ui_text_small(frame, app, row.x, row, stats, p.text_muted, rect);
    }
    let toggle_rect = Rect::new(group_x, toggle_y, toggle_w, VIEW_TOGGLE_H);
    let copy_rect = Rect::new(
        group_x + toggle_w + HEADER_ACTION_GAP,
        y,
        copy_w,
        HEADER_ACTION_H,
    );
    let send_rect = Rect::new(
        copy_rect.right() + HEADER_ACTION_GAP,
        y,
        send_w,
        HEADER_ACTION_H,
    );
    draw_view_toggle(app, frame, toggle_rect, rect);
    draw_header_action(app, frame, copy_rect, &copy, rect);
    draw_header_action(app, frame, send_rect, &send, rect);
}

/// 返回输出栏的统计文字：「对象: N · 数组: N · 键: N · 深度: N · 输入 → 输出 字节 · Nms」。
fn json_stats_text(app: &App) -> Option<String> {
    let report = &app.toolkit.json_report;
    let stats = report.stats.as_ref()?;
    let line = t!(
        "tools-json-stats",
        objects = stats.objects as u64,
        arrays = stats.arrays as u64,
        keys = stats.keys as u64,
        depth = stats.max_depth as u64,
    );
    let bytes = t!(
        "tools-json-bytes",
        input = report.input_bytes as u64,
        output = report.output_bytes as u64,
        ms = report.elapsed_ms,
    );
    Some(format!("{line} · {bytes}"))
}

/// 返回视图切换的三项：文字、图标与是否可用（目前只有文本视图接入）。
fn view_toggle_items() -> [(&'static str, HeaderIcon, bool); 3] {
    [
        (t!("tools-json-view-text"), icons::file_text, true),
        (t!("tools-json-view-tree"), icons::list_tree, false),
        (t!("tools-json-view-jsonpath"), icons::brackets, false),
    ]
}

/// 返回视图切换控件的宽度。
fn view_toggle_width(app: &App, frame: &mut Frame<'_>) -> f32 {
    2.0 + view_toggle_items()
        .iter()
        .map(|(label, ..)| {
            VIEW_TOGGLE_PAD * 2.0
                + HEADER_ICON
                + HEADER_ICON_GAP
                + frame.measure(Font::ui(app.fonts.ui_small), label)
        })
        .sum::<f32>()
}

/// 绘制输出视图切换：文本（当前选中）、树形、JSONPath；后两者尚未接入，画成禁用色。
fn draw_view_toggle(app: &mut App, frame: &mut Frame<'_>, rect: Rect, clip: Rect) {
    let p = &*app.palette;
    frame.rect_clipped(rect, RADIUS_ROW, p.sidebar_bg, clip);
    let border = Stroke::rounded_rect(rect, RADIUS_ROW);
    frame.stroke(&border, 1.0, p.border, clip);
    let mut x = rect.x + 1.0;
    for (label, icon, enabled) in view_toggle_items() {
        let w = VIEW_TOGGLE_PAD * 2.0
            + HEADER_ICON
            + HEADER_ICON_GAP
            + frame.measure(Font::ui(app.fonts.ui_small), label);
        let item = Rect::new(x, rect.y + 1.0, w, rect.h - 2.0);
        x += w;
        if enabled {
            frame.rect_clipped(item, RADIUS_ROW - 1.0, p.selected, clip);
        }
        let color = if enabled { p.text } else { p.text_dim };
        let cy = item.y + item.h / 2.0;
        icon(
            frame,
            (item.x + VIEW_TOGGLE_PAD + HEADER_ICON / 2.0, cy),
            color,
            clip,
        );
        let label_x = item.x + VIEW_TOGGLE_PAD + HEADER_ICON + HEADER_ICON_GAP;
        let row = Rect::new(label_x, item.y, item.w, item.h);
        ui_text_small(frame, app, label_x, row, label, color, clip);
    }
}

/// 返回动作按钮的宽度：两侧留白、图标、图标与文字的间隔、文字，以及下拉箭头。
fn header_action_width(app: &App, frame: &mut Frame<'_>, label: &str, chevron: bool) -> f32 {
    let text = frame.measure(Font::ui(app.fonts.ui_small), label);
    let arrow = if chevron { 2.0 + 6.0 } else { 0.0 };
    HEADER_ACTION_PAD * 2.0 + HEADER_ICON + HEADER_ICON_GAP + text + arrow
}

/// 绘制一个头部动作按钮，登记点击区域。
fn draw_header_action(
    app: &mut App,
    frame: &mut Frame<'_>,
    rect: Rect,
    action: &HeaderAction,
    clip: Rect,
) {
    let enabled = action.hit.is_some();
    let hovered = action
        .hit
        .is_some_and(|hit| app.pointer.hover == Hover::Toolkit(hit));
    let p = &*app.palette;
    if hovered {
        frame.rect_clipped(rect, RADIUS_ROW, p.hover, clip);
    }
    let color = if action.danger {
        p.error
    } else if !enabled {
        p.text_dim
    } else if hovered {
        p.text
    } else {
        p.text_muted
    };
    let cy = rect.y + rect.h / 2.0;
    let icon_at = (rect.x + HEADER_ACTION_PAD + HEADER_ICON / 2.0, cy);
    (action.icon)(frame, icon_at, color, clip);
    let label_x = rect.x + HEADER_ACTION_PAD + HEADER_ICON + HEADER_ICON_GAP;
    let label_row = Rect::new(label_x, rect.y, rect.w, rect.h);
    let end = ui_text_small(frame, app, label_x, label_row, &action.label, color, clip);
    if action.chevron {
        icons::chevron(
            frame,
            (end + 2.0 + 3.0, cy),
            6.0,
            icons::Direction::Down,
            color,
            clip,
        );
    }
    if let Some(hit) = action.hit {
        let hit_rect = rect.intersect(clip);
        if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
            app.hits.toolkit.push((hit_rect, hit));
        }
    }
}
