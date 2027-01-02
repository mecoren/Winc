//! 开发者工具箱：JSON 格式化器的标签栏、输入输出头部、树形视图、JSONPath 查询与「发送到」菜单。

use winc_theme::{RADIUS_ROW, TAB_HEIGHT, TAB_INSET, TAB_WIDTH_MIN};
use winc_toolkit::json_query::QueryEngine;
use winc_toolkit::json_repair::JsonErrorKind;
use winc_toolkit::json_tree::{self, InferredKind, TreeKind, TreeRow};
use winc_toolkit::{ToolId, json};

use super::*;
use crate::app::Focus;
use crate::app::toolkit::{JsonMenu, JsonView, SendTarget, TOOL_HEADER_H, ToolkitHit};
use crate::view::workspace::top_bar::{draw_tab_close, draw_tab_fill, tab_close};

/// JSON 文档 Tab 的最大宽度（逻辑像素）。
const DOC_TAB_MAX_W: f32 = 208.0;
/// Tab 栏「+」新建按钮的宽度（逻辑像素）。
const DOC_ADD_W: f32 = 28.0;

/// 绘制 JSON 格式化器顶部的文档 Tab 栏与缩进选项：每个文档一个可切换 Tab（固定文档排在前面），
/// 右侧是「+」新建按钮与缩进选择；没有文档时只显示「+」。
pub(super) fn draw_tool_tabs(app: &mut App, frame: &mut Frame<'_>) {
    let l = app.layout;
    let right = toolbar_right(app);
    let clip = Rect::new(
        l.top_bar.x,
        l.top_bar.y,
        (right - l.top_bar.x).max(0.0),
        l.top_bar.h,
    );
    let indent = app.json_resolved_indent();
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
            t!("tools-indent-eight"),
            indent == json::Indent::Eight,
            ToolkitHit::Indent(json::Indent::Eight),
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
    let follow_label = t!("tools-indent-follow");
    let has_override = app
        .json_active_doc()
        .is_some_and(|doc| doc.indent_override.is_some());
    let follow_w = if has_override {
        frame.measure(Font::ui(app.fonts.ui_small), follow_label) + 14.0
    } else {
        0.0
    };
    let follow_gap = if has_override { 6.0 } else { 0.0 };
    let indent_w = label_w + 8.0 + follow_w + follow_gap + segment_w;
    let left = (l.top_bar.x + TAB_INSET).max(l.sidebar_button.right() + TAB_GAP);
    let show_indent = right - 8.0 - indent_w - DOC_ADD_W - 8.0 >= left + DOC_ADD_W;
    let plus = Rect::new(
        if show_indent {
            right - 8.0 - indent_w - 8.0 - DOC_ADD_W
        } else {
            right - 8.0 - DOC_ADD_W
        },
        l.top_bar.y,
        DOC_ADD_W,
        l.top_bar.h,
    );
    let tabs_clip = Rect::new(
        left,
        l.top_bar.y,
        (plus.x - 4.0 - left).max(0.0),
        l.top_bar.h,
    );
    let active_index = app.json_active_index();
    let tabs: Vec<(usize, String, bool)> = app
        .json_sorted_doc_indices()
        .into_iter()
        .filter_map(|index| {
            app.toolkit
                .json_docs
                .get(index)
                .map(|doc| (index, doc.title.clone(), doc.pinned))
        })
        .collect();
    let y = l.top_bar.y + (l.top_bar.h - TAB_HEIGHT) / 2.0;
    let mut x = left;
    for (index, title, pinned) in tabs {
        let ui_font = Font::ui(app.fonts.ui);
        let text_w = frame.measure(ui_font, &title).min(DOC_TAB_MAX_W - 80.0);
        let width = (10.0 + 14.0 + 6.0 + text_w + 6.0 + 22.0).clamp(TAB_WIDTH_MIN, DOC_TAB_MAX_W);
        if x >= tabs_clip.right() {
            break;
        }
        let tab = Rect::new(x, y, width, TAB_HEIGHT);
        let tab_clip = Rect::new(tab.x, tab.y, tab.w.min(tabs_clip.right() - tab.x), tab.h);
        let active = active_index == Some(index);
        let tab_hit = ToolkitHit::JsonDocTab(index);
        let close_hit = ToolkitHit::JsonDocClose(index);
        let tab_hovered = app.pointer.hover == Hover::Toolkit(tab_hit);
        let close = tab_close(tab);
        let close_hovered = app.pointer.hover == Hover::Toolkit(close_hit);
        let palette = std::sync::Arc::clone(&app.palette);
        let p = &*palette;
        draw_tab_fill(frame, p, tab, active, tab_hovered, tab_clip);
        let cy = center(tab).1;
        let icon_x = tab.x + 10.0 + 7.0;
        if pinned {
            icons::pin(frame, (icon_x, cy), p.accent, tab_clip);
        } else {
            icons::braces(
                frame,
                (icon_x, cy),
                if active { p.text } else { p.text_muted },
                tab_clip,
            );
        }
        let text_x = tab.x + 10.0 + 14.0 + 6.0;
        let room = (close.x - text_x - 4.0).max(0.0);
        let renaming = app
            .toolkit
            .json_tab_rename
            .as_ref()
            .is_some_and(|(rename_index, _)| *rename_index == index);
        if renaming {
            if let Some((_, mut field)) = app.toolkit.json_tab_rename.take() {
                let area = Rect::new(text_x, tab.y, room, tab.h);
                let caret = draw_bar_field(app, frame, area, &mut field, "", true);
                app.toolkit.json_tab_rename = Some((index, field));
                if let Some(caret) = caret {
                    app.ime.cursor = Some(caret);
                }
            }
        } else {
            let text = ellipsize(frame, &title, app.fonts.ui, room);
            let color = if active || tab_hovered {
                p.text
            } else {
                p.text_muted
            };
            ui_text(
                frame,
                app,
                text_x,
                Rect::new(text_x, tab.y, width, tab.h),
                &text,
                color,
                tab_clip,
            );
        }
        draw_tab_close(frame, p, close, close_hovered, tab_clip);
        // 关闭按钮先登记，命中时优先于整个标签。
        let close_rect = close.intersect(tab_clip);
        if close_rect.w > 0.0 && close_rect.h > 0.0 {
            app.hits.toolkit.push((close_rect, close_hit));
        }
        let tab_rect =
            Rect::new(tab.x, tab.y, (close.x - tab.x).max(0.0), tab.h).intersect(tab_clip);
        if tab_rect.w > 0.0 && tab_rect.h > 0.0 {
            app.hits.toolkit.push((tab_rect, tab_hit));
        }
        x += width + 2.0;
    }
    // 固定的「+」新建按钮在 Tab 区之外，Tab 溢出时仍可见。
    let plus_hovered = app.pointer.hover == Hover::Toolkit(ToolkitHit::JsonDocNew);
    {
        let p = &*app.palette;
        if plus_hovered {
            frame.rect_clipped(plus, RADIUS_ROW, p.hover, clip);
        }
        icons::plus(
            frame,
            center(plus),
            6.5,
            if plus_hovered { p.text } else { p.text_muted },
            clip,
        );
    }
    app.hits.toolkit.push((plus, ToolkitHit::JsonDocNew));

    if show_indent {
        let start = right - 8.0 - indent_w;
        let row = Rect::new(start, l.top_bar.y, label_w, l.top_bar.h);
        {
            let p = &*app.palette;
            ui_text_small(frame, app, start, row, label, p.text_muted, clip);
        }
        let mut segments_x = start + label_w + 8.0;
        if has_override {
            let follow = Rect::new(
                segments_x,
                l.top_bar.y + (l.top_bar.h - SEGMENT_H) / 2.0,
                follow_w,
                SEGMENT_H,
            );
            let hovered = app.pointer.hover == Hover::Toolkit(ToolkitHit::IndentFollow);
            let palette = std::sync::Arc::clone(&app.palette);
            let p = &*palette;
            if hovered {
                frame.rect_clipped(follow, RADIUS_ROW, p.hover, clip);
            }
            let text_w = frame.measure(Font::ui(app.fonts.ui_small), follow_label);
            ui_text_small(
                frame,
                app,
                follow.x + (follow.w - text_w) / 2.0,
                follow,
                follow_label,
                if hovered { p.text } else { p.text_dim },
                clip,
            );
            app.hits.toolkit.push((follow, ToolkitHit::IndentFollow));
            segments_x += follow_w + follow_gap;
        }
        draw_segments_at(
            app,
            frame,
            segments_x,
            l.top_bar.y + (l.top_bar.h - SEGMENT_H) / 2.0,
            &options,
            clip,
        );
    }
}

