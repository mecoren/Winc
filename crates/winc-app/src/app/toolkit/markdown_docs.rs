//! Markdown 工具的多文档工作区：Tab 增删切换、打开/保存、自动标题与关闭确认。
//!
//! 文档内容保存在 `toolkit.markdown_docs`，当前激活文档的正文与通用工具的输入文档同步；
//! 富文本分栏预览仍通过「在编辑器中打开 / 分栏实时编辑」交给原生编辑器承载。

use std::path::Path;
use std::time::Duration;

use super::*;
use winc_toolkit::prefs::{MarkdownDoc, next_auto_number};

impl App {
    /// 确保 Markdown 工具至少有一个文档；没有时创建空白的 `md-1` 并激活。
    pub(super) fn markdown_ensure_docs(&mut self) {
        if self.toolkit.markdown_docs.is_empty() {
            let saved = self.toolkit.generic.saved_input.clone();
            let id = self.markdown_allocate_id();
            let mut doc = MarkdownDoc {
                id: id.clone(),
                title: "md-1".into(),
                auto_title: Some("md-1".into()),
                pinned: false,
                content: String::new(),
                path: None,
                saved_content: None,
            };
            if !saved.is_empty() {
                doc.update_content(&saved);
            }
            self.toolkit.markdown_docs.push(doc);
            self.toolkit.markdown_active = Some(id);
        } else if self.markdown_active_index().is_none() {
            self.toolkit.markdown_active = Some(self.toolkit.markdown_docs[0].id.clone());
        }
    }

    /// 返回当前激活 Markdown 文档在 `markdown_docs` 中的下标。
    pub(crate) fn markdown_active_index(&self) -> Option<usize> {
        let active = self.toolkit.markdown_active.as_deref()?;
        self.toolkit
            .markdown_docs
            .iter()
            .position(|doc| doc.id == active)
    }

    /// 返回当前激活的 Markdown 文档。
    pub(crate) fn markdown_active_doc(&self) -> Option<&MarkdownDoc> {
        self.markdown_active_index()
            .and_then(|index| self.toolkit.markdown_docs.get(index))
    }

    /// 返回 Tab 显示顺序：固定文档在前，同组保持原顺序。
    pub(crate) fn markdown_sorted_doc_indices(&self) -> Vec<usize> {
        let mut indices: Vec<usize> = (0..self.toolkit.markdown_docs.len()).collect();
        indices.sort_by_key(|&index| std::cmp::Reverse(self.toolkit.markdown_docs[index].pinned));
        indices
    }

    /// 生成新的 Markdown 文档标识。
    fn markdown_allocate_id(&mut self) -> String {
        let stamp = now_millis();
        loop {
            self.toolkit.markdown_doc_seq = self.toolkit.markdown_doc_seq.wrapping_add(1);
            let id = format!("md-{stamp}-{}", self.toolkit.markdown_doc_seq);
            if self.toolkit.markdown_docs.iter().all(|doc| doc.id != id) {
                return id;
            }
        }
    }

    /// 扫描现有文档标题与自动标题，返回下一个可用的 `md-N` 序号。
    fn markdown_next_auto_number(&self) -> u64 {
        let names =
            self.toolkit.markdown_docs.iter().flat_map(|doc| {
                std::iter::once(doc.title.as_str()).chain(doc.auto_title.as_deref())
            });
        next_auto_number("md-", names)
    }

    /// 把当前输入文档的文本同步回激活的 Markdown 文档。
    pub(super) fn markdown_sync_active_content(&mut self) {
        let Some(index) = self.markdown_active_index() else {
            return;
        };
        let Some(input) = self.toolkit.generic.input else {
            return;
        };
        let Some(text) = self.doc_text(input) else {
            return;
        };
        if self.toolkit.markdown_docs[index].content != text {
            self.toolkit.markdown_docs[index].update_content(&text);
        }
        self.toolkit.generic.saved_input = text;
    }

    /// 把当前输入文档的修订号记为已同步，并取消待执行的自动执行。
    fn markdown_mark_synced(&mut self) {
        let revision = self
            .toolkit
            .generic
            .input
            .and_then(|id| self.editor.documents.iter().find(|doc| doc.id == id))
            .map_or(0, |doc| doc.revision);
        self.toolkit.simple_seen_revision = Some((revision, 0));
        self.toolkit.simple_auto_due = None;
    }

