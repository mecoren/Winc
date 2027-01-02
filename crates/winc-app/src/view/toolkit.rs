//! 开发者工具箱：侧边栏中的工具列表与工具页顶部。
//!
//! 工具箱作为侧边栏的一个视图（与文件、搜索并列），列表第一项是文本编辑器，默认选中；其余工具
//! 参考 Arke 的侧边栏分为可折叠的分类（主）和工具（子）。工具页是独立页面：JSON 格式化器在顶部
//! 有单独的工具标签栏，Base64 转换器顶部是配置面板，文本比较顶部是运行按钮；它们都不显示编辑器
//! 的文件标签栏，输入、输出头部与窗格分隔线由这里绘制。

mod codec;
mod compare;
mod docx_pages;
mod json_formatter;
mod json_menu;
mod pdf_workspace;
mod pptx_preview;
mod sidebar;
mod simple;
use winc_theme::{RADIUS_ROW, SETTINGS_SWITCH_H, SETTINGS_SWITCH_W};
use winc_toolkit::ToolId;

use super::*;
use crate::app::toolkit::{JsonView, ToolkitHit};

use codec::{
    draw_base64_config, draw_base64_file_dropzone, draw_base64_header, draw_base64_preview,
    draw_mode_menu,
};
use compare::{draw_compare_header, draw_compare_tab_menu, draw_compare_toolbar};
use json_formatter::{
    draw_json_header, draw_json_query, draw_json_tree, draw_precision_panel, draw_send_menu,
    draw_tool_tabs,
};
use json_menu::{draw_json_history, draw_json_menu, draw_json_tab_menu};
pub(in crate::view) use sidebar::draw_sidebar;

/// 侧栏工具行的左右留白（逻辑像素）。
const SIDEBAR_PAD: f32 = 8.0;
/// 侧栏工具行的高度（逻辑像素），与 Arke 侧栏的行高一致。
const SIDEBAR_ROW_H: f32 = 30.0;
/// 子工具行相对父分类行的缩进（逻辑像素）。
const SIDEBAR_INDENT: f32 = 16.0;
/// Base64 配置面板中标签列到控件的水平距离（逻辑像素）。
pub(super) const CONFIG_LABEL_GAP: f32 = 96.0;
/// 分段选择控件的高度（逻辑像素）。
pub(super) const SEGMENT_H: f32 = 24.0;
/// 顶栏右侧为当前工具标识与弹出按钮预留的宽度（逻辑像素）。
const TOOL_IDENTITY_RESERVE: f32 = 164.0;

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
        Some(ToolId::Generic(_)) => simple::draw_simple_chrome(app, frame),
        None => {}
    }
    draw_tool_identity(app, frame);
}

/// 绘制顶栏右侧的当前工具图标、名称与「在新窗口打开」按钮（独立窗口只显示标识）。
fn draw_tool_identity(app: &mut App, frame: &mut Frame<'_>) {
    let Some(tool) = app.toolkit_page() else {
        return;
    };
    let l = app.layout;
    let p = &*app.palette;
    let right = if l.controls.w > 0.0 {
        l.controls.x - TAB_GAP
    } else {
        l.top_bar.right() - 8.0
    };
    let rect = Rect::new(
        (right - TOOL_IDENTITY_RESERVE).max(l.top_bar.x),
        l.top_bar.y,
        TOOL_IDENTITY_RESERVE.min(l.top_bar.w),
        l.top_bar.h,
    );
    if rect.w <= 24.0 {
        return;
    }
    let clip = rect;
    let show_popout = !app.toolkit.standalone;
    let button_w = if show_popout { 24.0 } else { 0.0 };
    let mut text_right = rect.right() - 4.0;
    if show_popout {
        let button = Rect::new(
            rect.right() - button_w - 4.0,
            rect.y + (rect.h - 24.0) / 2.0,
            button_w,
            24.0,
        );
        let hovered = app.pointer.hover == Hover::Toolkit(ToolkitHit::PopOutTool);
        if hovered {
            frame.rect_clipped(button, RADIUS_ROW, p.hover, clip);
        }
        let color = if hovered { p.text } else { p.text_muted };
        icons::external(
            frame,
            (button.x + button.w / 2.0, button.y + button.h / 2.0),
            color,
            clip,
        );
        let hit = button.intersect(clip);
        if hit.w > 0.0 && hit.h > 0.0 {
            app.hits.toolkit.push((hit, ToolkitHit::PopOutTool));
        }
        text_right = button.x - 4.0;
    }
    let english = winc_i18n::locale() == winc_i18n::Locale::EnUs;
    let label =
        winc_toolkit::catalog::find(tool.id()).map_or(tool.id(), |entry| entry.name.text(english));
    let icon_x = rect.x + 10.0;
    let text_x = icon_x + 18.0;
    let text_w = (text_right - text_x).max(0.0);
    let label = ellipsize(frame, label, app.fonts.ui_small, text_w);
    let color = p.text_muted;
    let icon = sidebar::tool_icon(tool);
    icon(frame, (icon_x, center(rect).1), color, clip);
    ui_text_small(frame, app, text_x, rect, &label, color, clip);
    let identity_w = (text_right - rect.x).max(0.0);
    if identity_w > 0.0 {
        app.hits.toolkit.push((
            Rect::new(rect.x, rect.y, identity_w, rect.h),
            ToolkitHit::ToolIdentity,
        ));
    }
}