/// 绘制 JSON 格式化器的工具页头部：输入、输出两栏各自的标题、动作与统计。
///
/// 头部位于工具标签栏之下、两个窗格的编辑区之上；左半是输入栏，右半是输出栏。
pub(super) fn draw_json_header(app: &mut App, frame: &mut Frame<'_>) {
    let l = app.layout;
    let strip = Rect::new(l.top_bar.x, l.top_bar.bottom(), l.top_bar.w, TOOL_HEADER_H);
    let mid = pane_mid(app);
    let left = Rect::new(strip.x, strip.y, (mid - strip.x).max(0.0), strip.h);
    let right = Rect::new(mid, strip.y, (strip.right() - mid).max(0.0), strip.h);
    draw_chrome_strip(app, frame, strip);
    draw_json_input_header(app, frame, left);
    draw_json_output_header(app, frame, right);
    draw_json_banners(app, frame, strip.bottom(), mid);
}

/// 绘制输入、输出两侧的报告条：左侧修复 / 展开报告，右侧大数字精度警示。
fn draw_json_banners(app: &mut App, frame: &mut Frame<'_>, y: f32, mid: f32) {
    let height = app.toolkit_banner_h();
    app.toolkit.json_precision_anchor = None;
    if height <= 0.0 {
        return;
    }
    let l = &app.layout;
    let strip = Rect::new(l.top_bar.x, y, l.top_bar.w, height);
    let left = Rect::new(strip.x, strip.y, (mid - strip.x).max(0.0), strip.h);
    let right = Rect::new(mid, strip.y, (strip.right() - mid).max(0.0), strip.h);
    {
        let p = &*app.palette;
        frame.rect(strip, p.editor_bg);
        frame.rect(
            Rect::new(strip.x, strip.bottom() - 1.0, strip.w, 1.0),
            p.border,
        );
        frame.rect(Rect::new(mid, strip.y, 1.0, strip.h), p.border);
    }
    if let Some(text) = app.toolkit.json_repair_report.clone() {
        draw_banner(
            app,
            frame,
            left,
            &text,
            icons::wrench,
            app.palette.text_muted,
            ToolkitHit::RepairReportClose,
        );
    } else if app.json_clipboard_candidate().is_some() {
        draw_json_clipboard_banner(app, frame, left);
    }
    if !app.toolkit.json_precision.is_empty() {
        let count = app.toolkit.json_precision.len() as u64;
        let sample = app.toolkit.json_precision[0].raw.clone();
        let text = t!(
            "tools-json-precision-warning",
            count = count,
            sample = sample
        );
        app.toolkit.json_precision_anchor = Some(right);
        draw_precision_banner(app, frame, right, &text);
    }
}

/// 绘制精度警示条：点击正文展开/收起完整问题列表，右侧关闭按钮清空警示。
fn draw_precision_banner(app: &mut App, frame: &mut Frame<'_>, rect: Rect, text: &str) {
    if rect.w <= 0.0 {
        return;
    }
    let palette = std::sync::Arc::clone(&app.palette);
    let p = &*palette;
    let warning = p.warning;
    frame.rect(rect, warning.alpha(0.08));
    let cy = rect.y + rect.h / 2.0;
    icons::warning(frame, (rect.x + 14.0, cy), warning, rect);
    let close_rect = Rect::new(rect.right() - 22.0, rect.y, 22.0, rect.h);
    let room = (close_rect.x - 6.0 - (rect.x + 26.0)).max(0.0);
    let shown = ellipsize(frame, text, app.fonts.ui_small, room);
    ui_text_small(frame, app, rect.x + 26.0, rect, &shown, p.text_muted, rect);
    let close_hovered = app.pointer.hover == Hover::Toolkit(ToolkitHit::PrecisionClose);
    if close_hovered {
        frame.rect_clipped(close_rect.inset(2.0, 3.0), RADIUS_ROW, p.hover, rect);
    }
    icons::close(
        frame,
        center(close_rect),
        5.5,
        if close_hovered { p.text } else { p.text_muted },
        rect,
    );
    // 关闭按钮先登记，命中时优先于整条警示正文。
    app.hits
        .toolkit
        .push((close_rect, ToolkitHit::PrecisionClose));
    let body = Rect::new(rect.x, rect.y, (rect.w - 22.0).max(0.0), rect.h);
    if body.w > 0.0 {
        app.hits.toolkit.push((body, ToolkitHit::PrecisionDetails));
    }
}

