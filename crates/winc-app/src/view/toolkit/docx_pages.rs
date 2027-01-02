//! DOCX 分页预览绘制：居中纸张页面、行文字与滚动。

use super::*;
use crate::app::toolkit::{DOCX_LINE_H, DOCX_PAD, DOCX_PAGE_H, DOCX_PAGE_W, DocxLineKind};

const DOCX_GAP: f32 = 18.0;
const DOCX_HEADING_H: f32 = 26.0;

/// 在编辑区绘制 DOCX 分页预览（输出窗格覆盖）。
pub(super) fn draw_docx_pages(app: &mut App, frame: &mut Frame<'_>, area: Rect) {
    let palette = std::sync::Arc::clone(&app.palette);
    let p = &*palette;
    frame.rect(area, p.editor_bg);
    let Some(mut pages) = app.toolkit.docx_pages.take() else {
        return;
    };
    if area.w <= 16.0 || area.h <= 16.0 || pages.pages.is_empty() {
        app.toolkit.docx_pages = Some(pages);
        return;
    }
    pages.rect = Some(area);
    let top_h = 30.0_f32;
    let header = t!("tools-docx-pages-hint", pages = pages.pages.len() as u64);
    ui_text_small(
        frame,
        app,
        area.x + 16.0,
        Rect::new(area.x, area.y, area.w, top_h),
        &header,
        p.text_muted,
        area,
    );
    let viewport = Rect::new(area.x, area.y + top_h, area.w, (area.h - top_h).max(1.0));
    let page_w = DOCX_PAGE_W.min((area.w - 32.0).max(120.0));
    let page_h = page_w * (DOCX_PAGE_H / DOCX_PAGE_W);
    let total_h = DOCX_PAD + pages.pages.len() as f32 * (page_h + DOCX_GAP);
    pages.max_scroll = (total_h - viewport.h).max(0.0);
    pages.scroll = pages.scroll.clamp(0.0, pages.max_scroll);
    let mut y = viewport.y + 8.0 - pages.scroll;
    for page_lines in &pages.pages {
        if y + page_h < viewport.y {
            y += page_h + DOCX_GAP;
            continue;
        }
        if y > viewport.bottom() {
            break;
        }
        let page_rect = Rect::new(area.x + (area.w - page_w) / 2.0, y, page_w, page_h);
        let visible = page_rect.intersect(viewport);
        if visible.w > 0.0 && visible.h > 0.0 {
            frame.rect_clipped(
                page_rect,
                RADIUS_ROW,
                cpui_render::Color::hex(0xFF_FFFF),
                viewport,
            );
            let border = Stroke::rounded_rect(page_rect, RADIUS_ROW);
            frame.stroke(&border, 1.0, p.border, viewport);
            let scale = page_w / DOCX_PAGE_W;
            let pad = DOCX_PAD * scale;
            let line_h = DOCX_LINE_H * scale;
            let heading_h = DOCX_HEADING_H * scale;
            let mut line_y = page_rect.y + pad;
            for line in page_lines {
                let h = if line.kind == DocxLineKind::Heading {
                    heading_h
                } else {
                    line_h
                };
                if line_y + h > page_rect.bottom() - pad + 1.0 {
                    break;
                }
                let color = match line.kind {
                    DocxLineKind::Heading => p.accent,
                    DocxLineKind::Code | DocxLineKind::Quote => p.text_muted,
                    DocxLineKind::Table => p.text,
                    DocxLineKind::Rule => p.border,
                    DocxLineKind::Body => p.text,
                };
                let row = Rect::new(
                    page_rect.x + pad,
                    line_y,
                    (page_rect.w - pad * 2.0).max(1.0),
                    h,
                );
                let text = ellipsize(frame, &line.text, app.fonts.ui_small, row.w);
                ui_text_small(frame, app, row.x, row, &text, color, viewport);
                line_y += h;
            }
        }
        y += page_h + DOCX_GAP;
    }
    app.hits
        .toolkit_overlay
        .push((area, ToolkitHit::SimplePreviewPane));
    app.toolkit.docx_pages = Some(pages);
}
