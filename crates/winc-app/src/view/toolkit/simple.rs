//! 通用纯文本工具页：配置面板（分段 / 开关 / 输入 / 文件选择）与输入/输出头部。

use super::*;
use crate::app::Focus;
use crate::app::toolkit::simple::{
    ACTIONS_PER_ROW, FIELDS_PER_ROW, SIMPLE_PAD_Y, SIMPLE_ROW_H, SQL_DIALECT_LABELS,
    SQL_INDENT_LABELS, SQL_INDENT_VALUES, TOGGLES_PER_ROW, action_visible, actions, config_h,
    extras, field_visible, option_visible, picks_folder, spec, toggle_visible, uses_file_tabs,
};
use crate::app::toolkit::{RegexPanel, SimplePreview, TOOL_HEADER_H, WorkbookPreview};
use winc_i18n::Locale;
use winc_theme::RADIUS_ROW;

/// 绘制通用工具页的配置面板与头部行。
pub(super) fn draw_simple_chrome(app: &mut App, frame: &mut Frame<'_>) {
    let l = app.layout;
    let tool = app.toolkit_page().map_or("", ToolId::id);
    let config = config_h(
        tool,
        &app.toolkit.simple.choices,
        &app.toolkit.simple.toggles,
        app.toolkit.simple_matrix,
    );
    let strip = if config > 0.0 {
        draw_simple_config(app, frame, tool, config);
        Rect::new(
            l.top_bar.x,
            l.top_bar.y + config,
            l.top_bar.w,
            TOOL_HEADER_H,
        )
    } else {
        Rect::new(l.top_bar.x, l.top_bar.bottom(), l.top_bar.w, TOOL_HEADER_H)
    };
    draw_chrome_strip(app, frame, strip);
    let list_compare = tool == "list_comparer";
    let three_pane = matches!(tool, "list_comparer" | "xml_xsd_tester");
    let (result_rect, mut actions) = if three_pane {
        let headers = three_pane_headers(app, strip);
        let titles = if list_compare {
            let english = winc_i18n::locale() == Locale::EnUs;
            let mode = spec("list_comparer")
                .and_then(|spec| spec.options.first())
                .and_then(|option| option.labels.get(app.toolkit.simple.choices[0]))
                .map_or("", |label| label.text(english));
            [
                t!("tools-list-a").to_owned(),
                t!("tools-list-b").to_owned(),
                t!("tools-list-result", mode = mode),
            ]
        } else {
            [
                t!("tools-xsd-xml").to_owned(),
                t!("tools-xsd-schema").to_owned(),
                t!("tools-xsd-result").to_owned(),
            ]
        };
        for (rect, title) in headers.iter().zip(titles) {
            draw_header_title(app, frame, *rect, &title);
        }
        let result = headers.last().copied().unwrap_or(strip);
        let mut actions = Vec::new();
        if !list_compare {
            actions.push(HeaderAction::new(
                t!("tools-execute"),
                icons::sparkle,
                Some(ToolkitHit::Run),
            ));
        }
        actions.push(HeaderAction::new(
            t!("tools-copy-text"),
            icons::copy,
            Some(ToolkitHit::Copy),
        ));
        (result, actions)
    } else {
        let mid = pane_mid(app);
        let left = Rect::new(strip.x, strip.y, (mid - strip.x).max(0.0), strip.h);
        let right = Rect::new(mid, strip.y, (strip.right() - mid).max(0.0), strip.h);
        draw_header_title(app, frame, left, t!("tools-input"));
        draw_header_title(app, frame, right, t!("tools-output"));
        let mut actions = Vec::new();
        if app.toolkit.simple_cancel.is_some() {
            actions.push(HeaderAction::new(
                t!("tools-cancel-task"),
                icons::stop,
                Some(ToolkitHit::SimpleCancel),
            ));
        }
        actions.push(HeaderAction::new(
            t!("tools-execute"),
            icons::sparkle,
            Some(ToolkitHit::Run),
        ));
        actions.push(HeaderAction::new(
            t!("tools-copy-text"),
            icons::copy,
            Some(ToolkitHit::Copy),
        ));
        (right, actions)
    };

    let has_source = !app.toolkit.simple.fields[0].text().trim().is_empty();
    let save_ready = if matches!(
        tool,
        "image_converter" | "png_compressor" | "color_blindness_simulator" | "video_to_gif"
    ) {
        has_source
    } else {
        tool != "gzip_codec" || app.toolkit.gzip_result.is_some()
    };
    if !three_pane && extras(tool).save.is_some() && save_ready {
        actions.push(HeaderAction::new(
            t!("tools-save-result"),
            icons::download,
            Some(ToolkitHit::SimpleSave),
        ));
    }
    let has_output = app
        .toolkit_page()
        .is_some_and(|page| !app.toolkit_output_text(page).is_empty());
    if has_output {
        actions.push(HeaderAction::with_chevron(
            t!("tools-send-to"),
            icons::send,
            Some(ToolkitHit::SendMenu),
        ));
    }
    if !three_pane && let Some(meta) = app.toolkit.simple_meta.clone() {
        let title_w = frame.measure(Font::ui(app.fonts.ui_small), t!("tools-output"));
        let x = result_rect.x + 12.0 + title_w + 14.0;
        let actions_w = actions
            .iter()
            .map(|action| header_action_width(app, frame, &action.label, action.chevron))
            .sum::<f32>()
            + HEADER_ACTION_GAP * actions.len().saturating_sub(1) as f32;
        let room = (result_rect.right() - 8.0 - actions_w - x).max(0.0);
        if room > 24.0 {
            let text = ellipsize(frame, &meta, app.fonts.ui_small, room);
            let p = &*app.palette;
            ui_text_small(frame, app, x, result_rect, &text, p.text_dim, result_rect);
        }
    }
    draw_header_actions_right(app, frame, result_rect, &actions);
}

/// 返回三栏工具（列表比较 / XML-XSD）各自的头部区域；窗格尚未排版时按三等分退化。
fn three_pane_headers(app: &App, strip: Rect) -> [Rect; 3] {
    let mut panes: Vec<&crate::app::workspace::panes::PaneRects> = app.panes.rects.iter().collect();
    panes.sort_by(|a, b| a.whole.x.total_cmp(&b.whole.x));
    if panes.len() >= 3 {
        return std::array::from_fn(|index| {
            let pane = panes[index];
            Rect::new(pane.whole.x, strip.y, pane.whole.w, strip.h)
        });
    }
    let width = strip.w / 3.0;
    std::array::from_fn(|index| Rect::new(strip.x + index as f32 * width, strip.y, width, strip.h))
}

