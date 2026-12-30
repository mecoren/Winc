//! 开发者工具箱：文本比较的操作与规范化。

use super::*;

impl App {
    /// 比较文本 A 与文本 B：内容相同时只提示，否则在编辑器中打开差异标签。
    /// 忽略空白 / 大小写 / 换行的选项会先规范化比较文本，再生成差异。
    pub(super) fn toolkit_compare(&mut self) {
        let Some((left, right)) = self.toolkit_compare_texts() else {
            self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            return;
        };
        let options = self.toolkit.compare_options;
        let old_text = normalize_compare(&left, options);
        let new_text = normalize_compare(&right, options);
        let result = compare::compute_diff(&old_text, &new_text, options);
        self.toolkit.compare_stats = Some(result.stats);
        self.toolkit.compare_similarity = Some(result.similarity);
        if old_text == new_text {
            self.toolkit.message = Some(ToolMessage {
                text: t!("tools-compare-identical").to_owned(),
                error: false,
            });
            return;
        }
        let Some(language) = winc_syntax::by_id("text") else {
            return;
        };
        let (old_title, new_title) = self.compare_side_titles();
        let old = DiffSide::new(old_title, &old_text, None, language);
        let new = DiffSide::new(new_title, &new_text, None, language);
        let view = DiffView::new_with(old, new, self.editor.diff_indent_heuristic);
        // 保存输入文本并关闭工具文档，再打开差异标签。
        self.toolkit_dismiss(None);
        let index = self.editor.show_diff(t!("tools-compare-diff-title"), view);
        self.set_focus(Focus::Editor);
        self.relayout();
        self.show_first_hunk(index);
        self.request_redraw();
    }

    /// 返回当前比较文档两侧的来源标题：打开了文件时用文件名，否则用「文本 A / 文本 B」。
    fn compare_side_titles(&self) -> (String, String) {
        let doc = self.compare_active_doc();
        let old = doc
            .and_then(|doc| doc.original_file_name.clone())
            .unwrap_or_else(|| t!("tools-compare-a-title").to_owned());
        let new = doc
            .and_then(|doc| doc.modified_file_name.clone())
            .unwrap_or_else(|| t!("tools-compare-b-title").to_owned());
        (old, new)
    }

    /// 返回文本比较两侧的全文。
    pub(super) fn toolkit_compare_texts(&self) -> Option<(String, String)> {
        let docs = self.docs(ToolId::TextCompare);
        Some((
            docs.input.and_then(|id| self.doc_text(id))?,
            docs.output.and_then(|id| self.doc_text(id))?,
        ))
    }

    /// 切换比较选项，并刷新统计与相似度。
    pub(super) fn toolkit_compare_toggle(&mut self, change: impl FnOnce(&mut DiffOptions)) {
        change(&mut self.toolkit.compare_options);
        self.toolkit_compare_refresh();
    }

    /// 重新计算比较统计与相似度（不打开差异标签）。
    pub(super) fn toolkit_compare_refresh(&mut self) {
        let Some((left, right)) = self.toolkit_compare_texts() else {
            return;
        };
        let options = self.toolkit.compare_options;
        let result = compare::compute_diff(
            &normalize_compare(&left, options),
            &normalize_compare(&right, options),
            options,
        );
        self.toolkit.compare_stats = Some(result.stats);
        self.toolkit.compare_similarity = Some(result.similarity);
        self.toolkit.message = None;
    }

    /// 交换比较两侧的内容与来源文件名。
    pub(super) fn toolkit_compare_swap(&mut self) {
        self.compare_sync_active_content();
        let Some((left, right)) = self.toolkit_compare_texts() else {
            return;
        };
        let docs = self.docs(ToolId::TextCompare);
        if let Some(input) = docs.input {
            self.doc_replace(input, &right);
        }
        if let Some(output) = docs.output {
            self.doc_replace(output, &left);
        }
        self.toolkit.compare.saved_input = right.clone();
        self.toolkit.compare.saved_output = left;
        if let Some(index) = self.compare_active_index() {
            self.toolkit.compare_docs[index].swap();
        }
        self.toolkit.message = None;
        self.compare_mark_synced();
        self.toolkit_compare_refresh();
        super::prefs::schedule_save(self);
    }

    /// 导出统一格式补丁文件。
    pub(super) fn toolkit_compare_export_patch(&mut self) {
        let Some((left, right)) = self.toolkit_compare_texts() else {
            self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            return;
        };
        if left.trim().is_empty() && right.trim().is_empty() {
            self.toolkit.message = Some(ToolMessage {
                text: t!("tools-compare-patch-empty").to_owned(),
                error: false,
            });
            return;
        }
        let options = self.toolkit.compare_options;
        let (old_name, new_name) = self.compare_patch_names();
        let result = compare::compute_diff_with_names(
            &normalize_compare(&left, options),
            &normalize_compare(&right, options),
            options,
            &old_name,
            &new_name,
        );
        self.toolkit.compare_patch = Some(result.patch);
        self.toolkit.message = None;
        let title = self
            .compare_active_doc()
            .map(|doc| doc.title.trim().to_owned())
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| "compare".to_owned());
        let name = format!("{title}.patch");
        self.pick(crate::app::Pick::ToolkitSave {
            name: name.into_boxed_str(),
        });
    }

    /// 返回补丁头使用的两侧文件名：未从文件装入时与 qraft 一致回退为 `original` / `modified`。
    fn compare_patch_names(&self) -> (String, String) {
        let doc = self.compare_active_doc();
        let old = doc
            .and_then(|doc| doc.original_file_name.clone())
            .unwrap_or_else(|| "original".to_owned());
        let new = doc
            .and_then(|doc| doc.modified_file_name.clone())
            .unwrap_or_else(|| "modified".to_owned());
        (old, new)
    }
}

/// 按比较选项规范化待比较文本：忽略换行差异、行尾空白与大小写。
fn normalize_compare(text: &str, options: DiffOptions) -> String {
    let normalized = if options.ignore_eol {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text.to_owned()
    };
    if !options.ignore_whitespace && !options.ignore_case {
        return normalized;
    }
    let mut out = String::with_capacity(normalized.len());
    for line in normalized.split_inclusive('\n') {
        let (content, eol) = match line.strip_suffix('\n') {
            Some(content) => (content, "\n"),
            None => (line, ""),
        };
        let content = if options.ignore_whitespace {
            content.trim_end()
        } else {
            content
        };
        if options.ignore_case {
            out.push_str(&content.to_lowercase());
        } else {
            out.push_str(content);
        }
        out.push_str(eol);
    }
    out
}