    /// 激活下标为 `index` 的 Markdown 文档：正文载入输入文档并安排转换刷新。
    fn markdown_activate_index(&mut self, index: usize) {
        let Some(doc) = self.toolkit.markdown_docs.get(index).cloned() else {
            return;
        };
        self.toolkit.markdown_active = Some(doc.id);
        if let Some(input) = self.toolkit.generic.input {
            self.doc_replace(input, &doc.content);
        }
        self.toolkit.generic.saved_input = doc.content;
        self.toolkit.message = None;
        self.toolkit.simple_seen_revision = None;
        super::prefs::schedule_save(self);
        self.markdown_mark_synced();
        // 激活后安排一次 HTML 输出刷新。
        self.toolkit.simple_auto_due = Some(Instant::now() + json_docs::AUTO_FORMAT_DELAY);
        self.request_redraw();
    }

    /// 新建 Markdown 文档并激活；`from_system` 为系统打开（空文件也保留）。
    pub(crate) fn markdown_new_doc(&mut self) {
        if self.toolkit.active == Some(ToolId::Generic("markdown_editor")) {
            self.markdown_sync_active_content();
        }
        let id = self.markdown_allocate_id();
        let auto = format!("md-{}", self.markdown_next_auto_number());
        let doc = MarkdownDoc {
            id,
            title: auto.clone(),
            auto_title: Some(auto),
            pinned: false,
            content: String::new(),
            path: None,
            saved_content: None,
        };
        self.toolkit.markdown_docs.push(doc);
        let index = self.toolkit.markdown_docs.len() - 1;
        self.markdown_activate_index(index);
        self.simple_run();
    }

    /// 切换到下标为 `index` 的 Markdown 文档。
    pub(super) fn markdown_switch_doc(&mut self, index: usize) {
        if index >= self.toolkit.markdown_docs.len() || self.markdown_active_index() == Some(index)
        {
            return;
        }
        self.markdown_sync_active_content();
        self.markdown_activate_index(index);
    }