/// 绘制 PDF / Office 工具的多文档标签栏；没有打开文档时显示空态提示。
fn draw_simple_file_tabs(
    app: &mut App,
    frame: &mut Frame<'_>,
    tool: &str,
    x: f32,
    max_x: f32,
    y: f32,
    area: Rect,
) {
    let Some(state) = app.toolkit.simple_file_tabs.get(tool).cloned() else {
        let empty = t!("tools-file-tabs-empty");
        let row = Rect::new(x, y, (max_x - x).max(1.0), SIMPLE_ROW_H);
        ui_text_small(frame, app, x, row, empty, app.palette.text_dim, area);
        return;
    };
    if state.tabs.is_empty() {
        let empty = t!("tools-file-tabs-empty");
        let row = Rect::new(x, y, (max_x - x).max(1.0), SIMPLE_ROW_H);
        ui_text_small(frame, app, x, row, empty, app.palette.text_dim, area);
        return;
    }
    let height = 24.0;
    let top = y + (SIMPLE_ROW_H - height) / 2.0;
    let mut cx = x;
    for (index, tab) in state.tabs.iter().enumerate() {
        if cx + 72.0 > max_x {
            break;
        }
        let name = std::path::Path::new(&tab.path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(tab.path.as_str());
        let display_name = if tool == "pdf_editor" && tab.dirty {
            format!("{name} ●")
        } else {
            name.to_owned()
        };
        let text_w = frame.measure(Font::ui(app.fonts.ui_small), &display_name);
        let width = (text_w + 42.0).clamp(88.0, 190.0).min(max_x - cx);
        let rect = Rect::new(cx, top, width, height);
        let active = state.active == index;
        let tab_hit = ToolkitHit::SimpleTab(index);
        let close_hit = ToolkitHit::SimpleTabClose(index);
        let hovered = app.pointer.hover == Hover::Toolkit(tab_hit);
        let close_hovered = app.pointer.hover == Hover::Toolkit(close_hit);
        let p = &*app.palette;
        let fill = if active {
            p.selected
        } else if hovered {
            p.hover
        } else {
            p.sidebar_bg
        };
        frame.rect_clipped(rect, RADIUS_ROW, fill, area);
        let border = Stroke::rounded_rect(rect, RADIUS_ROW);
        frame.stroke(
            &border,
            1.0,
            if active || hovered {
                p.accent
            } else {
                p.border
            },
            area,
        );
        let close = Rect::new(rect.right() - 22.0, rect.y + 3.0, 18.0, 18.0);
        let label = ellipsize(
            frame,
            &display_name,
            app.fonts.ui_small,
            (close.x - rect.x - 14.0).max(1.0),
        );
        ui_text_small(
            frame,
            app,
            rect.x + 8.0,
            rect,
            &label,
            if active || hovered {
                p.text
            } else {
                p.text_muted
            },
            area,
        );
        icons::close(
            frame,
            center(close),
            4.5,
            if close_hovered { p.text } else { p.text_muted },
            area,
        );
        let tab_rect = Rect::new(rect.x, rect.y, (close.x - rect.x).max(0.0), rect.h);
        app.hits.toolkit.push((tab_rect, tab_hit));
        app.hits.toolkit.push((close, close_hit));
        cx += width + 4.0;
    }
}

/// 绘制通用工具的配置面板。
fn draw_simple_config(app: &mut App, frame: &mut Frame<'_>, tool: &str, height: f32) {
    let l = app.layout;
    let area = Rect::new(l.top_bar.x, l.top_bar.y, l.top_bar.w, height);
    {
        let p = &*app.palette;
        frame.rect(area, p.editor_bg);
        frame.rect(
            Rect::new(area.x, area.bottom() - 1.0, area.w, 1.0),
            p.border,
        );
    }
    let label_x = (l.top_bar.x + 20.0).max(l.sidebar_button.right() + 10.0);
    let max_x = (area.right() - 12.0).min(toolbar_right(app)).max(label_x);
    let english = winc_i18n::locale() == Locale::EnUs;
    let mut y = area.y + SIMPLE_PAD_Y;

    let Some(spec) = spec(tool) else {
        return;
    };
    let extras = extras(tool);
    if uses_file_tabs(tool) {
        draw_simple_file_tabs(app, frame, tool, label_x, max_x, y, area);
        y += SIMPLE_ROW_H;
    }
    if tool == "markdown_editor" {
        draw_markdown_doc_tabs(app, frame, label_x, max_x, y, area);
        y += SIMPLE_ROW_H;
        draw_markdown_toolbar(app, frame, label_x, max_x, y, area);
        y += SIMPLE_ROW_H;
    }

    // 时间戳转换器：每秒刷新的当前时间横幅与复制当前毫秒按钮。
    if tool == "timestamp_converter" {
        let millis = crate::app::toolkit::now_millis();
        let seconds = millis / 1000;
        let local = winc_toolkit::generator_tools::format_local_datetime(millis);
        let line = t!(
            "tools-timestamp-now-line",
            seconds = seconds,
            millis = millis,
            local = local.as_str()
        );
        let button_label = t!("tools-copy-text");
        let button_w = (frame.measure(Font::ui(app.fonts.ui_small), button_label) + 24.0).max(56.0);
        let button = Rect::new(
            (max_x - button_w).max(label_x),
            y + (SIMPLE_ROW_H - SEGMENT_H) / 2.0,
            button_w.min((max_x - label_x).max(1.0)),
            SEGMENT_H,
        );
        let text_w = (button.x - label_x - 10.0).max(1.0);
        let shown = ellipsize(frame, &line, app.fonts.ui_small, text_w);
        let color = app.palette.text_muted;
        ui_text_small(
            frame,
            app,
            label_x,
            Rect::new(label_x, y, text_w, SIMPLE_ROW_H),
            &shown,
            color,
            area,
        );
        draw_simple_button(
            app,
            frame,
            button,
            button_label,
            ToolkitHit::TimestampCopyNow,
            area,
        );
        y += SIMPLE_ROW_H;
    }

    // 每个分段选项一行（特定模式下隐藏无关选项，如 HTML 解码时的转义级别）。
    for (option_index, option) in spec.options.iter().enumerate() {
        if !option_visible(tool, option_index, &app.toolkit.simple.choices) {
            continue;
        }
        let selected = app.toolkit.simple.choices[option_index];
        let labels: Vec<(&str, bool, ToolkitHit)> = option
            .labels
            .iter()
            .enumerate()
            .map(|(value, label)| {
                (
                    label.text(english),
                    value == selected,
                    ToolkitHit::SimpleOption(option_index, value),
                )
            })
            .collect();
        draw_segments_at(
            app,
            frame,
            label_x,
            y + (SIMPLE_ROW_H - SEGMENT_H) / 2.0,
            &labels,
            area,
        );
        y += SIMPLE_ROW_H;
    }

    // 颜色转换器的取色器按钮单独一行。
    if tool == "color_converter" {
        let label = t!("tools-color-pick");
        let button_w = (frame.measure(Font::ui(app.fonts.ui_small), label) + 24.0).max(72.0);
        let rect = Rect::new(
            label_x,
            y + (SIMPLE_ROW_H - SEGMENT_H) / 2.0,
            button_w,
            SEGMENT_H,
        );
        draw_simple_button(app, frame, rect, label, ToolkitHit::SimpleColorPicker, area);
        app.toolkit.simple_color_picker_anchor = Some(rect);
        y += SIMPLE_ROW_H;
    }

    // 按钮动作按每行固定列数排列（按当前模式过滤隐藏动作，命中下标保持原顺序）。
    let visible_actions: Vec<(usize, _)> = actions(tool)
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            action_visible(
                tool,
                *index,
                &app.toolkit.simple.choices,
                &app.toolkit.simple.toggles,
            )
        })
        .collect();
    for chunk in visible_actions.chunks(ACTIONS_PER_ROW) {
        let available = (max_x - label_x).max(0.0);
        let gap = 8.0_f32;
        let button_w = ((available - gap * (chunk.len() as f32 - 1.0)) / chunk.len() as f32)
            .clamp(60.0, 150.0);
        let mut x = label_x;
        for (index, action) in chunk {
            let rect = Rect::new(x, y + (SIMPLE_ROW_H - SEGMENT_H) / 2.0, button_w, SEGMENT_H);
            draw_simple_button(
                app,
                frame,
                rect,
                action.label.text(english),
                ToolkitHit::SimpleAction(*index),
                area,
            );
            x += button_w + gap;
        }
        y += SIMPLE_ROW_H;
    }

    // 开关按每行三个排列（按当前模式过滤无关开关）。
    let visible_toggles: Vec<(usize, _)> = extras
        .toggles
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            toggle_visible(
                tool,
                *index,
                &app.toolkit.simple.choices,
                &app.toolkit.simple.toggles,
                app.toolkit.simple_matrix,
            )
        })
        .collect();
    for chunk in visible_toggles.chunks(TOGGLES_PER_ROW) {
        let mut x = label_x;
        for (index, toggle) in chunk {
            let label = toggle.label.text(english);
            let used = draw_switch_option(
                app,
                frame,
                (x, y + (SIMPLE_ROW_H - 26.0) / 2.0),
                label,
                app.toolkit.simple.toggles[*index],
                ToolkitHit::SimpleToggle(*index),
                area,
            );
            x += used + 12.0;
            if x > max_x {
                break;
            }
        }
        y += SIMPLE_ROW_H;
    }

    // 文件 / 文件夹选择按钮单独一行。
    if extras.pick.is_some() {
        let folder_pick = picks_folder(tool, &app.toolkit.simple.choices);
        let label = if folder_pick {
            t!("tools-pick-folder")
        } else {
            t!("tools-pick-file")
        };
        let button_w = (frame.measure(Font::ui(app.fonts.ui_small), label) + 24.0).max(72.0);
        let rect = Rect::new(
            label_x,
            y + (SIMPLE_ROW_H - SEGMENT_H) / 2.0,
            button_w,
            SEGMENT_H,
        );
        draw_simple_button(app, frame, rect, label, ToolkitHit::SimplePick, area);
        y += SIMPLE_ROW_H;
    }

    // SQL 格式化器：方言与缩进用下拉选择（12 种方言选项）。
    if tool == "sql_formatter" {
        draw_sql_select_row(app, frame, label_x, max_x, y, area, english);
        y += SIMPLE_ROW_H;
    }

    // 单行文本输入按每行两个排列（按当前模式过滤无关字段）。
    let visible_fields: Vec<(usize, _)> = spec
        .fields
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            tool != "sql_formatter"
                && field_visible(
                    tool,
                    *index,
                    &app.toolkit.simple.choices,
                    &app.toolkit.simple.toggles,
                )
        })
        .collect();
    for chunk in visible_fields.chunks(FIELDS_PER_ROW) {
        let available = (max_x - label_x).max(0.0);
        let width = if chunk.len() == 1 {
            360.0_f32.min(available)
        } else {
            ((available - 10.0) / 2.0).clamp(80.0, 240.0)
        };
        let mut x = label_x;
        for (index, field_spec) in chunk {
            let index = *index;
            if available < 80.0 {
                break;
            }
            let rect = Rect::new(x, y + (SIMPLE_ROW_H - SEGMENT_H) / 2.0, width, SEGMENT_H);
            let focused = app.focus == Focus::ToolkitOption(index);
            let mut field = std::mem::take(&mut app.toolkit.simple.fields[index]);
            let caret = draw_bar_field(
                app,
                frame,
                rect,
                &mut field,
                field_spec.label.text(english),
                focused,
            );
            app.toolkit.simple.fields[index] = field;
            if let Some(caret) = caret {
                app.ime.cursor = Some(caret);
            }
            app.hits
                .toolkit
                .push((rect, ToolkitHit::SimpleField(index)));
            x += width + 10.0;
        }
        y += SIMPLE_ROW_H;
    }
    let _ = y;
}

/// 绘制 SQL 格式化器的方言 / 缩进下拉按钮行。
fn draw_sql_select_row(
    app: &mut App,
    frame: &mut Frame<'_>,
    x: f32,
    max_x: f32,
    y: f32,
    area: Rect,
    english: bool,
) {
    let available = (max_x - x).max(0.0);
    if available < 80.0 {
        return;
    }
    let show_indent = field_visible(
        "sql_formatter",
        1,
        &app.toolkit.simple.choices,
        &app.toolkit.simple.toggles,
    );
    let (dialect_w, indent_w) = if show_indent {
        let dialect_w = (available * 0.62).clamp(120.0, 260.0).min(available);
        let indent_w = (available - dialect_w - 10.0).clamp(80.0, 150.0);
        (dialect_w, indent_w)
    } else {
        (240.0_f32.min(available), 0.0)
    };
    let raw_dialect = app.toolkit.simple.fields[0].text().trim();
    let dialect_index = winc_toolkit::formatter_tools::SQL_DIALECTS
        .iter()
        .position(|dialect| dialect.eq_ignore_ascii_case(raw_dialect))
        .unwrap_or(0);
    let top = y + (SIMPLE_ROW_H - SEGMENT_H) / 2.0;
    draw_sql_select(
        app,
        frame,
        Rect::new(x, top, dialect_w, SEGMENT_H),
        ToolkitHit::SqlSelect(0),
        SQL_DIALECT_LABELS[dialect_index].text(english),
        area,
    );
    if show_indent && indent_w >= 40.0 {
        let raw = app.toolkit.simple.fields[1]
            .text()
            .trim()
            .to_ascii_lowercase();
        let indent_index = match raw.as_str() {
            "" | "2" => 0,
            "4" => 1,
            "tab" | "\t" => 2,
            _ => 0,
        };
        draw_sql_select(
            app,
            frame,
            Rect::new(x + dialect_w + 10.0, top, indent_w, SEGMENT_H),
            ToolkitHit::SqlSelect(1),
            SQL_INDENT_LABELS[indent_index].text(english),
            area,
        );
    }
}

/// 绘制 SQL 下拉选择按钮：当前值 + 向下箭头。
fn draw_sql_select(
    app: &mut App,
    frame: &mut Frame<'_>,
    rect: Rect,
    hit: ToolkitHit,
    label: &str,
    clip: Rect,
) {
    let open = matches!(
        hit,
        ToolkitHit::SqlSelect(kind)
            if app
                .toolkit
                .sql_menu
                .is_some_and(|(open, ..)| open == kind)
    );
    let hovered = app.pointer.hover == Hover::Toolkit(hit) || open;
    let p = &*app.palette;
    frame.rect_clipped(rect, RADIUS_ROW, p.sidebar_bg, clip);
    let border = Stroke::rounded_rect(rect, RADIUS_ROW);
    frame.stroke(
        &border,
        1.0,
        if hovered { p.accent } else { p.border },
        clip,
    );
    let text = ellipsize(frame, label, app.fonts.ui_small, (rect.w - 36.0).max(1.0));
    ui_text_small(
        frame,
        app,
        rect.x + 10.0,
        rect,
        &text,
        if hovered { p.text } else { p.text_muted },
        clip,
    );
    icons::chevron(
        frame,
        (rect.right() - 14.0, center(rect).1),
        5.0,
        icons::Direction::Down,
        p.text_muted,
        clip,
    );
    app.hits.toolkit.push((rect, hit));
}

