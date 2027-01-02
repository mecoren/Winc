//! PDF 工具页的页级可视化工作区绘制：工具栏、连续页面、表单面板与标注浮层。

use super::*;
use crate::app::Focus;
use crate::app::toolkit::PdfMode;
use crate::view::fields::draw_bar_field;

/// 工具栏高度（逻辑像素）。
const TOOLBAR_H: f32 = 36.0;
/// 页面列上下留白与页间距（逻辑像素）。
const PDF_PAD: f32 = 16.0;
const PDF_GAP: f32 = 16.0;
/// 显示右侧面板所需的最小正文宽度（逻辑像素）。
const PANEL_MIN_BODY: f32 = 620.0;
/// 页面渲染宽度上限（像素）；与 `winc_preview::pdf::MAX_SIDE` 一致。
const MAX_RENDER_SIDE: f32 = 16384.0;

/// 解析 `#rrggbb` 颜色；非法输入返回黑色。
fn hex_color(hex: &str) -> cpui_render::Color {
    let raw = hex.trim().trim_start_matches('#');
    let expanded: String = match raw.len() {
        3 => raw.chars().flat_map(|c| [c, c]).collect(),
        6 => raw.to_owned(),
        _ => return cpui_render::Color::hex(0),
    };
    u32::from_str_radix(&expanded, 16)
        .map(cpui_render::Color::hex)
        .unwrap_or_else(|_| cpui_render::Color::hex(0))
}

/// 标注类型对应的本地化名称。
fn kind_label(kind: winc_toolkit::pdf_overlay::OverlayKind) -> String {
    use winc_toolkit::pdf_overlay::OverlayKind;
    match kind {
        OverlayKind::Text => t!("tools-pdf-mode-text").to_string(),
        OverlayKind::Note => t!("tools-pdf-mode-note").to_string(),
        OverlayKind::Highlight => t!("tools-pdf-mode-highlight").to_string(),
        OverlayKind::Strike => t!("tools-pdf-mode-strike").to_string(),
    }
}

fn draw_pill_button(
    app: &mut App,
    frame: &mut Frame<'_>,
    rect: Rect,
    label: &str,
    selected: bool,
    hit: ToolkitHit,
    clip: Rect,
) {
    let p = &*app.palette;
    let hovered = app.pointer.hover == Hover::Toolkit(hit);
    if selected {
        frame.rect_clipped(rect, RADIUS_ROW, p.selected, clip);
        let border = Stroke::rounded_rect(rect, RADIUS_ROW);
        frame.stroke(&border, 1.0, p.accent, clip);
    } else if hovered {
        frame.rect_clipped(rect, RADIUS_ROW, p.hover, clip);
    }
    let size = app.fonts.ui_small;
    let text_w = frame.measure(Font::ui(size), label);
    let x = rect.x + ((rect.w - text_w) / 2.0).max(0.0);
    let color = if selected || hovered {
        p.text
    } else {
        p.text_muted
    };
    ui_text_small(frame, app, x, rect, label, color, clip);
    let hit_rect = rect.intersect(clip);
    if hit_rect.w > 0.0 && hit_rect.h > 0.0 {
        app.hits.toolkit_overlay.push((hit_rect, hit));
    }
}

/// 绘制输入框底与边框。
fn draw_box(app: &App, frame: &mut Frame<'_>, rect: Rect, focused: bool, clip: Rect) {
    let p = &*app.palette;
    frame.rect_clipped(rect, RADIUS_ROW, p.editor_bg, clip);
    let border = Stroke::rounded_rect(rect, RADIUS_ROW);
    frame.stroke(
        &border,
        1.0,
        if focused { p.accent } else { p.border },
        clip,
    );
}

