//! 开发者工具箱：JSON 页头的「更多」菜单与历史面板。

use crate::app::toolkit::TOOL_HEADER_H;
use winc_theme::RADIUS_ROW;
use winc_toolkit::json_entity::EntityLanguage;
use winc_toolkit::json_formats::DataFormat;
use winc_toolkit::json_ops::{self, SortMode};

use super::*;
use crate::app::toolkit::{JsonConvert, JsonHistoryConfirm, JsonMenu, ToolkitHit};

/// 排序菜单的一组条目：组名与（标签、排序方式、是否逆序）列表。
type SortGroupSpec<'a> = (&'static str, &'a [(&'static str, SortMode, bool)]);

/// JSON 页头下拉菜单的一行。
struct JsonMenuRow {
    /// 文案。
    label: String,
    /// 点击目标；分组标题为 `None`。
    hit: Option<ToolkitHit>,
    /// 是否为分组标题。
    header: bool,
}

/// 返回当前打开的 JSON 下拉菜单的各行。
fn json_menu_rows(menu: JsonMenu) -> Vec<JsonMenuRow> {
    let mut rows = Vec::new();
    let item = |label: String, hit: ToolkitHit| JsonMenuRow {
        label,
        hit: Some(hit),
        header: false,
    };
    let header = |label: &str| JsonMenuRow {
        label: label.to_owned(),
        hit: None,
        header: true,
    };
    match menu {
        JsonMenu::Sort => {
            let groups: [SortGroupSpec<'_>; 3] = [
                (
                    t!("tools-json-sort-group-basic"),
                    &[
                        (t!("tools-json-sort-alpha-asc"), SortMode::Alpha, false),
                        (t!("tools-json-sort-alpha-desc"), SortMode::Alpha, true),
                        (
                            t!("tools-json-sort-alpha-insensitive-asc"),
                            SortMode::AlphaInsensitive,
                            false,
                        ),
                        (
                            t!("tools-json-sort-alpha-insensitive-desc"),
                            SortMode::AlphaInsensitive,
                            true,
                        ),
                    ],
                ),
                (
                    t!("tools-json-sort-group-natural"),
                    &[
                        (t!("tools-json-sort-natural-asc"), SortMode::Natural, false),
                        (t!("tools-json-sort-natural-desc"), SortMode::Natural, true),
                    ],
                ),
                (
                    t!("tools-json-sort-group-special"),
                    &[
                        (t!("tools-json-sort-length-asc"), SortMode::Length, false),
                        (t!("tools-json-sort-length-desc"), SortMode::Length, true),
                        (t!("tools-json-sort-hex-asc"), SortMode::Hex, false),
                        (t!("tools-json-sort-hex-desc"), SortMode::Hex, true),
                        (t!("tools-json-sort-reverse"), SortMode::Reverse, false),
                        (t!("tools-json-sort-random"), SortMode::Random, false),
                    ],
                ),
            ];
            for (group_index, (group, entries)) in groups.into_iter().enumerate() {
                if group_index > 0 {
                    rows.push(header(""));
                }
                rows.push(header(group));
                for (label, mode, descending) in entries {
                    rows.push(item(
                        (*label).to_owned(),
                        ToolkitHit::SortPick(*mode, *descending),
                    ));
                }
            }
        }
        JsonMenu::Convert => {
            rows.push(header(t!("tools-json-entity-class")));
            for language in [
                EntityLanguage::TypeScript,
                EntityLanguage::Java,
                EntityLanguage::Go,
                EntityLanguage::Rust,
                EntityLanguage::Python,
                EntityLanguage::CSharp,
            ] {
                rows.push(item(
                    entity_label(language).to_owned(),
                    ToolkitHit::ConvertPick(JsonConvert::Entity(language)),
                ));
            }
            rows.push(header(""));
            rows.push(header(t!("tools-json-data-format")));
            for format in [
                DataFormat::Xml,
                DataFormat::Yaml,
                DataFormat::Toml,
                DataFormat::Json5,
                DataFormat::Properties,
                DataFormat::UrlParams,
                DataFormat::Csv,
            ] {
                rows.push(item(
                    data_format_label(format).to_owned(),
                    ToolkitHit::ConvertPick(JsonConvert::Data(format)),
                ));
            }
        }
        JsonMenu::Timestamp => {
            rows.push(item(
                t!("tools-json-timestamp-to-date").to_owned(),
                ToolkitHit::TimestampPick(true),
            ));
            rows.push(item(
                t!("tools-json-timestamp-to-timestamp").to_owned(),
                ToolkitHit::TimestampPick(false),
            ));
        }
    }
    rows
}