/// 绘制 SQL 格式化器的方言 / 缩进下拉菜单。
pub(super) fn draw_sql_menu(app: &mut App, frame: &mut Frame<'_>) {
    let Some((kind, anchor_x, anchor_y)) = app.toolkit.sql_menu else {
        return;
    };
    let english = winc_i18n::locale() == Locale::EnUs;
    let items: Vec<(&str, &str)> = if kind == 0 {
        winc_toolkit::formatter_tools::SQL_DIALECTS
            .iter()
            .enumerate()
            .map(|(index, value)| (*value, SQL_DIALECT_LABELS[index].text(english)))
            .collect()
    } else {
        SQL_INDENT_VALUES
            .iter()
            .enumerate()
            .map(|(index, value)| (*value, SQL_INDENT_LABELS[index].text(english)))
            .collect()
    };
    if items.is_empty() {
        return;
    }
    let current = app.toolkit.simple.fields[kind]
        .text()
        .trim()
        .to_ascii_lowercase();
    let selected = if kind == 0 {
        items
            .iter()
            .position(|(value, _)| value.eq_ignore_ascii_case(&current))
            .unwrap_or(0)
    } else {
        match current.as_str() {
            "" | "2" => 0,
            "4" => 1,
            "tab" => 2,
            _ => 0,
        }
    };
    let item_h = 26.0_f32;
    let pad = 4.0_f32;
    let widest = items
        .iter()
        .map(|(_, label)| frame.measure(Font::ui(app.fonts.ui_small), label))
        .fold(0.0_f32, f32::max);
    let width = (widest + 40.0).max(132.0);
    let height = item_h * items.len() as f32 + pad * 2.0;
    let window = app.layout.window;
    let x = anchor_x.min(window.right() - width).max(window.x);
    let below = anchor_y + 4.0;
    let y = if below + height <= window.bottom() {
        below
    } else {
        (anchor_y - height - 4.0).max(window.y)
    };
    let y = y.min(window.bottom() - height).max(window.y);
    let rect = Rect::new(x, y, width, height);
    let clip = window;
    let p = &*app.palette;
    frame.rect_clipped(rect, RADIUS_ROW, p.sidebar_bg, clip);
    let border = Stroke::rounded_rect(rect, RADIUS_ROW);
    frame.stroke(&border, 1.0, p.border, clip);
    for (index, (_, label)) in items.iter().enumerate() {
        let row = Rect::new(
            rect.x + 3.0,
            rect.y + pad + index as f32 * item_h,
            rect.w - 6.0,
            item_h,
        );
        let hit = ToolkitHit::SqlPick(kind, index);
        let hovered = app.pointer.hover == Hover::Toolkit(hit);
        if hovered {
            frame.rect_clipped(row, RADIUS_ROW - 2.0, p.hover, clip);
        }
        let color = if hovered || index == selected {
            p.text
        } else {
            p.text_muted
        };
        ui_text_small(frame, app, row.x + 9.0, row, label, color, clip);
        let hit_rect = row.intersect(window);
        if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
            app.hits.toolkit_overlay.push((hit_rect, hit));
        }
    }
    app.hits
        .toolkit_overlay
        .push((window, ToolkitHit::SqlMenuDismiss));
}

/// 读取 Markdown 工具输入文档当前文本。
fn markdown_tool_text(app: &App) -> String {
    app.toolkit
        .generic
        .input
        .and_then(|id| app.editor.documents.iter().find(|doc| doc.id == id))
        .and_then(|doc| doc.text().rope())
        .map(|rope| rope.to_string())
        .unwrap_or_default()
}

/// 计算 Markdown 文档统计（词数 / 字符数 / 行数 / 阅读时长）。
fn markdown_stats_text(text: &str) -> String {
    let chars = text.chars().count();
    let lines = if text.is_empty() {
        1
    } else {
        text.split('\n').count()
    };
    let cjk = text
        .chars()
        .filter(|ch| matches!(*ch as u32, 0x4e00..=0x9fff | 0x3040..=0x30ff | 0xac00..=0xd7af))
        .count();
    let latin = text
        .split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'))
        .filter(|word| !word.is_empty())
        .count();
    let words = cjk + latin;
    let minutes = words.div_ceil(200);
    let summary = t!(
        "tools-markdown-status-summary",
        words = words as u64,
        chars = chars as u64,
        lines = lines as u64
    );
    if minutes > 0 {
        format!(
            "{summary} · {}",
            t!("tools-markdown-reading-time", minutes = minutes as u64)
        )
    } else {
        summary
    }
}

/// 绘制 Markdown 工具栏：格式按钮、大纲开关与文档统计。
fn draw_markdown_toolbar(
    app: &mut App,
    frame: &mut Frame<'_>,
    x: f32,
    max_x: f32,
    y: f32,
    area: Rect,
) {
    let height = 24.0;
    let top = y + (SIMPLE_ROW_H - height) / 2.0;
    let labels = ["B", "I", "S", "`", "H1", "H2", "❝", "•", "1.", "☑", "▦"];
    let mut cx = x;
    for (index, label) in labels.iter().enumerate() {
        if cx + 24.0 > max_x {
            break;
        }
        let rect = Rect::new(cx, top, 24.0, height);
        let hit = ToolkitHit::MarkdownFormat(index);
        draw_simple_button(app, frame, rect, label, hit, area);
        cx += 26.0;
    }
    let outline_label = t!("tools-markdown-outline");
    let outline_w = frame.measure(Font::ui(app.fonts.ui_small), outline_label) + 18.0;
    if cx + outline_w <= max_x {
        let rect = Rect::new(cx, top, outline_w, height);
        let hit = ToolkitHit::MarkdownOutlineToggle;
        let hovered = app.pointer.hover == Hover::Toolkit(hit);
        {
            let p = &*app.palette;
            if app.toolkit.markdown_outline {
                frame.rect_clipped(rect, RADIUS_ROW, p.selected, area);
                let border = Stroke::rounded_rect(rect, RADIUS_ROW);
                frame.stroke(&border, 1.0, p.accent, area);
            } else if hovered {
                frame.rect_clipped(rect, RADIUS_ROW, p.hover, area);
            }
        }
        let text_w = frame.measure(Font::ui(app.fonts.ui_small), outline_label);
        ui_text_small(
            frame,
            app,
            rect.x + (rect.w - text_w) / 2.0,
            rect,
            outline_label,
            if app.toolkit.markdown_outline || hovered {
                app.palette.text
            } else {
                app.palette.text_muted
            },
            area,
        );
        app.hits.toolkit.push((rect, hit));
        cx += outline_w + 10.0;
    }
    let stats = markdown_stats_text(&markdown_tool_text(app));
    let stats_w = frame.measure(Font::ui(app.fonts.ui_small), &stats);
    let start = max_x - stats_w;
    if start >= cx + 8.0 {
        let shown = ellipsize(frame, &stats, app.fonts.ui_small, max_x - start);
        ui_text_small(
            frame,
            app,
            start,
            Rect::new(start, y, max_x - start, SIMPLE_ROW_H),
            &shown,
            app.palette.text_muted,
            area,
        );
    }
}

/// 绘制 Markdown 工具的多文档标签栏与「+」新建按钮（可横向滚动，激活标签自动滚入）。
fn draw_markdown_doc_tabs(
    app: &mut App,
    frame: &mut Frame<'_>,
    x: f32,
    max_x: f32,
    y: f32,
    area: Rect,
) {
    let height = 24.0;
    let top = y + (SIMPLE_ROW_H - height) / 2.0;
    let menu_rect = Rect::new(x, top, crate::app::toolkit::TOOL_MENU_W, height);
    draw_tool_menu_button(
        app,
        frame,
        menu_rect,
        t!("menu-file"),
        crate::app::ToolMenuKind::MarkdownFile,
        ToolkitHit::MarkdownFileMenu,
        area,
    );
    let x = menu_rect.right() + 8.0;
    let active = app.markdown_active_index();
    let tabs: Vec<(usize, String, bool, bool)> = app
        .markdown_sorted_doc_indices()
        .into_iter()
        .filter_map(|index| {
            app.toolkit
                .markdown_docs
                .get(index)
                .map(|doc| (index, doc.title.clone(), doc.pinned, doc.is_dirty()))
        })
        .collect();
    let plus_w = 26.0_f32;
    let tab_limit = (max_x - plus_w - 4.0).max(x);
    let tab_rect_area = Rect::new(x, top, (tab_limit - x).max(0.0), height);
    let labels: Vec<String> = tabs
        .iter()
        .map(|(_, title, _, dirty)| {
            if *dirty {
                format!("{title} ●")
            } else {
                title.clone()
            }
        })
        .collect();
    let widths: Vec<f32> = labels
        .iter()
        .map(|label| {
            let text_w = frame.measure(Font::ui(app.fonts.ui_small), label);
            (text_w + 52.0).clamp(96.0, 190.0)
        })
        .collect();
    let total_w: f32 = widths.iter().map(|width| width + 4.0).sum();
    let max_scroll = (total_w - tab_rect_area.w).max(0.0);
    app.toolkit.markdown_tab_max_scroll = max_scroll;
    app.toolkit.markdown_tab_rect = Some(tab_rect_area);
    if app.toolkit.markdown_tab_seen_active != active {
        app.toolkit.markdown_tab_seen_active = active;
        if let Some(position) = tabs.iter().position(|(index, ..)| Some(*index) == active) {
            let start: f32 = widths[..position].iter().map(|width| width + 4.0).sum();
            let end = start + widths[position];
            let mut scroll = app.toolkit.markdown_tab_scroll;
            if start < scroll {
                scroll = start;
            }
            if end > scroll + tab_rect_area.w {
                scroll = end - tab_rect_area.w;
            }
            app.toolkit.markdown_tab_scroll = scroll.clamp(0.0, max_scroll);
        }
    }
    let scroll = app.toolkit.markdown_tab_scroll.clamp(0.0, max_scroll);
    app.toolkit.markdown_tab_scroll = scroll;
    let clip = Rect::new(x, y, (tab_limit - x).max(0.0), SIMPLE_ROW_H);
    let mut cx = x - scroll;
    for ((index, title, pinned, dirty), width) in tabs.into_iter().zip(widths).take(labels.len()) {
        let rect = Rect::new(cx, top, width, height);
        cx += width + 4.0;
        if rect.right() <= tab_rect_area.x || rect.x >= tab_rect_area.right() {
            continue;
        }
        let tab_hit = ToolkitHit::MarkdownTab(index);
        let close_hit = ToolkitHit::MarkdownTabClose(index);
        let is_active = active == Some(index);
        let hovered = app.pointer.hover == Hover::Toolkit(tab_hit);
        let close_hovered = app.pointer.hover == Hover::Toolkit(close_hit);
        {
            let p = &*app.palette;
            let fill = if is_active {
                p.selected
            } else if hovered {
                p.hover
            } else {
                p.sidebar_bg
            };
            frame.rect_clipped(rect, RADIUS_ROW, fill, clip);
            let border = Stroke::rounded_rect(rect, RADIUS_ROW);
            frame.stroke(
                &border,
                1.0,
                if is_active || hovered {
                    p.accent
                } else {
                    p.border
                },
                clip,
            );
        }
        let close = Rect::new(rect.right() - 22.0, rect.y + 3.0, 18.0, 18.0);
        let icon_x = rect.x + 12.0;
        if pinned {
            icons::pin(
                frame,
                (icon_x, rect.y + rect.h / 2.0),
                app.palette.accent,
                clip,
            );
        }
        let text_x = if pinned { rect.x + 24.0 } else { rect.x + 10.0 };
        let room = (close.x - text_x - 4.0).max(1.0);
        let label = if dirty { format!("{title} ●") } else { title };
        let renaming = app
            .toolkit
            .markdown_tab_rename
            .as_ref()
            .is_some_and(|(rename_index, _)| *rename_index == index);
        if renaming {
            if let Some((_, mut field)) = app.toolkit.markdown_tab_rename.take() {
                let field_rect = Rect::new(text_x, rect.y, room, rect.h);
                let caret = draw_bar_field(app, frame, field_rect, &mut field, "", true);
                app.toolkit.markdown_tab_rename = Some((index, field));
                if let Some(caret) = caret {
                    app.ime.cursor = Some(caret);
                }
            }
        } else {
            let shown = ellipsize(frame, &label, app.fonts.ui_small, room);
            let color = if is_active || hovered {
                app.palette.text
            } else {
                app.palette.text_muted
            };
            ui_text_small(
                frame,
                app,
                text_x,
                Rect::new(text_x, rect.y, room, rect.h),
                &shown,
                color,
                clip,
            );
        }
        if close_hovered {
            frame.rect_clipped(close, RADIUS_ROW, app.palette.hover, clip);
        }
        icons::close(
            frame,
            (close.x + close.w / 2.0, close.y + close.h / 2.0),
            4.5,
            if close_hovered {
                app.palette.text
            } else {
                app.palette.text_muted
            },
            clip,
        );
        let close_rect = close.intersect(clip);
        if close_rect.w > 0.0 && close_rect.h > 0.0 {
            app.hits.toolkit.push((close_rect, close_hit));
        }
        let tab_rect =
            Rect::new(rect.x, rect.y, (close.x - rect.x).max(0.0), rect.h).intersect(clip);
        if tab_rect.w > 0.0 && tab_rect.h > 0.0 {
            app.hits.toolkit.push((tab_rect, tab_hit));
        }
    }
    let plus = Rect::new(max_x - plus_w, top, plus_w, height);
    let hovered = app.pointer.hover == Hover::Toolkit(ToolkitHit::MarkdownTabNew);
    {
        let p = &*app.palette;
        frame.rect_clipped(
            plus,
            RADIUS_ROW,
            if hovered { p.hover } else { p.sidebar_bg },
            area,
        );
        let border = Stroke::rounded_rect(plus, RADIUS_ROW);
        frame.stroke(
            &border,
            1.0,
            if hovered { p.accent } else { p.border },
            area,
        );
    }
    let label = "+";
    let w = frame.measure(Font::ui(app.fonts.ui_small), label);
    let color = if hovered {
        app.palette.text
    } else {
        app.palette.text_muted
    };
    ui_text_small(
        frame,
        app,
        plus.x + (plus.w - w) / 2.0,
        plus,
        label,
        color,
        area,
    );
    app.hits
        .toolkit
        .push((plus.intersect(area), ToolkitHit::MarkdownTabNew));
}

