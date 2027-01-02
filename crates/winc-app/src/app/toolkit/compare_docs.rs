//! 文本比较的多文档工作区：Tab 的增删切换、自动标题、固定 / 重命名、内容与来源文件名同步，
//! 以及输入变化后的统计刷新与偏好落盘。

use std::time::Duration;

use super::*;
use winc_toolkit::prefs::{CompareDoc, CompareOptions, next_auto_number};

/// 文本比较输入变化后刷新统计的防抖窗口（毫秒）。
pub(crate) const COMPARE_AUTO_DELAY: Duration = Duration::from_millis(300);

impl App {
    /// 确保文本比较至少有一个文档：没有时创建空白的 `compare-1` 并激活。
    pub(super) fn compare_ensure_docs(&mut self) {
        if self.toolkit.compare_docs.is_empty() {
            let doc = CompareDoc {
                id: "default".into(),
                title: "compare-1".into(),
                auto_title: Some("compare-1".into()),
                pinned: false,
                original: String::new(),
                modified: String::new(),
                original_file_name: None,
                modified_file_name: None,
            };
            self.toolkit.compare_docs.push(doc);
            self.toolkit.compare_active = Some("default".into());
        } else if self.compare_active_index().is_none() {
            self.toolkit.compare_active = Some(self.toolkit.compare_docs[0].id.clone());
        }
    }

    /// 返回当前激活文本比较文档在 `compare_docs` 中的下标。
    pub(crate) fn compare_active_index(&self) -> Option<usize> {
        let active = self.toolkit.compare_active.as_deref()?;
        self.toolkit
            .compare_docs
            .iter()
            .position(|doc| doc.id == active)
    }

    /// 返回当前激活的文本比较文档。
    pub(crate) fn compare_active_doc(&self) -> Option<&CompareDoc> {
        self.compare_active_index()
            .and_then(|index| self.toolkit.compare_docs.get(index))
    }

    /// 返回 Tab 栏显示顺序：固定文档在前，同组保持原顺序。
    pub(crate) fn compare_sorted_doc_indices(&self) -> Vec<usize> {
        let mut indices: Vec<usize> = (0..self.toolkit.compare_docs.len()).collect();
        indices.sort_by_key(|&index| std::cmp::Reverse(self.toolkit.compare_docs[index].pinned));
        indices
    }

    /// 生成新的文本比较文档标识。
    fn compare_allocate_id(&mut self) -> String {
        let stamp = now_millis();
        loop {
            self.toolkit.compare_doc_seq = self.toolkit.compare_doc_seq.wrapping_add(1);
            let id = format!("compare-{stamp}-{}", self.toolkit.compare_doc_seq);
            if self.toolkit.compare_docs.iter().all(|doc| doc.id != id) {
                return id;
            }
        }
    }

    /// 扫描现有文档标题与自动标题，返回下一个可用的 `compare-N`。
    fn compare_next_auto_number(&self) -> u64 {
        let names =
            self.toolkit.compare_docs.iter().flat_map(|doc| {
                std::iter::once(doc.title.as_str()).chain(doc.auto_title.as_deref())
            });
        next_auto_number("compare-", names)
    }

    /// 把两侧输入文档的当前文本同步回激活的文本比较文档。
    pub(super) fn compare_sync_active_content(&mut self) {
        let Some(index) = self.compare_active_index() else {
            return;
        };
        let Some(left) = self.toolkit.compare.input.and_then(|id| self.doc_text(id)) else {
            return;
        };
        let Some(right) = self.toolkit.compare.output.and_then(|id| self.doc_text(id)) else {
            return;
        };
        let doc = &mut self.toolkit.compare_docs[index];
        if doc.original != left {
            doc.set_side(true, &left);
        }
        if doc.modified != right {
            doc.set_side(false, &right);
        }
        self.toolkit.compare.saved_input = left;
        self.toolkit.compare.saved_output = right;
    }

    /// 把当前两侧输入文档的修订号记为已同步，取消待执行的统计刷新。
    pub(super) fn compare_mark_synced(&mut self) {
        let revision = |id: Option<DocumentId>| {
            id.and_then(|id| self.editor.documents.iter().find(|doc| doc.id == id))
                .map_or(0, |doc| doc.revision)
        };
        self.toolkit.compare_seen_revisions = Some((
            revision(self.toolkit.compare.input),
            revision(self.toolkit.compare.output),
        ));
        self.toolkit.compare_auto_due = None;
    }