/// 返回实体类语言的显示名。
fn entity_label(language: EntityLanguage) -> &'static str {
    match language {
        EntityLanguage::TypeScript => t!("tools-json-entity-lang-ts"),
        EntityLanguage::Java => t!("tools-json-entity-lang-java"),
        EntityLanguage::Go => t!("tools-json-entity-lang-go"),
        EntityLanguage::Rust => t!("tools-json-entity-lang-rust"),
        EntityLanguage::Python => "Python",
        EntityLanguage::CSharp => t!("tools-json-entity-lang-csharp"),
    }
}

/// 返回数据格式的显示名。
fn data_format_label(format: DataFormat) -> &'static str {
    match format {
        DataFormat::Xml => "XML",
        DataFormat::Yaml => "YAML",
        DataFormat::Toml => "TOML",
        DataFormat::Json5 => "JSON5",
        DataFormat::Properties => "Properties",
        DataFormat::UrlParams => t!("tools-json-format-urlparams"),
        DataFormat::Csv => "CSV",
    }
}

/// 绘制 JSON 页头下拉菜单：在触发按钮下方展开，超出窗口时向上收；内容超出高度时可滚动。
pub(super) fn draw_json_menu(app: &mut App, frame: &mut Frame<'_>) {
    let Some(menu) = app.toolkit.json_menu else {
        return;
    };
    let rows = json_menu_rows(menu);
    let item_h = 24.0;
    let header_h = 20.0;
    let separator_h = 9.0;
    let pad = 4.0;
    let row_height = |row: &JsonMenuRow| {
        if row.header {
            if row.label.is_empty() {
                separator_h
            } else {
                header_h
            }
        } else {
            item_h
        }
    };
    let widest = rows
        .iter()
        .map(|row| frame.measure(Font::ui(app.fonts.ui_small), &row.label))
        .fold(0.0_f32, f32::max);
    let width = (widest + 26.0).max(170.0);
    let content_h: f32 = rows.iter().map(row_height).sum::<f32>() + pad * 2.0;
    let l = &app.layout;
    let anchor = app.toolkit.json_menu_anchor.unwrap_or(Rect::new(
        l.top_bar.x + 200.0,
        l.top_bar.bottom(),
        0.0,
        0.0,
    ));
    let mut x = anchor.x.min(l.window.right() - width).max(0.0);
    if x < l.top_bar.x {
        x = l.top_bar.x;
    }
    let max_h = (l.window.bottom() - 8.0).max(120.0);
    let height = content_h.min(max_h);
    let below = anchor.bottom() + 4.0;
    let y = if below + height <= l.window.bottom() - 4.0 {
        below
    } else {
        (anchor.y - height - 4.0).max(4.0)
    };
    let rect = Rect::new(x, y, width, height);
    app.toolkit.json_menu_rect = Some(rect);
    let max_scroll = (content_h - height).max(0.0);
    app.toolkit.json_menu_max_scroll = max_scroll;
    let scroll = app.toolkit.json_menu_scroll.clamp(0.0, max_scroll);
    app.toolkit.json_menu_scroll = scroll;
    let clip = l.window;
    let p = &*app.palette;
    frame.rect_clipped(rect, RADIUS_ROW, p.sidebar_bg, clip);
    let border = Stroke::rounded_rect(rect, RADIUS_ROW);
    frame.stroke(&border, 1.0, p.border, clip);
    let menu_clip = rect;
    let mut row_y = rect.y + pad - scroll;
    for row in rows {
        let row_h = row_height(&row);
        let row_rect = Rect::new(rect.x + 3.0, row_y, rect.w - 6.0, row_h);
        row_y += row_h;
        if row_rect.bottom() <= rect.y || row_rect.y >= rect.bottom() {
            continue;
        }
        if row.header {
            if row.label.is_empty() {
                frame.rect_clipped(
                    Rect::new(rect.x + 8.0, row_rect.y + row_h / 2.0, rect.w - 16.0, 1.0),
                    RADIUS_ROW,
                    p.border,
                    menu_clip,
                );
            } else {
                let text = ellipsize(frame, &row.label, app.fonts.ui_small, row_rect.w - 16.0);
                ui_text_small(
                    frame,
                    app,
                    row_rect.x + 8.0,
                    row_rect,
                    &text,
                    p.text_muted,
                    menu_clip,
                );
            }
            continue;
        }
        let Some(hit) = row.hit else {
            continue;
        };
        let hovered = app.pointer.hover == Hover::Toolkit(hit);
        if hovered {
            frame.rect_clipped(row_rect, RADIUS_ROW - 2.0, p.hover, menu_clip);
        }
        let color = if hovered { p.text } else { p.text_muted };
        let text = ellipsize(frame, &row.label, app.fonts.ui_small, row_rect.w - 18.0);
        ui_text_small(
            frame,
            app,
            row_rect.x + 9.0,
            row_rect,
            &text,
            color,
            menu_clip,
        );
        let hit_rect = row_rect.intersect(menu_clip);
        if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
            app.hits.toolkit_overlay.push((hit_rect, hit));
        }
    }
    // 内容超出菜单高度时在右侧画一段细滑块。
    if max_scroll > 0.0 {
        let track = Rect::new(
            rect.right() - 5.0,
            rect.y + 4.0,
            2.0,
            (rect.h - 8.0).max(0.0),
        );
        frame.rect_clipped(track, 1.0, p.border.alpha(0.5), clip);
        let thumb_h = (track.h * rect.h / content_h).clamp(24.0, track.h);
        let thumb_y = track.y + (track.h - thumb_h) * (scroll / max_scroll);
        frame.rect_clipped(
            Rect::new(track.x, thumb_y, track.w, thumb_h),
            1.0,
            p.text_muted.alpha(0.6),
            clip,
        );
    }
    app.hits
        .toolkit_overlay
        .push((l.window, ToolkitHit::MenuDismiss));
}