/// 绘制工具页上的浮层（Base64 输出格式菜单、工具箱右键菜单），在窗格与分隔线之后绘制。
pub(in crate::view) fn draw_page_overlay(app: &mut App, frame: &mut Frame<'_>) {
    // JSON 输出视图（树形 / JSONPath）覆盖在输出窗格上，先于各类菜单绘制。
    if app.toolkit_page() == Some(ToolId::JsonFormatter) {
        match app.toolkit.json_view {
            JsonView::Tree => draw_json_tree(app, frame),
            JsonView::JsonPath => draw_json_query(app, frame),
            JsonView::Text => {}
        }
    }
    if app.toolkit_page() == Some(ToolId::TextCompare) && app.toolkit.compare_inline {
        compare::draw_compare_inline(app, frame);
    }
    if app.toolkit_page() == Some(ToolId::Base64Codec) {
        draw_base64_file_dropzone(app, frame);
        draw_base64_preview(app, frame);
    }
    if app.toolkit_page() == Some(ToolId::Base64Codec) && app.toolkit.mode_open {
        draw_mode_menu(app, frame);
    }
    if app.toolkit.menu.is_some() {
        draw_toolkit_menu(app, frame);
    }
    if app.toolkit_page() == Some(ToolId::JsonFormatter) && app.toolkit.json_precision_open {
        draw_precision_panel(app, frame);
    }
    if app.toolkit_page() == Some(ToolId::JsonFormatter) && app.toolkit.json_menu.is_some() {
        draw_json_menu(app, frame);
    }
    if app.toolkit_page() == Some(ToolId::JsonFormatter) && app.toolkit.json_history_open {
        draw_json_history(app, frame);
    }
    if app.toolkit_page() == Some(ToolId::JsonFormatter) && app.toolkit.json_tab_menu.is_some() {
        draw_json_tab_menu(app, frame);
    }
    if app.toolkit_page() == Some(ToolId::TextCompare) && app.toolkit.compare_tab_menu.is_some() {
        draw_compare_tab_menu(app, frame);
    }
    if app.toolkit_page() == Some(ToolId::Generic("markdown_editor"))
        && app.toolkit.markdown_tab_menu.is_some()
    {
        simple::draw_markdown_tab_menu(app, frame);
    }
    if app.toolkit_page() == Some(ToolId::Generic("markdown_editor"))
        && app.toolkit.markdown_outline
    {
        simple::draw_markdown_outline(app, frame);
    }
    if matches!(app.toolkit_page(), Some(ToolId::Generic(_))) && app.toolkit.sql_menu.is_some() {
        simple::draw_sql_menu(app, frame);
    }
    if app.toolkit_page() == Some(ToolId::Generic("regex_tester"))
        && app.toolkit.regex_panel.is_some()
    {
        simple::draw_regex_panel(app, frame);
    }
    if matches!(app.toolkit_page(), Some(ToolId::Generic(_)))
        && app.toolkit.simple_preview.is_some()
    {
        simple::draw_simple_preview(app, frame);
    }
    if app.toolkit.send_open {
        draw_send_menu(app, frame);
    }
}