/// 在输出区（整块编辑区）绘制 PDF 页级工作区。
pub(super) fn draw_pdf_workspace(app: &mut App, frame: &mut Frame<'_>, area: Rect) {
    let palette = std::sync::Arc::clone(&app.palette);
    let p = &*palette;
    frame.rect(area, p.editor_bg);
    let Some(mut ws) = app.toolkit.pdf_workspace.take() else {
        return;
    };
    if area.w <= 16.0 || area.h <= 16.0 {
        app.toolkit.pdf_workspace = Some(ws);
        return;
    }

    // —— 布局：工具栏 + 左侧页面视图 + 右侧面板 ——
    let pending_mode = matches!(ws.mode, PdfMode::Text | PdfMode::Note);
    let wrap_field = pending_mode && area.w < 900.0;
    let toolbar_h = if wrap_field {
        TOOLBAR_H + 32.0
    } else {
        TOOLBAR_H
    };
    let bar = Rect::new(area.x, area.y, area.w, TOOLBAR_H);
    let toolbar = Rect::new(area.x, area.y, area.w, toolbar_h);
    frame.rect(toolbar, p.sidebar_bg);
    frame.rect(
        Rect::new(area.x, toolbar.bottom() - 1.0, area.w, 1.0),
        p.border,
    );
    let body = Rect::new(
        area.x,
        toolbar.bottom(),
        area.w,
        (area.h - toolbar_h).max(0.0),
    );
    let show_panel = body.w >= PANEL_MIN_BODY;
    let panel_w = (body.w * 0.30).clamp(220.0, 360.0);
    let viewer = if show_panel {
        Rect::new(body.x, body.y, (body.w - panel_w - 1.0).max(0.0), body.h)
    } else {
        body
    };
    let panel = show_panel.then(|| Rect::new(viewer.right() + 1.0, body.y, panel_w, body.h));
    ws.viewer_rect = Some(viewer);
    ws.panel_rect = panel;
    ws.pane_rect = Some(area);

    let content_w = (viewer.w - PDF_PAD * 2.0).max(1.0);
    let page_w = (content_w * ws.zoom).max(40.0);
    let mut heights = Vec::with_capacity(ws.pages.len());
    let mut total_h = PDF_PAD;
    for size in &ws.pages {
        let ratio = (size.height / size.width.max(1.0)) as f32;
        let h = (page_w * ratio).max(1.0);
        heights.push(h);
        total_h += h + PDF_GAP;
    }
    let content_h = (total_h - PDF_GAP + PDF_PAD).max(viewer.h);
    ws.max_scroll = (content_h - viewer.h).max(0.0);
    ws.scroll = ws.scroll.clamp(0.0, ws.max_scroll);
    let mut y = viewer.y + PDF_PAD - ws.scroll;
    let mut page_rects = Vec::with_capacity(ws.pages.len());
    for h in heights {
        page_rects.push(Rect::new(
            viewer.x + (viewer.w - page_w) / 2.0,
            y,
            page_w,
            h,
        ));
        y += h + PDF_GAP;
    }
    ws.page_rects = page_rects;
    let mid = viewer.y + viewer.h / 2.0;
    ws.current_page = ws
        .page_rects
        .iter()
        .position(|rect| mid >= rect.y && mid <= rect.bottom())
        .unwrap_or_else(|| {
            ws.page_rects
                .iter()
                .position(|rect| rect.y > mid)
                .unwrap_or(ws.pages.len().saturating_sub(1))
        });

    // —— 工具栏：模式切换 + 新标注文字 + 保存 / 页码 / 缩放 ——
    let mut x = bar.x + 8.0;
    let modes = [
        (PdfMode::Select, t!("tools-pdf-mode-select").to_string()),
        (PdfMode::Text, t!("tools-pdf-mode-text").to_string()),
        (PdfMode::Note, t!("tools-pdf-mode-note").to_string()),
        (
            PdfMode::Highlight,
            t!("tools-pdf-mode-highlight").to_string(),
        ),
        (PdfMode::Strike, t!("tools-pdf-mode-strike").to_string()),
    ];
    for (mode, label) in &modes {
        let text_w = frame.measure(Font::ui(app.fonts.ui_small), label);
        let w = (text_w + 16.0).max(44.0);
        let rect = Rect::new(x, bar.y + (TOOLBAR_H - 24.0) / 2.0, w, 24.0);
        draw_pill_button(
            app,
            frame,
            rect,
            label,
            ws.mode == *mode,
            ToolkitHit::PdfMode(*mode),
            bar,
        );
        x += w + 4.0;
    }

    // 右侧控件（从右向左排布），先算好左界供文字输入使用。
    let mut rx = bar.right() - 8.0;
    let save_label = t!("tools-pdf-save");
    let save_w = frame.measure(Font::ui(app.fonts.ui_small), &save_label) + 22.0;
    rx -= save_w;
    let save_rect = Rect::new(rx, bar.y + (TOOLBAR_H - 24.0) / 2.0, save_w, 24.0);
    {
        let p = &*app.palette;
        frame.rect_clipped(save_rect, RADIUS_ROW, p.accent, bar);
        let text_w = frame.measure(Font::ui(app.fonts.ui_small), &save_label);
        ui_text_small(
            frame,
            app,
            save_rect.x + (save_rect.w - text_w) / 2.0,
            save_rect,
            &save_label,
            p.text_on_accent,
            bar,
        );
        app.hits
            .toolkit_overlay
            .push((save_rect, ToolkitHit::PdfSave));
    }
    rx -= 10.0;
    let indicator = format!("{}/{}", ws.current_page + 1, ws.pages.len());
    let ind_w = frame.measure(Font::ui(app.fonts.ui_small), &indicator) + 10.0;
    rx -= ind_w;
    let ind_rect = Rect::new(rx, bar.y, ind_w, TOOLBAR_H);
    ui_text_small(
        frame,
        app,
        ind_rect.x + 5.0,
        ind_rect,
        &indicator,
        p.text_muted,
        bar,
    );
    rx -= 6.0;
    let zoom_btn = 24.0;
    rx -= zoom_btn;
    let zoom_in = Rect::new(rx, bar.y + (TOOLBAR_H - 24.0) / 2.0, zoom_btn, 24.0);
    draw_pill_button(app, frame, zoom_in, "+", false, ToolkitHit::PdfZoomIn, bar);
    rx -= 4.0;
    let zoom_label = format!("{}%", (ws.zoom * 100.0).round() as i32);
    let zoom_w = frame.measure(Font::ui(app.fonts.ui_small), &zoom_label) + 8.0;
    rx -= zoom_w;
    ui_text_small(
        frame,
        app,
        rx + 4.0,
        Rect::new(rx, bar.y, zoom_w, TOOLBAR_H),
        &zoom_label,
        p.text_muted,
        bar,
    );
    rx -= 4.0;
    rx -= zoom_btn;
    let zoom_out = Rect::new(rx, bar.y + (TOOLBAR_H - 24.0) / 2.0, zoom_btn, 24.0);
    draw_pill_button(
        app,
        frame,
        zoom_out,
        "-",
        false,
        ToolkitHit::PdfZoomOut,
        bar,
    );
    let right_limit = rx - 8.0;

    let field_rect = if pending_mode {
        if wrap_field {
            Some(Rect::new(
                area.x + 8.0,
                bar.bottom() + (32.0 - 24.0) / 2.0,
                (area.w - 16.0).min(360.0),
                24.0,
            ))
        } else if right_limit - x >= 90.0 {
            let field_w = (right_limit - x).clamp(120.0, 260.0);
            Some(Rect::new(
                x,
                bar.y + (TOOLBAR_H - 24.0) / 2.0,
                field_w,
                24.0,
            ))
        } else {
            None
        }
    } else {
        None
    };
    if let Some(field_rect) = field_rect {
        let focused = app.focus == Focus::ToolkitPdfInput(0);
        let placeholder = t!("tools-pdf-pending-text");
        {
            let p = &*app.palette;
            frame.rect_clipped(field_rect, RADIUS_ROW, p.editor_bg, toolbar);
            let border = Stroke::rounded_rect(field_rect, RADIUS_ROW);
            frame.stroke(
                &border,
                1.0,
                if focused { p.accent } else { p.border },
                toolbar,
            );
        }
        let inner = Rect::new(
            field_rect.x + 6.0,
            field_rect.y,
            (field_rect.w - 12.0).max(1.0),
            field_rect.h,
        );
        if let Some(caret) = draw_bar_field(
            app,
            frame,
            inner,
            &mut ws.pending_text,
            &placeholder,
            focused,
        ) {
            app.ime.cursor = Some(caret);
        }
        app.hits
            .toolkit_overlay
            .push((field_rect, ToolkitHit::PdfInput));
    }

    // —— 页面区：请求并绘制可见页，绘制标注浮层 ——
    let scale = frame.scale();
    let width_px = (page_w * scale).round().clamp(1.0, MAX_RENDER_SIDE) as u32;
    let mut requests: Vec<(usize, u32)> = Vec::new();
    let mut page_hits: Vec<(Rect, ToolkitHit)> = Vec::new();
    for (index, _size) in ws.pages.iter().enumerate() {
        let Some(rect) = ws.page_rects.get(index).copied() else {
            continue;
        };
        if rect.bottom() < viewer.y || rect.y > viewer.bottom() {
            continue;
        }
        let visible = rect.intersect(viewer);
        if visible.w <= 0.0 || visible.h <= 0.0 {
            continue;
        }
        let key = (index, width_px);
        frame.rect(visible.inset(-1.0, -1.0), p.border);
        frame.rect_clipped(rect, 0.0, cpui_render::Color::hex(0xFF_FFFF), viewer);
        if let Some(pixels) = ws.rendered.get(&key) {
            frame.pixels_scaled(rect, pixels.width, pixels.height, &pixels.rgba, viewer);
        } else if let Some(reason) = ws.failed.get(&key) {
            let text = t!("tools-pdf-render-failed", reason = reason.as_str());
            let row = Rect::new(rect.x + 12.0, rect.y + 12.0, (rect.w - 24.0).max(1.0), 20.0);
            let text = ellipsize(frame, &text, app.fonts.ui_small, row.w);
            ui_text_small(frame, app, row.x, row, &text, p.error, viewer);
        } else {
            let text = t!("tools-pdf-loading");
            let row = Rect::new(rect.x + 12.0, rect.y + 12.0, (rect.w - 24.0).max(1.0), 20.0);
            ui_text_small(frame, app, row.x, row, text, p.text_dim, viewer);
            requests.push(key);
        }
        page_hits.push((visible, ToolkitHit::PdfPage(index)));
    }

    // 标注浮层（按页绘制；删除按钮的命中先于整页点击）。
    for index in 0..ws.overlays.len() {
        let item = ws.overlays[index].clone();
        let Some(page_index) = item.page.checked_sub(1).map(|v| v as usize) else {
            continue;
        };
        let Some(page_rect) = ws.page_rects.get(page_index).copied() else {
            continue;
        };
        if page_rect.bottom() < viewer.y || page_rect.y > viewer.bottom() {
            continue;
        }
        let is_box = matches!(
            item.kind,
            winc_toolkit::pdf_overlay::OverlayKind::Highlight
                | winc_toolkit::pdf_overlay::OverlayKind::Strike
        );
        let font_ratio = item.font_size.unwrap_or(0.02);
        let (ow, oh) = if is_box {
            (item.width.unwrap_or(0.2), item.height.unwrap_or(0.03))
        } else {
            let w = (item.text.chars().count() as f32 + 2.0) * font_ratio;
            (w.max(0.02), font_ratio + 0.004)
        };
        let rect = Rect::new(
            page_rect.x + item.x.clamp(0.0, 1.0) * page_rect.w,
            page_rect.y + item.y.clamp(0.0, 1.0) * page_rect.h,
            (ow * page_rect.w).max(8.0),
            (oh * page_rect.h).max(8.0),
        );
        let visible = rect.intersect(viewer);
        if visible.w <= 0.0 || visible.h <= 0.0 {
            continue;
        }
        let selected = ws.selected_overlay == Some(index);
        let color_hex = item
            .color
            .clone()
            .unwrap_or_else(|| item.kind.default_color().to_owned());
        let color = hex_color(&color_hex);
        match item.kind {
            winc_toolkit::pdf_overlay::OverlayKind::Highlight => {
                frame.rect_clipped(rect, 2.0, color.alpha(0.35), viewer);
            }
            winc_toolkit::pdf_overlay::OverlayKind::Strike => {
                let line = Rect::new(
                    rect.x,
                    rect.y + (rect.h - 2.0) / 2.0,
                    rect.w,
                    2.0_f32.max(rect.h * 0.08),
                );
                frame.rect_clipped(line, 0.0, color.alpha(0.85), viewer);
            }
            winc_toolkit::pdf_overlay::OverlayKind::Text
            | winc_toolkit::pdf_overlay::OverlayKind::Note => {
                frame.rect_clipped(rect, 2.0, color.alpha(0.10), viewer);
                let text = ellipsize(
                    frame,
                    &item.text,
                    app.fonts.ui_small,
                    (rect.w - 4.0).max(1.0),
                );
                ui_text_small(frame, app, rect.x + 2.0, rect, &text, color, viewer);
            }
        }
        if selected {
            let border = Stroke::rounded_rect(rect, 2.0);
            frame.stroke(&border, 1.0, p.accent, viewer);
        }
        // 删除按钮：右上角小叉。
        let remove = Rect::new(rect.right() - 14.0, rect.y - 2.0, 16.0, 16.0);
        let remove_visible = remove.intersect(viewer);
        if remove_visible.w > 0.0 && remove_visible.h > 0.0 {
            frame.rect_clipped(remove, 8.0, p.error, viewer);
            icons::close(
                frame,
                (remove.x + remove.w / 2.0, remove.y + remove.h / 2.0),
                4.0,
                p.text_on_accent,
                viewer,
            );
            app.hits
                .toolkit_overlay
                .push((remove_visible, ToolkitHit::PdfOverlayRemove(index)));
        }
        app.hits
            .toolkit_overlay
            .push((visible, ToolkitHit::PdfOverlaySelect(index)));
    }
    app.hits.toolkit_overlay.extend(page_hits);

    // —— 右侧面板：表单域 + 标注列表 ——
    if let Some(panel) = panel {
        let clip = panel;
        frame.rect(panel, p.sidebar_bg);
        frame.rect(Rect::new(panel.x, panel.y, 1.0, panel.h), p.border);
        let pad = 12.0_f32;
        let content_x = panel.x + pad;
        let content_w = (panel.w - pad * 2.0).max(1.0);
        let mut y = panel.y + 10.0 - ws.panel_scroll;

        let form_header = t!(
            "tools-pdf-form-section",
            count = ws.form_fields.len() as u64
        );
        let row = Rect::new(content_x, y, content_w, 20.0);
        ui_text_small(frame, app, row.x, row, &form_header, p.text_muted, clip);
        y += 22.0;
        if ws.form_fields.is_empty() {
            let empty = Rect::new(content_x, y, content_w, 20.0);
            ui_text_small(
                frame,
                app,
                empty.x,
                empty,
                t!("tools-pdf-no-form"),
                p.text_dim,
                clip,
            );
            y += 24.0;
        } else {
            for index in 0..ws.form_fields.len() {
                let field = ws.form_fields[index].clone();
                let label_row = Rect::new(content_x, y, content_w, 16.0);
                if label_row.bottom() > panel.y && label_row.y < panel.bottom() {
                    let label = ellipsize(frame, &field.label, app.fonts.ui_small, content_w);
                    ui_text_small(frame, app, content_x, label_row, &label, p.text, clip);
                }
                y += 17.0;
                if y > panel.y && y < panel.bottom() {
                    let control = Rect::new(content_x, y, content_w, 24.0);
                    let disabled = field.read_only
                        || matches!(
                            field.kind,
                            winc_toolkit::pdf_form::FieldKind::Button
                                | winc_toolkit::pdf_form::FieldKind::Signature
                        );
                    match field.kind {
                        winc_toolkit::pdf_form::FieldKind::Text => {
                            let editing = ws
                                .form_edit
                                .as_ref()
                                .is_some_and(|edit| edit.index == index);
                            if editing {
                                let focused = app.focus == Focus::ToolkitPdfForm(index);
                                draw_box(app, frame, control, focused, clip);
                                if let Some(edit) = ws.form_edit.as_mut() {
                                    let inner = Rect::new(
                                        control.x + 6.0,
                                        control.y,
                                        (control.w - 12.0).max(1.0),
                                        control.h,
                                    );
                                    if let Some(caret) = draw_bar_field(
                                        app,
                                        frame,
                                        inner,
                                        &mut edit.field,
                                        "",
                                        focused,
                                    ) {
                                        app.ime.cursor = Some(caret);
                                    }
                                }
                            } else {
                                let value =
                                    ws.form_values.get(&field.name).cloned().unwrap_or_default();
                                draw_box(app, frame, control, false, clip);
                                let shown = ellipsize(
                                    frame,
                                    if value.is_empty() { "—" } else { &value },
                                    app.fonts.ui_small,
                                    (control.w - 12.0).max(1.0),
                                );
                                ui_text_small(
                                    frame,
                                    app,
                                    control.x + 6.0,
                                    control,
                                    &shown,
                                    if disabled { p.text_dim } else { p.text },
                                    clip,
                                );
                            }
                            if !disabled {
                                app.hits.toolkit_overlay.push((
                                    control.intersect(clip),
                                    ToolkitHit::PdfFormEdit(index),
                                ));
                            }
                        }
                        winc_toolkit::pdf_form::FieldKind::Checkbox => {
                            let checked = ws
                                .form_values
                                .get(&field.name)
                                .is_some_and(|value| value == "true");
                            draw_box(app, frame, control, false, clip);
                            let box_rect = Rect::new(
                                control.x + 6.0,
                                control.y + (control.h - 14.0) / 2.0,
                                14.0,
                                14.0,
                            );
                            let box_color = if checked { p.accent } else { p.border };
                            frame.rect_clipped(box_rect, 3.0, box_color, clip);
                            if checked {
                                icons::check(
                                    frame,
                                    (box_rect.x + box_rect.w / 2.0, box_rect.y + box_rect.h / 2.0),
                                    4.0,
                                    p.text_on_accent,
                                    clip,
                                );
                            }
                            let label = if checked {
                                t!("tools-pdf-checked")
                            } else {
                                t!("tools-pdf-unchecked")
                            };
                            ui_text_small(
                                frame,
                                app,
                                box_rect.right() + 8.0,
                                control,
                                label,
                                if disabled { p.text_dim } else { p.text },
                                clip,
                            );
                            if !disabled {
                                app.hits.toolkit_overlay.push((
                                    control.intersect(clip),
                                    ToolkitHit::PdfFormToggle(index),
                                ));
                            }
                        }
                        winc_toolkit::pdf_form::FieldKind::Radio
                        | winc_toolkit::pdf_form::FieldKind::Dropdown
                        | winc_toolkit::pdf_form::FieldKind::OptionList => {
                            let value =
                                ws.form_values.get(&field.name).cloned().unwrap_or_default();
                            draw_box(app, frame, control, false, clip);
                            let shown = ellipsize(
                                frame,
                                if value.is_empty() { "—" } else { &value },
                                app.fonts.ui_small,
                                (control.w - 28.0).max(1.0),
                            );
                            ui_text_small(
                                frame,
                                app,
                                control.x + 6.0,
                                control,
                                &shown,
                                if disabled { p.text_dim } else { p.text },
                                clip,
                            );
                            icons::chevron(
                                frame,
                                (control.right() - 12.0, control.y + control.h / 2.0),
                                6.0,
                                icons::Direction::Down,
                                p.text_muted,
                                clip,
                            );
                            if !disabled && !field.options.is_empty() {
                                app.hits.toolkit_overlay.push((
                                    control.intersect(clip),
                                    ToolkitHit::PdfFormToggle(index),
                                ));
                            }
                        }
                        winc_toolkit::pdf_form::FieldKind::Button
                        | winc_toolkit::pdf_form::FieldKind::Signature => {
                            draw_box(app, frame, control, false, clip);
                            let value = if field.value.is_empty() {
                                "—"
                            } else {
                                field.value.as_str()
                            };
                            let shown = ellipsize(
                                frame,
                                value,
                                app.fonts.ui_small,
                                (control.w - 12.0).max(1.0),
                            );
                            ui_text_small(
                                frame,
                                app,
                                control.x + 6.0,
                                control,
                                &shown,
                                p.text_dim,
                                clip,
                            );
                        }
                    }
                }
                y += 30.0;
            }
        }
        y += 6.0;

        let overlay_header = t!(
            "tools-pdf-overlay-section",
            count = ws.overlays.len() as u64
        );
        let row = Rect::new(content_x, y, content_w, 20.0);
        ui_text_small(frame, app, row.x, row, &overlay_header, p.text_muted, clip);
        y += 22.0;
        if ws.overlays.is_empty() {
            let empty = Rect::new(content_x, y, content_w, 20.0);
            ui_text_small(
                frame,
                app,
                empty.x,
                empty,
                t!("tools-pdf-no-overlays"),
                p.text_dim,
                clip,
            );
            y += 24.0;
        } else {
            for index in 0..ws.overlays.len() {
                let item = ws.overlays[index].clone();
                let row_rect = Rect::new(content_x, y, content_w, 22.0);
                if row_rect.bottom() > panel.y && row_rect.y < panel.bottom() {
                    let selected = ws.selected_overlay == Some(index);
                    if selected {
                        frame.rect_clipped(row_rect, RADIUS_ROW, p.selected, clip);
                    }
                    let label = format!("#{} {} {}", item.page, kind_label(item.kind), item.text);
                    let remove_w = 20.0_f32;
                    let shown = ellipsize(
                        frame,
                        &label,
                        app.fonts.ui_small,
                        (row_rect.w - remove_w - 6.0).max(1.0),
                    );
                    ui_text_small(
                        frame,
                        app,
                        row_rect.x + 4.0,
                        row_rect,
                        &shown,
                        if selected { p.text } else { p.text_muted },
                        clip,
                    );
                    let remove = Rect::new(
                        row_rect.right() - remove_w - 2.0,
                        row_rect.y + 2.0,
                        18.0,
                        18.0,
                    );
                    let remove_hovered =
                        app.pointer.hover == Hover::Toolkit(ToolkitHit::PdfOverlayRemove(index));
                    if remove_hovered {
                        frame.rect_clipped(remove, RADIUS_ROW, p.hover, clip);
                    }
                    icons::close(
                        frame,
                        (remove.x + remove.w / 2.0, remove.y + remove.h / 2.0),
                        4.0,
                        if remove_hovered { p.text } else { p.text_muted },
                        clip,
                    );
                    app.hits
                        .toolkit_overlay
                        .push((remove.intersect(clip), ToolkitHit::PdfOverlayRemove(index)));
                    app.hits.toolkit_overlay.push((
                        row_rect.intersect(clip),
                        ToolkitHit::PdfOverlaySelect(index),
                    ));
                }
                y += 24.0;
                if ws.selected_overlay == Some(index)
                    && matches!(
                        item.kind,
                        winc_toolkit::pdf_overlay::OverlayKind::Text
                            | winc_toolkit::pdf_overlay::OverlayKind::Note
                    )
                {
                    let edit_rect = Rect::new(content_x, y, content_w, 24.0);
                    if edit_rect.bottom() > panel.y && edit_rect.y < panel.bottom() {
                        let focused = app.focus == Focus::ToolkitPdfInput(1);
                        draw_box(app, frame, edit_rect, focused, clip);
                        if let Some(field_state) = ws.overlay_text_field.as_mut() {
                            let inner = Rect::new(
                                edit_rect.x + 6.0,
                                edit_rect.y,
                                (edit_rect.w - 12.0).max(1.0),
                                edit_rect.h,
                            );
                            if let Some(caret) =
                                draw_bar_field(app, frame, inner, field_state, "", focused)
                            {
                                app.ime.cursor = Some(caret);
                            }
                        }
                        app.hits
                            .toolkit_overlay
                            .push((edit_rect.intersect(clip), ToolkitHit::PdfOverlayTextInput));
                    }
                    y += 28.0;
                }
            }
        }
        let content_bottom = y + ws.panel_scroll + 10.0;
        ws.panel_max_scroll = (content_bottom - panel.bottom()).max(0.0);
        ws.panel_scroll = ws.panel_scroll.clamp(0.0, ws.panel_max_scroll);
    }

    // 空白区域遮挡：命中放在最后，保证具体按钮与页面优先。
    app.hits.toolkit_overlay.push((area, ToolkitHit::PdfPane));

    app.toolkit.pdf_workspace = Some(ws);
    for (page, width) in requests {
        app.pdf_request_page(page, width);
    }
}