    /// 打开磁盘 Markdown 文件：同路径复用并刷新，否则新建文档。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：Markdown 文件来自本机文件对话框或拖放"
    )]
    /// 弹出 Markdown 文件选择框，选中的文件交给统一的外部文件路由打开。
    pub(crate) fn markdown_open_dialog(&mut self) {
        let extensions: Vec<String> = ["md", "markdown", "txt"].map(str::to_owned).to_vec();
        self.pick(crate::app::Pick::ToolkitOpen {
            extensions: extensions.into_boxed_slice(),
        });
    }

    pub(super) fn markdown_open_path(&mut self, path: &Path) {
        let text = match super::codec::read_toolkit_text(path) {
            Ok(text) => text,
            Err(error) => {
                self.toolkit.message = Some(toolkit_error(format!("open markdown: {error}")));
                self.request_redraw();
                return;
            }
        };
        self.markdown_sync_active_content();
        let path_text = path.to_string_lossy().into_owned();
        let normalize = |value: &str| value.replace('/', "\\").to_lowercase();
        let existing = self.toolkit.markdown_docs.iter().position(|doc| {
            doc.path
                .as_deref()
                .is_some_and(|known| normalize(known) == normalize(&path_text))
        });
        if let Some(index) = existing {
            self.toolkit.markdown_docs[index].update_content(&text);
            self.toolkit.markdown_docs[index].mark_saved(&path_text, &text);
            self.markdown_activate_index(index);
            self.simple_run();
            return;
        }
        let id = self.markdown_allocate_id();
        let title = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "document.md".to_owned());
        let doc = MarkdownDoc {
            id,
            title,
            auto_title: None,
            pinned: false,
            content: text.clone(),
            path: Some(path_text.clone()),
            saved_content: Some(text),
        };
        self.toolkit.markdown_docs.push(doc);
        let index = self.toolkit.markdown_docs.len() - 1;
        self.toolkit.markdown_active = Some(self.toolkit.markdown_docs[index].id.clone());
        let content = self.toolkit.markdown_docs[index].content.clone();
        if let Some(input) = self.toolkit.generic.input {
            self.doc_replace(input, &content);
        }
        self.toolkit.generic.saved_input = content;
        self.toolkit.message = None;
        self.toolkit.simple_seen_revision = None;
        self.toolkit.simple_auto_due = Some(Instant::now() + json_docs::AUTO_FORMAT_DELAY);
        super::prefs::schedule_save(self);
        self.simple_run();
    }

    /// 返回文档另存为的默认文件名。
    fn markdown_save_name(doc: &MarkdownDoc) -> String {
        if let Some(path) = doc.path.as_deref()
            && let Some(name) = Path::new(path).file_name().and_then(|name| name.to_str())
            && !name.is_empty()
        {
            return name.to_owned();
        }
        let cleaned: String = doc
            .title
            .chars()
            .map(|ch| {
                if matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                    '_'
                } else {
                    ch
                }
            })
            .collect();
        if cleaned.to_ascii_lowercase().ends_with(".md")
            || cleaned.to_ascii_lowercase().ends_with(".markdown")
        {
            cleaned
        } else {
            format!("{cleaned}.md")
        }
    }

    /// 把文档 `index` 的内容写入 `path`，更新路径与保存快照。
    fn markdown_save_index(&mut self, index: usize, path: &Path) -> Result<String, String> {
        let content = self.toolkit.markdown_docs[index].content.clone();
        winc_config::files::write_private(path, &content)
            .map_err(|error| format!("write markdown: {error}"))?;
        let path_text = path.to_string_lossy().into_owned();
        self.toolkit.markdown_docs[index].mark_saved(&path_text, &content);
        self.toolkit.generic.saved_input = content;
        super::prefs::schedule_save(self);
        Ok(path_text)
    }

    /// 保存当前 Markdown 文档：有路径直接写回，否则弹出另存为。
    pub(crate) fn markdown_save_active(&mut self) {
        self.markdown_sync_active_content();
        let Some(index) = self.markdown_active_index() else {
            return;
        };
        let doc = self.toolkit.markdown_docs[index].clone();
        if let Some(path) = doc.path.as_deref() {
            match self.markdown_save_index(index, Path::new(path)) {
                Ok(saved_to) => {
                    let text = t!("tools-base64-saved-to", path = saved_to.as_str());
                    self.flash(text.clone());
                    self.toolkit.message = Some(ToolMessage { text, error: false });
                    if self.toolkit.markdown_pending_close.take().as_deref()
                        == Some(doc.id.as_str())
                    {
                        self.markdown_close_by_id(&doc.id);
                    }
                }
                Err(error) => {
                    self.flash(error.clone());
                    self.toolkit.message = Some(toolkit_error(error));
                }
            }
            self.request_redraw();
        } else {
            self.markdown_save_as_active();
        }
    }

    /// 当前 Markdown 文档另存为：选择路径后绑定文档并写出。
    pub(crate) fn markdown_save_as_active(&mut self) {
        self.markdown_sync_active_content();
        self.toolkit.markdown_pending_close = None;
        let Some(index) = self.markdown_active_index() else {
            return;
        };
        self.markdown_start_save_as(index);
    }

    /// 为文档 `index` 弹出另存为对话框。
    fn markdown_start_save_as(&mut self, index: usize) {
        let Some(doc) = self.toolkit.markdown_docs.get(index) else {
            return;
        };
        let name = Self::markdown_save_name(doc);
        self.toolkit.markdown_save_doc = true;
        self.pick(crate::app::Pick::ToolkitSave { name: name.into() });
    }

    /// 另存为完成：把当前 Markdown 文档内容写入所选路径。
    pub(in crate::app) fn markdown_file_saved(&mut self, path: &Path) {
        self.toolkit.markdown_save_doc = false;
        self.markdown_sync_active_content();
        let Some(index) = self.markdown_active_index() else {
            return;
        };
        let doc_id = self.toolkit.markdown_docs[index].id.clone();
        match self.markdown_save_index(index, path) {
            Ok(saved_to) => {
                let text = t!("tools-base64-saved-to", path = saved_to.as_str());
                self.flash(text.clone());
                self.toolkit.message = Some(ToolMessage { text, error: false });
                if self.toolkit.markdown_pending_close.take().as_deref() == Some(doc_id.as_str()) {
                    self.markdown_close_by_id(&doc_id);
                }
            }
            Err(error) => {
                self.flash(error.clone());
                self.toolkit.message = Some(toolkit_error(error));
            }
        }
        self.request_redraw();
    }

    /// 当前激活 Markdown 文档的正文；先同步输入文档。
    fn markdown_active_text(&mut self) -> String {
        self.markdown_sync_active_content();
        self.toolkit
            .generic
            .input
            .and_then(|id| self.doc_text(id))
            .unwrap_or_default()
    }

    /// 导出文件名的基名：去掉文件系统不允许的字符，最多 40 个字符，空时回退 `document`。
    fn markdown_export_base(title: &str) -> String {
        let cleaned: String = title
            .chars()
            .filter(|ch| !matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
            .take(40)
            .collect();
        let trimmed = cleaned.trim();
        if trimmed.is_empty() {
            "document".to_owned()
        } else {
            trimmed.to_owned()
        }
    }

    /// 复制当前 Markdown 文档的富文本（HTML 与纯文本回退同时写入剪贴板）。
    pub(super) fn markdown_copy_rich(&mut self) {
        let input = self.markdown_active_text();
        if input.trim().is_empty() {
            return;
        }
        let html = winc_toolkit::extra_tools::markdown_html(&input);
        let plain = winc_toolkit::extra_tools::markdown_plain_text(&html);
        if self.set_clipboard_rich_html(plain, html) {
            self.flash(t!("tools-markdown-rich-copied"));
        } else {
            self.flash(t!("tools-markdown-copy-failed"));
        }
        self.request_redraw();
    }

    /// 复制当前 Markdown 文档渲染后的 HTML 源码。
    pub(super) fn markdown_copy_html(&mut self) {
        let input = self.markdown_active_text();
        if input.trim().is_empty() {
            return;
        }
        let html = winc_toolkit::extra_tools::markdown_html(&input);
        self.set_clipboard(html, false);
        self.flash(t!("tools-markdown-html-copied"));
        self.request_redraw();
    }

    /// 导出当前 Markdown 文档为独立 HTML 文件（主题跟随当前选择）。
    pub(super) fn markdown_export_html(&mut self) {
        let input = self.markdown_active_text();
        if input.trim().is_empty() {
            return;
        }
        let title = winc_toolkit::extra_tools::markdown_first_heading(&input)
            .unwrap_or_else(|| t!("tools-markdown-untitled-doc").to_owned());
        let theme = self.toolkit.simple.choices[1];
        let html =
            winc_toolkit::extra_tools::markdown_document_with_theme_index(&input, &title, theme);
        let base = Self::markdown_export_base(&title);
        self.toolkit.markdown_save_doc = false;
        self.toolkit.markdown_export_text = Some(html);
        self.pick(crate::app::Pick::ToolkitSave {
            name: format!("{base}.html").into(),
        });
    }

    /// 导出当前 Markdown 文档为 `.md` 文件（不改变文档路径与脏状态）。
    pub(super) fn markdown_export_markdown(&mut self) {
        self.markdown_sync_active_content();
        let Some(index) = self.markdown_active_index() else {
            return;
        };
        let content = self.toolkit.markdown_docs[index].content.clone();
        if content.trim().is_empty() {
            return;
        }
        let base = Self::markdown_export_base(&self.toolkit.markdown_docs[index].title);
        self.toolkit.markdown_save_doc = false;
        self.toolkit.markdown_export_text = Some(content);
        self.pick(crate::app::Pick::ToolkitSave {
            name: format!("{base}.md").into(),
        });
    }

    /// 打印当前 Markdown 文档：写出自动弹出打印对话框的独立 HTML 并在浏览器中打开。
    pub(super) fn markdown_print(&mut self) {
        let input = self.markdown_active_text();
        if input.trim().is_empty() {
            return;
        }
        let title = winc_toolkit::extra_tools::markdown_first_heading(&input)
            .or_else(|| self.markdown_active_doc().map(|doc| doc.title.clone()))
            .unwrap_or_else(|| t!("tools-markdown-untitled-doc").to_owned());
        let theme = self.toolkit.simple.choices[1];
        let html = winc_toolkit::extra_tools::markdown_print_document_with_theme_index(
            &input, &title, theme,
        );
        let path = std::env::temp_dir()
            .join("winc-print")
            .join("markdown-print.html");
        if let Err(error) = winc_config::files::write_private(&path, &html) {
            self.flash(t!("tools-markdown-print-failed", error = error.to_string()));
            return;
        }
        if let Err(error) = crate::system::open_in_browser(&path) {
            self.flash(t!("tools-markdown-print-failed", error = error.to_string()));
        }
    }

    /// 开始重命名 Markdown 文档标签。
    pub(super) fn markdown_start_rename(&mut self, index: usize) {
        let Some(doc) = self.toolkit.markdown_docs.get(index) else {
            return;
        };
        let mut field = TextField::default();
        field.set_text(&doc.title);
        self.toolkit.markdown_tab_rename = Some((index, field));
        self.set_focus(Focus::ToolkitTabRename);
        self.request_redraw();
    }

    /// 结束 Markdown 文档标签重命名：`commit` 为真时写回标题。
    pub(crate) fn markdown_finish_rename(&mut self, commit: bool) {
        let Some((index, field)) = self.toolkit.markdown_tab_rename.take() else {
            return;
        };
        if commit && let Some(doc) = self.toolkit.markdown_docs.get_mut(index) {
            doc.rename(field.text());
            super::prefs::schedule_save(self);
        }
        if self.focus == Focus::ToolkitTabRename {
            self.set_focus(Focus::Editor);
        }
        self.request_redraw();
    }

    /// 切换 Markdown 文档的固定状态。
    pub(super) fn markdown_toggle_pin_doc(&mut self, index: usize) {
        if let Some(doc) = self.toolkit.markdown_docs.get_mut(index) {
            doc.pinned = !doc.pinned;
            super::prefs::schedule_save(self);
            self.request_redraw();
        }
    }

    /// 请求关闭下标为 `index` 的 Markdown 文档。
    pub(crate) fn markdown_request_close_doc(&mut self, index: usize) {
        if index >= self.toolkit.markdown_docs.len() {
            return;
        }
        self.markdown_sync_active_content();
        let Some(doc) = self.toolkit.markdown_docs.get(index).cloned() else {
            return;
        };
        if doc.pinned {
            let message = t!("tools-markdown-close-title", title = doc.title.as_str()).to_owned();
            let detail = t!("tools-markdown-close-pinned-desc").to_owned();
            let buttons = vec![
                crate::app::lifecycle::alert::AlertButton::new(t!("tools-json-tab-close")),
                crate::app::lifecycle::alert::AlertButton::cancel(t!("common-cancel")),
            ];
            let id = doc.id;
            self.show_alert(&message, &detail, buttons, None, move |choice, _| {
                (choice == 0).then(|| crate::app::UserEvent::ToolkitMarkdownClose(id.clone()))
            });
            return;
        }
        if doc.is_dirty() {
            let message = t!("tools-markdown-close-title", title = doc.title.as_str()).to_owned();
            let detail = t!("tools-markdown-close-dirty-desc").to_owned();
            let buttons = vec![
                crate::app::lifecycle::alert::AlertButton::new(t!("tools-markdown-save")),
                crate::app::lifecycle::alert::AlertButton::destructive(t!(
                    "tools-markdown-discard"
                )),
                crate::app::lifecycle::alert::AlertButton::cancel(t!("common-cancel")),
            ];
            let id = doc.id;
            self.show_alert(
                &message,
                &detail,
                buttons,
                None,
                move |choice, _| match choice {
                    0 => Some(crate::app::UserEvent::ToolkitMarkdownSaveClose(id.clone())),
                    1 => Some(crate::app::UserEvent::ToolkitMarkdownClose(id.clone())),
                    _ => None,
                },
            );
            return;
        }
        self.markdown_close_by_id(&doc.id);
    }

    /// 关闭确认框确认后按文档标识关闭 Markdown 文档。
    pub(in crate::app) fn toolkit_markdown_close_by_id(&mut self, id: &str) {
        self.markdown_close_by_id(id);
        self.request_redraw();
    }

    /// 关闭确认框选择「保存并关闭」：有路径直接写回，否则先另存为再关闭。
    pub(in crate::app) fn toolkit_markdown_save_close_by_id(&mut self, id: &str) {
        self.markdown_sync_active_content();
        let Some(index) = self
            .toolkit
            .markdown_docs
            .iter()
            .position(|doc| doc.id == id)
        else {
            return;
        };
        let doc = self.toolkit.markdown_docs[index].clone();
        if let Some(path) = doc.path.as_deref() {
            match self.markdown_save_index(index, Path::new(path)) {
                Ok(_) => self.markdown_close_by_id(id),
                Err(error) => {
                    self.flash(error.clone());
                    self.toolkit.message = Some(toolkit_error(error));
                }
            }
        } else {
            self.toolkit.markdown_pending_close = Some(id.to_owned());
            self.markdown_start_save_as(index);
        }
        self.request_redraw();
    }

    /// 关闭下标对应的 Markdown 文档；激活态跳到相邻文档，全部关闭后清空输入。
    pub(super) fn markdown_close_by_id(&mut self, id: &str) {
        self.markdown_sync_active_content();
        let Some(index) = self
            .toolkit
            .markdown_docs
            .iter()
            .position(|doc| doc.id == id)
        else {
            return;
        };
        let was_active = self.toolkit.markdown_active.as_deref() == Some(id);
        self.toolkit.markdown_docs.remove(index);
        if was_active {
            if self.toolkit.markdown_docs.is_empty() {
                self.toolkit.markdown_active = None;
                if let Some(input) = self.toolkit.generic.input {
                    self.doc_replace(input, "");
                }
                self.toolkit.generic.saved_input.clear();
                self.toolkit.simple_seen_revision = None;
                self.toolkit.simple_auto_due = Some(Instant::now() + Duration::from_millis(400));
            } else {
                let next = index.min(self.toolkit.markdown_docs.len() - 1);
                self.markdown_activate_index(next);
            }
        }
        super::prefs::schedule_save(self);
        self.request_redraw();
    }
}

