//! 全局剪贴板智能检测提示条：窗口聚焦检测到可识别内容时，在工具配置/头部下方展示建议工具。

use super::*;
use crate::app::toolkit::ToolkitHit;
use winc_i18n::Locale;
use winc_theme::RADIUS_ROW;

/// 把检测原因的 i18n 键映射为当前语言的提示文字。
fn reason_text(reason: &str) -> String {
    match reason {
        "chrome.detect.reason_pem" => t!("tools-detect-reason-pem").to_owned(),
        "chrome.detect.reason_key_pem" => t!("tools-detect-reason-key-pem").to_owned(),
        "chrome.detect.reason_jwt" => t!("tools-detect-reason-jwt").to_owned(),
        "chrome.detect.reason_json" => t!("tools-detect-reason-json").to_owned(),
        "chrome.detect.reason_base64" => t!("tools-detect-reason-base64").to_owned(),
        "chrome.detect.reason_url_encoded" => t!("tools-detect-reason-url-encoded").to_owned(),
        "chrome.detect.reason_timestamp" => t!("tools-detect-reason-timestamp").to_owned(),
        "chrome.detect.reason_hash" => t!("tools-detect-reason-hash").to_owned(),
        "chrome.detect.reason_url" => t!("tools-detect-reason-url").to_owned(),
        other => other.to_owned(),
    }
}

/// 绘制全局剪贴板检测提示条并登记点击区域。
pub(super) fn draw(app: &mut App, frame: &mut Frame<'_>) {
    let Some(area) = app.clipboard_bar_rect() else {
        return;
    };
    if app.frame.incremental.partial && !frame.damaged(area) {
        return;
    }
    {
        let p = &*app.palette;
        frame.rect(area, p.editor_bg);
        frame.rect(Rect::new(area.x, area.y, area.w, 1.0), p.border);
    }
    let english = winc_i18n::locale() == Locale::EnUs;
    let cy = area.y + area.h / 2.0;
    let chip_h = 22.0;
    let chip_y = area.y + (area.h - chip_h) / 2.0;
    let label = t!("tools-detect-bar-label");
    let mut x = area.x + 14.0;
    {
        let p = &*app.palette;
        icons::sparkle(frame, (x, cy), p.accent, area);
    }
    x += 18.0;
    let label_rect = Rect::new(x, area.y, area.w, area.h);
    x = {
        let p = &*app.palette;
        ui_text_small(frame, app, x, label_rect, label, p.text_muted, area)
    } + 12.0;

    let dismiss = Rect::new(
        area.right() - 30.0,
        area.y + (area.h - 22.0) / 2.0,
        22.0,
        22.0,
    );
    let max_x = dismiss.x - 8.0;
    let mut visible = 0_usize;
    let detections = app.toolkit.detect_tools.clone();
    for detection in &detections {
        let Some(entry) = winc_toolkit::catalog::find(detection.tool_id) else {
            continue;
        };
        let text = format!(
            "{} · {}",
            reason_text(detection.reason),
            entry.name.text(english)
        );
        let width = frame.measure(Font::ui(app.fonts.ui_small), &text) + 18.0;
        if x + width > max_x {
            break;
        }
        let rect = Rect::new(x, chip_y, width, chip_h);
        let hit = ToolkitHit::ClipboardDetect(visible);
        let hovered = app.pointer.hover == Hover::Toolkit(hit);
        {
            let p = &*app.palette;
            frame.rect_clipped(
                rect,
                RADIUS_ROW,
                if hovered { p.hover } else { p.sidebar_bg },
                area,
            );
            let border = Stroke::rounded_rect(rect, RADIUS_ROW);
            frame.stroke(&border, 1.0, p.border, area);
            ui_text_small(
                frame,
                app,
                rect.x + 9.0,
                rect,
                &text,
                if hovered { p.text } else { p.text_muted },
                rect,
            );
        }
        app.hits.toolkit.push((rect, hit));
        visible += 1;
        x += width + 6.0;
    }

    let dismiss_hovered = app.pointer.hover == Hover::Toolkit(ToolkitHit::ClipboardDismiss);
    {
        let p = &*app.palette;
        if dismiss_hovered {
            frame.rect_clipped(dismiss, RADIUS_ROW, p.hover, area);
        }
        icons::close(
            frame,
            center(dismiss),
            5.5,
            if dismiss_hovered {
                p.text
            } else {
                p.text_muted
            },
            area,
        );
    }
    app.hits
        .toolkit
        .push((dismiss, ToolkitHit::ClipboardDismiss));
    // 空白区域最后登记：建议项与关闭按钮先命中，其余点击留在提示条内不再落到下方区域。
    app.hits.toolkit.push((area, ToolkitHit::ClipboardBar));
}