/// 绘制精度问题完整列表（最多 20 条，格式与 qraft 的提示一致：`L行:C列 原文`）。
pub(super) fn draw_precision_panel(app: &mut App, frame: &mut Frame<'_>) {
    if !app.toolkit.json_precision_open || app.toolkit.json_precision.is_empty() {
        return;
    }
    let Some(anchor) = app.toolkit.json_precision_anchor else {
        return;
    };
    let lines: Vec<String> = app
        .toolkit
        .json_precision
        .iter()
        .take(20)
        .map(|issue| format!("L{}:C{} {}", issue.line, issue.column, issue.raw))
        .collect();
    let line_h = 18.0_f32;
    let window = app.layout.window;
    let width = (anchor.w - 16.0)
        .max(160.0)
        .min((window.w - 16.0).max(160.0));
    let x = (anchor.x + 8.0).clamp(
        window.x + 8.0,
        (window.right() - width - 8.0).max(window.x + 8.0),
    );
    let top = anchor.bottom() + 2.0;
    let max_h = (app.layout.status.y - top - 8.0).max(40.0);
    let height = (lines.len() as f32 * line_h + 12.0).min(max_h);
    let rect = Rect::new(x, top, width, height);
    let palette = std::sync::Arc::clone(&app.palette);
    let p = &*palette;
    frame.rect_clipped(rect, RADIUS_ROW, p.sidebar_bg, window);
    let border = Stroke::rounded_rect(rect, RADIUS_ROW);
    frame.stroke(&border, 1.0, p.border, window);
    for (index, line) in lines.iter().enumerate() {
        let y = rect.y + 6.0 + index as f32 * line_h;
        if y + line_h > rect.bottom() - 2.0 {
            break;
        }
        let row = Rect::new(rect.x + 10.0, y, (rect.w - 20.0).max(1.0), line_h);
        let shown = ellipsize(frame, line, app.fonts.ui_small, row.w);
        ui_text_small(frame, app, row.x, row, &shown, p.text_muted, window);
    }
    app.hits
        .toolkit_overlay
        .push((rect, ToolkitHit::PrecisionPanelBlock));
}

/// 绘制 JSON 剪贴板填充确认条：提示 + “填入”按钮 + 忽略按钮。
fn draw_json_clipboard_banner(app: &mut App, frame: &mut Frame<'_>, rect: Rect) {
    if rect.w <= 0.0 {
        return;
    }
    let ok = t!("tools-json-clipboard-fill-ok");
    let ok_w = frame.measure(Font::ui(app.fonts.ui_small), ok) + 16.0;
    let close_w = 22.0;
    let ok_rect = Rect::new(rect.right() - close_w - ok_w - 4.0, rect.y, ok_w, rect.h);
    let close_rect = Rect::new(rect.right() - close_w, rect.y, close_w, rect.h);
    let room = (ok_rect.x - 6.0 - (rect.x + 26.0)).max(0.0);
    let text = ellipsize(
        frame,
        t!("tools-json-clipboard-fill"),
        app.fonts.ui_small,
        room,
    );
    let ok_hovered = app.pointer.hover == Hover::Toolkit(ToolkitHit::JsonClipboardFill);
    let close_hovered = app.pointer.hover == Hover::Toolkit(ToolkitHit::JsonClipboardDismiss);
    {
        let p = &*app.palette;
        frame.rect(rect, p.accent.alpha(0.06));
        let cy = rect.y + rect.h / 2.0;
        icons::copy(frame, (rect.x + 14.0, cy), p.accent, rect);
        ui_text_small(frame, app, rect.x + 26.0, rect, &text, p.text_muted, rect);
        if ok_hovered {
            frame.rect_clipped(ok_rect, RADIUS_ROW, p.hover, rect);
        }
        let ok_text_w = frame.measure(Font::ui(app.fonts.ui_small), ok);
        ui_text_small(
            frame,
            app,
            ok_rect.x + (ok_rect.w - ok_text_w) / 2.0,
            ok_rect,
            ok,
            p.accent,
            rect,
        );
        if close_hovered {
            frame.rect_clipped(close_rect.inset(2.0, 3.0), RADIUS_ROW, p.hover, rect);
        }
        icons::close(
            frame,
            center(close_rect),
            5.5,
            if close_hovered { p.text } else { p.text_muted },
            rect,
        );
    }
    app.hits
        .toolkit
        .push((ok_rect, ToolkitHit::JsonClipboardFill));
    app.hits
        .toolkit
        .push((close_rect, ToolkitHit::JsonClipboardDismiss));
}

/// 绘制一条带图标与关闭按钮的报告条。
fn draw_banner(
    app: &mut App,
    frame: &mut Frame<'_>,
    rect: Rect,
    text: &str,
    icon: HeaderIcon,
    color: Color,
    close: ToolkitHit,
) {
    if rect.w <= 0.0 {
        return;
    }
    let cy = rect.y + rect.h / 2.0;
    icon(frame, (rect.x + 14.0, cy), color, rect);
    let close_rect = Rect::new(rect.right() - 22.0, rect.y, 22.0, rect.h);
    let room = (close_rect.x - 6.0 - (rect.x + 26.0)).max(0.0);
    let shown = ellipsize(frame, text, app.fonts.ui_small, room);
    {
        let p = &*app.palette;
        ui_text_small(frame, app, rect.x + 26.0, rect, &shown, p.text_muted, rect);
    }
    let hovered = app.pointer.hover == Hover::Toolkit(close);
    {
        let p = &*app.palette;
        if hovered {
            frame.rect_clipped(close_rect.inset(2.0, 3.0), RADIUS_ROW, p.hover, rect);
        }
        icons::close(
            frame,
            center(close_rect),
            5.5,
            if hovered { p.text } else { p.text_muted },
            rect,
        );
    }
    app.hits.toolkit.push((close_rect, close));
}

