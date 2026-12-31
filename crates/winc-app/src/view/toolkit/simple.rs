//! 通用纯文本工具页：配置面板（分段 / 开关 / 输入 / 文件选择）与输入/输出头部。

use super::*;
use crate::app::Focus;
use crate::app::toolkit::TOOL_HEADER_H;
use crate::app::toolkit::simple::{
    ACTIONS_PER_ROW, FIELDS_PER_ROW, SIMPLE_PAD_Y, SIMPLE_ROW_H, TOGGLES_PER_ROW, action_visible,
    actions, config_h, extras, field_visible, option_visible, spec, toggle_visible,
};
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
    let has_source = !app.toolkit.simple.fields[0].text().trim().is_empty();
    let save_ready = if matches!(
        tool,
        "image_converter" | "png_compressor" | "color_blindness_simulator" | "video_to_gif"
    ) {
        has_source
    } else {
        tool != "gzip_codec" || app.toolkit.gzip_result.is_some()
    };
    if extras(tool).save.is_some() && save_ready {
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
    draw_header_actions_right(app, frame, right, &actions);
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
    let max_x = (area.right() - 12.0).max(label_x);
    let english = winc_i18n::locale() == Locale::EnUs;
    let mut y = area.y + SIMPLE_PAD_Y;

    let Some(spec) = spec(tool) else {
        return;
    };
    let extras = extras(tool);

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
    if let Some(pick) = extras.pick {
        let label = if pick.folder {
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

    // 单行文本输入按每行两个排列（按当前模式过滤无关字段）。
    let visible_fields: Vec<(usize, _)> = spec
        .fields
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            field_visible(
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