/// 绘制 JSON 文档 Tab 的右键菜单：重命名 / 固定（或取消固定）/ 关闭。
pub(super) fn draw_json_tab_menu(app: &mut App, frame: &mut Frame<'_>) {
    let Some(menu) = app.toolkit.json_tab_menu else {
        return;
    };
    let Some(pinned) = app.toolkit.json_docs.get(menu.index).map(|doc| doc.pinned) else {
        return;
    };
    let items = [
        (
            t!("tools-json-tab-rename").to_owned(),
            ToolkitHit::JsonTabMenuRename(menu.index),
        ),
        (
            if pinned {
                t!("tools-json-tab-unpin").to_owned()
            } else {
                t!("tools-json-tab-pin").to_owned()
            },
            ToolkitHit::JsonTabMenuPin(menu.index),
        ),
        (
            t!("tools-json-tab-close").to_owned(),
            ToolkitHit::JsonTabMenuClose(menu.index),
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
            frame.rect_clipped(row, RADIUS_ROW - 2.0, p.hover, clip);
        }
        let color = if hovered { p.text } else { p.text_muted };
        let row_clip = Rect::new(row.x, row.y, row.w, row.h);
        ui_text_small(frame, app, row.x + 9.0, row_clip, label, color, clip);
        let hit_rect = row.intersect(clip);
        if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
            app.hits.toolkit_overlay.push((hit_rect, *hit));
        }
    }
    app.hits
        .toolkit_overlay
        .push((l.window, ToolkitHit::JsonTabMenuDismiss));
}