/// 绘制 Markdown 大纲面板（输入窗格右侧，点击标题跳转）。
pub(super) fn draw_markdown_outline(app: &mut App, frame: &mut Frame<'_>) {
    if !app.toolkit.markdown_outline {
        return;
    }
    let input = simple_input_rect(app);
    if input.w < 140.0 || input.h < 60.0 {
        return;
    }
    let panel_w = 190.0_f32.min(input.w * 0.45);
    let panel = Rect::new(input.right() - panel_w, input.y, panel_w, input.h);
    app.toolkit.markdown_outline_rect = Some(panel);
    let palette = std::sync::Arc::clone(&app.palette);
    let p = &*palette;
    frame.rect_clipped(panel, 0.0, p.sidebar_bg, panel);
    frame.rect(Rect::new(panel.x, panel.y, 1.0, panel.h), p.border);
    let header = Rect::new(panel.x, panel.y, panel.w, 26.0);
    ui_text_small(
        frame,
        app,
        header.x + 10.0,
        header,
        t!("tools-markdown-outline"),
        p.text_muted,
        panel,
    );
    app.hits
        .toolkit_overlay
        .push((header, ToolkitHit::MarkdownOutlineToggle));
    let list = Rect::new(
        panel.x,
        header.bottom(),
        panel.w,
        (panel.bottom() - header.bottom()).max(0.0),
    );
    let text = markdown_tool_text(app);
    let headings = crate::app::toolkit::markdown_doc_headings(&text);
    let row_h = 22.0_f32;
    let total = headings.len() as f32 * row_h;
    app.toolkit.markdown_outline_max_scroll = (total - list.h).max(0.0);
    app.toolkit.markdown_outline_scroll = app
        .toolkit
        .markdown_outline_scroll
        .clamp(0.0, app.toolkit.markdown_outline_max_scroll);
    if headings.is_empty() {
        let empty = t!("tools-markdown-outline-empty");
        let shown = ellipsize(frame, empty, app.fonts.ui_small, (list.w - 16.0).max(1.0));
        ui_text_small(
            frame,
            app,
            list.x + 8.0,
            Rect::new(list.x + 8.0, list.y + 8.0, list.w - 16.0, 20.0),
            &shown,
            p.text_dim,
            list,
        );
    } else {
        let mut y = list.y - app.toolkit.markdown_outline_scroll;
        for (index, heading) in headings.iter().enumerate() {
            let row = Rect::new(list.x, y, list.w, row_h);
            y += row_h;
            if row.bottom() <= list.y {
                continue;
            }
            if row.y >= list.bottom() {
                break;
            }
            let visible = row.intersect(list);
            let hit = ToolkitHit::MarkdownOutlineItem(index);
            let hovered = app.pointer.hover == Hover::Toolkit(hit);
            if hovered {
                frame.rect_clipped(visible, RADIUS_ROW, p.hover, list);
            }
            let indent = (heading.level.saturating_sub(1) as f32 * 10.0).min(list.w * 0.4);
            let room = (list.w - indent - 14.0).max(1.0);
            let text = ellipsize(frame, &heading.text, app.fonts.ui_small, room);
            ui_text_small(
                frame,
                app,
                list.x + 8.0 + indent,
                visible,
                &text,
                if hovered { p.text } else { p.text_muted },
                list,
            );
            app.hits.toolkit_overlay.push((visible, hit));
        }
    }
    if app.toolkit.message.is_some() {
        // 消息由侧栏显示；大纲面板只负责遮挡点击。
    }
    app.hits
        .toolkit_overlay
        .push((panel, ToolkitHit::SimplePreviewPane));
}