    /// 清空文本比较的输出摘要与提示（切换、新建、关闭文档时调用）。
    fn compare_reset_summary(&mut self) {
        self.toolkit.compare_stats = None;
        self.toolkit.compare_similarity = None;
        self.toolkit.compare_inline_text.clear();
        self.toolkit.compare_inline_lines.clear();
        self.toolkit.compare_blocks.clear();
        self.toolkit.compare_patch = None;
        self.toolkit.message = None;
    }

    /// 激活下标为 `index` 的文本比较文档：把内容载入左右输入文档并重算统计。
    fn compare_activate_index(&mut self, index: usize) {
        let Some(doc) = self.toolkit.compare_docs.get(index).cloned() else {
            return;
        };
        self.toolkit.compare_active = Some(doc.id);
        if let Some(left) = self.toolkit.compare.input {
            self.doc_replace(left, &doc.original);
            self.compare_apply_language(left, doc.original_file_name.as_deref());
        }
        if let Some(right) = self.toolkit.compare.output {
            self.doc_replace(right, &doc.modified);
            self.compare_apply_language(right, doc.modified_file_name.as_deref());
        }
        self.toolkit.compare.saved_input = doc.original;
        self.toolkit.compare.saved_output = doc.modified;
        self.compare_reset_summary();
        self.compare_mark_synced();
        if self.toolkit.compare.input.is_some() && self.toolkit.compare.output.is_some() {
            self.toolkit_compare_refresh();
        }
        super::prefs::schedule_save(self);
    }

    /// 新建文本比较文档并激活。
    pub(super) fn compare_new_doc(&mut self) {
        if self.toolkit.active == Some(ToolId::TextCompare) {
            self.compare_sync_active_content();
        }
        let id = self.compare_allocate_id();
        let auto = format!("compare-{}", self.compare_next_auto_number());
        let doc = CompareDoc {
            id,
            title: auto.clone(),
            auto_title: Some(auto),
            pinned: false,
            original: String::new(),
            modified: String::new(),
            original_file_name: None,
            modified_file_name: None,
        };
        self.toolkit.compare_docs.push(doc);
        let index = self.toolkit.compare_docs.len() - 1;
        self.compare_activate_index(index);
        self.toolkit_compare_refresh();
    }

    /// 切换到下标为 `index` 的文本比较文档。
    pub(super) fn compare_switch_doc(&mut self, index: usize) {
        if index >= self.toolkit.compare_docs.len() || self.compare_active_index() == Some(index) {
            return;
        }
        self.compare_sync_active_content();
        self.compare_activate_index(index);
    }

    /// 请求关闭下标为 `index` 的文本比较文档：一律先弹确认框，确认后关闭。
    pub(in crate::app) fn compare_request_close_doc(&mut self, index: usize) {
        if index >= self.toolkit.compare_docs.len() {
            return;
        }
        self.compare_sync_active_content();
        let Some(doc) = self.toolkit.compare_docs.get(index) else {
            return;
        };
        let id = doc.id.clone();
        let title = doc.title.clone();
        let doc_side = !doc.original.trim().is_empty() || !doc.modified.trim().is_empty();
        let message = t!("tools-compare-close-confirm-title", title = title.as_str()).to_owned();
        let detail = if doc_side {
            t!("tools-compare-close-confirm-desc").to_owned()
        } else {
            t!("tools-compare-close-confirm-empty-desc").to_owned()
        };
        let buttons = vec![
            crate::app::lifecycle::alert::AlertButton::new(t!("tools-json-tab-close")),
            crate::app::lifecycle::alert::AlertButton::cancel(t!("tools-compare-cancel")),
        ];
        self.show_alert(&message, &detail, buttons, None, move |choice, _| {
            (choice == 0).then(|| crate::app::UserEvent::ToolkitCompareClose(id.clone()))
        });
    }

    /// 关闭确认框确认后按文档标识关闭文本比较文档。
    pub(in crate::app) fn toolkit_compare_close_by_id(&mut self, id: &str) {
        if let Some(index) = self
            .toolkit
            .compare_docs
            .iter()
            .position(|doc| doc.id == id)
        {
            self.compare_close_doc(index);
            self.request_redraw();
        }
    }