/// 绘制 JSON 历史面板：标题、保存当前、清空、关闭与按固定优先排序的条目列表；
/// 清空 / 删除需要二次确认。
pub(super) fn draw_json_history(app: &mut App, frame: &mut Frame<'_>) {
    let window = app.layout.window;
    let top_bar = app.layout.top_bar;
    let status_y = app.layout.status.y;
    let width = 384.0_f32.min((window.w - 16.0).max(220.0));
    let anchor = app
        .hits
        .toolkit
        .iter()
        .find(|(_, hit)| *hit == ToolkitHit::History)
        .map(|(rect, _)| *rect);
    let top = anchor.map_or(
        top_bar.bottom() + TOOL_HEADER_H + app.toolkit_banner_h() + 4.0,
        |rect| rect.bottom() + 4.0,
    );
    let x = anchor
        .map_or(top_bar.x + 8.0, |rect| rect.right() - width)
        .clamp(
            window.x + 8.0,
            (window.right() - width - 8.0).max(window.x + 8.0),
        );
    let height = (status_y - top - 8.0).clamp(120.0, 420.0);
    let rect = Rect::new(x, top, width, height);
    let clip = window;
    let palette = std::sync::Arc::clone(&app.palette);
    let p = &*palette;
    frame.rect_clipped(rect, RADIUS_ROW, p.sidebar_bg, clip);
    let border = Stroke::rounded_rect(rect, RADIUS_ROW);
    frame.stroke(&border, 1.0, p.border, clip);

    // 头部：标题、保存当前、清空、关闭。
    let header = Rect::new(rect.x + 10.0, rect.y + 6.0, rect.w - 20.0, 26.0);
    ui_text_small(
        frame,
        app,
        header.x,
        header,
        t!("tools-json-history-title"),
        p.text,
        clip,
    );
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let close_rect = Rect::new(header.right() - 22.0, header.y, 22.0, header.h);
    {
        let hovered = app.pointer.hover == Hover::Toolkit(ToolkitHit::HistoryClose);
        if hovered {
            frame.rect_clipped(close_rect, RADIUS_ROW, p.hover, clip);
        }
        icons::close(
            frame,
            center(close_rect),
            5.5,
            if hovered { p.text } else { p.text_muted },
            clip,
        );
        app.hits
            .toolkit_overlay
            .push((close_rect, ToolkitHit::HistoryClose));
    }
    let unpinned = app
        .toolkit
        .json_history
        .iter()
        .filter(|entry| !entry.pinned)
        .count();
    let save_label = t!("tools-json-save-current");
    let clear_label = t!("tools-json-clear");
    let save_w = frame.measure(Font::ui(app.fonts.ui_small), save_label) + 16.0;
    let clear_w = frame.measure(Font::ui(app.fonts.ui_small), clear_label) + 16.0;
    let clear_rect = Rect::new(close_rect.x - 4.0 - clear_w, header.y, clear_w, header.h);
    let save_rect = Rect::new(clear_rect.x - 4.0 - save_w, header.y, save_w, header.h);
    let buttons = [
        (save_rect, save_label, ToolkitHit::HistorySave, true),
        (
            clear_rect,
            clear_label,
            ToolkitHit::HistoryClear,
            unpinned > 0,
        ),
    ];
    for (button, label, hit, enabled) in buttons {
        let hovered = enabled && app.pointer.hover == Hover::Toolkit(hit);
        if hovered {
            frame.rect_clipped(button, RADIUS_ROW, p.hover, clip);
        }
        let color = if !enabled {
            p.text_dim
        } else if hovered {
            p.text
        } else {
            p.text_muted
        };
        ui_text_small(frame, app, button.x + 8.0, button, label, color, clip);
        if enabled {
            app.hits.toolkit_overlay.push((button, hit));
        }
    }
    frame.rect(
        Rect::new(rect.x + 8.0, rect.y + 36.0, rect.w - 16.0, 1.0),
        p.border,
    );

    let list_top = rect.y + 44.0;
    let list_clip = Rect::new(
        rect.x,
        list_top,
        rect.w,
        (rect.bottom() - list_top).max(0.0),
    );
    if app.toolkit.json_history.is_empty() {
        let text = ellipsize(
            frame,
            t!("tools-json-history-empty"),
            app.fonts.ui_small,
            rect.w - 24.0,
        );
        ui_text_small(
            frame,
            app,
            rect.x + 12.0,
            Rect::new(rect.x + 12.0, list_top + 8.0, rect.w - 24.0, 20.0),
            &text,
            p.text_muted,
            list_clip,
        );
    } else {
        let row_h = 34.0;
        let mut entries: Vec<(usize, &json_ops::JsonHistoryEntry)> =
            app.toolkit.json_history.iter().enumerate().collect();
        entries.sort_by_key(|(_, entry)| !entry.pinned);
        for (display, (index, entry)) in entries.into_iter().enumerate() {
            let row_y = list_top + display as f32 * row_h;
            if row_y + row_h > rect.bottom() {
                break;
            }
            let row = Rect::new(rect.x + 4.0, row_y, rect.w - 8.0, row_h - 2.0);
            let restore = ToolkitHit::HistoryRestore(index);
            let hovered = app.pointer.hover == Hover::Toolkit(restore);
            if hovered {
                frame.rect_clipped(row, RADIUS_ROW, p.hover, clip);
            }
            let pin_rect = Rect::new(row.right() - 26.0, row.y + 4.0, 26.0, 24.0);
            let delete_rect = Rect::new(pin_rect.x - 22.0, row.y + 4.0, 26.0, 24.0);
            let pin_hit = ToolkitHit::HistoryPin(index);
            let delete_hit = ToolkitHit::HistoryDelete(index);
            let pin_hovered = app.pointer.hover == Hover::Toolkit(pin_hit);
            let delete_hovered = app.pointer.hover == Hover::Toolkit(delete_hit);
            let pin_color = if entry.pinned {
                p.accent
            } else if pin_hovered {
                p.text
            } else {
                p.text_muted
            };
            icons::star(
                frame,
                (pin_rect.x + 13.0, center(pin_rect).1),
                entry.pinned,
                pin_color,
                list_clip,
            );
            let delete_color = if delete_hovered {
                p.error
            } else {
                p.text_muted
            };
            icons::trash(
                frame,
                (delete_rect.x + 13.0, center(delete_rect).1),
                delete_color,
                list_clip,
            );
            let text_w = (delete_rect.x - row.x - 12.0).max(40.0);
            let title = ellipsize(frame, &entry.title, app.fonts.ui_small, text_w);
            let title_row = Rect::new(row.x + 8.0, row.y, text_w, 18.0);
            ui_text_small(
                frame,
                app,
                row.x + 8.0,
                title_row,
                &title,
                if hovered { p.text } else { p.text_muted },
                list_clip,
            );
            let chars = t!(
                "tools-json-chars-unit",
                count = entry.content.chars().count() as u64
            );
            let meta = format!(
                "{} · {chars}",
                json_ops::relative_time_label(entry.saved_at_ms, now)
            );
            let meta_row = Rect::new(row.x + 8.0, row.y + 14.0, text_w, 18.0);
            ui_text_small(
                frame,
                app,
                row.x + 8.0,
                meta_row,
                &meta,
                p.text_dim,
                list_clip,
            );
            let hit_rect = Rect::new(row.x, row.y, text_w + 8.0, row.h).intersect(list_clip);
            if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
                app.hits.toolkit_overlay.push((hit_rect, restore));
            }
            for (button, hit) in [(pin_rect, pin_hit), (delete_rect, delete_hit)] {
                let hit_rect = button.intersect(list_clip);
                if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
                    app.hits.toolkit_overlay.push((hit_rect, hit));
                }
            }
        }
    }

    if let Some(confirm) = app.toolkit.json_history_confirm {
        draw_history_confirm(app, frame, rect, confirm);
    }
    app.hits
        .toolkit_overlay
        .push((window, ToolkitHit::MenuDismiss));
}