/// 绘制输入栏头部：标题「输入」、格式提示与右对齐的动作按钮。
fn draw_json_input_header(app: &mut App, frame: &mut Frame<'_>, rect: Rect) {
    let title_end = {
        let p = &*app.palette;
        ui_text_small(
            frame,
            app,
            rect.x + 12.0,
            rect,
            t!("tools-input"),
            p.text,
            rect,
        )
    };
    let mut actions = json_input_actions(app);
    let y = rect.y + (rect.h - 1.0 - HEADER_ACTION_H) / 2.0;
    let available = ((rect.right() - 6.0) - (rect.x + 40.0)).max(0.0);
    let full_w: f32 = actions
        .iter()
        .map(|action| header_action_width(app, frame, &action.label, action.chevron))
        .sum::<f32>()
        + HEADER_ACTION_GAP * actions.len().saturating_sub(1) as f32;
    // 工具栏放不下时，把除格式化 / 错误定位 / 历史以外的按钮收成纯图标（保留顺序与点击区域），
    // 避免较窄窗口下尾部的「历史」被完全裁掉。
    if full_w > available {
        for action in &mut actions {
            let keep_label = matches!(
                action.hit,
                Some(ToolkitHit::Format | ToolkitHit::ErrorChip | ToolkitHit::History)
            );
            if !keep_label {
                action.label.clear();
                action.chevron = false;
            }
        }
    }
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
    if let Some(hint) = app.toolkit.json_format_hint.clone() {
        let start = title_end + 10.0;
        let room = (x - 8.0 - start).max(0.0);
        if room > 48.0 {
            let shown = ellipsize(frame, &hint, app.fonts.ui_small, room);
            let p = &*app.palette;
            ui_text_small(
                frame,
                app,
                start,
                Rect::new(start, rect.y, room, rect.h),
                &shown,
                p.text_muted,
                rect,
            );
        }
    }
    for (action, w) in actions.iter().zip(widths) {
        if x >= rect.right() {
            break;
        }
        let button = Rect::new(x, y, w, HEADER_ACTION_H);
        x += w + HEADER_ACTION_GAP;
        draw_header_action(app, frame, button, action, rect);
    }
}

/// 返回输入栏的动作按钮，顺序与 qraft 的工具栏一致：打开文件、格式化、修复、错误定位、
/// 压缩、转义 / 去除转义、转义提示、展开嵌套、排序、转换、时间戳、历史。
fn json_input_actions(app: &App) -> Vec<HeaderAction> {
    let mut actions = vec![
        HeaderAction::new(
            t!("cmd-open-file"),
            icons::open_file,
            Some(ToolkitHit::OpenFile),
        ),
        HeaderAction::new(
            t!("tools-json-format"),
            icons::sparkle,
            Some(ToolkitHit::Format),
        ),
    ];
    actions.push(HeaderAction::new(
        t!("tools-json-repair"),
        icons::wrench,
        Some(ToolkitHit::Repair),
    ));
    if let Some(json::JsonError::Syntax { line, column }) = app.toolkit.json_report.error {
        let mut label = t!(
            "tools-json-error-chip",
            line = line as u64,
            column = column as u64,
        )
        .to_owned();
        if let Some(diagnostic) = app.toolkit.json_report.diagnostic {
            label.push_str(" · ");
            label.push_str(diagnostic_label(diagnostic));
        }
        actions.push(HeaderAction {
            label,
            icon: icons::warning,
            hit: Some(ToolkitHit::ErrorChip),
            chevron: false,
            danger: true,
        });
    }
    actions.push(HeaderAction::new(
        t!("tools-json-minify"),
        icon_minify,
        Some(ToolkitHit::Minify),
    ));
    actions.push(HeaderAction::new(
        t!("tools-json-escape"),
        icons::braces,
        Some(ToolkitHit::Escape),
    ));
    actions.push(HeaderAction::new(
        t!("tools-json-unescape"),
        icons::brackets,
        Some(ToolkitHit::Unescape),
    ));
    if app.toolkit.json_escaped_hint {
        actions.push(HeaderAction::new(
            t!("tools-json-escaped-hint"),
            icons::sparkle,
            Some(ToolkitHit::Unescape),
        ));
    }
    actions.push(HeaderAction::new(
        t!("tools-json-expand-nested"),
        icons::up_down,
        Some(ToolkitHit::ExpandNested),
    ));
    actions.push(HeaderAction::with_chevron(
        t!("tools-json-sort"),
        icons::up_down,
        Some(ToolkitHit::JsonMenuOpen(JsonMenu::Sort)),
    ));
    actions.push(HeaderAction::with_chevron(
        t!("tools-json-convert-to"),
        icons::file_code,
        Some(ToolkitHit::JsonMenuOpen(JsonMenu::Convert)),
    ));
    actions.push(HeaderAction::with_chevron(
        t!("tools-json-timestamp"),
        icons::refresh,
        Some(ToolkitHit::JsonMenuOpen(JsonMenu::Timestamp)),
    ));
    let history = t!("tools-json-history");
    let label = if app.toolkit.json_history.is_empty() {
        history.to_owned()
    } else {
        format!("{history} {}", app.toolkit.json_history.len().min(50))
    };
    actions.push(HeaderAction::new(
        &label,
        icons::history,
        Some(ToolkitHit::History),
    ));
    actions
}

/// 压缩按钮的图标：减号（调整到头部图标的边长）。
fn icon_minify(frame: &mut Frame<'_>, center: (f32, f32), color: Color, clip: Rect) {
    icons::minus(frame, center, 6.5, color, clip);
}

/// 返回 JSON 语法诊断类别的文案。
fn diagnostic_label(kind: JsonErrorKind) -> &'static str {
    match kind {
        JsonErrorKind::UnexpectedToken => t!("tools-json-diag-unexpected-token"),
        JsonErrorKind::MissingComma => t!("tools-json-diag-missing-comma"),
        JsonErrorKind::MissingColon => t!("tools-json-diag-missing-colon"),
        JsonErrorKind::TrailingComma => t!("tools-json-diag-trailing-comma"),
        JsonErrorKind::UnterminatedString => t!("tools-json-diag-unterminated-string"),
        JsonErrorKind::SingleQuotes => t!("tools-json-diag-single-quotes"),
        JsonErrorKind::UnquotedKey => t!("tools-json-diag-unquoted-key"),
        JsonErrorKind::UnbalancedBrackets => t!("tools-json-diag-unbalanced-brackets"),
        JsonErrorKind::UnclosedBrackets => t!("tools-json-diag-unclosed-brackets"),
        JsonErrorKind::DuplicateKey => t!("tools-json-diag-duplicate-key"),
        JsonErrorKind::BadEscape => t!("tools-json-diag-bad-escape"),
    }
}