/// 绘制 Markdown 文档标签的右键菜单（重命名 / 固定 / 关闭）。
pub(super) fn draw_markdown_tab_menu(app: &mut App, frame: &mut Frame<'_>) {
    let Some(menu) = app.toolkit.markdown_tab_menu else {
        return;
    };
    let Some(pinned) = app
        .toolkit
        .markdown_docs
        .get(menu.index)
        .map(|doc| doc.pinned)
    else {
        return;
    };
    let items = [
        (
            t!("tools-markdown-tab-activate").to_owned(),
            ToolkitHit::MarkdownTabMenuActivate(menu.index),
        ),
        (
            t!("tools-json-tab-rename").to_owned(),
            ToolkitHit::MarkdownTabMenuRename(menu.index),
        ),
        (
            if pinned {
                t!("tools-json-tab-unpin").to_owned()
            } else {
                t!("tools-json-tab-pin").to_owned()
            },
            ToolkitHit::MarkdownTabMenuPin(menu.index),
        ),
        (
            t!("tools-json-tab-close").to_owned(),
            ToolkitHit::MarkdownTabMenuClose(menu.index),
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
        if index == 3 {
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
        .push((window, ToolkitHit::MarkdownTabMenuDismiss));
}

/// 绘制配置面板中的一个小按钮。
fn draw_simple_button(
    app: &mut App,
    frame: &mut Frame<'_>,
    rect: Rect,
    label: &str,
    hit: ToolkitHit,
    clip: Rect,
) {
    let p = &*app.palette;
    let hovered = app.pointer.hover == Hover::Toolkit(hit);
    frame.rect_clipped(
        rect,
        RADIUS_ROW,
        if hovered { p.hover } else { p.sidebar_bg },
        clip,
    );
    let border = Stroke::rounded_rect(rect, RADIUS_ROW);
    frame.stroke(
        &border,
        1.0,
        if hovered { p.accent } else { p.border },
        clip,
    );
    let text_w = frame.measure(Font::ui(app.fonts.ui_small), label);
    ui_text_small(
        frame,
        app,
        rect.x + (rect.w - text_w) / 2.0,
        rect,
        label,
        if hovered { p.text } else { p.text_muted },
        clip,
    );
    app.hits.toolkit.push((rect, hit));
}

/// Regex Lab 右侧面板的宽度（逻辑像素）。
const REGEX_PANEL_W: f32 = 360.0;
/// 分类标题行高度。
const REGEX_CATEGORY_H: f32 = 24.0;
/// 条目行高度（两行文字：语法/表达式 + 说明）。
const REGEX_ITEM_H: f32 = 34.0;

/// 绘制 Regex Lab 的快速参考 / 常用模板面板。
pub(super) fn draw_regex_panel(app: &mut App, frame: &mut Frame<'_>) {
    let Some(panel) = app.toolkit.regex_panel else {
        return;
    };
    let l = app.layout;
    let window = l.window;
    let config = config_h(
        "regex_tester",
        &app.toolkit.simple.choices,
        &app.toolkit.simple.toggles,
        app.toolkit.simple_matrix,
    );
    let top = l.top_bar.y + config + TOOL_HEADER_H + 4.0;
    let width = REGEX_PANEL_W.min((window.w - 16.0).max(240.0));
    let x = (window.right() - width - 8.0).max(window.x + 8.0);
    let height = (l.status.y - top - 8.0).max(160.0);
    let rect = Rect::new(x, top, width, height);
    let clip = window;
    let palette = std::sync::Arc::clone(&app.palette);
    let p = &*palette;
    let english = winc_i18n::locale() == Locale::EnUs;

    frame.rect_clipped(rect, RADIUS_ROW, p.sidebar_bg, clip);
    let border = Stroke::rounded_rect(rect, RADIUS_ROW);
    frame.stroke(&border, 1.0, p.border, clip);

    // 顶部页签：快速参考 / 常用模板，右侧关闭按钮。
    let tabs = [
        (RegexPanel::Reference, t!("tools-regex-reference")),
        (RegexPanel::Templates, t!("tools-regex-templates")),
    ];
    let mut tab_x = rect.x + 8.0;
    for (kind, label) in tabs {
        let tab_w = frame.measure(Font::ui(app.fonts.ui_small), label) + 20.0;
        let tab = Rect::new(tab_x, rect.y + 4.0, tab_w, 26.0);
        let selected = kind == panel;
        let hovered = app.pointer.hover == Hover::Toolkit(ToolkitHit::RegexPanelTab(kind));
        if selected {
            frame.rect_clipped(
                Rect::new(tab.x + 8.0, tab.bottom() - 2.0, tab.w - 16.0, 2.0),
                1.0,
                p.accent,
                clip,
            );
        }
        ui_text_small(
            frame,
            app,
            tab.x + 10.0,
            tab,
            label,
            if selected || hovered {
                p.text
            } else {
                p.text_muted
            },
            clip,
        );
        app.hits
            .toolkit_overlay
            .push((tab, ToolkitHit::RegexPanelTab(kind)));
        tab_x += tab_w + 4.0;
    }
    let close_rect = Rect::new(rect.right() - 30.0, rect.y + 6.0, 22.0, 22.0);
    {
        let hovered = app.pointer.hover == Hover::Toolkit(ToolkitHit::RegexPanelClose);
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
            .push((close_rect, ToolkitHit::RegexPanelClose));
    }
    frame.rect(
        Rect::new(rect.x + 8.0, rect.y + 34.0, rect.w - 16.0, 1.0),
        p.border,
    );

    let list_top = rect.y + 38.0;
    let list_h = (rect.bottom() - list_top).max(0.0);
    let list_clip = Rect::new(rect.x, list_top, rect.w, list_h);
    let collapsed = app.toolkit.regex_panel_collapsed;
    let total = regex_panel_content_height(panel, &collapsed);
    let max_scroll = (total - list_h).max(0.0);
    app.toolkit.regex_panel_max_scroll = max_scroll;
    let scroll = app.toolkit.regex_panel_scroll.clamp(0.0, max_scroll);
    app.toolkit.regex_panel_scroll = scroll;
    app.toolkit.regex_panel_rect = Some(rect);

    let mut y = list_top + 4.0 - scroll;
    match panel {
        RegexPanel::Reference => {
            for (category_index, category) in winc_toolkit::regex_reference::QUICK_REFERENCE
                .iter()
                .enumerate()
            {
                let is_collapsed = collapsed.get(category_index).copied().unwrap_or(false);
                draw_regex_category(
                    app,
                    frame,
                    rect,
                    &mut y,
                    list_clip,
                    p,
                    category.zh,
                    category.en,
                    english,
                    is_collapsed,
                    category_index,
                );
                if is_collapsed {
                    continue;
                }
                for (item_index, token) in category.tokens.iter().enumerate() {
                    let row = Rect::new(rect.x + 6.0, y, rect.w - 12.0, REGEX_ITEM_H - 2.0);
                    if row.bottom() > list_top && row.y < rect.bottom() {
                        let hit = ToolkitHit::RegexPanelPick(category_index, item_index);
                        let hovered = app.pointer.hover == Hover::Toolkit(hit);
                        if hovered {
                            frame.rect_clipped(row, RADIUS_ROW, p.hover, list_clip);
                        }
                        let syntax =
                            ellipsize(frame, token.syntax, app.fonts.ui_small, row.w - 16.0);
                        ui_text_small(
                            frame,
                            app,
                            row.x + 8.0,
                            Rect::new(row.x + 8.0, row.y, row.w - 16.0, 16.0),
                            &syntax,
                            if hovered { p.text } else { p.text_muted },
                            list_clip,
                        );
                        let desc = ellipsize(
                            frame,
                            if english { token.en } else { token.zh },
                            app.fonts.ui_small,
                            row.w - 16.0,
                        );
                        ui_text_small(
                            frame,
                            app,
                            row.x + 8.0,
                            Rect::new(row.x + 8.0, row.y + 15.0, row.w - 16.0, 16.0),
                            &desc,
                            p.text_dim,
                            list_clip,
                        );
                        let hit_rect = row.intersect(list_clip);
                        if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
                            app.hits.toolkit_overlay.push((hit_rect, hit));
                        }
                    }
                    y += REGEX_ITEM_H;
                }
            }
        }
        RegexPanel::Templates => {
            for (category_index, category) in
                winc_toolkit::regex_reference::TEMPLATES.iter().enumerate()
            {
                let is_collapsed = collapsed.get(category_index).copied().unwrap_or(false);
                draw_regex_category(
                    app,
                    frame,
                    rect,
                    &mut y,
                    list_clip,
                    p,
                    category.zh,
                    category.en,
                    english,
                    is_collapsed,
                    category_index,
                );
                if is_collapsed {
                    continue;
                }
                for (item_index, template) in category.templates.iter().enumerate() {
                    let row = Rect::new(rect.x + 6.0, y, rect.w - 12.0, REGEX_ITEM_H - 2.0);
                    if row.bottom() > list_top && row.y < rect.bottom() {
                        let hit = ToolkitHit::RegexPanelPick(category_index, item_index);
                        let hovered = app.pointer.hover == Hover::Toolkit(hit);
                        if hovered {
                            frame.rect_clipped(row, RADIUS_ROW, p.hover, list_clip);
                        }
                        let header = format!("/{}/{}", template.pattern, template.flags);
                        let header = ellipsize(frame, &header, app.fonts.ui_small, row.w - 16.0);
                        ui_text_small(
                            frame,
                            app,
                            row.x + 8.0,
                            Rect::new(row.x + 8.0, row.y, row.w - 16.0, 16.0),
                            &header,
                            if hovered { p.text } else { p.text_muted },
                            list_clip,
                        );
                        let desc = ellipsize(
                            frame,
                            if english { template.en } else { template.zh },
                            app.fonts.ui_small,
                            row.w - 16.0,
                        );
                        ui_text_small(
                            frame,
                            app,
                            row.x + 8.0,
                            Rect::new(row.x + 8.0, row.y + 15.0, row.w - 16.0, 16.0),
                            &desc,
                            p.text_dim,
                            list_clip,
                        );
                        let hit_rect = row.intersect(list_clip);
                        if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
                            app.hits.toolkit_overlay.push((hit_rect, hit));
                        }
                    }
                    y += REGEX_ITEM_H;
                }
            }
        }
    }

    // 空白区域拦截点击，避免落到下方的编辑器。
    app.hits
        .toolkit_overlay
        .push((window, ToolkitHit::RegexPanelBlock));
}

/// 绘制 Regex Lab 面板的分类标题，返回后 `y` 前进一行。
#[allow(clippy::too_many_arguments)]
fn draw_regex_category(
    app: &mut App,
    frame: &mut Frame<'_>,
    panel: Rect,
    y: &mut f32,
    list_clip: Rect,
    p: &winc_theme::Palette,
    zh: &str,
    en: &str,
    english: bool,
    collapsed: bool,
    index: usize,
) {
    let row = Rect::new(panel.x + 6.0, *y, panel.w - 12.0, REGEX_CATEGORY_H - 2.0);
    if row.bottom() > list_clip.y && row.y < list_clip.bottom() {
        let hit = ToolkitHit::RegexPanelCategory(index);
        let hovered = app.pointer.hover == Hover::Toolkit(hit);
        if hovered {
            frame.rect_clipped(row, RADIUS_ROW, p.hover, list_clip);
        }
        let direction = if collapsed {
            icons::Direction::Right
        } else {
            icons::Direction::Down
        };
        icons::chevron(
            frame,
            (row.x + 10.0, row.y + row.h / 2.0),
            5.0,
            direction,
            p.text_muted,
            list_clip,
        );
        let label = ellipsize(
            frame,
            if english { en } else { zh },
            app.fonts.ui_small,
            row.w - 28.0,
        );
        ui_text_small(
            frame,
            app,
            row.x + 22.0,
            row,
            &label,
            p.text_muted,
            list_clip,
        );
        let hit_rect = row.intersect(list_clip);
        if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
            app.hits.toolkit_overlay.push((hit_rect, hit));
        }
    }
    *y += REGEX_CATEGORY_H;
}

/// 面板内容总高度（用于滚动上限）。
fn regex_panel_content_height(panel: RegexPanel, collapsed: &[bool; 9]) -> f32 {
    let mut height = 8.0;
    match panel {
        RegexPanel::Reference => {
            for (index, category) in winc_toolkit::regex_reference::QUICK_REFERENCE
                .iter()
                .enumerate()
            {
                height += REGEX_CATEGORY_H;
                if !collapsed.get(index).copied().unwrap_or(false) {
                    height += category.tokens.len() as f32 * REGEX_ITEM_H;
                }
            }
        }
        RegexPanel::Templates => {
            for (index, category) in winc_toolkit::regex_reference::TEMPLATES.iter().enumerate() {
                height += REGEX_CATEGORY_H;
                if !collapsed.get(index).copied().unwrap_or(false) {
                    height += category.templates.len() as f32 * REGEX_ITEM_H;
                }
            }
        }
    }
    height
}

/// 返回通用工具输出窗格的屏幕区域。
fn simple_output_rect(app: &App) -> Rect {
    let Some(id) = app.toolkit.generic.output else {
        return app.layout.editor;
    };
    app.panes
        .rects
        .iter()
        .find(|pane| app.editor.pane_tabs(pane.id).0.contains(&id))
        .map_or(app.layout.editor, |pane| pane.editor)
}

/// 返回通用工具输入窗格的屏幕区域。
fn simple_input_rect(app: &App) -> Rect {
    let Some(id) = app.toolkit.generic.input else {
        return app.layout.editor;
    };
    app.panes
        .rects
        .iter()
        .find(|pane| app.editor.pane_tabs(pane.id).0.contains(&id))
        .map_or(app.layout.editor, |pane| pane.editor)
}