/// 大纲中的一条标题。
#[derive(Debug, Clone)]
pub(crate) struct MarkdownHeading {
    /// 行号（从 0 起）。
    pub line: usize,
    /// 标题级别 1–6。
    pub level: u8,
    /// 标题文字。
    pub text: String,
}

/// 从 Markdown 文本提取标题（跳过围栏代码块）。
pub(crate) fn markdown_headings(text: &str) -> Vec<MarkdownHeading> {
    let mut headings = Vec::new();
    let mut fence: Option<&str> = None;
    for (line, raw) in text.lines().enumerate() {
        let trimmed = raw.trim_start();
        if let Some(marker) = fence {
            if trimmed.starts_with(marker) {
                fence = None;
            }
            continue;
        }
        if trimmed.starts_with("```") {
            fence = Some("```");
            continue;
        }
        if trimmed.starts_with("~~~") {
            fence = Some("~~~");
            continue;
        }
        let hashes = trimmed.chars().take_while(|ch| *ch == '#').count();
        if !(1..=6).contains(&hashes) {
            continue;
        }
        let rest = &trimmed[hashes..];
        if !rest.starts_with([' ', '\t']) {
            continue;
        }
        let title = rest.trim().trim_end_matches('#').trim();
        if !title.is_empty() {
            headings.push(MarkdownHeading {
                line,
                level: hashes as u8,
                text: title.to_owned(),
            });
        }
    }
    headings
}

