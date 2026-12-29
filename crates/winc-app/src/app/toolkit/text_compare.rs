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
        let old = DiffSide::new(t!("tools-compare-a-title"), &old_text, None, language);
        let new = DiffSide::new(t!("tools-compare-b-title"), &new_text, None, language);
        let view = DiffView::new_with(old, new, self.editor.diff_indent_heuristic);
        // 保存输入文本并关闭工具文档，再打开差异标签。
        self.toolkit_dismiss(None);
        let index = self.editor.show_diff(t!("tools-compare-diff-title"), view);
        self.set_focus(Focus::Editor);
        self.relayout();
        self.show_first_hunk(index);
        self.request_redraw();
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

    /// 交换比较两侧的内容。
    pub(super) fn toolkit_compare_swap(&mut self) {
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
        self.toolkit_compare_refresh();
    }

    /// 导出统一格式补丁文件。
    pub(super) fn toolkit_compare_export_patch(&mut self) {
        let Some((left, right)) = self.toolkit_compare_texts() else {
            self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            return;
        };
        if left.is_empty() && right.is_empty() {
            self.toolkit.message = Some(ToolMessage {
                text: t!("tools-compare-patch-empty").to_owned(),
                error: false,
            });
            return;
        }
        let options = self.toolkit.compare_options;
        let result = compare::compute_diff_with_names(
            &normalize_compare(&left, options),
            &normalize_compare(&right, options),
            options,
            t!("tools-compare-a-title"),
            t!("tools-compare-b-title"),
        );
        self.toolkit.compare_patch = Some(result.patch);
        self.toolkit.message = None;
        self.pick(crate::app::Pick::ToolkitSave {
            name: "changes.patch".into(),
        });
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
