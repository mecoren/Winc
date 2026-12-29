//! 开发者工具箱：Base64 转换器的配置面板、模式与输出格式菜单、头部状态。

use winc_theme::RADIUS_ROW;
use winc_toolkit::{ToolId, base64};

use super::*;
use crate::app::toolkit::{BASE64_CONFIG_H, TOOL_HEADER_H, ToolkitHit};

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
pub(super) fn draw_base64_config(app: &mut App, frame: &mut Frame<'_>) {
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
    let segments_w = draw_segments_at(app, frame, ctrl_x, row1_y, &options, clip);
    let mode = app.toolkit_base64_mode();
    let mode_label = base64_mode_label(mode);
    let mode_x = ctrl_x + segments_w + 12.0;
    let mode_button = Rect::new(
        mode_x,
        row1_y,
        dropdown_width(app, frame, mode_label),
        SEGMENT_H,
    );
    draw_dropdown_state(
        app,
        frame,
        mode_button,
        mode_label,
        false,
        ToolkitHit::ModeMenu,
        clip,
    );

    let file_kind = mode.is_file();
    let encode = action == base64::Action::Encode;
    let decode = action == base64::Action::Decode;
    let mut cx = ctrl_x;
    if !file_kind {
        cx += draw_switch_option(
            app,
            frame,
            (cx, row2_y),
            t!("tools-base64-url-safe"),
            app.toolkit.url_safe,
            ToolkitHit::UrlSafe,
            clip,
        ) + 14.0;
    }
    if decode && mode == base64::Mode::Hex {
        cx += draw_switch_option(
            app,
            frame,
            (cx, row2_y),
            t!("tools-base64-hex-upper"),
            app.toolkit.hex_upper,
            ToolkitHit::HexUpper,
            clip,
        ) + 14.0;
    }
    if encode && file_kind {
        cx += draw_switch_option(
            app,
            frame,
            (cx, row2_y),
            t!("tools-base64-data-url"),
            app.toolkit.data_url,
            ToolkitHit::DataUrl,
            clip,
        ) + 14.0;
    }
    if !file_kind {
        cx += draw_switch_option(
            app,
            frame,
            (cx, row2_y),
            t!("tools-base64-strict"),
            app.toolkit.strict,
            ToolkitHit::Strict,
            clip,
        ) + 14.0;
    }
    let label = format_label(app.toolkit.format);
    let button = Rect::new(cx, row2_y + 1.0, dropdown_width(app, frame, label), 26.0);
    draw_dropdown(app, frame, button, label, ToolkitHit::FormatMenu, clip);
}

/// 返回 Base64 模式的显示名。
fn base64_mode_label(mode: base64::Mode) -> &'static str {
    match mode {
        base64::Mode::Text => "Text",
        base64::Mode::Url => "URL",
        base64::Mode::Css => "CSS",
        base64::Mode::Html => "HTML",
        base64::Mode::Hex => "Hex",
        base64::Mode::Ascii => "ASCII",
        base64::Mode::BasicAuth => "Basic Auth",
        base64::Mode::File => t!("tools-base64-mode-file"),
        base64::Mode::Image => t!("tools-base64-mode-image"),
        base64::Mode::Audio => t!("tools-base64-mode-audio"),
        base64::Mode::Video => t!("tools-base64-mode-video"),
        base64::Mode::Pdf => "PDF",
    }
}

/// 返回 Base64 模式按钮的矩形，绘制模式菜单时使用。
fn base64_mode_button(app: &App, frame: &mut Frame<'_>) -> Rect {
    let l = app.layout;
    let (_, ctrl_x) = base64_origin(app);
    let row1_y = l.top_bar.y + 40.0;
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
    let (_, segments_w) = segment_metrics(app, frame, &options);
    let label = base64_mode_label(app.toolkit_base64_mode());
    Rect::new(
        ctrl_x + segments_w + 12.0,
        row1_y,
        dropdown_width(app, frame, label),
        SEGMENT_H,
    )
}

