//! JSON 格式化器的多文档工作区：Tab 的增删切换、自动标题、缩进覆盖、内容同步，
//! 以及切换/关闭时输出与查询状态的复位。状态落盘由 `prefs` 子模块负责。

use std::time::Duration;

use super::*;
use winc_toolkit::prefs::{JsonDoc, next_auto_number};

/// 自动格式化的防抖窗口（毫秒），与 qraft 的 400ms 一致。
pub(crate) const AUTO_FORMAT_DELAY: Duration = Duration::from_millis(400);

impl App {
    /// 确保 JSON 至少有一个文档：没有时创建空白的 `json-1` 并激活。
    pub(super) fn json_ensure_docs(&mut self) {
        if self.toolkit.json_docs.is_empty() {
            let doc = JsonDoc {
                id: "default".into(),
                title: "json-1".into(),
                auto_title: Some("json-1".into()),
                pinned: false,
                content: String::new(),
                indent_override: None,
            };
            self.toolkit.json_docs.push(doc);
            self.toolkit.json_active = Some("default".into());
        } else if self.json_active_index().is_none() {
            self.toolkit.json_active = Some(self.toolkit.json_docs[0].id.clone());
        }
    }

    /// 返回当前激活 JSON 文档在 `json_docs` 中的下标。
    pub(crate) fn json_active_index(&self) -> Option<usize> {
        let active = self.toolkit.json_active.as_deref()?;
        self.toolkit
            .json_docs
            .iter()
            .position(|doc| doc.id == active)
    }

    /// 返回当前激活的 JSON 文档。
    pub(crate) fn json_active_doc(&self) -> Option<&JsonDoc> {
        self.json_active_index()
            .and_then(|index| self.toolkit.json_docs.get(index))
    }

    /// 返回 Tab 栏的显示顺序：固定的文档排在前面，同组内保持原顺序。
    pub(crate) fn json_sorted_doc_indices(&self) -> Vec<usize> {
        let mut indices: Vec<usize> = (0..self.toolkit.json_docs.len()).collect();
        indices.sort_by_key(|&index| std::cmp::Reverse(self.toolkit.json_docs[index].pinned));
        indices
    }

    /// 生成新的 JSON 文档标识；包含毫秒时间戳与递增序号，避免与已有文档冲突。
    fn json_allocate_id(&mut self) -> String {
        let stamp = now_millis();
        loop {
            self.toolkit.json_doc_seq = self.toolkit.json_doc_seq.wrapping_add(1);
            let id = format!("json-{stamp}-{}", self.toolkit.json_doc_seq);
            if self.toolkit.json_docs.iter().all(|doc| doc.id != id) {
                return id;
            }
        }
    }

    /// 扫描现有文档的标题与自动标题，返回下一个可用的 `json-N` 序号。
    fn json_next_auto_number(&self) -> u64 {
        let names =
            self.toolkit.json_docs.iter().flat_map(|doc| {
                std::iter::once(doc.title.as_str()).chain(doc.auto_title.as_deref())
            });
        next_auto_number("json-", names)
    }

    /// 把当前输入文档的文本同步回激活的 JSON 文档（内容与自动标题）。
    pub(super) fn json_sync_active_content(&mut self) {
        let Some(index) = self.json_active_index() else {
            return;
        };
        let Some(input) = self.toolkit.json.input else {
            return;
        };
        let Some(text) = self.doc_text(input) else {
            return;
        };
        if self.toolkit.json_docs[index].content != text {
            self.toolkit.json_docs[index].update_content(&text);
            self.toolkit.json_format_hint =
                json_ops::detected_format_label(&text).map(str::to_owned);
            self.toolkit.json_escaped_hint = json_ops::looks_like_escaped_json(&text);
        }
        self.toolkit.json.saved_input = text;
    }

    /// 把输入文档当前的修订号记为已同步，取消待执行的自动格式化。
    pub(super) fn json_mark_input_synced(&mut self) {
        let Some(input) = self.toolkit.json.input else {
            return;
        };
        if let Some(doc) = self.editor.documents.iter().find(|doc| doc.id == input) {
            self.toolkit.json_seen_revision = Some(doc.revision);
        }
        self.toolkit.json_auto_due = None;
    }

