//! 开发者工具箱：文本比较的工具栏与输入头部。

use winc_theme::TAB_INSET;
use winc_toolkit::ToolId;

use super::sidebar::tool_label;
use super::*;
use crate::app::toolkit::{TOOL_HEADER_H, ToolkitHit};

/// 绘制文本比较工具页顶部的工具栏：标题与运行按钮。
pub(super) fn draw_compare_toolbar(app: &mut App, frame: &mut Frame<'_>) {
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

    let options = app.toolkit.compare_options;
    let right_actions = vec![
        HeaderAction::new(
            t!("tools-compare-swap"),
            icons::swap,
            Some(ToolkitHit::CompareSwap),
        ),
        HeaderAction::new(
            t!("tools-compare-export-patch"),
            icons::download,
            Some(ToolkitHit::ComparePatch),
        ),
        HeaderAction::new(t!("tools-run"), icons::sparkle, Some(ToolkitHit::Run)),
    ];
    let y = strip.y + (strip.h - 1.0 - HEADER_ACTION_H) / 2.0;
    let total_right: f32 = right_actions
        .iter()
        .map(|action| header_action_width(app, frame, &action.label, action.chevron))
        .sum::<f32>()
        + HEADER_ACTION_GAP * right_actions.len().saturating_sub(1) as f32;
    let mut rx = right - 6.0 - total_right;
    for action in &right_actions {
        let w = header_action_width(app, frame, &action.label, action.chevron);
        if rx >= title_end + 12.0 {
            let button = Rect::new(rx, y, w, HEADER_ACTION_H);
            draw_header_action(app, frame, button, action, clip);
        }
        rx += w + HEADER_ACTION_GAP;
    }
    // 统计与相似度写在按钮左侧。
    if let Some(stats) = app.toolkit.compare_stats {
        let line = t!(
            "tools-compare-stats",
            added = stats.added as u64,
            removed = stats.removed as u64,
            unchanged = stats.unchanged as u64,
        );
        let similarity = app
            .toolkit
            .compare_similarity
            .map(|ratio| {
                t!(
                    "tools-compare-similarity",
                    percent = (ratio * 100.0).round() as u64,
                )
            })
            .unwrap_or_default();
        let text = if similarity.is_empty() {
            line
        } else {
            format!("{line} · {similarity}")
        };
        let text_w = frame.measure(Font::ui(app.fonts.ui_small), &text);
        let start = right - 6.0 - total_right - text_w - 12.0;
        if start > title_end + 8.0 {
            let p = &*app.palette;
            ui_text_small(
                frame,
                app,
                start,
                Rect::new(start, strip.y, text_w, strip.h),
                &text,
                p.text_muted,
                clip,
            );
        }
    }

    let mut cx = title_end + 12.0;
    let chips = [
        (
            t!("tools-compare-ignore-whitespace"),
            options.ignore_whitespace,
            ToolkitHit::CompareWhitespace,
        ),
        (
            t!("tools-compare-ignore-case"),
            options.ignore_case,
            ToolkitHit::CompareCase,
        ),
        (
            t!("tools-compare-ignore-eol"),
            options.ignore_eol,
            ToolkitHit::CompareEol,
        ),
    ];
    let limit = (right - 6.0 - total_right - 8.0).max(title_end);
    for (label, on, hit) in chips {
        let w = frame.measure(Font::ui(app.fonts.ui_small), label) + 14.0;
        if cx + w > limit {
            break;
        }
        let chip = Rect::new(cx, y, w, HEADER_ACTION_H);
        let hovered = app.pointer.hover == Hover::Toolkit(hit);
        let p = &*app.palette;
        if on {
            frame.rect_clipped(chip, RADIUS_ROW, p.selected, clip);
        } else if hovered {
            frame.rect_clipped(chip, RADIUS_ROW, p.hover, clip);
        }
        let text_w = frame.measure(Font::ui(app.fonts.ui_small), label);
        ui_text_small(
            frame,
            app,
            chip.x + (chip.w - text_w) / 2.0,
            chip,
            label,
            if on || hovered { p.text } else { p.text_muted },
            clip,
        );
        app.hits.toolkit.push((chip, hit));
        cx += w + 4.0;
    }
}

/// 绘制文本比较工具页的输入头部：「文本 A」与「文本 B」，各带打开文件按钮。
pub(super) fn draw_compare_header(app: &mut App, frame: &mut Frame<'_>) {
    let l = app.layout;
    let strip = Rect::new(l.top_bar.x, l.top_bar.bottom(), l.top_bar.w, TOOL_HEADER_H);
    draw_chrome_strip(app, frame, strip);
    let mid = pane_mid(app);
    let left = Rect::new(strip.x, strip.y, (mid - strip.x).max(0.0), strip.h);
    let right = Rect::new(mid, strip.y, (strip.right() - mid).max(0.0), strip.h);
    draw_header_title(app, frame, left, t!("tools-compare-a-title"));
    draw_header_title(app, frame, right, t!("tools-compare-b-title"));
    let open_a = [HeaderAction::new(
        t!("cmd-open-file"),
        icons::open_file,
        Some(ToolkitHit::CompareOpenA),
    )];
    let open_b = [HeaderAction::new(
        t!("cmd-open-file"),
        icons::open_file,
        Some(ToolkitHit::CompareOpenB),
    )];
    draw_header_actions_right(app, frame, left, &open_a);
    draw_header_actions_right(app, frame, right, &open_b);
}