/// 绘制 Base64 模式菜单：展开在模式按钮下方。
pub(super) fn draw_mode_menu(app: &mut App, frame: &mut Frame<'_>) {
    let button = base64_mode_button(app, frame);
    let modes: &[base64::Mode] = match app.toolkit.action {
        base64::Action::Encode => &base64::ENCODE_MODES,
        base64::Action::Decode => &base64::DECODE_MODES,
    };
    let labels: Vec<&'static str> = modes.iter().map(|mode| base64_mode_label(*mode)).collect();
    let widest = labels
        .iter()
        .map(|label| frame.measure(Font::ui(app.fonts.ui_small), label))
        .fold(0.0_f32, f32::max);
    let item_h = 26.0;
    let p = &*app.palette;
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
    let current = app.toolkit_base64_mode();
    for (index, mode) in modes.iter().copied().enumerate() {
        let label = labels[index];
        let row = Rect::new(
            menu.x + 3.0,
            menu.y + 3.0 + index as f32 * item_h,
            menu.w - 6.0,
            item_h,
        );
        let selected = current == mode;
        let hit = ToolkitHit::ModePick(mode);
        let hovered = app.pointer.hover == Hover::Toolkit(hit);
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
            app.hits.toolkit_overlay.push((hit_rect, hit));
        }
    }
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
pub(super) fn draw_format_menu(app: &mut App, frame: &mut Frame<'_>) {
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
                .toolkit_overlay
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

/// 绘制 Base64 工具页的输入、输出头部：左「输入」+「执行/选择文件」，右「输出」+「另存为/复制」。
pub(super) fn draw_base64_header(app: &mut App, frame: &mut Frame<'_>) {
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
    let encode = app.toolkit.action == base64::Action::Encode;
    let encode_file = encode && app.toolkit_base64_mode().is_file();
    let mut left_actions = Vec::new();
    if encode_file {
        left_actions.push(HeaderAction::new(
            t!("tools-base64-choose-file"),
            icons::open_file,
            Some(ToolkitHit::PickFile),
        ));
    }
    left_actions.push(HeaderAction::new(
        t!("tools-execute"),
        icons::sparkle,
        Some(ToolkitHit::Run),
    ));
    let mut right_actions = Vec::new();
    if app.toolkit.binary.is_some() {
        right_actions.push(HeaderAction::new(
            t!("tools-base64-save-as"),
            icons::download,
            Some(ToolkitHit::SaveBinary),
        ));
    }
    right_actions.push(HeaderAction::new(
        t!("tools-copy-text"),
        icons::copy,
        Some(ToolkitHit::Copy),
    ));
    let has_output =
        app.toolkit.binary.is_none() && !app.toolkit_output_text(ToolId::Base64Codec).is_empty();
    right_actions.push(HeaderAction::new(
        t!("tools-send-to"),
        icons::send,
        has_output.then_some(ToolkitHit::SendMenu),
    ));
    // 文件类编码：在左侧标题后显示已选文件名与大小。
    if encode_file && let Some(name) = app.toolkit.file_name.as_ref() {
        let size = app
            .toolkit
            .file_bytes
            .as_ref()
            .map_or(0, |bytes| bytes.len());
        let info = format!("{name} · {}", base64::format_bytes(size));
        let title_w = frame.measure(Font::ui(app.fonts.ui_small), t!("tools-input"));
        let actions_w = header_actions_width(app, frame, &left_actions);
        let start = left.x + 12.0 + title_w + 10.0;
        let room = (left.right() - 6.0 - actions_w - 8.0 - start).max(0.0);
        if room > 24.0 {
            let shown = ellipsize(frame, &info, app.fonts.ui_small, room);
            let p = &*app.palette;
            ui_text_small(
                frame,
                app,
                start,
                left,
                &shown,
                p.text_muted,
                Rect::new(left.x, left.y, (left.w - actions_w - 8.0).max(0.0), left.h),
            );
        }
    }
    // 输出栏动作按钮左侧显示最近一次运行的字节数与耗时。
    if let Some(status) = base64_status_text(app) {
        let actions_w = header_actions_width(app, frame, &right_actions);
        let status_w = frame.measure(Font::ui(app.fonts.ui_small), &status);
        let x = right.right() - 6.0 - actions_w - 8.0 - status_w;
        if x > right.x + 40.0 {
            let p = &*app.palette;
            let row = Rect::new(x, right.y, status_w, right.h);
            ui_text_small(frame, app, x, row, &status, p.text_muted, right);
        }
    }
    draw_header_actions_right(app, frame, left, &left_actions);
    draw_header_actions_right(app, frame, right, &right_actions);
}

/// 返回 Base64 最近一次运行的状态文字；尚未运行时为 `None`。
fn base64_status_text(app: &App) -> Option<String> {
    let report = &app.toolkit.base64_report;
    if report.input_bytes == 0 && report.output_bytes == 0 && report.elapsed_ms == 0 {
        return None;
    }
    Some(t!(
        "tools-json-bytes",
        input = report.input_bytes as u64,
        output = report.output_bytes as u64,
        ms = report.elapsed_ms,
    ))
}

/// 返回一组动作按钮的总宽度（含按钮之间的间隔）。
fn header_actions_width(app: &App, frame: &mut Frame<'_>, actions: &[HeaderAction]) -> f32 {
    actions
        .iter()
        .map(|action| header_action_width(app, frame, &action.label, action.chevron))
        .sum::<f32>()
        + HEADER_ACTION_GAP * actions.len().saturating_sub(1) as f32
}