    /// 返回激活文档的缩进：文档覆盖优先，否则跟随全局缩进。
    pub(crate) fn json_resolved_indent(&self) -> json::Indent {
        self.json_active_doc()
            .and_then(|doc| doc.indent_override)
            .map(super::prefs::indent_from_choice)
            .unwrap_or(self.toolkit.indent)
    }

    /// 切换缩进：更新全局档位与当前文档的独立覆盖，并立即重新格式化当前输入。
    pub(super) fn json_set_indent(&mut self, indent: json::Indent) {
        self.toolkit.indent = indent;
        if !indent.is_tab() {
            self.toolkit.indent_size = u32::try_from(indent.spaces()).unwrap_or(2);
        }
        let size = self.json_indent_size();
        if let Some(index) = self.json_active_index() {
            self.toolkit.json_docs[index].indent_override =
                Some(super::prefs::indent_to_choice(indent, size));
        }
        if self.toolkit_page() == Some(ToolId::JsonFormatter)
            && self
                .toolkit_docs_text(ToolId::JsonFormatter)
                .is_some_and(|text| !text.trim().is_empty())
        {
            self.toolkit_format(false);
        }
        super::prefs::schedule_save(self);
    }

    /// 清除当前文档的缩进覆盖，恢复跟随全局缩进，并立即重新格式化当前输入。
    pub(super) fn json_follow_global_indent(&mut self) {
        let Some(index) = self.json_active_index() else {
            return;
        };
        if self.toolkit.json_docs[index].indent_override.is_none() {
            return;
        }
        self.toolkit.json_docs[index].indent_override = None;
        if self.toolkit_page() == Some(ToolId::JsonFormatter)
            && self
                .toolkit_docs_text(ToolId::JsonFormatter)
                .is_some_and(|text| !text.trim().is_empty())
        {
            self.toolkit_format(false);
        }
        super::prefs::schedule_save(self);
        self.request_redraw();
    }

    /// 激活下标为 `index` 的 JSON 文档：把内容载入输入文档、清空输出，并在内容非空时
    /// 安排 400ms 后的自动格式化。
    fn json_activate_index(&mut self, index: usize, schedule_auto: bool) {
        let Some(doc) = self.toolkit.json_docs.get(index).cloned() else {
            return;
        };
        self.toolkit.json_active = Some(doc.id);
        if let Some(input) = self.toolkit.json.input {
            self.doc_replace(input, &doc.content);
        }
        self.toolkit.json.saved_input = doc.content.clone();
        self.json_reset_output();
        self.json_mark_input_synced();
        if schedule_auto && !doc.content.trim().is_empty() {
            self.toolkit.json_auto_due = Some(Instant::now() + AUTO_FORMAT_DELAY);
        }
        super::prefs::schedule_save(self);
    }

    /// 清空 JSON 的输出去向、统计、查询视图与浮层状态（切换 Tab 或关闭全部文档时使用）。
    fn json_reset_output(&mut self) {
        self.toolkit.json_report = JsonReport::default();
        self.toolkit.json_repair_report = None;
        self.toolkit.json_precision.clear();
        self.toolkit.json_view = JsonView::Text;
        self.toolkit.json_query_key = None;
        self.toolkit.json_history_confirm = None;
        self.toolkit.json_menu = None;
        self.toolkit.json_history_open = false;
        self.toolkit.send_open = false;
        self.toolkit.tree = None;
        self.toolkit.tree_touched = false;
        self.toolkit.tree_collapsed.clear();
        self.toolkit.tree_scroll = 0.0;
        self.toolkit.tree_max_scroll = 0.0;
        self.toolkit.query_result.clear();
        self.toolkit.query_error = None;
        self.toolkit.query_ran = false;
        self.toolkit.query_count = 0;
        self.toolkit.query_scroll = 0.0;
        self.toolkit.query_max_scroll = 0.0;
        if self.toolkit.json.output.is_some() {
            let language = self.editor.find_language("json");
            self.toolkit_write_output(
                ToolId::JsonFormatter,
                t!("tools-json-output-title"),
                "",
                language,
            );
        }
    }

