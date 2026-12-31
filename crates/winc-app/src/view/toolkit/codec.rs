//! 开发者工具箱：Base64 转换器的配置面板、模式菜单、头部状态、文件拖放区与二进制预览。

use winc_theme::RADIUS_ROW;
use winc_toolkit::{ToolId, base64};

use super::*;
use crate::app::toolkit::{BASE64_CONFIG_H, TOOL_HEADER_H, ToolkitHit};

/// 配置面板中模式按钮的高度（逻辑像素）。
const MODE_BUTTON_H: f32 = 26.0;
/// 文件拖放区与预览面板中「选择文件」按钮的宽高。
const DROP_BUTTON_W: f32 = 104.0;
const DROP_BUTTON_H: f32 = 28.0;

/// 返回 Base64 配置面板中标签列与控件列的起始 x 坐标，避开顶栏左侧的侧栏开关。
fn base64_origin(app: &App) -> (f32, f32) {
    let l = app.layout;
    let label_x = (l.top_bar.x + 20.0).max(l.sidebar_button.right() + 10.0);
    let ctrl_x = (label_x + CONFIG_LABEL_GAP)
        .min(l.top_bar.right() - 8.0)
        .max(label_x);
    (label_x, ctrl_x)
}

/// 配置面板两行的 y 坐标（方向行、模式行）。
fn config_rows(app: &App) -> (f32, f32) {
    let row1 = app.layout.top_bar.y + 40.0;
    (row1, row1 + 34.0)
}

/// 返回当前模式下「模式」一行各开关的文案与点击目标，以及它们在该行的总宽度。
fn mode_switches(app: &App) -> Vec<(&'static str, bool, ToolkitHit)> {
    let action = app.toolkit.action;
    let mode = app.toolkit_base64_mode();
    let mut switches = Vec::new();
    if !mode.is_file() {
        switches.push((
            t!("tools-base64-url-safe"),
            app.toolkit.url_safe,
            ToolkitHit::UrlSafe,
        ));
    }
    if action == base64::Action::Decode && mode == base64::Mode::Hex {
        switches.push((
            t!("tools-base64-hex-upper"),
            app.toolkit.hex_upper,
            ToolkitHit::HexUpper,
        ));
    }
    if action == base64::Action::Encode && mode.is_file() {
        switches.push((
            t!("tools-base64-data-url"),
            app.toolkit.data_url,
            ToolkitHit::DataUrl,
        ));
    }
    if action == base64::Action::Decode && !mode.is_file() {
        switches.push((
            t!("tools-base64-strict"),
            app.toolkit.strict,
            ToolkitHit::Strict,
        ));
    }
    switches
}

/// 返回模式下拉按钮的矩形；`measure` 用来量开关宽度，绘制与菜单定位共用。
fn mode_button(app: &App, frame: &mut Frame<'_>) -> Rect {
    let (_, ctrl_x) = base64_origin(app);
    let (_, row2_y) = config_rows(app);
    let mut cx = ctrl_x;
    for (label, ..) in mode_switches(app) {
        cx += switch_option_width(app, frame, label) + 14.0;
    }
    let label = base64_mode_label(app.toolkit_base64_mode());
    let width = dropdown_width(app, frame, label).max(144.0);
    Rect::new(cx, row2_y + 1.0, width, MODE_BUTTON_H)
}

/// 绘制 Base64 工具页顶部的配置面板：标题、方向行与模式行（开关 + 模式下拉）。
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

    let (row1_y, row2_y) = config_rows(app);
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
            Rect::new(label_x, row2_y, CONFIG_LABEL_GAP, MODE_BUTTON_H),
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
    for (label, on, hit) in mode_switches(app) {
        cx += draw_switch_option(app, frame, (cx, row2_y), label, on, hit, clip) + 14.0;
    }
    let button = Rect::new(cx, row2_y + 1.0, mode_button(app, frame).w, MODE_BUTTON_H);
    let mode_label = base64_mode_label(app.toolkit_base64_mode());
    draw_dropdown_state(
        app,
        frame,
        button,
        mode_label,
        app.toolkit.mode_open,
        ToolkitHit::ModeMenu,
        clip,
    );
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