/// 在输出窗格上绘制通用工具的原生图片预览（二维码 / 色盲四宫格 / PNG 压缩对比）。
pub(super) fn draw_simple_preview(app: &mut App, frame: &mut Frame<'_>) {
    if matches!(app.toolkit.simple_preview, Some(SimplePreview::Pdf)) {
        let area = app.layout.editor;
        super::pdf_workspace::draw_pdf_workspace(app, frame, area);
        return;
    }
    if matches!(app.toolkit.simple_preview, Some(SimplePreview::Pptx)) {
        let area = app.layout.editor;
        super::pptx_preview::draw_pptx_workspace(app, frame, area);
        return;
    }
    if matches!(app.toolkit.simple_preview, Some(SimplePreview::Docx)) {
        let area = app.layout.editor;
        super::docx_pages::draw_docx_pages(app, frame, area);
        return;
    }
    let Some(preview) = app.toolkit.simple_preview.clone() else {
        return;
    };
    let area = if matches!(preview, SimplePreview::SourceImage(_)) {
        simple_input_rect(app)
    } else {
        simple_output_rect(app)
    };
    if area.w <= 8.0 || area.h <= 8.0 {
        return;
    }
    let palette = std::sync::Arc::clone(&app.palette);
    let p = &*palette;
    frame.rect(area, p.editor_bg);
    app.toolkit.simple_table_rect = None;

    match preview {
        SimplePreview::QrCode(pixels) => {
            let pad = 18.0;
            let card = Rect::new(
                area.x + pad,
                area.y + pad,
                (area.w - pad * 2.0).max(1.0),
                (area.h - pad * 2.0).max(1.0),
            );
            frame.rect_clipped(card, RADIUS_ROW, cpui_render::Color::hex(0xFF_FFFF), area);
            let image = Rect::new(
                card.x + 16.0,
                card.y + 16.0,
                (card.w - 32.0).max(1.0),
                (card.h - 32.0).max(1.0),
            );
            draw_preview_pixels(frame, image, &pixels, area);
        }
        SimplePreview::ColorBlindness {
            original,
            protanopia,
            deuteranopia,
            tritanopia,
            achromatopsia,
        } => {
            let pad = 14.0_f32;
            let gap = 10.0_f32;
            let mut cells = vec![
                (original, t!("tools-preview-original").to_string()),
                (protanopia, t!("tools-preview-protanopia").to_string()),
                (deuteranopia, t!("tools-preview-deuteranopia").to_string()),
                (tritanopia, t!("tools-preview-tritanopia").to_string()),
            ];
            if let Some(pixels) = achromatopsia {
                cells.push((pixels, t!("tools-preview-achromatopsia").to_string()));
            }
            let columns = if cells.len() > 4 { 3 } else { 2 };
            let rows = cells.len().div_ceil(columns).max(1);
            let cell_w =
                ((area.w - pad * 2.0 - gap * (columns as f32 - 1.0)) / columns as f32).max(1.0);
            let cell_h = ((area.h - pad * 2.0 - gap * (rows as f32 - 1.0)) / rows as f32).max(1.0);
            for (index, (pixels, label)) in cells.into_iter().enumerate() {
                let column = index % columns;
                let row = index / columns;
                let cell = Rect::new(
                    area.x + pad + column as f32 * (cell_w + gap),
                    area.y + pad + row as f32 * (cell_h + gap),
                    cell_w,
                    cell_h,
                );
                draw_preview_cell(app, frame, cell, &label, &pixels, area);
            }
        }
        SimplePreview::PngCompare {
            before,
            before_bytes,
            after,
            after_bytes,
            saving,
            colors_used,
        } => {
            let pad = 14.0_f32;
            let gap = 12.0_f32;
            let footer_h = 26.0_f32;
            let cell_w = ((area.w - pad * 2.0 - gap) / 2.0).max(1.0);
            let cell_h = (area.h - pad * 2.0 - footer_h).max(1.0);
            let before_label = format!(
                "{} · {}",
                t!("tools-preview-original"),
                t!("tools-preview-bytes", bytes = before_bytes)
            );
            let mut after_label = format!(
                "{} · {} · {}",
                t!("tools-preview-compressed"),
                t!("tools-preview-bytes", bytes = after_bytes),
                t!("tools-preview-saving", percent = format!("{saving:.1}"))
            );
            if let Some(colors) = colors_used {
                after_label.push_str(&format!(
                    " · {}",
                    t!("tools-preview-colors", count = colors as u64)
                ));
            }
            let left = Rect::new(area.x + pad, area.y + pad, cell_w, cell_h);
            let right = Rect::new(left.right() + gap, left.y, cell_w, cell_h);
            draw_preview_cell(app, frame, left, &before_label, &before, area);
            draw_preview_cell(app, frame, right, &after_label, &after, area);
            let footer = Rect::new(
                area.x + pad,
                left.bottom() + 2.0,
                (area.w - pad * 2.0).max(1.0),
                footer_h - 4.0,
            );
            let status = ellipsize(frame, &after_label, app.fonts.ui_small, footer.w);
            ui_text_small(
                frame,
                app,
                footer.x,
                footer,
                &status,
                app.palette.text_muted,
                area,
            );
        }
        SimplePreview::Color { hex, shades, rows } => {
            let pad = 14.0_f32;
            let inner_w = (area.w - pad * 2.0).max(1.0);
            let swatch = Rect::new(
                area.x + pad,
                area.y + pad,
                inner_w,
                (area.h * 0.22).clamp(48.0, 96.0),
            );
            frame.rect_clipped(swatch, RADIUS_ROW, p.sidebar_bg, area);
            if let Some(color) = preview_hex_color(&hex) {
                frame.rect_clipped(
                    Rect::new(
                        swatch.x + 1.0,
                        swatch.y + 1.0,
                        (swatch.w - 2.0).max(1.0),
                        (swatch.h - 2.0).max(1.0),
                    ),
                    RADIUS_ROW,
                    color,
                    area,
                );
            }
            let border = Stroke::rounded_rect(swatch, RADIUS_ROW);
            frame.stroke(&border, 1.0, p.border, area);
            let sample_text = format!("{} · {hex}", t!("tools-preview-color-sample"));
            let sample_label = ellipsize(frame, &sample_text, app.fonts.ui_small, swatch.w - 20.0);
            ui_text_small(
                frame,
                app,
                swatch.x + 10.0,
                Rect::new(swatch.x + 10.0, swatch.y + 4.0, swatch.w - 20.0, 16.0),
                &sample_label,
                p.text_muted,
                area,
            );

            let shade_y = swatch.bottom() + 8.0;
            let segment_w = inner_w / shades.len().max(1) as f32;
            for (index, shade) in shades.iter().enumerate() {
                if let Some(color) = preview_hex_color(shade) {
                    let rect = Rect::new(
                        area.x + pad + index as f32 * segment_w,
                        shade_y,
                        segment_w.max(1.0),
                        22.0,
                    );
                    frame.rect_clipped(rect, 0.0, color, area);
                }
            }
            let shade_rect = Rect::new(area.x + pad, shade_y, inner_w, 22.0);
            let shade_border = Stroke::rounded_rect(shade_rect, RADIUS_ROW);
            frame.stroke(&shade_border, 1.0, p.border, area);

            let copy_label = t!("tools-preview-copy").to_string();
            let mut row_y = shade_y + 30.0;
            let row_h = 28.0_f32;
            for (index, (label, value)) in rows.iter().enumerate() {
                if row_y + row_h > area.bottom() - 4.0 {
                    break;
                }
                let row = Rect::new(area.x + pad, row_y, inner_w, row_h - 2.0);
                let hit = ToolkitHit::SimplePreviewCopy(index);
                let hovered = app.pointer.hover == Hover::Toolkit(hit);
                if hovered {
                    frame.rect_clipped(row, RADIUS_ROW, p.hover, area);
                }
                let label_w = 110.0_f32.min(row.w * 0.3);
                let label_text = ellipsize(frame, label, app.fonts.ui_small, label_w);
                ui_text_small(
                    frame,
                    app,
                    row.x + 8.0,
                    Rect::new(row.x + 8.0, row.y, label_w, row.h),
                    &label_text,
                    p.text_muted,
                    area,
                );
                let copy_w = frame.measure(Font::ui(app.fonts.ui_small), &copy_label) + 4.0;
                let value_x = row.x + 8.0 + label_w + 8.0;
                let value_w = (row.right() - copy_w - 16.0 - value_x).max(1.0);
                let value_text = ellipsize(frame, value, app.fonts.ui_small, value_w);
                ui_text_small(
                    frame,
                    app,
                    value_x,
                    Rect::new(value_x, row.y, value_w, row.h),
                    &value_text,
                    p.text,
                    area,
                );
                ui_text_small(
                    frame,
                    app,
                    row.right() - copy_w - 8.0,
                    Rect::new(row.right() - copy_w - 8.0, row.y, copy_w, row.h),
                    &copy_label,
                    if hovered { p.text } else { p.text_dim },
                    area,
                );
                let hit_rect = row.intersect(area);
                if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
                    app.hits.toolkit_overlay.push((hit_rect, hit));
                }
                row_y += row_h;
            }
        }
        SimplePreview::Rows { rows } => {
            let pad = 10.0_f32;
            let inner = Rect::new(
                area.x + pad,
                area.y + pad,
                (area.w - pad * 2.0).max(1.0),
                (area.h - pad * 2.0).max(1.0),
            );
            let row_h = 28.0_f32;
            let view = inner;
            let max_scroll = (rows.len() as f32 * row_h - view.h).max(0.0);
            app.toolkit.simple_table_max_scroll = max_scroll;
            let scroll = app.toolkit.simple_table_scroll.clamp(0.0, max_scroll);
            app.toolkit.simple_table_scroll = scroll;
            app.toolkit.simple_table_rect = Some(view);
            let first = (scroll / row_h).floor() as usize;
            let offset = scroll - first as f32 * row_h;
            let mut y = view.y - offset;
            let copy_label = t!("tools-preview-copy").to_string();
            for (index, (label, value)) in rows.iter().enumerate().skip(first) {
                if y >= view.bottom() {
                    break;
                }
                let row = Rect::new(view.x, y, view.w, row_h - 2.0);
                y += row_h;
                if row.bottom() <= view.y {
                    continue;
                }
                let hit = ToolkitHit::SimplePreviewCopy(index);
                let hovered = app.pointer.hover == Hover::Toolkit(hit);
                if hovered {
                    frame.rect_clipped(row, RADIUS_ROW, p.hover, area);
                }
                let label_w = 150.0_f32.min(row.w * 0.34);
                let label_text = ellipsize(frame, label, app.fonts.ui_small, label_w);
                ui_text_small(
                    frame,
                    app,
                    row.x + 8.0,
                    Rect::new(row.x + 8.0, row.y, label_w, row.h),
                    &label_text,
                    p.text_muted,
                    area,
                );
                let copy_w = frame.measure(Font::ui(app.fonts.ui_small), &copy_label) + 4.0;
                let value_x = row.x + 8.0 + label_w + 10.0;
                let value_w = (row.right() - copy_w - 16.0 - value_x).max(1.0);
                let value_text = ellipsize(frame, value, app.fonts.ui_small, value_w);
                ui_text_small(
                    frame,
                    app,
                    value_x,
                    Rect::new(value_x, row.y, value_w, row.h),
                    &value_text,
                    p.text,
                    area,
                );
                ui_text_small(
                    frame,
                    app,
                    row.right() - copy_w - 8.0,
                    Rect::new(row.right() - copy_w - 8.0, row.y, copy_w, row.h),
                    &copy_label,
                    if hovered { p.text } else { p.text_dim },
                    area,
                );
                let hit_rect = row.intersect(view);
                if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
                    app.hits.toolkit_overlay.push((hit_rect, hit));
                }
            }
        }
        SimplePreview::SourceImage(pixels) => {
            let pad = 12.0_f32;
            let inner = Rect::new(
                area.x + pad,
                area.y + pad,
                (area.w - pad * 2.0).max(1.0),
                (area.h - pad * 2.0).max(1.0),
            );
            draw_preview_pixels(frame, inner, &pixels, area);
        }
        SimplePreview::SingleImage { pixels, info } => {
            let pad = 14.0_f32;
            let footer_h = 26.0_f32;
            let image = Rect::new(
                area.x + pad,
                area.y + pad,
                (area.w - pad * 2.0).max(1.0),
                (area.h - pad * 2.0 - footer_h).max(1.0),
            );
            draw_preview_pixels(frame, image, &pixels, area);
            let footer = Rect::new(
                area.x + pad,
                image.bottom() + 2.0,
                (area.w - pad * 2.0).max(1.0),
                footer_h - 4.0,
            );
            let status = ellipsize(frame, &info, app.fonts.ui_small, footer.w);
            ui_text_small(
                frame,
                app,
                footer.x,
                footer,
                &status,
                app.palette.text_muted,
                area,
            );
        }
        SimplePreview::ImageCompare {
            before,
            after,
            info,
        } => {
            let pad = 14.0_f32;
            let gap = 12.0_f32;
            let footer_h = 26.0_f32;
            let cell_w = ((area.w - pad * 2.0 - gap) / 2.0).max(1.0);
            let cell_h = (area.h - pad * 2.0 - footer_h).max(1.0);
            let left = Rect::new(area.x + pad, area.y + pad, cell_w, cell_h);
            let right = Rect::new(left.right() + gap, left.y, cell_w, cell_h);
            let before_label = t!("tools-preview-original").to_string();
            let after_label = t!("tools-preview-converted").to_string();
            draw_preview_cell(app, frame, left, &before_label, &before, area);
            draw_preview_cell(app, frame, right, &after_label, &after, area);
            let footer = Rect::new(
                area.x + pad,
                left.bottom() + 2.0,
                (area.w - pad * 2.0).max(1.0),
                footer_h - 4.0,
            );
            let status = ellipsize(frame, &info, app.fonts.ui_small, footer.w);
            ui_text_small(
                frame,
                app,
                footer.x,
                footer,
                &status,
                app.palette.text_muted,
                area,
            );
        }
        SimplePreview::Workbook(workbook) => {
            draw_workbook_preview(app, frame, area, &workbook);
        }
        SimplePreview::Pdf => {}
        SimplePreview::Pptx => {}
        SimplePreview::Docx => {}
        SimplePreview::Table(table) => {
            let pad = 10.0_f32;
            let inner = Rect::new(
                area.x + pad,
                area.y + pad,
                (area.w - pad * 2.0).max(1.0),
                (area.h - pad * 2.0).max(1.0),
            );
            let mut body_top = inner.y;
            if !table.summary.is_empty() || table.sortable {
                let summary_h = 26.0_f32;
                let mut actions: Vec<(String, ToolkitHit)> = vec![
                    (
                        t!("tools-table-copy-tsv").to_string(),
                        ToolkitHit::SimpleTableCopyTsv,
                    ),
                    (
                        t!("tools-table-copy-markdown").to_string(),
                        ToolkitHit::SimpleTableCopyMarkdown,
                    ),
                ];
                if table.sortable {
                    actions.push((
                        t!("tools-table-export-csv").to_string(),
                        ToolkitHit::SimpleTableExportCsv,
                    ));
                }
                let gap = 4.0_f32;
                let widths: Vec<f32> = actions
                    .iter()
                    .map(|(label, _)| frame.measure(Font::ui(app.fonts.ui_small), label) + 14.0)
                    .collect();
                let total_w: f32 = widths.iter().sum::<f32>() + gap * (actions.len() as f32 - 1.0);
                let show_actions = total_w + 24.0 <= inner.w;
                if show_actions {
                    let mut ax = inner.right() - total_w;
                    for ((label, hit), width) in actions.iter().zip(widths.iter()) {
                        let rect = Rect::new(ax, inner.y + 3.0, *width, 20.0);
                        let hovered = app.pointer.hover == Hover::Toolkit(*hit);
                        frame.rect_clipped(
                            rect,
                            RADIUS_ROW,
                            if hovered { p.hover } else { p.sidebar_bg },
                            area,
                        );
                        let label_text =
                            ellipsize(frame, label, app.fonts.ui_small, (*width - 8.0).max(1.0));
                        ui_text_small(
                            frame,
                            app,
                            rect.x + 7.0,
                            rect,
                            &label_text,
                            if hovered { p.text } else { p.text_muted },
                            area,
                        );
                        let hit_rect = rect.intersect(area);
                        if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
                            app.hits.toolkit_overlay.push((hit_rect, *hit));
                        }
                        ax += *width + gap;
                    }
                }
                let summary_w = if show_actions {
                    (inner.w - total_w - 10.0).max(1.0)
                } else {
                    inner.w
                };
                let summary = ellipsize(frame, &table.summary, app.fonts.ui_small, summary_w);
                ui_text_small(
                    frame,
                    app,
                    inner.x,
                    Rect::new(inner.x, inner.y, summary_w, summary_h),
                    &summary,
                    p.text_muted,
                    area,
                );
                body_top += summary_h;
            }
            let header_h = 26.0_f32;
            let row_h = 24.0_f32;
            let columns = table.headers.len().max(1);
            let col_w = (inner.w / columns as f32).max(110.0);
            let view = Rect::new(
                inner.x,
                body_top,
                inner.w,
                (inner.bottom() - body_top).max(1.0),
            );
            let max_scroll_x = (columns as f32 * col_w - view.w).max(0.0);
            app.toolkit.simple_table_max_scroll_x = max_scroll_x;
            let scroll_x = app.toolkit.simple_table_scroll_x.clamp(0.0, max_scroll_x);
            app.toolkit.simple_table_scroll_x = scroll_x;
            if view.h > header_h {
                let header = Rect::new(view.x, view.y, view.w, header_h);
                frame.rect_clipped(header, 0.0, p.sidebar_bg, area);
                frame.rect_clipped(
                    Rect::new(header.x, header.bottom() - 1.0, header.w, 1.0),
                    0.0,
                    p.border,
                    area,
                );
                let sort_col = app.toolkit.simple_table_sort;
                for column in 0..columns {
                    let cell_x = header.x + column as f32 * col_w - scroll_x;
                    if cell_x + col_w <= header.x || cell_x >= header.right() {
                        continue;
                    }
                    let cell = Rect::new(cell_x, header.y, col_w, header.h);
                    let hit = ToolkitHit::SimpleTableSort(column);
                    if table.sortable && app.pointer.hover == Hover::Toolkit(hit) {
                        frame.rect_clipped(cell, 0.0, p.hover, header);
                    }
                    let label = table.headers.get(column).map_or("", String::as_str);
                    let sorted = sort_col.filter(|(col, _)| *col == column);
                    let arrow_w = if sorted.is_some() { 14.0 } else { 0.0 };
                    let text = ellipsize(
                        frame,
                        label,
                        app.fonts.ui_small,
                        (cell.w - 16.0 - arrow_w).max(1.0),
                    );
                    ui_text_small(
                        frame,
                        app,
                        cell.x + 8.0,
                        cell,
                        &text,
                        if sorted.is_some() {
                            p.text
                        } else {
                            p.text_muted
                        },
                        header,
                    );
                    if let Some((_, descending)) = sorted {
                        let direction = if descending {
                            icons::Direction::Down
                        } else {
                            icons::Direction::Up
                        };
                        icons::chevron(
                            frame,
                            (cell.x + cell.w - 14.0, cell.y + cell.h / 2.0),
                            7.0,
                            direction,
                            p.text,
                            header,
                        );
                    }
                    if table.sortable {
                        let hit_rect = cell.intersect(header);
                        if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
                            app.hits.toolkit_overlay.push((hit_rect, hit));
                        }
                    }
                }
                let rows_clip = Rect::new(
                    view.x,
                    view.y + header_h,
                    view.w,
                    (view.h - header_h).max(0.0),
                );
                if rows_clip.h > 0.0 {
                    let max_scroll = (table.rows.len() as f32 * row_h - rows_clip.h).max(0.0);
                    app.toolkit.simple_table_max_scroll = max_scroll;
                    let scroll = app.toolkit.simple_table_scroll.clamp(0.0, max_scroll);
                    app.toolkit.simple_table_scroll = scroll;
                    app.toolkit.simple_table_rect = Some(view);
                    if table.rows.is_empty() {
                        let empty = t!("tools-table-empty");
                        let row = Rect::new(
                            rows_clip.x + 8.0,
                            rows_clip.y + 8.0,
                            (rows_clip.w - 16.0).max(1.0),
                            row_h,
                        );
                        ui_text_small(frame, app, row.x, row, empty, p.text_dim, area);
                    } else {
                        let first = (scroll / row_h).floor() as usize;
                        let offset = scroll - first as f32 * row_h;
                        let mut y = rows_clip.y - offset;
                        let limit = table.rows.len().min(2000);
                        for row in table.rows.iter().take(limit).skip(first) {
                            if y >= rows_clip.bottom() {
                                break;
                            }
                            if y + row_h > rows_clip.y {
                                for column in 0..columns {
                                    let cell_x = rows_clip.x + column as f32 * col_w - scroll_x;
                                    if cell_x + col_w <= rows_clip.x || cell_x >= rows_clip.right()
                                    {
                                        continue;
                                    }
                                    let cell = Rect::new(cell_x, y, col_w, row_h);
                                    let value = row.get(column).map_or("", String::as_str);
                                    let text = ellipsize(
                                        frame,
                                        value,
                                        app.fonts.ui_small,
                                        (cell.w - 16.0).max(1.0),
                                    );
                                    ui_text_small(
                                        frame,
                                        app,
                                        cell.x + 8.0,
                                        cell,
                                        &text,
                                        p.text,
                                        rows_clip,
                                    );
                                }
                                frame.rect_clipped(
                                    Rect::new(rows_clip.x, y + row_h - 1.0, rows_clip.w, 1.0),
                                    0.0,
                                    p.border,
                                    rows_clip,
                                );
                            }
                            y += row_h;
                        }
                    }
                }
            }
        }
    }

    app.hits
        .toolkit_overlay
        .push((area, ToolkitHit::SimplePreviewPane));
}