    /// 新建 JSON 文档并激活；`content` 非空时由内容派生标题，否则使用 `json-N`。
    pub(super) fn json_new_doc(&mut self, content: &str) {
        if self.toolkit.active == Some(ToolId::JsonFormatter) {
            self.json_sync_active_content();
        }
        let id = self.json_allocate_id();
        let auto = format!("json-{}", self.json_next_auto_number());
        let derived = winc_toolkit::compare::derive_title_from_content(content);
        let (title, auto_title) = match derived {
            Some(title) => (title, None),
            None => (auto.clone(), Some(auto)),
        };
        let doc = JsonDoc {
            id,
            title,
            auto_title,
            pinned: false,
            content: content.to_string(),
            indent_override: None,
        };
        self.toolkit.json_docs.push(doc);
        let index = self.toolkit.json_docs.len() - 1;
        self.json_activate_index(index, false);
        if self.toolkit.json.input.is_some() && !content.trim().is_empty() {
            self.toolkit_format(false);
        }
    }

    /// 切换到下标为 `index` 的 JSON 文档。
    pub(super) fn json_switch_doc(&mut self, index: usize) {
        if index >= self.toolkit.json_docs.len() || self.json_active_index() == Some(index) {
            return;
        }
        self.json_sync_active_content();
        self.json_activate_index(index, true);
    }

    /// 请求关闭下标为 `index` 的 JSON 文档：一律先弹确认框，确认后关闭并快照非空内容。
    pub(in crate::app) fn json_request_close_doc(&mut self, index: usize) {
        if index >= self.toolkit.json_docs.len() {
            return;
        }
        self.json_sync_active_content();
        let Some(doc) = self.toolkit.json_docs.get(index) else {
            return;
        };
        let id = doc.id.clone();
        let title = doc.title.clone();
        let empty = doc.content.trim().is_empty();
        let message = t!("tools-json-close-confirm-title", title = title.as_str()).to_owned();
        let detail = if empty {
            t!("tools-json-close-confirm-empty").to_owned()
        } else {
            t!("tools-json-close-confirm-snapshot").to_owned()
        };
        let buttons = vec![
            crate::app::lifecycle::alert::AlertButton::new(t!("tools-json-tab-close")),
            crate::app::lifecycle::alert::AlertButton::cancel(t!("tools-json-cancel")),
        ];
        self.show_alert(&message, &detail, buttons, None, move |choice, _| {
            (choice == 0).then(|| crate::app::UserEvent::ToolkitJsonClose(id.clone()))
        });
    }

    /// 关闭确认框确认后按文档标识关闭 JSON 文档。
    pub(in crate::app) fn toolkit_json_close_by_id(&mut self, id: &str) {
        if let Some(index) = self.toolkit.json_docs.iter().position(|doc| doc.id == id) {
            self.json_close_doc(index);
            self.request_redraw();
        }
    }

    /// 关闭下标为 `index` 的 JSON 文档：非空内容先快照进历史，激活态跳到相邻文档；
    /// 全部关闭后清空输入输出，保留工具页等待新建。
    pub(super) fn json_close_doc(&mut self, index: usize) {
        if index >= self.toolkit.json_docs.len() {
            return;
        }
        self.json_sync_active_content();
        let Some(removed) = self.toolkit.json_docs.get(index).cloned() else {
            return;
        };
        let was_active = self.toolkit.json_active.as_deref() == Some(removed.id.as_str());
        if !removed.content.trim().is_empty() {
            self.toolkit_record_history(&removed.content);
        }
        self.toolkit.json_docs.remove(index);
        if was_active {
            if self.toolkit.json_docs.is_empty() {
                self.toolkit.json_active = None;
                if let Some(input) = self.toolkit.json.input {
                    self.doc_replace(input, "");
                }
                self.toolkit.json.saved_input.clear();
                self.json_reset_output();
                self.json_mark_input_synced();
            } else {
                let next = index.min(self.toolkit.json_docs.len() - 1);
                self.json_activate_index(next, true);
            }
        }
        super::prefs::schedule_save(self);
    }

