//! 开发者工具箱：文本比较的多文档 Tab 栏、比较选项与两侧输入头部。
//!
//! 顶栏左侧是文档 Tab（与 JSON 格式化器同款：固定优先、右键菜单、内联重命名），右侧
//! 是三个忽略选项、交换两侧、导出补丁、比较按钮与新建 Tab 按钮。

use winc_theme::{TAB_HEIGHT, TAB_INSET, TAB_WIDTH_MIN};

use super::*;
use crate::app::toolkit::{TOOL_HEADER_H, ToolkitHit};
use crate::view::workspace::top_bar::{draw_tab_close, draw_tab_fill, tab_close};

/// 文本比较文档 Tab 的最大宽度（逻辑像素）。
const DOC_TAB_MAX_W: f32 = 208.0;
/// 顶栏图标按钮的边长（逻辑像素）。
const BAR_BUTTON: f32 = 26.0;

/// 绘制文本比较顶栏：左侧文档 Tab，右侧忽略选项、交换、导出补丁、比较与新建按钮。
pub(super) fn draw_compare_toolbar(app: &mut App, frame: &mut Frame<'_>) {
    let l = app.layout;
    let right = toolbar_right(app);
    let strip = Rect::new(
        l.top_bar.x,
        l.top_bar.y,
        (right - l.top_bar.x).max(0.0),
        l.top_bar.h,
    );
    draw_chrome_strip(app, frame, strip);
    let clip = strip;
    let y = strip.y + (strip.h - 1.0 - BAR_BUTTON) / 2.0;

    // 右侧控件从右往左：新建、比较、导出补丁、交换、三个忽略开关。
    let run_label = t!("tools-compare-run");
    let run_w = frame.measure(Font::ui(app.fonts.ui_small), run_label) + 16.0 + HEADER_ICON + 6.0;
    let options = [
        (
            t!("tools-compare-ignore-whitespace"),
            app.toolkit.compare_options.ignore_whitespace,
            ToolkitHit::CompareWhitespace,
        ),
        (
            t!("tools-compare-ignore-case"),
            app.toolkit.compare_options.ignore_case,
            ToolkitHit::CompareCase,
        ),
        (
            t!("tools-compare-ignore-eol"),
            app.toolkit.compare_options.ignore_eol,
            ToolkitHit::CompareEol,
        ),
        (
            t!("tools-compare-inline"),
            app.toolkit.compare_inline,
            ToolkitHit::CompareInline,
        ),
    ];
    let option_ws: Vec<f32> = options
        .iter()
        .map(|(label, ..)| frame.measure(Font::ui(app.fonts.ui_small), label) + 14.0)
        .collect();
    let mut controls_w = 28.0; // +
    controls_w += 2.0 + run_w;
    controls_w += 2.0 + BAR_BUTTON;
    controls_w += 2.0 + BAR_BUTTON;
    controls_w += option_ws.iter().sum::<f32>() + 4.0 * options.len() as f32;
    let controls_start = (right - 6.0 - controls_w).max(strip.x + 8.0);
    let mut cx = controls_start;
    for ((label, on, hit), w) in options.iter().zip(&option_ws) {
        let chip = Rect::new(cx, y, *w, BAR_BUTTON);
        let hovered = app.pointer.hover == Hover::Toolkit(*hit);
        let p = &*app.palette;
        if *on {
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
            if *on || hovered { p.text } else { p.text_muted },
            clip,
        );
        app.hits.toolkit.push((chip, *hit));
        cx += w + 4.0;
    }
    // 交换两侧 / 导出补丁：图标按钮。
    for (hit, icon) in [
        (ToolkitHit::CompareSwap, icons::swap as HeaderIcon),
        (ToolkitHit::ComparePatch, icons::download as HeaderIcon),
    ] {
        let button = Rect::new(cx, y, BAR_BUTTON, BAR_BUTTON);
        draw_icon_button(app, frame, button, icon, hit, clip);
        cx += BAR_BUTTON + 2.0;
    }
    // 比较按钮：文字 + 图标。
    let run = Rect::new(cx, y, run_w, BAR_BUTTON);
    {
        let p = &*app.palette;
        let hovered = app.pointer.hover == Hover::Toolkit(ToolkitHit::Run);
        let fill = if hovered {
            p.accent_fill.alpha(0.9)
        } else {
            p.accent_fill
        };
        frame.rect_clipped(run, RADIUS_ROW, fill, clip);
        let cy = center(run).1;
        icons::sparkle(
            frame,
            (run.x + 6.0 + HEADER_ICON / 2.0, cy),
            p.text_on_accent,
            clip,
        );
        ui_text_small(
            frame,
            app,
            run.x + 6.0 + HEADER_ICON + 6.0,
            run,
            run_label,
            p.text_on_accent,
            clip,
        );
        app.hits.toolkit.push((run, ToolkitHit::Run));
    }
    cx += run_w + 2.0;
    // 新建对比文档。
    let plus = Rect::new(cx, y, 28.0, BAR_BUTTON);
    draw_icon_button(app, frame, plus, icon_plus, ToolkitHit::CompareDocNew, clip);

    // 左侧文档 Tab，放不下时裁掉超出部分；固定文档排在前面。
    let tabs_clip = Rect::new(
        (l.top_bar.x + TAB_INSET).max(l.sidebar_button.right() + TAB_GAP),
        l.top_bar.y,
        (cx - 6.0 - (l.top_bar.x + TAB_INSET)).max(0.0),
        l.top_bar.h,
    );
    let active_index = app.compare_active_index();
    let tabs: Vec<(usize, String, bool)> = app
        .compare_sorted_doc_indices()
        .into_iter()
        .filter_map(|index| {
            app.toolkit
                .compare_docs
                .get(index)
                .map(|doc| (index, doc.title.clone(), doc.pinned))
        })
        .collect();
    let tab_y = l.top_bar.y + (l.top_bar.h - TAB_HEIGHT) / 2.0;
    let widths: Vec<f32> = tabs
        .iter()
        .map(|(_, title, _)| {
            let text_w = frame
                .measure(Font::ui(app.fonts.ui), title)
                .min(DOC_TAB_MAX_W - 80.0);
            (10.0 + 14.0 + 6.0 + text_w + 6.0 + 22.0).clamp(TAB_WIDTH_MIN, DOC_TAB_MAX_W)
        })
        .collect();
    let total_w: f32 = widths.iter().map(|width| *width + 2.0).sum();
    let max_scroll = (total_w - tabs_clip.w).max(0.0);
    app.toolkit.compare_tab_max_scroll = max_scroll;
    app.toolkit.compare_tab_rect = Some(tabs_clip);
    if app.toolkit.compare_tab_seen_active != active_index {
        app.toolkit.compare_tab_seen_active = active_index;
        if let Some(position) = tabs
            .iter()
            .position(|(index, _, _)| Some(*index) == active_index)
        {
            let start: f32 = widths[..position].iter().map(|width| *width + 2.0).sum();
            let end = start + widths[position];
            let mut scroll = app.toolkit.compare_tab_scroll;
            if start < scroll {
                scroll = start;
            }
            if end > scroll + tabs_clip.w {
                scroll = end - tabs_clip.w;
            }
            app.toolkit.compare_tab_scroll = scroll.clamp(0.0, max_scroll);
        }
    }
    let tab_scroll = app.toolkit.compare_tab_scroll.clamp(0.0, max_scroll);
    app.toolkit.compare_tab_scroll = tab_scroll;
    let mut x = tabs_clip.x - tab_scroll;
    for ((index, title, pinned), width) in tabs.into_iter().zip(widths) {
        if x >= tabs_clip.right() {
            break;
        }
        let tab = Rect::new(x, tab_y, width, TAB_HEIGHT);
        if tab.right() <= tabs_clip.x {
            x += width + 2.0;
            continue;
        }
        let left = tab.x.max(tabs_clip.x);
        let right = tab.right().min(tabs_clip.right());
        let tab_clip = Rect::new(left, tab.y, (right - left).max(0.0), tab.h);
        let active = active_index == Some(index);
        let tab_hit = ToolkitHit::CompareDocTab(index);
        let close_hit = ToolkitHit::CompareDocClose(index);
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
            icons::compare(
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
            .compare_tab_rename
            .as_ref()
            .is_some_and(|(rename_index, _)| *rename_index == index);
        if renaming {
            if let Some((_, mut field)) = app.toolkit.compare_tab_rename.take() {
                let area = Rect::new(text_x, tab.y, room, tab.h);
                let caret = draw_bar_field(app, frame, area, &mut field, "", true);
                app.toolkit.compare_tab_rename = Some((index, field));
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
    // 统计与相似度：Tab 与右侧控件之间放得下时显示（不挤占 Tab 与动作按钮）。
    if let Some(stats) = app.toolkit.compare_stats {
        let line = t!(
            "tools-compare-stats",
            added = stats.added as u64,
            removed = stats.removed as u64,
            modified = stats.modified as u64,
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
        let start = controls_start - 8.0 - text_w;
        if start >= x + 8.0 {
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
}

/// 绘制一个图标按钮（含悬停底色）并登记点击区域。
fn draw_icon_button(
    app: &mut App,
    frame: &mut Frame<'_>,
    rect: Rect,
    icon: HeaderIcon,
    hit: ToolkitHit,
    clip: Rect,
) {
    let hovered = app.pointer.hover == Hover::Toolkit(hit);
    {
        let p = &*app.palette;
        if hovered {
            frame.rect_clipped(rect, RADIUS_ROW, p.hover, clip);
        }
        icon(
            frame,
            center(rect),
            if hovered { p.text } else { p.text_muted },
            clip,
        );
    }
    app.hits.toolkit.push((rect, hit));
}

/// 加号图标的 `HeaderIcon` 适配器。
fn icon_plus(frame: &mut Frame<'_>, center: (f32, f32), color: Color, clip: Rect) {
    icons::plus(frame, center, 6.5, color, clip);
}

/// 绘制文本比较工具页的输入头部：文本 A / 文本 B 标题（优先显示已打开文件名）与打开 / 清空按钮。
pub(super) fn draw_compare_header(app: &mut App, frame: &mut Frame<'_>) {
    let l = app.layout;
    let strip = Rect::new(l.top_bar.x, l.top_bar.bottom(), l.top_bar.w, TOOL_HEADER_H);
    draw_chrome_strip(app, frame, strip);
    let mid = pane_mid(app);
    let left = Rect::new(strip.x, strip.y, (mid - strip.x).max(0.0), strip.h);
    let right = Rect::new(mid, strip.y, (strip.right() - mid).max(0.0), strip.h);
    let doc = app.compare_active_doc();
    let left_title = doc
        .and_then(|doc| doc.original_file_name.clone())
        .unwrap_or_else(|| t!("tools-compare-a-title").to_owned());
    let right_title = doc
        .and_then(|doc| doc.modified_file_name.clone())
        .unwrap_or_else(|| t!("tools-compare-b-title").to_owned());
    draw_header_title(app, frame, left, &left_title);
    draw_header_title(app, frame, right, &right_title);
    let actions = |paste: ToolkitHit, open: ToolkitHit, clear: ToolkitHit| {
        [
            HeaderAction::new(t!("tools-compare-paste"), icons::copy, Some(paste)),
            HeaderAction::new(t!("cmd-open-file"), icons::open_file, Some(open)),
            HeaderAction::new(t!("tools-compare-clear"), icons::trash, Some(clear)),
        ]
    };
    let left_actions = actions(
        ToolkitHit::ComparePasteA,
        ToolkitHit::CompareOpenA,
        ToolkitHit::CompareClearA,
    );
    let right_actions = actions(
        ToolkitHit::ComparePasteB,
        ToolkitHit::CompareOpenB,
        ToolkitHit::CompareClearB,
    );
    draw_header_actions_right(app, frame, left, &left_actions);
    draw_header_actions_right(app, frame, right, &right_actions);
}

/// 绘制文本比较文档 Tab 的右键菜单：重命名 / 固定（或取消固定）/ 关闭。
pub(super) fn draw_compare_tab_menu(app: &mut App, frame: &mut Frame<'_>) {
    let Some(menu) = app.toolkit.compare_tab_menu else {
        return;
    };
    let Some(pinned) = app
        .toolkit
        .compare_docs
        .get(menu.index)
        .map(|doc| doc.pinned)
    else {
        return;
    };
    let items = [
        (
            t!("tools-json-tab-rename").to_owned(),
            ToolkitHit::CompareTabMenuRename(menu.index),
        ),
        (
            if pinned {
                t!("tools-json-tab-unpin").to_owned()
            } else {
                t!("tools-json-tab-pin").to_owned()
            },
            ToolkitHit::CompareTabMenuPin(menu.index),
        ),
        (
            t!("tools-json-tab-close").to_owned(),
            ToolkitHit::CompareTabMenuClose(menu.index),
        ),
    ];
    let item_h = 28.0;
    let pad = 4.0;
    let separator = 9.0;
    let widest = items
        .iter()
        .map(|(label, _)| frame.measure(Font::ui(app.fonts.ui_small), label))
        .fold(0.0_f32, f32::max);
    let width = (widest + 28.0).max(148.0);
    let height = item_h * items.len() as f32 + pad * 2.0 + separator;
    let window = app.layout.window;
    let x = menu.x.min(window.right() - width).max(0.0);
    let y = menu.y.min(window.bottom() - height).max(0.0);
    let rect = Rect::new(x, y, width, height);
    let palette = std::sync::Arc::clone(&app.palette);
    let p = &*palette;
    frame.rect_clipped(rect, RADIUS_ROW, p.sidebar_bg, window);
    let border = Stroke::rounded_rect(rect, RADIUS_ROW);
    frame.stroke(&border, 1.0, p.border, window);
    let mut row_y = rect.y + pad;
    for (index, (label, hit)) in items.iter().enumerate() {
        if index == 2 {
            frame.rect(
                Rect::new(rect.x + 8.0, row_y + separator / 2.0, rect.w - 16.0, 1.0),
                p.border,
            );
            row_y += separator;
        }
        let row = Rect::new(rect.x + 3.0, row_y, rect.w - 6.0, item_h);
        row_y += item_h;
        let hovered = app.pointer.hover == Hover::Toolkit(*hit);
        if hovered {
            frame.rect_clipped(row, RADIUS_ROW - 2.0, p.hover, window);
        }
        let color = if hovered { p.text } else { p.text_muted };
        let row_clip = Rect::new(row.x, row.y, row.w, row.h);
        ui_text_small(frame, app, row.x + 9.0, row_clip, label, color, window);
        let hit_rect = row.intersect(window);
        if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
            app.hits.toolkit_overlay.push((hit_rect, *hit));
        }
    }
    app.hits
        .toolkit_overlay
        .push((window, ToolkitHit::CompareTabMenuDismiss));
}

/// 绘制文本比较页内实时差异面板（覆盖编辑区上方，不阻断下方输入与工具栏开关）。
///
/// 每个差异块首行的右端绘制箭头按钮，把该块复制到对侧：`→` 取左侧写入右侧，`←` 取右侧写入左侧。
pub(super) fn draw_compare_inline(app: &mut App, frame: &mut Frame<'_>) {
    let l = app.layout;
    if l.editor.w <= 0.0 || l.editor.h <= 0.0 {
        return;
    }
    let width = (l.editor.w - 16.0).max(0.0);
    let height = (l.editor.h * 0.42).clamp(80.0, 260.0).min(l.editor.h);
    let area = Rect::new(l.editor.x + 8.0, l.editor.y + 8.0, width, height);
    let palette = std::sync::Arc::clone(&app.palette);
    let p = &*palette;
    frame.rect_clipped(area, RADIUS_ROW, p.popup_bg, l.window);
    let border = Stroke::rounded_rect(area, RADIUS_ROW);
    frame.stroke(&border, 1.0, p.popup_border, l.window);
    let header = t!("tools-compare-inline-title");
    let header_rect = Rect::new(area.x + 8.0, area.y + 4.0, area.w - 16.0, 20.0);
    ui_text_small(frame, app, header_rect.x, header_rect, header, p.text, area);
    let hint = t!("tools-compare-inline-hint");
    let header_w = frame.measure(Font::ui(app.fonts.ui_small), header);
    let hint_w = frame.measure(Font::ui(app.fonts.ui_small), hint);
    if header_rect.w >= header_w + hint_w + 16.0 {
        let hint_rect = Rect::new(
            header_rect.right() - hint_w,
            header_rect.y,
            hint_w,
            header_rect.h,
        );
        ui_text_small(frame, app, hint_rect.x, hint_rect, hint, p.text_dim, area);
    }
    let body = Rect::new(
        area.x + 8.0,
        area.y + 26.0,
        area.w - 16.0,
        (area.h - 30.0).max(0.0),
    );
    if body.h > 0.0 {
        let line_h = 16.0;
        let max_lines = (body.h / line_h).floor().max(1.0) as usize;
        let lines = app.toolkit.compare_inline_lines.clone();
        let blocks = app.toolkit.compare_blocks.clone();
        if lines.is_empty() {
            for (index, line) in app
                .toolkit
                .compare_inline_text
                .lines()
                .take(max_lines)
                .enumerate()
            {
                let baseline = Rect::new(body.x, body.y + index as f32 * line_h, body.w, line_h);
                ui_text_small(frame, app, body.x, baseline, line, p.text_muted, body);
            }
        } else {
            let mut seen = vec![false; blocks.len()];
            for (index, line) in lines.iter().take(max_lines).enumerate() {
                let baseline = Rect::new(body.x, body.y + index as f32 * line_h, body.w, line_h);
                let mut buttons: Vec<(Rect, ToolkitHit, icons::Direction)> = Vec::new();
                let mut left_most = body.right();
                if let Some(block_index) = line.block
                    && let Some(block) = blocks.get(block_index)
                    && let Some(is_seen) = seen.get_mut(block_index)
                    && !*is_seen
                {
                    *is_seen = true;
                    let mut x = body.right() - 20.0;
                    if block.mod_start.is_some() {
                        let rect = Rect::new(x, baseline.y + 1.0, 18.0, line_h - 2.0);
                        buttons.push((
                            rect,
                            ToolkitHit::CompareBlockCopy(
                                block_index,
                                winc_toolkit::compare::BlockSide::Modified,
                            ),
                            icons::Direction::Left,
                        ));
                        left_most = left_most.min(rect.x);
                        x -= 20.0;
                    }
                    if block.orig_start.is_some() {
                        let rect = Rect::new(x, baseline.y + 1.0, 18.0, line_h - 2.0);
                        buttons.push((
                            rect,
                            ToolkitHit::CompareBlockCopy(
                                block_index,
                                winc_toolkit::compare::BlockSide::Original,
                            ),
                            icons::Direction::Right,
                        ));
                        left_most = left_most.min(rect.x);
                    }
                }
                let text_right = if left_most < body.right() {
                    (left_most - 4.0).max(body.x)
                } else {
                    body.right()
                };
                let shown = ellipsize(
                    frame,
                    &line.text,
                    app.fonts.ui_small,
                    (text_right - body.x).max(1.0),
                );
                ui_text_small(frame, app, body.x, baseline, &shown, p.text_muted, body);
                for (rect, hit, direction) in buttons {
                    let hovered = app.pointer.hover == Hover::Toolkit(hit);
                    if hovered {
                        frame.rect_clipped(rect, RADIUS_ROW, p.hover, body);
                    }
                    let color = if hovered { p.text } else { p.text_muted };
                    icons::chevron(frame, center(rect), 6.0, direction, color, body);
                    let hit_rect = rect.intersect(body);
                    if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
                        app.hits.toolkit_overlay.push((hit_rect, hit));
                    }
                }
            }
        }
    }
    app.hits
        .toolkit_overlay
        .push((area.intersect(l.window), ToolkitHit::CompareInlinePanel));
}