/// 工作簿网格的布局尺寸（逻辑像素）。
const WORKBOOK_ROW_H: f32 = 24.0;
const WORKBOOK_HEADER_H: f32 = 24.0;
const WORKBOOK_INDEX_W: f32 = 44.0;
const WORKBOOK_TAB_H: f32 = 28.0;
const WORKBOOK_FOOTER_H: f32 = 22.0;

/// 列序号转为 Excel 列标（0 → A，25 → Z，26 → AA）。
fn workbook_column_label(index: usize) -> String {
    let mut label = String::new();
    let mut n = index as i64;
    while n >= 0 {
        label.insert(0, (b'A' + (n % 26) as u8) as char);
        n = n / 26 - 1;
    }
    label
}

/// 绘制 Office 工作簿网格：工作表标签、行列标题、可滚动单元格与底部状态。
fn draw_workbook_preview(
    app: &mut App,
    frame: &mut Frame<'_>,
    area: Rect,
    workbook: &WorkbookPreview,
) {
    let palette = std::sync::Arc::clone(&app.palette);
    let p = &*palette;
    let pad = 10.0_f32;
    let inner = Rect::new(
        area.x + pad,
        area.y + pad,
        (area.w - pad * 2.0).max(1.0),
        (area.h - pad * 2.0).max(1.0),
    );

    // 工作表标签栏。
    let tabs = Rect::new(inner.x, inner.y, inner.w, WORKBOOK_TAB_H);
    let mut tx = tabs.x;
    let button_h = 22.0_f32;
    for (index, sheet) in workbook.sheets.iter().enumerate() {
        if tx + 48.0 > tabs.right() {
            break;
        }
        let text_w = frame.measure(Font::ui(app.fonts.ui_small), &sheet.name);
        let width = (text_w + 22.0).clamp(56.0, 160.0).min(tabs.right() - tx);
        let rect = Rect::new(tx, tabs.y + (tabs.h - button_h) / 2.0, width, button_h);
        let active = index == workbook.active;
        let hit = ToolkitHit::WorkbookSheet(index);
        let hovered = app.pointer.hover == Hover::Toolkit(hit);
        let fill = if active {
            p.selected
        } else if hovered {
            p.hover
        } else {
            p.sidebar_bg
        };
        frame.rect_clipped(rect, RADIUS_ROW, fill, area);
        let border = Stroke::rounded_rect(rect, RADIUS_ROW);
        frame.stroke(
            &border,
            1.0,
            if active || hovered {
                p.accent
            } else {
                p.border
            },
            area,
        );
        let label = ellipsize(
            frame,
            &sheet.name,
            app.fonts.ui_small,
            (rect.w - 12.0).max(1.0),
        );
        ui_text_small(
            frame,
            app,
            rect.x + 6.0,
            rect,
            &label,
            if active { p.text } else { p.text_muted },
            area,
        );
        let hit_rect = rect.intersect(area);
        if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
            app.hits.toolkit_overlay.push((hit_rect, hit));
        }
        tx += width + 4.0;
    }

    // 底部状态摘要。
    let footer = Rect::new(
        inner.x,
        inner.bottom() - WORKBOOK_FOOTER_H,
        inner.w,
        WORKBOOK_FOOTER_H,
    );
    let summary = ellipsize(frame, &workbook.summary, app.fonts.ui_small, footer.w);
    ui_text_small(frame, app, footer.x, footer, &summary, p.text_muted, area);

    // 网格区域。
    let grid = Rect::new(
        inner.x,
        tabs.bottom() + 4.0,
        inner.w,
        (footer.y - tabs.bottom() - 8.0).max(1.0),
    );
    frame.rect_clipped(grid, RADIUS_ROW, p.editor_bg, area);
    let border = Stroke::rounded_rect(grid, RADIUS_ROW);
    frame.stroke(&border, 1.0, p.border, area);
    let Some(sheet) = workbook.sheets.get(workbook.active) else {
        return;
    };
    let rows = sheet.rows.len();
    let cols = sheet.rows.iter().map(Vec::len).max().unwrap_or(0);
    if rows == 0 || cols == 0 {
        let empty = t!("tools-workbook-empty");
        ui_text_small(frame, app, grid.x + 12.0, grid, empty, p.text_dim, grid);
        app.hits
            .toolkit_overlay
            .push((grid.intersect(area), ToolkitHit::SimplePreviewPane));
        return;
    }
    let header_h = WORKBOOK_HEADER_H;
    let body = Rect::new(
        grid.x,
        grid.y + header_h,
        grid.w,
        (grid.h - header_h).max(1.0),
    );
    let mut col_widths = vec![64.0_f32; cols];
    for row in &sheet.rows {
        for (column, cell) in row.iter().enumerate().take(cols) {
            let chars = cell.chars().count().min(32) as f32;
            let needed = (chars * 8.0 + 16.0).clamp(64.0, 280.0);
            if needed > col_widths[column] {
                col_widths[column] = needed;
            }
        }
    }
    let mut col_edges = Vec::with_capacity(cols + 1);
    col_edges.push(0.0_f32);
    for width in &col_widths {
        let next = col_edges.last().copied().unwrap_or(0.0) + *width;
        col_edges.push(next);
    }
    let total_w = col_edges.last().copied().unwrap_or(0.0);
    let visible_w = (body.w - WORKBOOK_INDEX_W).max(1.0);
    let max_scroll_x = (total_w - visible_w).max(0.0);
    let max_scroll_y = (rows as f32 * WORKBOOK_ROW_H - body.h).max(0.0);
    app.toolkit.simple_table_max_scroll_x = max_scroll_x;
    app.toolkit.simple_table_max_scroll = max_scroll_y;
    let scroll_x = app.toolkit.simple_table_scroll_x.clamp(0.0, max_scroll_x);
    app.toolkit.simple_table_scroll_x = scroll_x;
    let scroll_y = app.toolkit.simple_table_scroll.clamp(0.0, max_scroll_y);
    app.toolkit.simple_table_scroll = scroll_y;
    app.toolkit.simple_table_rect = Some(grid);

    let first_col = col_edges
        .partition_point(|&edge| edge <= scroll_x)
        .saturating_sub(1)
        .min(cols.saturating_sub(1));

    // 左上角与列标题。
    let corner = Rect::new(grid.x, grid.y, WORKBOOK_INDEX_W, header_h);
    frame.rect_clipped(corner, 0.0, p.sidebar_bg, grid);
    for column in first_col..cols {
        let left = (grid.x + WORKBOOK_INDEX_W + col_edges[column] - scroll_x)
            .max(grid.x + WORKBOOK_INDEX_W);
        let right =
            (grid.x + WORKBOOK_INDEX_W + col_edges[column + 1] - scroll_x).min(grid.right());
        if right <= left {
            continue;
        }
        let cell = Rect::new(left, grid.y, right - left, header_h);
        frame.rect_clipped(cell, 0.0, p.sidebar_bg, grid);
        let label = workbook_column_label(column);
        ui_text_small(frame, app, cell.x + 6.0, cell, &label, p.text_muted, grid);
        frame.rect_clipped(
            Rect::new(cell.right() - 1.0, cell.y, 1.0, cell.h),
            0.0,
            p.border,
            grid,
        );
    }

    // 行与单元格（合并区域以左上角为锚点跨行跨列绘制，被覆盖的格子跳过）。
    let first_row = (scroll_y / WORKBOOK_ROW_H).floor() as usize;
    let row_offset = scroll_y - first_row as f32 * WORKBOOK_ROW_H;
    let mut y = body.y - row_offset;
    for row in first_row..rows {
        if y >= body.bottom() {
            break;
        }
        if y + WORKBOOK_ROW_H <= body.y {
            y += WORKBOOK_ROW_H;
            continue;
        }
        let index_cell = Rect::new(grid.x, y, WORKBOOK_INDEX_W, WORKBOOK_ROW_H);
        frame.rect_clipped(index_cell, 0.0, p.sidebar_bg, body);
        let number = (row + 1).to_string();
        ui_text_small(
            frame,
            app,
            index_cell.x + 6.0,
            index_cell,
            &number,
            p.text_muted,
            body,
        );
        frame.rect_clipped(
            Rect::new(index_cell.right() - 1.0, index_cell.y, 1.0, index_cell.h),
            0.0,
            p.border,
            body,
        );
        let mut column = first_col;
        while column < cols {
            let merge = sheet
                .merges
                .iter()
                .find(|area| area.contains(row, column))
                .copied();
            if let Some(area) = merge {
                if row != area.top || column != area.left {
                    column += 1;
                    continue;
                }
                let right_col = area.right.min(cols - 1);
                let bottom_row = area.bottom.min(rows - 1);
                let left = (grid.x + WORKBOOK_INDEX_W + col_edges[area.left] - scroll_x)
                    .max(grid.x + WORKBOOK_INDEX_W);
                let right = (grid.x + WORKBOOK_INDEX_W + col_edges[right_col + 1] - scroll_x)
                    .min(grid.right());
                let height = (bottom_row - area.top + 1) as f32 * WORKBOOK_ROW_H;
                if right > left {
                    let cell = Rect::new(left, y, right - left, height);
                    let value = sheet
                        .rows
                        .get(area.top)
                        .and_then(|cells| cells.get(area.left))
                        .map_or("", String::as_str);
                    draw_workbook_cell(
                        app, frame, workbook, value, area.top, area.left, cell, body,
                    );
                }
                column = right_col + 1;
                continue;
            }
            let left = (grid.x + WORKBOOK_INDEX_W + col_edges[column] - scroll_x)
                .max(grid.x + WORKBOOK_INDEX_W);
            let right =
                (grid.x + WORKBOOK_INDEX_W + col_edges[column + 1] - scroll_x).min(grid.right());
            if right > left {
                let cell = Rect::new(left, y, right - left, WORKBOOK_ROW_H);
                let value = sheet
                    .rows
                    .get(row)
                    .and_then(|cells| cells.get(column))
                    .map_or("", String::as_str);
                draw_workbook_cell(app, frame, workbook, value, row, column, cell, body);
            }
            column += 1;
        }
        y += WORKBOOK_ROW_H;
    }
}