fn byte_of_char(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map_or(text.len(), |(byte, _)| byte)
}

impl App {
    /// Markdown 工具栏：在当前输入文档选区上应用格式动作（0 粗体 … 10 插入表格）。
    pub(super) fn markdown_format(&mut self, op: usize) {
        if self.toolkit.active != Some(ToolId::Generic("markdown_editor")) {
            return;
        }
        let Some(input) = self.toolkit.generic.input else {
            return;
        };
        let Some(text) = self.doc_text(input) else {
            return;
        };
        let selection = self
            .editor
            .documents
            .iter()
            .find(|doc| doc.id == input)
            .map_or(Selection::point(0), |doc| doc.selection);
        let len = text.chars().count();
        let start = selection.from().min(len);
        let end = selection.to().min(len);
        let (range, replacement, caret) = match op {
            0..=3 => {
                let (open, close) = match op {
                    0 => ("**", "**"),
                    1 => ("*", "*"),
                    2 => ("~~", "~~"),
                    _ => ("`", "`"),
                };
                let start_byte = byte_of_char(&text, start);
                let end_byte = byte_of_char(&text, end);
                let selected = &text[start_byte..end_byte];
                let replacement = format!("{open}{selected}{close}");
                let open_chars = open.chars().count();
                let caret = if start == end {
                    start + open_chars
                } else {
                    start + open_chars + selected.chars().count() + close.chars().count()
                };
                (start..end, replacement, caret)
            }
            4..=9 => {
                let start_byte = byte_of_char(&text, start);
                let line_start = text[..start_byte].rfind('\n').map_or(0, |i| i + 1);
                let end_byte = byte_of_char(&text, end);
                let line_end = text[end_byte..]
                    .find('\n')
                    .map_or(text.len(), |i| end_byte + i);
                let segment = &text[line_start..line_end];
                let target = match op {
                    4 => "# ",
                    5 => "## ",
                    6 => "> ",
                    7 => "- ",
                    8 => "1. ",
                    _ => "- [ ] ",
                };
                let prefixes: &[&str] = match op {
                    4 => &["# ", "## ", "### ", "#### ", "##### ", "###### "],
                    5 => &["## ", "# ", "### ", "#### ", "##### ", "###### "],
                    6 => &["> "],
                    7 => &["- ", "* "],
                    8 => &["1. "],
                    _ => &["- [ ] ", "- [x] ", "* [ ] ", "* [x] "],
                };
                let non_empty: Vec<&str> = segment
                    .split('\n')
                    .filter(|line| !line.trim().is_empty())
                    .collect();
                let all_target = !non_empty.is_empty()
                    && non_empty
                        .iter()
                        .all(|line| line.trim_start().starts_with(target));
                let mut lines = Vec::new();
                for line in segment.split('\n') {
                    let line = line.trim_start();
                    let stripped = if all_target {
                        line.strip_prefix(target).unwrap_or(line).trim_start()
                    } else {
                        let mut rest = line;
                        for prefix in prefixes {
                            if let Some(after) = rest.strip_prefix(prefix) {
                                rest = after.trim_start();
                                break;
                            }
                        }
                        rest
                    };
                    if all_target {
                        lines.push(stripped.to_owned());
                    } else if stripped.is_empty() {
                        lines.push(String::new());
                    } else {
                        lines.push(format!("{target}{stripped}"));
                    }
                }
                let replacement = lines.join("\n");
                let start_char = text[..line_start].chars().count();
                let end_char = start_char + segment.chars().count();
                let caret = start_char + replacement.chars().count();
                (start_char..end_char, replacement, caret)
            }
            _ => {
                let snippet = "| Column 1 | Column 2 |\n| --- | --- |\n|  |  |\n";
                let caret = start + snippet.chars().count();
                (start..start, snippet.to_owned(), caret)
            }
        };
        let Some(doc) = self.editor.documents.iter_mut().find(|doc| doc.id == input) else {
            return;
        };
        if !doc.replace_text_range(range, replacement, Selection::point(caret)) {
            return;
        }
        self.markdown_sync_active_content();
        self.markdown_mark_synced();
        self.simple_run_impl(false);
        self.set_focus(Focus::Editor);
        self.request_redraw();
    }

