//! 通用纯文本工具页：输入/输出标题、分段选项与执行/复制动作。

use super::*;
use crate::app::Focus;
use crate::app::toolkit::TOOL_HEADER_H;
use crate::app::toolkit::simple::spec;
use winc_i18n::Locale;

/// 绘制通用工具页的头部行。
pub(super) fn draw_simple_chrome(app: &mut App, frame: &mut Frame<'_>) {
    let l = &app.layout;
    let strip = Rect::new(l.top_bar.x, l.top_bar.bottom(), l.top_bar.w, TOOL_HEADER_H);
    draw_chrome_strip(app, frame, strip);
    let mid = pane_mid(app);
    let left = Rect::new(strip.x, strip.y, (mid - strip.x).max(0.0), strip.h);
    let right = Rect::new(mid, strip.y, (strip.right() - mid).max(0.0), strip.h);
    draw_header_title(app, frame, left, t!("tools-input"));
    draw_header_title(app, frame, right, t!("tools-output"));

    let tool = app.toolkit_page().map_or("", ToolId::id);
    if let Some(spec) = spec(tool) {
        let english = winc_i18n::locale() == Locale::EnUs;
        let mut x = left.x + 58.0;
        let y = left.y + (left.h - 1.0 - SEGMENT_H) / 2.0;
        for (option_index, option) in spec.options.iter().take(2).enumerate() {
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
            let width = draw_segments_at(app, frame, x, y, &labels, left);
            x += width + 10.0;
            if x >= left.right() - 20.0 {
                break;
            }
        }
        for (index, field_spec) in spec.fields.iter().take(2).enumerate() {
            let available = (left.right() - 12.0 - x).max(0.0);
            if available < 60.0 {
                break;
            }
            let width = 140.0_f32.min(available);
            let rect = Rect::new(x, y, width, SEGMENT_H);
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
            x += width + 8.0;
        }
    }

    let actions = [
        HeaderAction::new(t!("tools-execute"), icons::sparkle, Some(ToolkitHit::Run)),
        HeaderAction::new(t!("tools-copy-text"), icons::copy, Some(ToolkitHit::Copy)),
    ];
    draw_header_actions_right(app, frame, right, &actions);
}