/// 在历史面板上绘制清空 / 删除确认小框。
fn draw_history_confirm(
    app: &mut App,
    frame: &mut Frame<'_>,
    panel: Rect,
    confirm: JsonHistoryConfirm,
) {
    let width = 260.0_f32.min(panel.w - 24.0);
    let height = 112.0;
    let rect = Rect::new(
        panel.x + (panel.w - width) / 2.0,
        panel.y + (panel.h - height) / 2.0,
        width,
        height,
    );
    let clip = panel;
    let palette = std::sync::Arc::clone(&app.palette);
    let p = &*palette;
    frame.rect_clipped(rect, RADIUS_ROW, p.editor_bg, clip);
    let border = Stroke::rounded_rect(rect, RADIUS_ROW);
    frame.stroke(&border, 1.0, p.border, clip);
    let (title, desc, ok_label, ok_hit) = match confirm {
        JsonHistoryConfirm::Clear => {
            let count = app
                .toolkit
                .json_history
                .iter()
                .filter(|entry| !entry.pinned)
                .count() as u64;
            (
                t!("tools-json-history-clear-confirm-title").to_owned(),
                t!("tools-json-history-clear-confirm-desc", count = count),
                t!("tools-json-clear").to_owned(),
                ToolkitHit::HistoryConfirmOk,
            )
        }
        JsonHistoryConfirm::Delete(_) => (
            t!("tools-json-history-remove-confirm-title").to_owned(),
            t!("tools-json-history-remove-confirm-desc").to_owned(),
            t!("tools-json-delete").to_owned(),
            ToolkitHit::HistoryConfirmOk,
        ),
    };
    let title = ellipsize(frame, &title, app.fonts.ui_small, rect.w - 24.0);
    ui_text_small(
        frame,
        app,
        rect.x + 12.0,
        Rect::new(rect.x + 12.0, rect.y + 10.0, rect.w - 24.0, 18.0),
        &title,
        p.text,
        clip,
    );
    let desc = ellipsize(frame, &desc, app.fonts.ui_small, rect.w - 24.0);
    ui_text_small(
        frame,
        app,
        rect.x + 12.0,
        Rect::new(rect.x + 12.0, rect.y + 30.0, rect.w - 24.0, 18.0),
        &desc,
        p.text_muted,
        clip,
    );
    let cancel_label = t!("tools-json-cancel");
    let ok_w = frame.measure(Font::ui(app.fonts.ui_small), &ok_label) + 20.0;
    let cancel_w = frame.measure(Font::ui(app.fonts.ui_small), cancel_label) + 20.0;
    let ok_rect = Rect::new(rect.right() - 12.0 - ok_w, rect.bottom() - 36.0, ok_w, 26.0);
    let cancel_rect = Rect::new(ok_rect.x - 6.0 - cancel_w, ok_rect.y, cancel_w, 26.0);
    for (button, label, hit, primary) in [
        (
            cancel_rect,
            cancel_label,
            ToolkitHit::HistoryConfirmCancel,
            false,
        ),
        (ok_rect, ok_label.as_str(), ok_hit, true),
    ] {
        let hovered = app.pointer.hover == Hover::Toolkit(hit);
        if primary {
            let fill = if hovered {
                p.accent_fill.alpha(0.9)
            } else {
                p.accent_fill
            };
            frame.rect_clipped(button, RADIUS_ROW, fill, clip);
        } else {
            frame.rect_clipped(button, RADIUS_ROW, p.sidebar_bg, clip);
            let border = Stroke::rounded_rect(button, RADIUS_ROW);
            frame.stroke(&border, 1.0, p.border, clip);
        }
        let color = if primary {
            p.text_on_accent
        } else if hovered {
            p.text
        } else {
            p.text_muted
        };
        let text_w = frame.measure(Font::ui(app.fonts.ui_small), label);
        ui_text_small(
            frame,
            app,
            button.x + (button.w - text_w) / 2.0,
            button,
            label,
            color,
            clip,
        );
        app.hits.toolkit_overlay.push((button, hit));
    }
}
