//! 开发者工具箱：文本比较的操作与规范化。

use super::*;

/// 实时统计与页内差异的同步计算上限（每侧字符数），超出后跳过重算避免卡顿。
const COMPARE_LIVE_MAX_CHARS: usize = 100_000;
/// 显式比较每侧的字节上限；超出后给出提示而不是阻塞界面。
const COMPARE_RUN_MAX_BYTES: usize = 1024 * 1024;

impl App {
    /// 比较文本 A 与文本 B：内容相同时只提示，否则在编辑器中打开差异标签。
    /// 忽略空白 / 大小写 / 换行的选项会先规范化比较文本，再生成差异。
    pub(super) fn toolkit_compare(&mut self) {
        let Some((left, right)) = self.toolkit_compare_texts() else {
            self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            return;
        };
        if left.len() > COMPARE_RUN_MAX_BYTES || right.len() > COMPARE_RUN_MAX_BYTES {
            self.toolkit.message = Some(toolkit_error(t!("tools-compare-too-large").to_owned()));
            self.request_redraw();
            return;
        }
        let options = self.toolkit.compare_options;
        // 忽略选项只在 compute_diff 内部用于比较；展示与补丁必须保留原始文本。
        let result = compare::compute_diff(&left, &right, options);
        self.toolkit.compare_stats = Some(result.stats);
        self.toolkit.compare_similarity = Some(result.similarity);
        self.compare_set_inline_state(&result);
        if result.stats.added == 0 && result.stats.removed == 0 && result.stats.modified == 0 {
            self.toolkit.message = Some(ToolMessage {
                text: t!("tools-compare-identical").to_owned(),
                error: false,
            });
            return;
        }
        let (old_title, new_title) = self.compare_side_titles();
        let (old_language, new_language) = self.compare_side_languages();
        let old = DiffSide::new(old_title, &left, None, old_language);
        let new = DiffSide::new(new_title, &right, None, new_language);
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

    /// 按两侧来源文件名推断语言；没有文件名时回退纯文本。
    fn compare_side_languages(
        &self,
    ) -> (
        &'static winc_syntax::Language,
        &'static winc_syntax::Language,
    ) {
        let fallback = winc_syntax::by_id("text").expect("text language");
        let doc = self.compare_active_doc();
        let detect = |name: Option<&String>| -> &'static winc_syntax::Language {
            name.map_or(fallback, |name| {
                self.editor.detect_language(std::path::Path::new(name))
            })
        };
        (
            detect(doc.and_then(|doc| doc.original_file_name.as_ref())),
            detect(doc.and_then(|doc| doc.modified_file_name.as_ref())),
        )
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
        if left.chars().count() > COMPARE_LIVE_MAX_CHARS
            || right.chars().count() > COMPARE_LIVE_MAX_CHARS
        {
            self.toolkit.compare_stats = None;
            self.toolkit.compare_similarity = None;
            self.toolkit.compare_inline_text = t!("tools-compare-live-too-large").to_owned();
            self.toolkit.compare_inline_lines.clear();
            self.toolkit.compare_blocks.clear();
            self.toolkit.message = None;
            return;
        }
        let options = self.toolkit.compare_options;
        let result = compare::compute_diff(&left, &right, options);
        self.toolkit.compare_stats = Some(result.stats);
        self.toolkit.compare_similarity = Some(result.similarity);
        self.compare_set_inline_state(&result);
        self.toolkit.message = None;
    }

    /// 把一次比较结果的页内差异文本、行与差异块写入状态。
    fn compare_set_inline_state(&mut self, result: &compare::DiffResult) {
        self.toolkit.compare_blocks = result.blocks.clone();
        self.toolkit.compare_inline_lines = compare_inline_lines(result);
        self.toolkit.compare_inline_text = compare_inline_text(result);
    }

    /// 把页内差异面板中的第 `index` 个差异块复制到对侧：
    /// `Original` 表示取左侧块写入右侧，`Modified` 表示取右侧块写入左侧。
    pub(super) fn compare_copy_block(&mut self, index: usize, side: compare::BlockSide) {
        self.compare_sync_active_content();
        let Some((left, right)) = self.toolkit_compare_texts() else {
            return;
        };
        let Some(block) = self.toolkit.compare_blocks.get(index).copied() else {
            return;
        };
        match side {
            compare::BlockSide::Original => {
                let next = compare::apply_diff_block_copy(&left, &right, &block, side);
                if next != right {
                    self.compare_set_side(false, &next, None);
                }
            }
            compare::BlockSide::Modified => {
                let next = compare::apply_diff_block_copy(&right, &left, &block, side);
                if next != left {
                    self.compare_set_side(true, &next, None);
                }
            }
        }
        self.toolkit.message = None;
        self.request_redraw();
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
        let result = compare::compute_diff_with_names(&left, &right, options, &old_name, &new_name);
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

/// 生成页内实时差异的行（最多 200 行，带统一前缀与所属差异块下标）。
fn compare_inline_lines(result: &compare::DiffResult) -> Vec<CompareInlineLine> {
    use winc_toolkit::compare::RowKind;
    let mut lines = Vec::new();
    let mut block_cursor = 0_usize;
    for row in result.rows.iter().take(200) {
        let (text, prefix) = match row.kind {
            RowKind::Equal => {
                let text = row.left.as_ref().map_or("", |cell| cell.text.as_str());
                (text.to_owned(), "  ")
            }
            RowKind::Delete => {
                let text = row.left.as_ref().map_or("", |cell| cell.text.as_str());
                (text.to_owned(), "- ")
            }
            RowKind::Insert => {
                let text = row.right.as_ref().map_or("", |cell| cell.text.as_str());
                (text.to_owned(), "+ ")
            }
            RowKind::Replace => {
                let left = row.left.as_ref().map_or("", |cell| cell.text.as_str());
                let right = row.right.as_ref().map_or("", |cell| cell.text.as_str());
                (format!("{left} -> {right}"), "~ ")
            }
        };
        let block = if row.kind == RowKind::Equal {
            None
        } else {
            while block_cursor < result.blocks.len()
                && !compare::row_in_block(row, &result.blocks[block_cursor])
            {
                block_cursor += 1;
            }
            (block_cursor < result.blocks.len()).then_some(block_cursor)
        };
        lines.push(CompareInlineLine {
            text: format!("{prefix}{text}"),
            block,
        });
    }
    if result.rows.len() > 200 {
        lines.push(CompareInlineLine {
            text: format!("... ({} more lines)", result.rows.len() - 200),
            block: None,
        });
    }
    if lines.is_empty() {
        lines.push(CompareInlineLine {
            text: "(no differences)".into(),
            block: None,
        });
    }
    lines
}

/// 生成页内实时差异文本（由行拼接）；保留供状态查询与既有测试使用。
fn compare_inline_text(result: &compare::DiffResult) -> String {
    compare_inline_lines(result)
        .into_iter()
        .map(|line| line.text)
        .collect::<Vec<_>>()
        .join(
            "
",
        )
}