    /// 点击大纲标题：把输入文档光标移到对应行并滚动到可见位置。
    pub(super) fn markdown_outline_jump(&mut self, index: usize) {
        let Some(input) = self.toolkit.generic.input else {
            return;
        };
        let Some(text) = self.doc_text(input) else {
            return;
        };
        let Some(heading) = markdown_headings(&text).into_iter().nth(index) else {
            return;
        };
        let start_byte: usize = text
            .lines()
            .take(heading.line)
            .map(|line| line.len() + 1)
            .sum::<usize>()
            .min(text.len());
        let position = text[..start_byte].chars().count();
        if let Some(doc) = self.editor.documents.iter_mut().find(|doc| doc.id == input) {
            doc.selection = Selection::point(position);
        }
        self.set_focus(Focus::Editor);
        self.scroll_to_line(heading.line, 1.0 / 3.0, false);
        self.request_redraw();
    }

    /// 把图片字节写入应用数据目录 `markdown_assets/img-<hex>.<ext>` 并在光标处插入 `mdasset:` 引用。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：资源写入应用自己的数据目录"
    )]
    pub(super) fn markdown_insert_asset(&mut self, ext: &str, bytes: Vec<u8>) {
        let ext = ext.to_ascii_lowercase();
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") {
            self.toolkit.message = Some(toolkit_error(
                "image format must be png, jpeg or webp".to_owned(),
            ));
            self.request_redraw();
            return;
        }
        if bytes.len() > 16 * 1024 * 1024 {
            self.toolkit.message = Some(toolkit_error("image too large (max 16MB)".to_owned()));
            self.request_redraw();
            return;
        }
        let base = self
            .toolkit
            .prefs_path
            .as_ref()
            .and_then(|path| path.parent().map(std::path::Path::to_path_buf))
            .unwrap_or_else(|| std::env::temp_dir().join("winc-toolkit"));
        let dir = base.join("markdown_assets");
        if let Err(error) = std::fs::create_dir_all(&dir) {
            self.toolkit.message = Some(toolkit_error(format!("create assets dir: {error}")));
            self.request_redraw();
            return;
        }
        use std::hash::{BuildHasher as _, Hasher as _};
        let seed = std::collections::hash_map::RandomState::new()
            .build_hasher()
            .finish()
            & 0xffff_ffff_ffff;
        let name = (0_u64..)
            .map(|offset| format!("img-{:012x}.{ext}", (seed + offset) & 0xffff_ffff_ffff))
            .find(|name| !dir.join(name).exists())
            .expect("unique asset name");
        let path = dir.join(&name);
        if let Err(error) = winc_config::files::write_private(&path, &bytes) {
            self.toolkit.message = Some(toolkit_error(format!("save image asset: {error}")));
            self.request_redraw();
            return;
        }
        let Some(input) = self.toolkit.generic.input else {
            return;
        };
        let Some(text) = self.doc_text(input) else {
            return;
        };
        let selection = self
            .editor
            .documents
            .iter()
            .find(|doc| doc.id == input)
            .map_or(Selection::point(0), |doc| doc.selection);
        let len = text.chars().count();
        let start = selection.from().min(len);
        let end = selection.to().min(len);
        let snippet = format!("![image](mdasset:{name})");
        let caret = start + snippet.chars().count();
        if let Some(doc) = self.editor.documents.iter_mut().find(|doc| doc.id == input)
            && doc.replace_text_range(start..end, snippet, Selection::point(caret))
        {
            self.markdown_sync_active_content();
            self.markdown_mark_synced();
            self.toolkit.message = None;
            self.simple_run_impl(false);
            self.set_focus(Focus::Editor);
        }
        self.request_redraw();
    }

    /// 在编辑器中打开当前 Markdown 文档：有未修改路径时打开原文件，否则用当前内容新建标签。
    pub(super) fn markdown_open_in_editor(&mut self, split: bool) {
        self.markdown_sync_active_content();
        let Some(doc) = self.markdown_active_doc().cloned() else {
            return;
        };
        self.toolkit_dismiss(None);
        let path = doc
            .path
            .as_deref()
            .filter(|path| {
                !doc.is_dirty() && winc_backend::fs::metadata(path).is_ok_and(|meta| meta.is_file())
            })
            .map(|path| Path::new(path).to_path_buf());
        if let Some(path) = path {
            self.open_path(&path);
        } else {
            let title = if doc.title.trim().is_empty() {
                t!("tools-markdown-editor-document").to_owned()
            } else {
                doc.title.clone()
            };
            self.editor.open_untitled_with(&title, &doc.content);
            if let Some(language) = self.editor.find_language("markdown") {
                self.editor.choose_active_language(language);
            }
        }
        self.choose_preview_mode(if split {
            winc_editor::PreviewMode::Split
        } else {
            winc_editor::PreviewMode::Preview
        });
        self.set_focus(Focus::Editor);
        self.relayout();
        self.request_redraw();
    }
}
