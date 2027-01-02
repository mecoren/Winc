//! PPTX 幻灯片预览绘制：居中幻灯片画布与底部翻页器。

use super::*;

/// 底部翻页器高度（逻辑像素）。
const NAV_H: f32 = 44.0;
/// 幻灯片渲染宽度上限（像素）。
const MAX_RENDER_SIDE: f32 = 16384.0;

/// 绘制一枚翻页按钮；禁用时不登记点击。
fn draw_nav_button(
    app: &mut App,
    frame: &mut Frame<'_>,
    rect: Rect,
    label: &str,
    enabled: bool,
    hit: ToolkitHit,
    clip: Rect,
) {
    let p = &*app.palette;
    let hovered = enabled && app.pointer.hover == Hover::Toolkit(hit);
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
        if enabled { p.text } else { p.text_dim },
        clip,
    );
    if enabled {
        app.hits.toolkit_overlay.push((rect.intersect(clip), hit));
    }
}

/// 在整个编辑区绘制 PPTX 幻灯片预览。
pub(super) fn draw_pptx_workspace(app: &mut App, frame: &mut Frame<'_>, area: Rect) {
    let palette = std::sync::Arc::clone(&app.palette);
    let p = &*palette;
    frame.rect(area, p.editor_bg);
    let Some(mut ws) = app.toolkit.pptx_workspace.take() else {
        return;
    };
    if area.w <= 16.0 || area.h <= 16.0 {
        app.toolkit.pptx_workspace = Some(ws);
        return;
    }
    ws.pane_rect = Some(area);
    let Some(size) = ws.pages.get(ws.current).copied() else {
        app.toolkit.pptx_workspace = Some(ws);
        return;
    };
    let ratio = (size.width / size.height.max(1.0)) as f32;
    let nav = Rect::new(
        area.x,
        (area.bottom() - NAV_H).max(area.y),
        area.w,
        NAV_H.min(area.h),
    );
    let stage = Rect::new(
        area.x + 20.0,
        area.y + 16.0,
        (area.w - 40.0).max(1.0),
        (nav.y - area.y - 28.0).max(1.0),
    );
    let mut show_w = stage.w;
    let mut show_h = show_w / ratio.max(0.01);
    if show_h > stage.h {
        show_h = stage.h;
        show_w = show_h * ratio;
    }
    let canvas = Rect::new(
        stage.x + (stage.w - show_w) / 2.0,
        stage.y + (stage.h - show_h) / 2.0,
        show_w.max(1.0),
        show_h.max(1.0),
    );
    frame.rect_clipped(canvas, RADIUS_ROW, cpui_render::Color::hex(0xFF_FFFF), area);
    let border = Stroke::rounded_rect(canvas, RADIUS_ROW);
    frame.stroke(&border, 1.0, p.border, area);

    let width_px = (canvas.w * frame.scale())
        .round()
        .clamp(1.0, MAX_RENDER_SIDE) as u32;
    let key = (ws.current, width_px);
    let mut requests: Vec<(usize, u32)> = Vec::new();
    if let Some(pixels) = ws.rendered.get(&key) {
        frame.pixels_scaled(canvas, pixels.width, pixels.height, &pixels.rgba, area);
    } else if let Some(reason) = ws.failed.get(&key) {
        let text = t!("tools-pdf-render-failed", reason = reason.as_str());
        let text = ellipsize(frame, &text, app.fonts.ui_small, (canvas.w - 24.0).max(1.0));
        ui_text_small(
            frame,
            app,
            canvas.x + 12.0,
            Rect::new(
                canvas.x + 12.0,
                canvas.y + 12.0,
                (canvas.w - 24.0).max(1.0),
                20.0,
            ),
            &text,
            p.error,
            area,
        );
    } else {
        let text = t!("tools-pdf-loading");
        ui_text_small(
            frame,
            app,
            canvas.x + 12.0,
            Rect::new(
                canvas.x + 12.0,
                canvas.y + 12.0,
                (canvas.w - 24.0).max(1.0),
                20.0,
            ),
            text,
            p.text_dim,
            area,
        );
        requests.push(key);
    }

    // 底部翻页器：上一页 / 页码 / 下一页。
    let button_w = 84.0_f32;
    let button_h = 26.0_f32;
    let gap = 12.0_f32;
    let center_x = area.x + area.w / 2.0;
    let indicator = t!(
        "tools-pptx-slide-indicator",
        current = (ws.current + 1) as u64,
        total = ws.pages.len() as u64
    );
    let ind_w = frame.measure(Font::ui(app.fonts.ui_small), &indicator) + 16.0;
    let y = nav.y + (nav.h - button_h) / 2.0;
    let prev = Rect::new(
        center_x - ind_w / 2.0 - gap - button_w,
        y,
        button_w,
        button_h,
    );
    let next = Rect::new(center_x + ind_w / 2.0 + gap, y, button_w, button_h);
    draw_nav_button(
        app,
        frame,
        prev,
        t!("tools-pptx-prev-slide"),
        ws.current > 0,
        ToolkitHit::PptxPrev,
        nav,
    );
    let ind_rect = Rect::new(center_x - ind_w / 2.0, nav.y, ind_w, nav.h);
    let text_w = frame.measure(Font::ui(app.fonts.ui_small), &indicator);
    ui_text_small(
        frame,
        app,
        ind_rect.x + (ind_rect.w - text_w) / 2.0,
        ind_rect,
        &indicator,
        p.text_muted,
        nav,
    );
    draw_nav_button(
        app,
        frame,
        next,
        t!("tools-pptx-next-slide"),
        ws.current + 1 < ws.pages.len(),
        ToolkitHit::PptxNext,
        nav,
    );

    app.hits.toolkit_overlay.push((area, ToolkitHit::PptxPane));
    app.toolkit.pptx_workspace = Some(ws);
    for (page, width) in requests {
        app.pptx_request_slide(page, width);
    }
}