    /// 开始重命名 JSON 文档 Tab：把当前标题放进 Tab 栏内联输入框并聚焦。
    pub(super) fn json_start_rename(&mut self, index: usize) {
        let Some(doc) = self.toolkit.json_docs.get(index) else {
            return;
        };
        let mut field = TextField::default();
        field.set_text(&doc.title);
        self.toolkit.json_tab_rename = Some((index, field));
        self.set_focus(Focus::ToolkitTabRename);
        self.request_redraw();
    }

    /// 结束 JSON 文档 Tab 重命名：`commit` 为真时写回标题，否则放弃。
    pub(crate) fn json_finish_rename(&mut self, commit: bool) {
        let Some((index, field)) = self.toolkit.json_tab_rename.take() else {
            return;
        };
        if commit {
            let title = field.text().to_owned();
            self.json_rename_doc(index, &title);
        }
        if self.focus == Focus::ToolkitTabRename {
            self.set_focus(Focus::Editor);
        }
        self.request_redraw();
    }

    /// 处理 JSON 文档 Tab 重命名输入框中的按键：回车提交，Esc 取消，其余交给输入框。
    /// 处理文档 Tab 重命名输入框（JSON / 文本比较共用）中的按键：回车提交，Esc 取消，
    /// 其余交给输入框。
    pub(in crate::app) fn on_key_toolkit_tab_rename(
        &mut self,
        event: &winit::event::KeyEvent,
        base: &str,
        cmd: bool,
    ) {
        use winit::keyboard::{Key, NamedKey};

        let editing = self.toolkit.json_tab_rename.is_some()
            || self.toolkit.compare_tab_rename.is_some()
            || self.toolkit.markdown_tab_rename.is_some();
        if self.focus != Focus::ToolkitTabRename || !editing {
            if self.focus == Focus::ToolkitTabRename {
                self.set_focus(Focus::Editor);
            }
            return;
        }
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.finish_toolkit_tab_rename(false),
            Key::Named(NamedKey::Enter) if !cmd => self.finish_toolkit_tab_rename(true),
            _ => self.on_key_field(event, base, cmd),
        }
    }

    /// 结束当前文档 Tab 重命名（JSON 或文本比较）：`commit` 为真时写回标题。
    pub(crate) fn finish_toolkit_tab_rename(&mut self, commit: bool) {
        if self.toolkit.json_tab_rename.is_some() {
            self.json_finish_rename(commit);
        } else if self.toolkit.compare_tab_rename.is_some() {
            self.compare_finish_rename(commit);
        } else if self.toolkit.markdown_tab_rename.is_some() {
            self.markdown_finish_rename(commit);
        }
    }

    /// 重命名 JSON 文档并清除自动标题。
    pub(crate) fn json_rename_doc(&mut self, index: usize, title: &str) {
        if let Some(doc) = self.toolkit.json_docs.get_mut(index) {
            doc.rename(title);
            super::prefs::schedule_save(self);
        }
    }

    /// 切换 JSON 文档的固定状态（固定文档排在 Tab 栏最前）。
    pub(crate) fn json_toggle_pin_doc(&mut self, index: usize) {
        if let Some(doc) = self.toolkit.json_docs.get_mut(index) {
            doc.pinned = !doc.pinned;
            super::prefs::schedule_save(self);
        }
    }

    /// 把 `text` 写为当前 JSON 文档内容并同步输入文档；用于「发送到」与历史恢复。
    pub(super) fn json_set_active_content(&mut self, text: &str) {
        self.json_ensure_docs();
        let Some(index) = self.json_active_index() else {
            return;
        };
        self.toolkit.json_docs[index].update_content(text);
        if let Some(input) = self.toolkit.json.input {
            self.doc_replace(input, text);
        }
        self.toolkit.json.saved_input = text.to_string();
        self.json_mark_input_synced();
        super::prefs::schedule_save(self);
    }
}