/// 返回 mode 在模式列表（编码或解码）中的布局菜单下方的选项。
pub(super) fn draw_mode_menu(app: &mut App, frame: &mut Frame<'_>) {
    let button = mode_button(app, frame);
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
    let top_bar = app.layout.top_bar;
    let clip = Rect::new(
        top_bar.x,
        top_bar.y,
        top_bar.w,
        (app.layout.status.y - top_bar.y).max(0.0),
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

/// 绘制 Base64 工具页的输入、输出头部：左「输入 / 文件 / Base64 输入」、右「输出 / 预览」。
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
    let encode_file = app.base64_is_file_encode();
    let file_decode = app.base64_is_file_decode();
    let left_title = if encode_file {
        t!("tools-base64-file-title")
    } else if file_decode {
        t!("tools-base64-input-title-base64")
    } else {
        t!("tools-input")
    };
    let right_title = if file_decode {
        t!("tools-base64-preview-title")
    } else if encode_file {
        t!("tools-base64-output-title")
    } else {
        t!("tools-output")
    };
    draw_header_title(app, frame, left, left_title);
    draw_header_title(app, frame, right, right_title);

    let mut left_actions = Vec::new();
    if encode_file {
        left_actions.push(HeaderAction::new(
            t!("tools-base64-choose-file"),
            icons::open_file,
            Some(ToolkitHit::PickFile),
        ));
    } else {
        left_actions.push(HeaderAction::new(
            t!("tools-execute"),
            icons::sparkle,
            Some(ToolkitHit::Run),
        ));
        if app.toolkit.action == base64::Action::Decode
            && let Some((line, column)) = app.base64_error_location()
        {
            left_actions.push(HeaderAction {
                label: t!(
                    "tools-json-error-chip",
                    line = line as u64,
                    column = column as u64
                ),
                icon: icons::warning,
                hit: Some(ToolkitHit::Base64ErrorChip),
                chevron: false,
                danger: true,
            });
        }
    }

    let mut right_actions = Vec::new();
    if file_decode {
        if app.toolkit.binary.is_some() {
            right_actions.push(HeaderAction::new(
                t!("tools-base64-save-as"),
                icons::download,
                Some(ToolkitHit::SaveBinary),
            ));
        }
    } else {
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
        let has_output = app.toolkit.binary.is_none()
            && !app.toolkit_output_text(ToolId::Base64Codec).is_empty();
        right_actions.push(HeaderAction::new(
            t!("tools-send-to"),
            icons::send,
            has_output.then_some(ToolkitHit::SendMenu),
        ));
    }

    if let Some(name) = app.toolkit.file_name.as_ref()
        && encode_file
    {
        let size = app
            .toolkit
            .file_bytes
            .as_ref()
            .map_or(0, |bytes| bytes.len());
        let info = format!("{name} · {}", base64::format_bytes(size));
        let title_w = frame.measure(Font::ui(app.fonts.ui_small), left_title);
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

    let mut status = String::new();
    if let Some(alert) = app.toolkit.base64_alert.as_ref() {
        status.push_str("⚠ ");
        status.push_str(alert);
    }
    if let Some(bytes) = base64_status_text(app) {
        if !status.is_empty() {
            status.push_str(" · ");
        }
        status.push_str(&bytes);
    }
    if !status.is_empty() && !file_decode && !encode_file {
        let actions_w = header_actions_width(app, frame, &right_actions);
        let room = (right.w - 12.0 - actions_w - 8.0 - 40.0).max(0.0);
        let shown = ellipsize(frame, &status, app.fonts.ui_small, room);
        let status_w = frame.measure(Font::ui(app.fonts.ui_small), &shown);
        let x = right.right() - 6.0 - actions_w - 8.0 - status_w;
        if x > right.x + 40.0 {
            let p = &*app.palette;
            let color = if app.toolkit.base64_alert.is_some() {
                p.warning
            } else {
                p.text_muted
            };
            ui_text_small(
                frame,
                app,
                x,
                Rect::new(x, right.y, status_w, right.h),
                &shown,
                color,
                right,
            );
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
        ms = report.elapsed_ms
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

/// 当前编码模式的拖放区占位提示。
fn encode_file_hint(mode: base64::Mode) -> &'static str {
    match mode {
        base64::Mode::Image => t!("tools-base64-encode-image-hint"),
        base64::Mode::Audio => t!("tools-base64-encode-audio-hint"),
        base64::Mode::Video => t!("tools-base64-encode-video-hint"),
        base64::Mode::Pdf => t!("tools-base64-encode-pdf-hint"),
        _ => t!("tools-base64-encode-file-hint"),
    }
}

/// 当前解码模式的预览占位提示。
fn decode_file_hint(mode: base64::Mode) -> &'static str {
    match mode {
        base64::Mode::Image => t!("tools-base64-decode-image-hint"),
        base64::Mode::Audio => t!("tools-base64-decode-audio-hint"),
        base64::Mode::Video => t!("tools-base64-decode-video-hint"),
        base64::Mode::Pdf => t!("tools-base64-decode-pdf-hint"),
        _ => t!("tools-base64-decode-file-hint"),
    }
}

/// 绘制文件类编码的左侧拖放区：覆盖输入编辑器，显示文件信息或选择提示与按钮。
pub(super) fn draw_base64_file_dropzone(app: &mut App, frame: &mut Frame<'_>) {
    if !app.base64_is_file_encode() {
        return;
    }
    let Some(rect) =
        app.toolkit_tool_pane_rect(ToolId::Base64Codec, app.toolkit.base64.input, true)
    else {
        return;
    };
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    let palette = std::sync::Arc::clone(&app.palette);
    let p = &*palette;
    frame.rect(rect, p.editor_bg);
    let cx = rect.x + rect.w / 2.0;
    let cy = rect.y + rect.h / 2.0;
    let mode = app.toolkit_base64_mode();
    let icon_y = cy - 34.0;
    if let Some(name) = app.toolkit.file_name.clone() {
        let size = app
            .toolkit
            .file_bytes
            .as_ref()
            .map_or(0, |bytes| bytes.len());
        let mime = base64::mime_for_name(&name);
        icons::download(frame, (cx, icon_y), p.accent, rect);
        let line = format!("{name} · {} · {mime}", base64::format_bytes(size));
        let line = ellipsize(frame, &line, app.fonts.ui_small, rect.w - 32.0);
        let line_w = frame.measure(Font::ui(app.fonts.ui_small), &line);
        ui_text_small(
            frame,
            app,
            cx - line_w / 2.0,
            Rect::new(rect.x, icon_y + 18.0, rect.w, 20.0),
            &line,
            p.text_muted,
            rect,
        );
    } else {
        icons::open_file(frame, (cx, icon_y), p.text_muted, rect);
        let hint = ellipsize(
            frame,
            encode_file_hint(mode),
            app.fonts.ui_small,
            rect.w - 32.0,
        );
        let hint_w = frame.measure(Font::ui(app.fonts.ui_small), &hint);
        ui_text_small(
            frame,
            app,
            cx - hint_w / 2.0,
            Rect::new(rect.x, icon_y + 18.0, rect.w, 20.0),
            &hint,
            p.text_muted,
            rect,
        );
    }
    // 选择文件按钮。
    let button = Rect::new(
        cx - DROP_BUTTON_W / 2.0,
        icon_y + 48.0,
        DROP_BUTTON_W,
        DROP_BUTTON_H,
    );
    let hovered = app.pointer.hover == Hover::Toolkit(ToolkitHit::PickFile);
    frame.rect_clipped(
        button,
        RADIUS_ROW,
        if hovered { p.hover } else { p.sidebar_bg },
        rect,
    );
    let border = Stroke::rounded_rect(button, RADIUS_ROW);
    frame.stroke(
        &border,
        1.0,
        if hovered { p.accent } else { p.border },
        rect,
    );
    let label = t!("tools-base64-choose-file");
    let text_w = frame.measure(Font::ui(app.fonts.ui_small), label);
    ui_text_small(
        frame,
        app,
        cx - text_w / 2.0,
        button,
        label,
        if hovered { p.text } else { p.text_muted },
        rect,
    );
    app.hits
        .toolkit_overlay
        .push((button, ToolkitHit::PickFile));
    app.hits
        .toolkit_overlay
        .push((rect, ToolkitHit::Base64Pane));
}

/// 绘制文件类解码的右侧预览面板：图片位图预览，其他类型显示文件卡片，出错时显示错误文字。
pub(super) fn draw_base64_preview(app: &mut App, frame: &mut Frame<'_>) {
    if !app.base64_is_file_decode() {
        return;
    }
    let Some(rect) =
        app.toolkit_tool_pane_rect(ToolId::Base64Codec, app.toolkit.base64.output, false)
    else {
        return;
    };
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    let palette = std::sync::Arc::clone(&app.palette);
    let p = &*palette;
    frame.rect(rect, p.editor_bg);
    let mode = app.toolkit_base64_mode();
    if let Some(error) = app.toolkit.base64_error.clone() {
        let font = Font::ui(app.fonts.ui_small);
        let lines = wrap_text(frame, font, &error, (rect.w - 40.0).max(60.0));
        let line_h = 18.0;
        let total = lines.len() as f32 * line_h;
        let mut y = rect.y + (rect.h - total) / 2.0;
        for line in lines {
            let text_w = frame.measure(font, &line);
            ui_text_small(
                frame,
                app,
                rect.x + (rect.w - text_w) / 2.0,
                Rect::new(rect.x, y, rect.w, line_h),
                &line,
                p.error,
                rect,
            );
            y += line_h;
        }
        app.hits
            .toolkit_overlay
            .push((rect, ToolkitHit::Base64Pane));
        return;
    }
    let Some(binary) = app.toolkit.binary.clone() else {
        let hint = ellipsize(
            frame,
            decode_file_hint(mode),
            app.fonts.ui_small,
            rect.w - 32.0,
        );
        let text_w = frame.measure(Font::ui(app.fonts.ui_small), &hint);
        ui_text_small(
            frame,
            app,
            rect.x + (rect.w - text_w) / 2.0,
            Rect::new(rect.x, rect.y + (rect.h - 20.0) / 2.0, rect.w, 20.0),
            &hint,
            p.text_muted,
            rect,
        );
        app.hits
            .toolkit_overlay
            .push((rect, ToolkitHit::Base64Pane));
        return;
    };

    // 内嵌视频播放：绘制当前帧与底部播放控制条。
    let video_state = app
        .toolkit
        .base64_media
        .as_ref()
        .filter(|media| media.is_video && !media.frames.is_empty())
        .map(|media| {
            (
                media.frames[media.frame_index % media.frames.len()].clone(),
                media.frame_index,
                media.frames.len(),
                media.playing,
            )
        });
    if let Some((pixel, index, total, playing)) = video_state {
        let pad = 10.0;
        let controls_h = 34.0_f32.min(rect.h);
        let avail_h = (rect.h - controls_h - pad * 2.0).max(1.0);
        let avail_w = (rect.w - pad * 2.0).max(1.0);
        let scale = (avail_w / pixel.width as f32)
            .min(avail_h / pixel.height as f32)
            .min(1.0);
        let w = (pixel.width as f32 * scale).max(1.0);
        let h = (pixel.height as f32 * scale).max(1.0);
        let dest = Rect::new(
            rect.x + (rect.w - w) / 2.0,
            rect.y + pad + (avail_h - h) / 2.0,
            w,
            h,
        );
        frame.pixels_scaled(dest, pixel.width, pixel.height, &pixel.rgba, rect);
        let bar = Rect::new(rect.x, rect.bottom() - controls_h, rect.w, controls_h);
        frame.rect_clipped(bar, 0.0, p.sidebar_bg, rect);
        let label = if playing {
            t!("tools-media-pause")
        } else {
            t!("tools-media-play")
        };
        let button_w = (frame.measure(Font::ui(app.fonts.ui_small), label) + 24.0).max(72.0);
        let button = Rect::new(bar.x + 10.0, bar.y + 5.0, button_w, 24.0);
        frame.rect_clipped(button, RADIUS_ROW, p.accent_fill, bar);
        let tw = frame.measure(Font::ui(app.fonts.ui_small), label);
        ui_text_small(
            frame,
            app,
            button.x + (button.w - tw) / 2.0,
            button,
            label,
            p.text_on_accent,
            bar,
        );
        let info = format!("{}/{} · {:.1}s", index + 1, total, 0.0);
        let _ = info;
        let open_label = t!("tools-base64-media-open");
        let open_w = (frame.measure(Font::ui(app.fonts.ui_small), open_label) + 16.0).max(72.0);
        let open_rect = Rect::new(bar.right() - open_w - 10.0, button.y, open_w, 24.0);
        frame.rect_clipped(open_rect, RADIUS_ROW, p.sidebar_bg, bar);
        let border = Stroke::rounded_rect(open_rect, RADIUS_ROW);
        frame.stroke(&border, 1.0, p.border, bar);
        ui_text_small(
            frame,
            app,
            open_rect.x + 8.0,
            open_rect,
            open_label,
            p.text_muted,
            bar,
        );
        app.hits
            .toolkit_overlay
            .push((button, ToolkitHit::Base64MediaToggle));
        app.hits
            .toolkit_overlay
            .push((open_rect, ToolkitHit::Base64MediaOpen));
        app.hits
            .toolkit_overlay
            .push((rect, ToolkitHit::Base64Pane));
        return;
    }

    if let Some(image) = app.toolkit.base64_image.as_ref() {
        let pad = 14.0;
        let (avail_w, avail_h) = ((rect.w - pad * 2.0).max(1.0), (rect.h - pad * 2.0).max(1.0));
        let scale = (avail_w / image.width as f32)
            .min(avail_h / image.height as f32)
            .min(1.0);
        let w = (image.width as f32 * scale).max(1.0);
        let h = (image.height as f32 * scale).max(1.0);
        let dest = Rect::new(
            rect.x + (rect.w - w) / 2.0,
            rect.y + (rect.h - h) / 2.0,
            w,
            h,
        );
        frame.pixels_scaled(dest, image.width, image.height, &image.rgba, rect);
    } else {
        // 非图片：文件卡片（名称 / MIME / 大小），音频/视频附带内嵌播放与系统播放入口。
        let is_media = binary.mime.starts_with("audio/") || binary.mime.starts_with("video/");
        let audio_state = app
            .toolkit
            .base64_media
            .as_ref()
            .filter(|media| !media.is_video && is_media)
            .map(|media| media.audio_playing);
        let card_w = 280.0_f32.min(rect.w - 32.0);
        let card_h = if audio_state.is_some() {
            164.0_f32.min(rect.h - 24.0)
        } else {
            132.0_f32.min(rect.h - 32.0)
        };
        let card = Rect::new(
            rect.x + (rect.w - card_w) / 2.0,
            rect.y + (rect.h - card_h) / 2.0,
            card_w,
            card_h,
        );
        frame.rect_clipped(card, RADIUS_ROW, p.sidebar_bg, rect);
        let border = Stroke::rounded_rect(card, RADIUS_ROW);
        frame.stroke(&border, 1.0, p.border, rect);
        let cx = card.x + card.w / 2.0;
        icons::download(frame, (cx, card.y + 30.0), p.accent, card);
        let ext = mime_ext(binary.mime);
        let name = format!("decoded.{ext}");
        let name_w = frame.measure(Font::ui(app.fonts.ui), &name);
        ui_text(
            frame,
            app,
            cx - name_w / 2.0,
            Rect::new(card.x, card.y + 54.0, card.w, 20.0),
            &name,
            p.text,
            card,
        );
        let meta = format!(
            "{} · {}",
            binary.mime,
            base64::format_bytes(binary.bytes.len())
        );
        let meta = ellipsize(frame, &meta, app.fonts.ui_small, card.w - 16.0);
        let meta_w = frame.measure(Font::ui(app.fonts.ui_small), &meta);
        ui_text_small(
            frame,
            app,
            cx - meta_w / 2.0,
            Rect::new(card.x, card.y + 78.0, card.w, 20.0),
            &meta,
            p.text_muted,
            card,
        );
        if let Some(playing) = audio_state {
            let label = if playing {
                t!("tools-media-pause")
            } else {
                t!("tools-media-play")
            };
            let button = Rect::new(card.x + 12.0, card.y + 104.0, card.w - 24.0, 26.0);
            frame.rect_clipped(button, RADIUS_ROW, p.accent_fill, card);
            let tw = frame.measure(Font::ui(app.fonts.ui_small), label);
            ui_text_small(
                frame,
                app,
                button.x + (button.w - tw) / 2.0,
                button,
                label,
                p.text_on_accent,
                card,
            );
            let open_label = t!("tools-base64-media-open");
            let open_rect = Rect::new(card.x + 12.0, card.y + 134.0, card.w - 24.0, 22.0);
            let tw = frame.measure(Font::ui(app.fonts.ui_small), open_label);
            ui_text_small(
                frame,
                app,
                open_rect.x + (open_rect.w - tw) / 2.0,
                open_rect,
                open_label,
                p.text_muted,
                card,
            );
            app.hits
                .toolkit_overlay
                .push((button, ToolkitHit::Base64MediaToggle));
            app.hits
                .toolkit_overlay
                .push((open_rect, ToolkitHit::Base64MediaOpen));
            app.hits
                .toolkit_overlay
                .push((rect, ToolkitHit::Base64Pane));
            return;
        }
    }
    app.hits
        .toolkit_overlay
        .push((rect, ToolkitHit::Base64Pane));
}

/// 返回 MIME 对应的默认扩展名（预览卡片文件名使用）。
fn mime_ext(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/bmp" => "bmp",
        "image/svg+xml" => "svg",
        "image/x-icon" => "ico",
        "application/pdf" => "pdf",
        "audio/mpeg" => "mp3",
        "audio/wav" => "wav",
        "audio/ogg" => "ogg",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        _ => "bin",
    }
}

/// 按最大宽度逐字折行（保留原有换行）。
fn wrap_text(frame: &mut Frame<'_>, font: Font, text: &str, max_w: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for raw in text.split('\n') {
        if raw.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut line = String::new();
        for ch in raw.chars() {
            let mut candidate = line.clone();
            candidate.push(ch);
            if !line.is_empty() && frame.measure(font, &candidate) > max_w {
                lines.push(std::mem::take(&mut line));
                line.push(ch);
            } else {
                line = candidate;
            }
        }
        lines.push(line);
    }
    lines
}