/// 工具栏右键菜单的一项；固定文本编辑器只有「在新窗口打开」。
fn menu_labels(app: &App, tool: Option<ToolId>) -> Vec<(String, bool, ToolkitHit)> {
    let mut items = vec![(
        t!("tools-popout").to_owned(),
        true,
        ToolkitHit::MenuOpenWindow,
    )];
    let Some(tool) = tool else {
        return items;
    };
    let favorite = app.toolkit_is_favorite(tool);
    let favorites = app.toolkit_favorites();
    let index = favorites.iter().position(|item| *item == tool);
    if favorite {
        items.push((
            t!("tools-unfavorite").to_owned(),
            true,
            ToolkitHit::MenuFavorite,
        ));
    } else {
        items.push((
            t!("tools-favorite").to_owned(),
            true,
            ToolkitHit::MenuFavorite,
        ));
    }
    if let Some(index) = index {
        items.push((
            t!("tools-move-up").to_owned(),
            index > 0,
            ToolkitHit::MenuMoveUp,
        ));
        items.push((
            t!("tools-move-down").to_owned(),
            index + 1 < favorites.len(),
            ToolkitHit::MenuMoveDown,
        ));
    }
    items
}

/// 绘制工具箱侧栏右键菜单。
fn draw_toolkit_menu(app: &mut App, frame: &mut Frame<'_>) {
    let Some(menu) = app.toolkit.menu else {
        return;
    };
    let items = menu_labels(app, menu.tool);
    let item_h = 28.0;
    let pad = 4.0;
    let separator = 9.0;
    let widest = items
        .iter()
        .map(|(label, ..)| frame.measure(Font::ui(app.fonts.ui_small), label))
        .fold(0.0_f32, f32::max);
    let width = (widest + 28.0).max(148.0);
    let has_separator = items.len() > 1;
    let height =
        item_h * items.len() as f32 + pad * 2.0 + if has_separator { separator } else { 0.0 };
    let l = &app.layout;
    let x = menu.x.min(l.window.right() - width).max(0.0);
    let y = menu.y.min(l.window.bottom() - height).max(0.0);
    let rect = Rect::new(x, y, width, height);
    let clip = l.window;
    let p = &*app.palette;
    frame.rect_clipped(rect, RADIUS_ROW, p.sidebar_bg, clip);
    let border = Stroke::rounded_rect(rect, RADIUS_ROW);
    frame.stroke(&border, 1.0, p.border, clip);
    let mut row_y = rect.y + pad;
    for (index, (label, enabled, hit)) in items.iter().enumerate() {
        if index == 1 && has_separator {
            frame.rect(
                Rect::new(rect.x + 8.0, row_y + separator / 2.0, rect.w - 16.0, 1.0),
                p.border,
            );
            row_y += separator;
        }
        let row = Rect::new(rect.x + 3.0, row_y, rect.w - 6.0, item_h);
        row_y += item_h;
        let hovered = *enabled && app.pointer.hover == Hover::Toolkit(*hit);
        if hovered {
            frame.rect_clipped(row, RADIUS_ROW - 2.0, p.hover, clip);
        }
        let color = if !*enabled {
            p.text_dim
        } else if hovered {
            p.text
        } else {
            p.text_muted
        };
        let label_row = Rect::new(row.x, row.y, row.w, row.h);
        ui_text_small(frame, app, row.x + 9.0, label_row, label, color, clip);
        if *enabled {
            let hit_rect = row.intersect(clip);
            if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
                app.hits.toolkit_overlay.push((hit_rect, *hit));
            }
        }
    }
    // 最后登记整窗的关闭区域：菜单项先命中，其余位置的点击关闭菜单。
    app.hits
        .toolkit_overlay
        .push((l.window, ToolkitHit::MenuDismiss));
}