/// 绘制输出栏头部：标题、统计文字、视图切换与右对齐的「复制」「发送到」。
fn draw_json_output_header(app: &mut App, frame: &mut Frame<'_>, rect: Rect) {
    let title = if app.toolkit.json_view == JsonView::JsonPath {
        t!("tools-json-jsonpath-title")
    } else {
        t!("tools-output")
    };
    {
        let p = &*app.palette;
        ui_text_small(frame, app, rect.x + 12.0, rect, title, p.text, rect);
    }
    let y = rect.y + (rect.h - 1.0 - HEADER_ACTION_H) / 2.0;
    let has_output = match app.toolkit.active {
        Some(ToolId::JsonFormatter) if app.toolkit.json_view == JsonView::JsonPath => {
            !app.toolkit.query_result.is_empty()
        }
        Some(tool) => !app.toolkit_output_text(tool).is_empty(),
        None => false,
    };
    let send = HeaderAction::new(
        t!("tools-send-to"),
        icons::send,
        has_output.then_some(ToolkitHit::SendMenu),
    );
    let copy = HeaderAction::new(t!("tools-copy-text"), icons::copy, Some(ToolkitHit::Copy));
    let send_w = header_action_width(app, frame, &send.label, false);
    let copy_w = header_action_width(app, frame, &copy.label, false);
    let toggle_w = view_toggle_width(app, frame);
    let is_query = app.toolkit.json_view == JsonView::JsonPath;
    let engine_options = query_engine_options(app);
    let (_, engine_w) = if is_query {
        segment_metrics(app, frame, &engine_options)
    } else {
        (0.0, 0.0)
    };
    let engine_gap = if is_query { HEADER_ACTION_GAP } else { 0.0 };
    let toggle_y = rect.y + (rect.h - 1.0 - VIEW_TOGGLE_H) / 2.0;
    let group_w =
        engine_w + engine_gap + toggle_w + HEADER_ACTION_GAP + copy_w + HEADER_ACTION_GAP + send_w;
    let stats = (!is_query).then(|| json_stats_text(app)).flatten();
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
    let mut next_x = group_x;
    if is_query {
        draw_segments_at(
            app,
            frame,
            next_x,
            rect.y + (rect.h - 1.0 - SEGMENT_H) / 2.0,
            &engine_options,
            rect,
        );
        next_x += engine_w + engine_gap;
    }
    let toggle_rect = Rect::new(next_x, toggle_y, toggle_w, VIEW_TOGGLE_H);
    let copy_rect = Rect::new(
        toggle_rect.right() + HEADER_ACTION_GAP,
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

/// 返回查询引擎分段控件的选项（`JSONPath` / `JMESPath`）。
fn query_engine_options(app: &App) -> [(&'static str, bool, ToolkitHit); 2] {
    [
        (
            t!("tools-json-jsonpath-engine-jsonpath"),
            app.toolkit.query_engine == QueryEngine::JsonPath,
            ToolkitHit::QueryEnginePick(QueryEngine::JsonPath),
        ),
        (
            t!("tools-json-jsonpath-engine-jmespath"),
            app.toolkit.query_engine == QueryEngine::JmesPath,
            ToolkitHit::QueryEnginePick(QueryEngine::JmesPath),
        ),
    ]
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

/// 返回视图切换的三项：文字、图标与对应的视图。
fn view_toggle_items() -> [(&'static str, HeaderIcon, JsonView); 3] {
    [
        (t!("tools-json-view-text"), icons::file_text, JsonView::Text),
        (t!("tools-json-view-tree"), icons::list_tree, JsonView::Tree),
        (
            t!("tools-json-view-jsonpath"),
            icons::brackets,
            JsonView::JsonPath,
        ),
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

/// 绘制输出视图切换：文本、树形、JSONPath，当前视图高亮并登记点击区域。
fn draw_view_toggle(app: &mut App, frame: &mut Frame<'_>, rect: Rect, clip: Rect) {
    let p = &*app.palette;
    frame.rect_clipped(rect, RADIUS_ROW, p.sidebar_bg, clip);
    let border = Stroke::rounded_rect(rect, RADIUS_ROW);
    frame.stroke(&border, 1.0, p.border, clip);
    let current = app.toolkit.json_view;
    let mut x = rect.x + 1.0;
    for (label, icon, view) in view_toggle_items() {
        let w = VIEW_TOGGLE_PAD * 2.0
            + HEADER_ICON
            + HEADER_ICON_GAP
            + frame.measure(Font::ui(app.fonts.ui_small), label);
        let item = Rect::new(x, rect.y + 1.0, w, rect.h - 2.0);
        x += w;
        let hit = ToolkitHit::JsonView(view);
        let selected = current == view;
        let hovered = app.pointer.hover == Hover::Toolkit(hit);
        if selected {
            frame.rect_clipped(item, RADIUS_ROW - 1.0, p.selected, clip);
        } else if hovered {
            frame.rect_clipped(item, RADIUS_ROW - 1.0, p.hover, clip);
        }
        let color = if selected || hovered {
            p.text
        } else {
            p.text_muted
        };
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
        let hit_rect = item.intersect(clip);
        if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
            app.hits.toolkit.push((hit_rect, hit));
        }
    }
}

/// 树形视图每一行的高度（逻辑像素）。
const TREE_ROW_H: f32 = 22.0;
/// 树形视图顶部工具栏的高度（逻辑像素）。
const TREE_TOOLBAR_H: f32 = 28.0;
/// 树形视图每一层的缩进（逻辑像素）。
const TREE_INDENT: f32 = 14.0;
/// `JSONPath` 查询条的高度（逻辑像素）。
const QUERY_BAR_H: f32 = 34.0;
/// `JSONPath` 表达式输入框的高度（逻辑像素）。
const QUERY_FIELD_H: f32 = 24.0;

/// 在覆盖区域的中央绘制一条提示文字。
fn draw_overlay_hint(app: &mut App, frame: &mut Frame<'_>, rect: Rect, text: &str) {
    let p = &*app.palette;
    let width = frame.measure(Font::ui(app.fonts.ui_small), text);
    let row = Rect::new(
        rect.x + (rect.w - width) / 2.0,
        rect.y + (rect.h - 20.0) / 2.0,
        width,
        20.0,
    );
    ui_text_small(frame, app, row.x, row, text, p.text_muted, rect);
}

/// 绘制 JSON 树形视图：顶部工具栏（展开全部 / 收起全部 / 容器计数）与可折叠的节点行。
pub(super) fn draw_json_tree(app: &mut App, frame: &mut Frame<'_>) {
    let Some(rect) = app.toolkit_json_output_rect() else {
        return;
    };
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    {
        let p = &*app.palette;
        frame.rect(rect, p.editor_bg);
    }
    let Some(tree) = app.toolkit.tree.take() else {
        let output = app.toolkit_output_text(ToolId::JsonFormatter);
        let message = if output.trim().is_empty() {
            t!("tools-json-tree-empty")
        } else {
            t!("tools-json-tree-invalid")
        };
        app.toolkit.tree_max_scroll = 0.0;
        draw_overlay_hint(app, frame, rect, message);
        return;
    };
    let bar = Rect::new(rect.x, rect.y, rect.w, TREE_TOOLBAR_H);
    let actions = [
        (
            t!("tools-json-tree-expand-all"),
            ToolkitHit::TreeExpandAll,
            !tree.all_paths.is_empty(),
        ),
        (
            t!("tools-json-tree-collapse-all"),
            ToolkitHit::TreeCollapseAll,
            !tree.all_paths.is_empty(),
        ),
    ];
    let mut x = rect.x + 8.0;
    let button_y = bar.y + (bar.h - 1.0 - HEADER_ACTION_H) / 2.0;
    {
        let p = &*app.palette;
        frame.rect(Rect::new(bar.x, bar.bottom() - 1.0, bar.w, 1.0), p.border);
        for (label, hit, enabled) in actions {
            let width = frame.measure(Font::ui(app.fonts.ui_small), label) + 16.0;
            let button = Rect::new(x, button_y, width, HEADER_ACTION_H);
            x += width + 4.0;
            let hovered = enabled && app.pointer.hover == Hover::Toolkit(hit);
            if hovered {
                frame.rect_clipped(button, RADIUS_ROW, p.hover, bar);
            }
            let color = if !enabled {
                p.text_dim
            } else if hovered {
                p.text
            } else {
                p.text_muted
            };
            ui_text_small(frame, app, button.x + 8.0, button, label, color, bar);
            if enabled {
                app.hits.toolkit.push((button, hit));
            }
        }
    }
    let count_label = if tree.primitive {
        t!("tools-json-tree-primitive").to_owned()
    } else {
        t!(
            "tools-json-tree-containers",
            count = tree.all_paths.len() as u64
        )
    };
    let count_w = frame.measure(Font::ui(app.fonts.ui_small), &count_label);
    if x + count_w + 8.0 <= bar.right() {
        let p = &*app.palette;
        ui_text_small(
            frame,
            app,
            bar.right() - 8.0 - count_w,
            bar,
            &count_label,
            p.text_muted,
            bar,
        );
    }
    let list = Rect::new(
        rect.x,
        bar.bottom(),
        rect.w,
        (rect.bottom() - bar.bottom()).max(0.0),
    );
    let content_h = tree.rows.len() as f32 * TREE_ROW_H + 8.0;
    let max_scroll = (content_h - list.h).max(0.0);
    app.toolkit.tree_max_scroll = max_scroll;
    let scroll = app.toolkit.tree_scroll.clamp(0.0, max_scroll);
    app.toolkit.tree_scroll = scroll;
    let code_size = app.fonts.code;
    let mut y = list.y + 4.0 - scroll;
    for (index, row) in tree.rows.iter().enumerate() {
        let row_rect = Rect::new(list.x, y, list.w, TREE_ROW_H);
        y += TREE_ROW_H;
        if row_rect.bottom() <= list.y || row_rect.y >= list.bottom() {
            continue;
        }
        draw_tree_row(app, frame, list, row_rect, index, row, code_size);
    }
    app.toolkit.tree = Some(tree);
}

/// 绘制树形视图中的一行：折叠箭头、键、按类型着色的值、推断标签与复制按钮。
fn draw_tree_row(
    app: &mut App,
    frame: &mut Frame<'_>,
    clip: Rect,
    row_rect: Rect,
    index: usize,
    row: &TreeRow,
    code_size: f32,
) {
    let row_clip = row_rect.intersect(clip);
    if row_clip.w <= 0.0 || row_clip.h <= 0.0 {
        return;
    }
    let p = &*app.palette;
    let cy = row_rect.y + row_rect.h / 2.0;
    let base_x = row_rect.x + 10.0 + row.depth as f32 * TREE_INDENT;
    if row.hidden > 0 {
        let label = t!("tools-json-tree-hidden", count = row.hidden as u64);
        let shown = ellipsize(
            frame,
            &label,
            app.fonts.ui_small,
            row_rect.w - (base_x - row_rect.x) - 16.0,
        );
        ui_text_small(
            frame,
            app,
            base_x + 12.0,
            row_rect,
            &shown,
            p.text_muted,
            row_clip,
        );
        return;
    }
    let hovered = match app.pointer.hover {
        Hover::Toolkit(
            ToolkitHit::TreeToggle(i)
            | ToolkitHit::TreeCopyPath(i)
            | ToolkitHit::TreeCopyValue(i)
            | ToolkitHit::TreeCopyInferred(i),
        ) => i == index,
        _ => false,
    };
    if hovered {
        frame.rect_clipped(row_rect, RADIUS_ROW - 2.0, p.hover, clip);
    }
    let key_x = base_x + 12.0;
    if row.expandable {
        icons::chevron(
            frame,
            (base_x + 4.0, cy),
            5.0,
            if row.expanded {
                icons::Direction::Down
            } else {
                icons::Direction::Right
            },
            p.text_muted,
            row_clip,
        );
    }
    let small = Font::ui(app.fonts.ui_small);
    let mono = Font::mono(code_size);
    let right = row_rect.right() - 6.0;
    let path_rect = Rect::new(right - 18.0, cy - 9.0, 18.0, 18.0);
    let value_rect = Rect::new(path_rect.x - 4.0 - 18.0, cy - 9.0, 18.0, 18.0);
    let content_right = value_rect.x - 6.0;
    let chip = row.inferred.as_ref().map(|tag| {
        let label = inferred_label(tag.kind);
        let swatch = if tag.kind == InferredKind::Color
            && json_tree::parse_inferred_color(&tag.value).is_some()
        {
            14.0
        } else {
            0.0
        };
        let width = 10.0 + swatch + frame.measure(small, label);
        (tag, label, swatch, width)
    });
    let chip_w = chip.as_ref().map_or(0.0, |(.., width)| width + 6.0);
    let key_room = (content_right - chip_w - key_x - 12.0).max(0.0);
    let key_shown = truncate_mono(frame, mono, &row.key, key_room);
    let key_w = frame.measure(mono, &key_shown);
    mono_label(
        frame,
        app,
        code_size,
        (key_x, row_rect),
        &key_shown,
        p.accent,
        row_clip,
    );
    let value_x = key_x + key_w + 6.0;
    let value_room = (content_right - chip_w - value_x).max(0.0);
    let mut value_end = value_x;
    if let Some(value) = &row.value {
        let color = match row.kind {
            TreeKind::String => p.syntax_string,
            TreeKind::Number => p.syntax_number,
            TreeKind::Bool => p.syntax_keyword,
            TreeKind::Null | TreeKind::Object | TreeKind::Array => p.text_muted,
        };
        let shown = truncate_mono(frame, mono, value, value_room);
        value_end = value_x + frame.measure(mono, &shown).min(value_room);
        let value_clip = Rect::new(value_x, row_rect.y, value_room, row_rect.h);
        mono_label(
            frame,
            app,
            code_size,
            (value_x, row_rect),
            &shown,
            color,
            value_clip,
        );
    }
    if let Some((tag, label, swatch, width)) = chip {
        let chip_rect = Rect::new(value_end + 6.0, cy - 8.0, width, 16.0);
        let chip_clip = chip_rect.intersect(row_clip);
        if chip_clip.w > 0.0 {
            frame.rect_clipped(chip_rect, 4.0, p.selected, chip_clip);
            let border = Stroke::rounded_rect(chip_rect, 4.0);
            frame.stroke(&border, 1.0, p.border, chip_clip);
            let mut text_x = chip_rect.x + 5.0;
            if swatch > 0.0
                && let Some((rgb, alpha)) = json_tree::parse_inferred_color(&tag.value)
            {
                let square = Rect::new(text_x, cy - 5.0, 10.0, 10.0);
                frame.rect_clipped(square, 2.0, Color::hex(rgb).alpha(alpha), chip_clip);
                text_x += swatch;
            }
            ui_text_small(
                frame,
                app,
                text_x,
                chip_rect,
                label,
                p.text_muted,
                chip_clip,
            );
            app.hits
                .toolkit
                .push((chip_clip, ToolkitHit::TreeCopyInferred(index)));
        }
    }
    draw_tree_icon_button(
        app,
        frame,
        value_rect,
        icons::copy,
        ToolkitHit::TreeCopyValue(index),
        row_clip,
    );
    draw_tree_icon_button(
        app,
        frame,
        path_rect,
        icons::braces,
        ToolkitHit::TreeCopyPath(index),
        row_clip,
    );
    // 整行可点击：可展开的节点折叠或展开，叶子行点击无操作但保留悬停高亮。
    app.hits
        .toolkit
        .push((row_clip, ToolkitHit::TreeToggle(index)));
}

/// 绘制树形视图行尾的图标按钮并登记点击区域。
fn draw_tree_icon_button(
    app: &mut App,
    frame: &mut Frame<'_>,
    rect: Rect,
    icon: HeaderIcon,
    hit: ToolkitHit,
    clip: Rect,
) {
    let p = &*app.palette;
    let hovered = app.pointer.hover == Hover::Toolkit(hit);
    if hovered {
        frame.rect_clipped(rect, RADIUS_ROW, p.hover, clip);
    }
    let color = if hovered { p.text } else { p.text_muted };
    icon(
        frame,
        (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0),
        color,
        clip,
    );
    let hit_rect = rect.intersect(clip);
    if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
        app.hits.toolkit.push((hit_rect, hit));
    }
}

/// 返回字符串叶子推断标签的显示文案。
fn inferred_label(kind: InferredKind) -> &'static str {
    match kind {
        InferredKind::Url => t!("tools-json-tree-inferred-url"),
        InferredKind::Color => t!("tools-json-tree-inferred-color"),
        InferredKind::Date => t!("tools-json-tree-inferred-date"),
    }
}

/// 按最大宽度截断等宽文本，超出时在末尾加省略号。
fn truncate_mono(frame: &mut Frame<'_>, font: Font, text: &str, max_w: f32) -> String {
    if max_w <= 0.0 {
        return String::new();
    }
    if frame.measure(font, text) <= max_w {
        return text.to_owned();
    }
    let ellipsis = "…";
    if frame.measure(font, ellipsis) > max_w {
        return String::new();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut candidate = out.clone();
        candidate.push(ch);
        let width = frame.measure(font, &format!("{candidate}{ellipsis}"));
        if width > max_w {
            break;
        }
        out = candidate;
    }
    out.push_str(ellipsis);
    out
}

/// 绘制 `JSONPath` 查询视图：表达式输入条（含引擎切换、运行、结果数）与结果文本。
pub(super) fn draw_json_query(app: &mut App, frame: &mut Frame<'_>) {
    let Some(rect) = app.toolkit_json_output_rect() else {
        return;
    };
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    {
        let p = &*app.palette;
        frame.rect(rect, p.editor_bg);
    }
    let bar = Rect::new(rect.x, rect.y, rect.w, QUERY_BAR_H);
    {
        let p = &*app.palette;
        frame.rect(Rect::new(bar.x, bar.bottom() - 1.0, bar.w, 1.0), p.border);
    }
    let field_rect = Rect::new(
        bar.x + 10.0,
        bar.y + (bar.h - 1.0 - QUERY_FIELD_H) / 2.0,
        (bar.w - 20.0).max(40.0),
        QUERY_FIELD_H,
    );
    let focused = app.focus == Focus::Toolkit;
    {
        let p = &*app.palette;
        frame.rect_clipped(field_rect, RADIUS_ROW, p.sidebar_bg, bar);
        let border = Stroke::rounded_rect(field_rect, RADIUS_ROW);
        frame.stroke(&border, 1.0, if focused { p.accent } else { p.border }, bar);
        icons::brackets(
            frame,
            (field_rect.x + 11.0, center(field_rect).1),
            p.text_muted,
            bar,
        );
    }
    let inner = Rect::new(
        field_rect.x + 22.0,
        field_rect.y,
        (field_rect.w - 30.0).max(0.0),
        field_rect.h,
    );
    let placeholder = if app.toolkit.query_engine == QueryEngine::JmesPath {
        "store.book[*].author"
    } else {
        "$.store.book[*].author"
    };
    let mut field = std::mem::take(&mut app.toolkit.query_field);
    let caret = draw_bar_field(app, frame, inner, &mut field, placeholder, focused);
    app.toolkit.query_field = field;
    if let Some(caret) = caret {
        app.ime.cursor = Some(caret);
    }

    let result = Rect::new(
        rect.x,
        bar.bottom(),
        rect.w,
        (rect.bottom() - bar.bottom()).max(0.0),
    );
    if !app.toolkit.query_ran || app.toolkit.query_result.trim().is_empty() {
        app.toolkit.query_max_scroll = 0.0;
        draw_overlay_hint(app, frame, result, t!("tools-json-jsonpath-empty"));
        return;
    }
    let text = app.toolkit.query_result.clone();
    let line_h = (app.fonts.code * 1.5).max(16.0);
    let lines: Vec<&str> = text.lines().collect();
    let content_h = lines.len() as f32 * line_h + 8.0;
    let max_scroll = (content_h - result.h).max(0.0);
    app.toolkit.query_max_scroll = max_scroll;
    let scroll = app.toolkit.query_scroll.clamp(0.0, max_scroll);
    app.toolkit.query_scroll = scroll;
    let mut y = result.y + 4.0 - scroll;
    let code_size = app.fonts.code;
    for line in lines {
        let row = Rect::new(result.x, y, result.w, line_h);
        y += line_h;
        if row.bottom() <= result.y || row.y >= result.bottom() {
            continue;
        }
        let p = &*app.palette;
        mono_label(
            frame,
            app,
            code_size,
            (result.x + 12.0, row),
            line,
            p.text,
            result,
        );
    }
}

/// 返回「发送到」菜单的条目：当前工具之外的工具与文本比较两侧、文本编辑器。
fn send_tool_label(id: &str) -> String {
    let english = winc_i18n::locale() == winc_i18n::Locale::EnUs;
    winc_toolkit::catalog::find(id).map_or_else(
        || id.to_owned(),
        |entry| entry.name.text(english).to_owned(),
    )
}

fn send_menu_items(app: &App) -> Vec<(String, SendTarget)> {
    let current = app.toolkit.active;
    let mut items = Vec::new();
    items.push((send_tool_label("text_editor"), SendTarget::Editor));
    if current != Some(ToolId::JsonFormatter) {
        items.push((send_tool_label("json_formatter"), SendTarget::JsonFormatter));
    }
    if current != Some(ToolId::Base64Codec) {
        items.push((send_tool_label("base64_codec"), SendTarget::Base64Codec));
    }
    if current != Some(ToolId::Generic("hash_calculator")) {
        items.push((
            send_tool_label("hash_calculator"),
            SendTarget::HashCalculator,
        ));
    }
    if current != Some(ToolId::Generic("json_minifier")) {
        items.push((send_tool_label("json_minifier"), SendTarget::TextMinifier));
    }
    let compare = send_tool_label("text_compare");
    items.push((
        format!("{compare} · {}", t!("tools-send-side-original")),
        SendTarget::CompareA,
    ));
    items.push((
        format!("{compare} · {}", t!("tools-send-side-modified")),
        SendTarget::CompareB,
    ));
    items
}

/// 绘制「发送到」下拉菜单：锚定在触发按钮下方，超出窗口时向上收。
pub(super) fn draw_send_menu(app: &mut App, frame: &mut Frame<'_>) {
    let items = send_menu_items(app);
    if items.is_empty() {
        return;
    }
    let item_h = 26.0;
    let pad = 4.0;
    let widest = items
        .iter()
        .map(|(label, _)| frame.measure(Font::ui(app.fonts.ui_small), label))
        .fold(0.0_f32, f32::max);
    let width = (widest + 24.0).max(170.0);
    let height = item_h * items.len() as f32 + pad * 2.0;
    let l = &app.layout;
    let anchor = app.toolkit.send_anchor.unwrap_or(Rect::new(
        l.top_bar.x + 200.0,
        l.top_bar.bottom(),
        0.0,
        0.0,
    ));
    let mut x = anchor.x.min(l.window.right() - width).max(0.0);
    if x < l.top_bar.x {
        x = l.top_bar.x;
    }
    let below = anchor.bottom() + 4.0;
    let y = if below + height <= l.window.bottom() {
        below
    } else {
        (anchor.y - height - 4.0).max(0.0)
    };
    let rect = Rect::new(x, y, width, height);
    let clip = l.window;
    let p = &*app.palette;
    frame.rect_clipped(rect, RADIUS_ROW, p.sidebar_bg, clip);
    let border = Stroke::rounded_rect(rect, RADIUS_ROW);
    frame.stroke(&border, 1.0, p.border, clip);
    for (index, (label, target)) in items.iter().enumerate() {
        let row = Rect::new(
            rect.x + 3.0,
            rect.y + pad + index as f32 * item_h,
            rect.w - 6.0,
            item_h,
        );
        let hit = ToolkitHit::SendPick(*target);
        let hovered = app.pointer.hover == Hover::Toolkit(hit);
        if hovered {
            frame.rect_clipped(row, RADIUS_ROW - 2.0, p.hover, clip);
        }
        let color = if hovered { p.text } else { p.text_muted };
        let text = ellipsize(frame, label, app.fonts.ui_small, row.w - 18.0);
        ui_text_small(frame, app, row.x + 9.0, row, &text, color, clip);
        let hit_rect = row.intersect(clip);
        if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
            app.hits.toolkit_overlay.push((hit_rect, hit));
        }
    }
    app.hits
        .toolkit_overlay
        .push((l.window, ToolkitHit::MenuDismiss));
}
