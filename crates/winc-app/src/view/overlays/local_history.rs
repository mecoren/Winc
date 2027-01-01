//! 本地历史版本对话框：快照列表、对比当前、恢复内容与清空历史。

use super::*;
use crate::app::workspace::file_history::{
    LOCAL_HISTORY_ROW_H, LOCAL_HISTORY_VISIBLE_ROWS, LocalHistoryLayout, history_size_text,
    local_history_row_start,
};

/// 在 `rect` 内绘制居中文字按钮。
fn draw_dialog_button(
    app: &App,
    frame: &mut Frame<'_>,
    rect: Rect,
    label: &str,
    (enabled, hovered, destructive): (bool, bool, bool),
    clip: Rect,
) {
    let p = &*app.palette;
    let fill = if !enabled {
        p.group_bg
    } else if hovered {
        p.hover
    } else {
        p.group_bg
    };
    frame.rounded(rect, 6.0, fill);
    let color = if !enabled {
        p.text_dim
    } else if destructive {
        p.error
    } else if hovered {
        p.text
    } else {
        p.text_muted
    };
    let label = ellipsize(frame, label, app.fonts.ui_small, (rect.w - 10.0).max(1.0));
    let width = frame.measure(Font::ui(app.fonts.ui_small), &label);
    let text_rect = Rect::new(
        rect.x + ((rect.w - width) / 2.0).max(0.0),
        rect.y,
        width.min(rect.w),
        rect.h,
    );
    ui_text_small(frame, app, text_rect.x, text_rect, &label, color, clip);
}

pub(in crate::view) fn draw_local_history_dialog(app: &mut App, frame: &mut Frame<'_>) {
    let Some(dialog) = app.overlays.local_history.as_ref() else {
        return;
    };
    let p = &*app.palette;
    let window = app.layout.window;
    let layout = LocalHistoryLayout::compute(window, dialog.snapshots.len(), dialog.selected);
    let panel = layout.panel;
    let (mx, my) = app.mouse_position();
    frame.rect(window, p.scrim);
    draw_card(frame, p, panel, RADIUS_CARD, p.popup_bg);

    let title_rect = Rect::new(
        panel.x + 14.0,
        layout.close.y,
        (panel.w - 50.0).max(1.0),
        layout.close.h,
    );
    ui_text(
        frame,
        app,
        title_rect.x,
        title_rect,
        t!("workspace-local-history-title"),
        p.text,
        panel,
    );
    if layout.close.contains(mx, my) {
        frame.rounded(layout.close, 5.0, p.hover);
    }
    icons::close(
        frame,
        (
            layout.close.x + layout.close.w / 2.0,
            layout.close.y + layout.close.h / 2.0,
        ),
        5.0,
        if layout.close.contains(mx, my) {
            p.text
        } else {
            p.text_muted
        },
        panel,
    );

    let desc_y = panel.y + 14.0 + 20.0 + 6.0;
    let desc = t!("workspace-local-history-desc", name = dialog.title.as_str());
    let desc = ellipsize(frame, &desc, app.fonts.ui_small, (panel.w - 28.0).max(1.0));
    ui_text_small(
        frame,
        app,
        panel.x + 14.0,
        Rect::new(panel.x + 14.0, desc_y, (panel.w - 28.0).max(1.0), 18.0),
        &desc,
        p.text_muted,
        panel,
    );

    frame.rounded(layout.list, 8.0, p.group_bg);
    let list_clip = layout.list;
    if dialog.snapshots.is_empty() {
        let empty = t!("workspace-local-history-empty");
        let width = frame.measure(Font::ui(app.fonts.ui_small), empty);
        let row = Rect::new(
            layout.list.x + ((layout.list.w - width) / 2.0).max(0.0),
            layout.list.y + (layout.list.h - 20.0) / 2.0,
            width.min(layout.list.w),
            20.0,
        );
        ui_text_small(frame, app, row.x, row, empty, p.text_dim, list_clip);
    } else {
        let count = dialog.snapshots.len();
        let start = local_history_row_start(dialog.selected, count);
        for (visible, rect) in layout.rows.iter().enumerate() {
            let index = start + visible;
            let Some(meta) = dialog.snapshots.get(index) else {
                break;
            };
            let selected = index == dialog.selected;
            let hovered = rect.contains(mx, my);
            if selected {
                frame.rounded(*rect, 5.0, p.selected);
            } else if hovered {
                frame.rounded(*rect, 5.0, p.hover);
            }
            let time = winc_toolkit::generator_tools::format_local_datetime(
                i64::try_from(meta.saved_at_ms).unwrap_or(i64::MAX),
            );
            let size = history_size_text(meta.original_bytes);
            let version = t!(
                "workspace-local-history-version",
                num = (count - index) as u64
            );
            let time_rect = Rect::new(rect.x + 8.0, rect.y, (rect.w * 0.52).max(1.0), rect.h);
            let time = ellipsize(frame, &time, app.fonts.ui_small, time_rect.w);
            ui_text_small(
                frame,
                app,
                time_rect.x,
                time_rect,
                &time,
                if selected { p.text } else { p.text_muted },
                list_clip,
            );
            let right = format!(
                "{} · {}",
                t!("workspace-local-history-size", size = size),
                version
            );
            let right_w = (rect.w * 0.42).max(1.0);
            let right_rect = Rect::new(rect.right() - right_w - 8.0, rect.y, right_w, rect.h);
            let right = ellipsize(frame, &right, app.fonts.ui_small, right_w);
            ui_text_small(
                frame,
                app,
                right_rect.x,
                right_rect,
                &right,
                if selected { p.text_muted } else { p.text_dim },
                list_clip,
            );
            if visible + 1 == LOCAL_HISTORY_VISIBLE_ROWS && count > LOCAL_HISTORY_VISIBLE_ROWS {
                // 列表底部提示还有更多版本可滚动查看。
            }
        }
    }

    let has_selection = !dialog.snapshots.is_empty() && dialog.selected < dialog.snapshots.len();
    let clear_label = if dialog.clear_armed {
        t!("workspace-local-history-clear-confirm")
    } else {
        t!("workspace-local-history-clear")
    };
    draw_dialog_button(
        app,
        frame,
        layout.compare,
        t!("workspace-local-history-compare"),
        (has_selection, layout.compare.contains(mx, my), false),
        panel,
    );
    draw_dialog_button(
        app,
        frame,
        layout.restore,
        t!("workspace-local-history-restore"),
        (has_selection, layout.restore.contains(mx, my), false),
        panel,
    );
    draw_dialog_button(
        app,
        frame,
        layout.clear,
        clear_label,
        (
            !dialog.snapshots.is_empty(),
            layout.clear.contains(mx, my),
            dialog.clear_armed,
        ),
        panel,
    );
    draw_dialog_button(
        app,
        frame,
        layout.cancel,
        t!("common-cancel"),
        (true, layout.cancel.contains(mx, my), false),
        panel,
    );
    let _ = LOCAL_HISTORY_ROW_H;
}