    /// 关闭下标为 `index` 的文本比较文档：激活态跳到相邻文档；全部关闭后清空输入输出。
    pub(super) fn compare_close_doc(&mut self, index: usize) {
        if index >= self.toolkit.compare_docs.len() {
            return;
        }
        self.compare_sync_active_content();
        let Some(removed) = self.toolkit.compare_docs.get(index).cloned() else {
            return;
        };
        let was_active = self.toolkit.compare_active.as_deref() == Some(removed.id.as_str());
        self.toolkit.compare_docs.remove(index);
        if was_active {
            if self.toolkit.compare_docs.is_empty() {
                self.toolkit.compare_active = None;
                if let Some(left) = self.toolkit.compare.input {
                    self.doc_replace(left, "");
                }
                if let Some(right) = self.toolkit.compare.output {
                    self.doc_replace(right, "");
                }
                self.toolkit.compare.saved_input.clear();
                self.toolkit.compare.saved_output.clear();
                self.compare_reset_summary();
                self.compare_mark_synced();
            } else {
                let next = index.min(self.toolkit.compare_docs.len() - 1);
                self.compare_activate_index(next);
            }
        }
        super::prefs::schedule_save(self);
    }

    /// 开始重命名文本比较文档 Tab。
    pub(super) fn compare_start_rename(&mut self, index: usize) {
        let Some(doc) = self.toolkit.compare_docs.get(index) else {
            return;
        };
        let mut field = TextField::default();
        field.set_text(&doc.title);
        self.toolkit.compare_tab_rename = Some((index, field));
        self.set_focus(Focus::ToolkitTabRename);
        self.request_redraw();
    }

    /// 结束文本比较文档 Tab 重命名：`commit` 为真时写回标题。
    pub(crate) fn compare_finish_rename(&mut self, commit: bool) {
        let Some((index, field)) = self.toolkit.compare_tab_rename.take() else {
            return;
        };
        if commit {
            let title = field.text().to_owned();
            if let Some(doc) = self.toolkit.compare_docs.get_mut(index) {
                doc.rename(&title);
                super::prefs::schedule_save(self);
            }
        }
        if self.focus == Focus::ToolkitTabRename {
            self.set_focus(Focus::Editor);
        }
        self.request_redraw();
    }

    /// 切换文本比较文档的固定状态。
    pub(crate) fn compare_toggle_pin_doc(&mut self, index: usize) {
        if let Some(doc) = self.toolkit.compare_docs.get_mut(index) {
            doc.pinned = !doc.pinned;
            super::prefs::schedule_save(self);
        }
    }

    /// 更新当前文档某一侧内容（「发送到」、打开文件、清空按钮共用），并立即刷新统计。
    pub(crate) fn compare_set_side(&mut self, original: bool, text: &str, file_name: Option<&str>) {
        self.compare_ensure_docs();
        let Some(index) = self.compare_active_index() else {
            return;
        };
        if let Some(doc) = self.toolkit.compare_docs.get_mut(index) {
            if let Some(name) = file_name {
                doc.set_side_file(original, text, Some(name));
            } else {
                doc.set_side(original, text);
            }
        }
        let doc_id = if original {
            self.toolkit.compare.input
        } else {
            self.toolkit.compare.output
        };
        if let Some(id) = doc_id {
            self.doc_replace(id, text);
            if file_name.is_some() {
                self.compare_apply_language(id, file_name);
            }
        }
        if original {
            self.toolkit.compare.saved_input = text.to_owned();
        } else {
            self.toolkit.compare.saved_output = text.to_owned();
        }
        self.toolkit.message = None;
        self.compare_mark_synced();
        self.toolkit_compare_refresh();
        super::prefs::schedule_save(self);
    }

    /// 把剪贴板文字粘贴到当前对比文档的一侧。
    pub(super) fn compare_paste(&mut self, original: bool) {
        let Some(text) = self.clipboard_text().filter(|text| !text.is_empty()) else {
            return;
        };
        self.compare_set_side(original, &text, None);
        self.request_redraw();
    }

    /// 按来源文件名更新输入文档的高亮语言，对应 qraft 按文件名推断语言的行为。
    fn compare_apply_language(&mut self, id: DocumentId, file_name: Option<&str>) {
        let Some(name) = file_name else {
            return;
        };
        if let Some(index) = self.editor.documents.iter().position(|doc| doc.id == id) {
            self.editor.documents[index].set_language(name);
        }
    }

    /// 读取当前比较选项为持久化形状。
    pub(super) fn compare_options_value(&self) -> CompareOptions {
        CompareOptions {
            ignore_whitespace: self.toolkit.compare_options.ignore_whitespace,
            ignore_case: self.toolkit.compare_options.ignore_case,
            ignore_eol: self.toolkit.compare_options.ignore_eol,
        }
    }

    /// 从持久化的比较选项恢复界面状态。
    pub(super) fn compare_apply_options(&mut self, options: CompareOptions) {
        self.toolkit.compare_options = DiffOptions {
            ignore_whitespace: options.ignore_whitespace,
            ignore_case: options.ignore_case,
            ignore_eol: options.ignore_eol,
        };
    }
}