/// 绘制工作簿网格中的一个单元格（合并区域的锚点覆盖整个区域）。
#[allow(clippy::too_many_arguments)]
fn draw_workbook_cell(
    app: &mut App,
    frame: &mut Frame<'_>,
    workbook: &WorkbookPreview,
    value: &str,
    row: usize,
    column: usize,
    cell: Rect,
    clip: Rect,
) {
    let palette = std::sync::Arc::clone(&app.palette);
    let p = &*palette;
    let hit = ToolkitHit::WorkbookCell(row, column);
    let selected = workbook.selected == Some((row, column));
    let editing = app
        .toolkit
        .workbook_edit
        .as_ref()
        .is_some_and(|edit| edit.row == row && edit.col == column);
    if editing {
        if let Some(mut edit) = app.toolkit.workbook_edit.take() {
            frame.rect_clipped(cell, 0.0, p.editor_bg, clip);
            let field_rect = Rect::new(
                cell.x + 1.0,
                cell.y + 1.0,
                (cell.w - 2.0).max(1.0),
                (cell.h - 2.0).max(1.0),
            );
            let caret = draw_bar_field(app, frame, field_rect, &mut edit.field, "", true);
            frame.stroke(&Stroke::rounded_rect(cell, 0.0), 1.0, p.accent, clip);
            app.toolkit.workbook_edit = Some(edit);
            if let Some(caret) = caret {
                app.ime.cursor = Some(caret);
            }
        }
    } else {
        if selected {
            frame.rect_clipped(cell, 0.0, p.selected, clip);
        } else if app.pointer.hover == Hover::Toolkit(hit) {
            frame.rect_clipped(cell, 0.0, p.hover, clip);
        }
        let text = ellipsize(frame, value, app.fonts.ui_small, (cell.w - 12.0).max(1.0));
        ui_text_small(frame, app, cell.x + 5.0, cell, &text, p.text, clip);
    }
    frame.rect_clipped(
        Rect::new(cell.right() - 1.0, cell.y, 1.0, cell.h),
        0.0,
        p.border,
        clip,
    );
    frame.rect_clipped(
        Rect::new(cell.x, cell.bottom() - 1.0, cell.w, 1.0),
        0.0,
        p.border,
        clip,
    );
    let hit_rect = cell.intersect(clip);
    if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
        app.hits.toolkit_overlay.push((hit_rect, hit));
    }
}

/// 绘制单个预览卡片：标题 + 居中缩放后的图片。
fn draw_preview_cell(
    app: &mut App,
    frame: &mut Frame<'_>,
    rect: Rect,
    label: &str,
    pixels: &winc_preview::image::Pixels,
    parent: Rect,
) {
    let palette = std::sync::Arc::clone(&app.palette);
    let p = &*palette;
    frame.rect_clipped(rect, RADIUS_ROW, p.sidebar_bg, parent);
    let border = Stroke::rounded_rect(rect, RADIUS_ROW);
    frame.stroke(&border, 1.0, p.border, parent);
    let label_row = Rect::new(rect.x + 10.0, rect.y + 4.0, (rect.w - 20.0).max(1.0), 18.0);
    let label = ellipsize(frame, label, app.fonts.ui_small, label_row.w);
    ui_text_small(
        frame,
        app,
        label_row.x,
        label_row,
        &label,
        p.text_muted,
        parent,
    );
    let image = Rect::new(
        rect.x + 8.0,
        rect.y + 24.0,
        (rect.w - 16.0).max(1.0),
        (rect.h - 30.0).max(1.0),
    );
    draw_preview_pixels(frame, image, pixels, parent);
}

/// 把 `#rrggbb`（或带 alpha 的 8 位形式）转为渲染颜色。
fn preview_hex_color(hex: &str) -> Option<cpui_render::Color> {
    let raw = hex.trim().trim_start_matches('#');
    let expanded: String = match raw.len() {
        3 | 4 => raw.chars().take(3).flat_map(|c| [c, c]).collect(),
        6 | 8 => raw.chars().take(6).collect(),
        _ => return None,
    };
    let value = u32::from_str_radix(&expanded, 16).ok()?;
    Some(cpui_render::Color::hex(value))
}

/// 在 `area` 内按原始比例居中绘制位图（不放大超过原始像素尺寸）。
fn draw_preview_pixels(
    frame: &mut Frame<'_>,
    area: Rect,
    pixels: &winc_preview::image::Pixels,
    clip: Rect,
) {
    if pixels.width == 0 || pixels.height == 0 || area.w <= 0.0 || area.h <= 0.0 {
        return;
    }
    let scale = (area.w / pixels.width as f32)
        .min(area.h / pixels.height as f32)
        .min(1.0);
    let width = (pixels.width as f32 * scale).max(1.0);
    let height = (pixels.height as f32 * scale).max(1.0);
    let dest = Rect::new(
        area.x + (area.w - width) / 2.0,
        area.y + (area.h - height) / 2.0,
        width,
        height,
    );
    frame.pixels_scaled(dest, pixels.width, pixels.height, &pixels.rgba, clip);
}