/// 返回工具页顶栏可用的右边界（逻辑像素）：避开右上角的窗口控制按钮与当前工具标识。
pub(super) fn toolbar_right(app: &App) -> f32 {
    let l = &app.layout;
    let base = if l.controls.w > 0.0 {
        l.controls.x - TAB_GAP
    } else {
        l.top_bar.right() - 8.0
    };
    if app.toolkit_page().is_some() {
        base - TOOL_IDENTITY_RESERVE
    } else {
        base
    }
}
/// 在头部行右端排开一组动作按钮，放不下时从标题右侧依次排开并裁掉超出部分。
pub(super) fn draw_header_actions_right(
    app: &mut App,
    frame: &mut Frame<'_>,
    rect: Rect,
    actions: &[HeaderAction],
) {
    let y = rect.y + (rect.h - 1.0 - HEADER_ACTION_H) / 2.0;
    let widths: Vec<f32> = actions
        .iter()
        .map(|action| header_action_width(app, frame, &action.label, action.chevron))
        .collect();
    let gaps = HEADER_ACTION_GAP * actions.len().saturating_sub(1) as f32;
    let total: f32 = widths.iter().sum::<f32>() + gaps;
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

/// 绘制工具页头部行的底色与底部细线。
pub(super) fn draw_chrome_strip(app: &App, frame: &mut Frame<'_>, strip: Rect) {
    let p = &*app.palette;
    frame.rect(strip, p.editor_bg);
    frame.rect(
        Rect::new(strip.x, strip.bottom() - 1.0, strip.w, 1.0),
        p.border,
    );
}

/// 在头部行左端绘制标题。
pub(super) fn draw_header_title(app: &mut App, frame: &mut Frame<'_>, rect: Rect, title: &str) {
    let p = &*app.palette;
    ui_text_small(frame, app, rect.x + 12.0, rect, title, p.text, rect);
}

/// 返回输入 / 输出两半的中间位置（窗格分隔线所在处）。
pub(super) fn pane_mid(app: &App) -> f32 {
    let l = app.layout;
    app.panes
        .rects
        .first()
        .map_or(l.top_bar.x + l.top_bar.w / 2.0, |r| r.whole.right())
}

/// 返回分段控件中每段的宽度与总宽度。
pub(super) fn segment_metrics(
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
pub(super) fn draw_segments_at(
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
pub(super) fn switch_option_width(app: &App, frame: &mut Frame<'_>, label: &str) -> f32 {
    frame.measure(Font::ui(app.fonts.ui_small), label) + 8.0 + SETTINGS_SWITCH_W
}

/// 绘制一个开关项（标签 + 右端开关），整项可点击，返回宽度。
pub(super) fn draw_switch_option(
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
pub(super) fn dropdown_width(app: &App, frame: &mut Frame<'_>, label: &str) -> f32 {
    10.0 + frame.measure(Font::ui(app.fonts.ui_small), label) + 16.0
}

/// 绘制一个带展开状态的下拉按钮（当前值与向下箭头）。
pub(super) fn draw_dropdown_state(
    app: &mut App,
    frame: &mut Frame<'_>,
    rect: Rect,
    label: &str,
    open: bool,
    hit: ToolkitHit,
    clip: Rect,
) {
    let p = &*app.palette;
    let hovered = app.pointer.hover == Hover::Toolkit(hit);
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
pub(super) type HeaderIcon = fn(&mut Frame<'_>, (f32, f32), Color, Rect);

/// 工具页头部里一个动作按钮。
pub(super) struct HeaderAction {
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
    pub(super) fn new(label: &str, icon: HeaderIcon, hit: Option<ToolkitHit>) -> Self {
        Self {
            label: label.to_owned(),
            icon,
            hit,
            chevron: false,
            danger: false,
        }
    }

    /// 一个带下拉箭头的动作按钮。
    pub(super) fn with_chevron(label: &str, icon: HeaderIcon, hit: Option<ToolkitHit>) -> Self {
        Self {
            chevron: true,
            ..Self::new(label, icon, hit)
        }
    }
}

/// 头部动作按钮的高度（逻辑像素），与 qraft 的工具栏按钮相同。
pub(super) const HEADER_ACTION_H: f32 = 26.0;
/// 动作按钮左右内边距（逻辑像素）。
pub(super) const HEADER_ACTION_PAD: f32 = 4.0;
/// 头部图标的边长（逻辑像素）。
pub(super) const HEADER_ICON: f32 = 14.0;
/// 图标与文字之间的间隔（逻辑像素）。
pub(super) const HEADER_ICON_GAP: f32 = 4.0;
/// 相邻动作按钮之间的间隔（逻辑像素）。
pub(super) const HEADER_ACTION_GAP: f32 = 2.0;
/// 视图切换控件的高度（逻辑像素）。
pub(super) const VIEW_TOGGLE_H: f32 = 22.0;
/// 视图切换每段左右的内边距（逻辑像素）。
pub(super) const VIEW_TOGGLE_PAD: f32 = 8.0;

/// 返回动作按钮的宽度：两侧留白、图标、图标与文字的间隔、文字，以及下拉箭头。
pub(super) fn header_action_width(
    app: &App,
    frame: &mut Frame<'_>,
    label: &str,
    chevron: bool,
) -> f32 {
    if label.is_empty() {
        return HEADER_ACTION_PAD * 2.0 + HEADER_ICON;
    }
    let text = frame.measure(Font::ui(app.fonts.ui_small), label);
    let arrow = if chevron { 2.0 + 6.0 } else { 0.0 };
    HEADER_ACTION_PAD * 2.0 + HEADER_ICON + HEADER_ICON_GAP + text + arrow
}

/// 绘制一个头部动作按钮，登记点击区域。
pub(super) fn draw_header_action(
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
    if action.label.is_empty() {
        let icon_at = (rect.x + rect.w / 2.0, cy);
        (action.icon)(frame, icon_at, color, clip);
    } else {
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
    }
    if let Some(hit) = action.hit {
        let hit_rect = rect.intersect(clip);
        if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
            app.hits.toolkit.push((hit_rect, hit));
        }
    }
}

/// 绘制一个顶栏工具菜单按钮（文字 + 下拉箭头），登记命中并返回。
pub(in crate::view) fn draw_tool_menu_button(
    app: &mut App,
    frame: &mut Frame<'_>,
    rect: Rect,
    label: &str,
    kind: crate::app::ToolMenuKind,
    hit: ToolkitHit,
    clip: Rect,
) {
    let p = &*app.palette;
    let open = app.overlays.menu_button == Some(crate::app::MenuButton::ToolMenu(kind));
    let hovered = app.pointer.hover == Hover::Toolkit(hit);
    if hovered || open {
        frame.rect_clipped(rect, RADIUS_ROW, p.hover, clip);
    }
    let color = if hovered || open {
        p.text
    } else {
        p.text_muted
    };
    let size = app.fonts.ui_small;
    let text_w = frame.measure(Font::ui(size), label);
    let arrow = 6.0;
    let total = text_w + 4.0 + arrow;
    let x = rect.x + ((rect.w - total) / 2.0).max(3.0);
    ui_text_small(frame, app, x, rect, label, color, clip);
    icons::chevron(
        frame,
        (x + text_w + 4.0 + arrow / 2.0, center(rect).1),
        arrow,
        icons::Direction::Down,
        color,
        clip,
    );
    let hit_rect = rect.intersect(clip);
    if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
        app.hits.toolkit.push((hit_rect, hit));
    }
}

/// 绘制文本编辑器顶栏的「文件」「视图」菜单按钮。
pub(in crate::view) fn draw_editor_menus(app: &mut App, frame: &mut Frame<'_>) {
    let area = app.layout.tool_menus;
    if area.w <= 0.0 || area.h <= 0.0 {
        return;
    }
    let clip = app.layout.top_bar;
    let height = 24.0;
    let y = area.y + (area.h - height) / 2.0;
    let file = Rect::new(area.x, y, crate::app::toolkit::TOOL_MENU_W, height);
    draw_tool_menu_button(
        app,
        frame,
        file,
        t!("menu-file"),
        crate::app::ToolMenuKind::EditorFile,
        ToolkitHit::EditorFileMenu,
        clip,
    );
    let view = Rect::new(
        file.right() + 2.0,
        y,
        crate::app::toolkit::TOOL_MENU_W,
        height,
    );
    draw_tool_menu_button(
        app,
        frame,
        view,
        t!("menu-view"),
        crate::app::ToolMenuKind::EditorView,
        ToolkitHit::EditorViewMenu,
        clip,
    );
}
