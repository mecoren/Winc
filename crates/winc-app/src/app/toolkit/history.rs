//! 工具箱统一执行历史的记录、清理与面板查询。

use super::*;
use crate::app::input::palette::{needle, rate};
use std::time::Duration;
use winc_toolkit::history::{self, HistoryEntry};

impl App {
    /// 记录一次成功执行；预览截断与条数上限由纯逻辑模块负责。
    pub(crate) fn toolkit_record_execution_history(
        &mut self,
        tool: ToolId,
        input: &str,
        output: &str,
        elapsed: Duration,
    ) {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| {
                u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
            });
        let duration_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
        let limit = self.tools_history_limit();
        history::record_with_limit(
            &mut self.toolkit.history,
            HistoryEntry::new(tool.id(), input, output, timestamp, duration_ms),
            limit,
        );
    }

    /// 按当前配置的最大条数裁剪历史并安排写回；0 表示不限制。
    pub(crate) fn trim_toolkit_history(&mut self) {
        let limit = self.tools_history_limit();
        if limit > 0 {
            self.toolkit.history.truncate(limit);
        }
        prefs::schedule_save(self);
    }

    /// 清空统一执行历史。
    pub(crate) fn toolkit_clear_history(&mut self) {
        history::clear(&mut self.toolkit.history);
        prefs::schedule_save(self);
        if self.overlays.picker.open && self.overlays.picker.tool_history() {
            self.picker_refresh();
        }
        self.request_redraw();
    }

    /// 在快速打开面板中列出统一执行历史，支持按工具名与输入/输出摘要筛选。
    pub(in crate::app) fn open_tool_history(&mut self) {
        if !self.tools_enabled() || self.toolkit.standalone {
            return;
        }
        self.finish_name_input();
        let picker = &mut self.overlays.picker;
        picker.mode = crate::app::workspace::picker::PickerMode::ToolHistory;
        picker.log_choices = None;
        picker.tab_windows = None;
        picker.open = true;
        picker.doc = self.editor.active().map(|d| d.id);
        picker.input.set_text("");
        self.set_focus(Focus::Picker);
        self.picker_refresh();
        self.relayout();
        self.reset_blink();
        self.request_redraw();
    }

    /// 返回历史条目用于搜索的文本：本地化工具名、标识与输入/输出摘要。
    fn tool_history_search_text(&self, entry: &HistoryEntry) -> String {
        let name = winc_toolkit::catalog::find(&entry.tool_id).map_or("", |catalog| {
            if winc_i18n::locale() == winc_i18n::Locale::EnUs {
                catalog.name.en
            } else {
                catalog.name.zh
            }
        });
        format!(
            "{name} {} {} {}",
            entry.tool_id, entry.input_summary, entry.output_summary
        )
    }

    /// 按查询筛选执行历史；没有查询时保持最新在前的顺序，有查询时按匹配度排列。
    pub(in crate::app) fn tool_history_refresh(&mut self) {
        let query = needle(self.overlays.picker.input.text());
        if query.is_empty() {
            self.overlays.picker.hits = (0..self.toolkit.history.len()).collect();
            return;
        }
        let mut ranked: Vec<(u32, usize)> = self
            .toolkit
            .history
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                let text = self.tool_history_search_text(entry);
                rate(&query, &text).map(|score| (score, index))
            })
            .collect();
        ranked.sort_unstable();
        self.overlays.picker.hits = ranked.into_iter().map(|(_, index)| index).collect();
    }

    /// 返回当前面板第 `row` 行对应的历史条目。
    pub(crate) fn tool_history_row(&self, row: usize) -> Option<&HistoryEntry> {
        let index = *self.overlays.picker.hits.get(row)?;
        self.toolkit.history.get(index)
    }

    /// 执行选中的历史条目：打开对应工具。
    pub(in crate::app) fn tool_history_accept(&mut self) {
        let Some(tool_id) = self
            .tool_history_row(self.overlays.picker.selected)
            .map(|entry| entry.tool_id.clone())
        else {
            return;
        };
        self.close_picker();
        if let Some(tool) = ToolId::from_id(&tool_id) {
            self.toolkit_open_tool(tool);
        }
        self.request_redraw();
    }
}
