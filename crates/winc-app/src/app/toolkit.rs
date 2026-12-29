//! 开发者工具箱：工具状态、打开与运行。
//!
//! 工具是独立页面而不是编辑器标签：选中工具后主区域显示工具页，编辑器的文件标签栏隐藏；JSON
//! 格式化器在顶部有自己的工具标签栏，Base64 转换器与文本比较整页显示、没有标签。工具页关闭或
//! 用户切回文件时，关闭工具文档并恢复编辑器视图；各工具的输入、输出文本保存在状态里，再次打开
//! 时恢复。工具页的文本区仍是 Winc 的可编辑 / 只读文档，绘制与输入复用编辑器。

use std::time::Instant;

use winc_core::Selection;
use winc_editor::diff_view::{DiffSide, DiffView};
use winc_editor::panes::{Axis, PaneId};
use winc_i18n::t;
use winc_syntax::Language;
use winc_toolkit::{ToolId, base64, json};

use super::*;

/// 工具页输入、输出两手栏头部的高度（逻辑像素）：与 qraft 的编辑器标题栏同高（26，含 1 像素底线）。
pub(crate) const TOOL_HEADER_H: f32 = 26.0;
/// Base64 工具页配置面板的高度（逻辑像素）：从卡片顶部（原标签栏位置）开始，包含标题与两行选项。
pub(crate) const BASE64_CONFIG_H: f32 = 114.0;

/// 侧栏工具箱中的分类数量，与视图中的分组顺序一致。
pub(crate) const TOOL_GROUP_COUNT: usize = 3;

/// 侧栏工具箱、工具标签与工具页上的可点击目标。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolkitHit {
    /// 侧栏工具列表中的「文本编辑器」：回到编辑器视图。
    Editor,
    /// 侧栏工具列表中的一个分类标题：展开或折叠子工具。
    Group(usize),
    /// 侧栏工具列表中的一项工具。
    Tool(ToolId),
    /// 工具标签栏上的标签。
    ToolTab(ToolId),
    /// 工具标签上的关闭按钮：回到编辑器。
    CloseTab,
    /// JSON 的缩进方式。
    Indent(json::Indent),
    /// JSON：格式化输入。
    Format,
    /// JSON：压缩为单行。
    Minify,
    /// JSON：转义为字符串字面量。
    Escape,
    /// JSON：去除转义。
    Unescape,
    /// JSON：跳到输入文档中出错的行列。
    ErrorChip,
    /// Base64 的转换方向。
    Action(base64::Action),
    /// Base64 是否使用 URL 安全字母表。
    UrlSafe,
    /// Base64 是否使用严格模式。
    Strict,
    /// Base64：展开或收起输出格式菜单。
    FormatMenu,
    /// Base64：选择一种输出格式。
    FormatPick(base64::OutputFormat),
    /// 运行当前工具（Base64 的执行、文本比较的运行）。
    Run,
    /// 复制输出。
    Copy,
}

/// JSON 格式化器最近一次运行的结果摘要，显示在输出栏头部。
#[derive(Debug, Clone, Default)]
pub(crate) struct JsonReport {
    /// 输出 JSON 的结构统计；格式化失败或最近一次是转义类操作时为 `None`。
    pub stats: Option<json::Stats>,
    /// 输入中的语法错误位置；没有错误时为 `None`。
    pub error: Option<json::JsonError>,
    /// 输入字节数。
    pub input_bytes: usize,
    /// 输出字节数。
    pub output_bytes: usize,
    /// 耗时（毫秒）。
    pub elapsed_ms: u64,
}

/// 工具及其输入、输出文档，以及文档关闭后保留的文本。
#[derive(Debug, Default, Clone)]
pub(crate) struct ToolDocs {
    /// 输入文档（文本比较为左侧的文本 A）。
    pub input: Option<DocumentId>,
    /// 输出文档（文本比较为右侧的文本 B）。
    pub output: Option<DocumentId>,
    /// 上次关闭时的输入文本。
    pub saved_input: String,
    /// 上次关闭时的输出文本。
    pub saved_output: String,
}

/// 工具箱面板底部的一条提示。
#[derive(Debug, Clone)]
pub(crate) struct ToolMessage {
    /// 提示文字。
    pub text: String,
    /// 是否为错误。
    pub error: bool,
}

/// 工具箱的状态。
#[derive(Debug, Default)]
pub(crate) struct ToolkitState {
    /// 当前显示的工具页；回到编辑器时为 `None`。
    pub active: Option<ToolId>,
    /// 侧栏各分类是否已折叠。
    pub collapsed: [bool; TOOL_GROUP_COUNT],
    /// JSON 的缩进方式。
    pub indent: json::Indent,
    /// JSON 格式化器最近一次运行的结果摘要。
    pub json_report: JsonReport,
    /// Base64 的转换方向。
    pub action: base64::Action,
    /// Base64 是否使用 URL 安全字母表。
    pub url_safe: bool,
    /// Base64 是否使用严格模式。
    pub strict: bool,
    /// Base64 解码输出的格式。
    pub format: base64::OutputFormat,
    /// Base64 输出格式菜单是否展开。
    pub format_open: bool,
    /// 最近一次运行的提示。
    pub message: Option<ToolMessage>,
    /// JSON 格式化器的文档。
    pub json: ToolDocs,
    /// Base64 转换器的文档。
    pub base64: ToolDocs,
    /// 文本比较的文档。
    pub compare: ToolDocs,
}

impl App {
    /// 开发者工具箱模块是否启用（`tools.enabled`，默认为否）。
    pub(crate) fn tools_enabled(&self) -> bool {
        self.config.tools_enabled == Some(true)
    }

    /// 当前显示的工具页；回到编辑器或模块关闭时为 `None`。
    pub(crate) fn toolkit_page(&self) -> Option<ToolId> {
        self.tools_enabled()
            .then_some(self.toolkit.active)
            .flatten()
    }

    /// 工具页里窗格分隔线的上端（逻辑像素）：从头部行开始，不穿过标签栏或配置面板。
    pub(crate) fn toolkit_split_top(&self) -> Option<f32> {
        let l = &self.layout;
        match self.toolkit_page()? {
            ToolId::JsonFormatter | ToolId::TextCompare => Some(l.top_bar.bottom()),
            ToolId::Base64Codec => Some(l.top_bar.y + BASE64_CONFIG_H),
        }
    }

    /// 工具页在顶栏下方额外占用的高度（逻辑像素），窗格的编辑区随之下移。
    pub(crate) fn toolkit_editor_shift(&self) -> f32 {
        match self.toolkit_page() {
            None => 0.0,
            Some(ToolId::JsonFormatter | ToolId::TextCompare) => TOOL_HEADER_H,
            Some(ToolId::Base64Codec) => {
                (BASE64_CONFIG_H + TOOL_HEADER_H - self.layout.top_bar.h).max(0.0)
            }
        }
    }

    /// 重新排版前同步工具页：活动标签已不是工具文档（用户打开文件、关闭工具标签或模块关闭）时
    /// 保存文本、关闭工具文档并恢复编辑器视图。
    pub(crate) fn toolkit_sync(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        if !self.tools_enabled() {
            self.toolkit_dismiss(None);
            return;
        }
        let docs = self.docs(tool);
        let live = |id: Option<DocumentId>| id.is_some_and(|id| self.editor.index_of(id).is_some());
        let active_id = self.editor.active().map(|d| d.id);
        let on_tool_doc =
            active_id.is_some_and(|id| docs.input == Some(id) || docs.output == Some(id));
        if live(docs.input) && live(docs.output) && on_tool_doc {
            return;
        }
        let keep = active_id.filter(|&id| docs.input != Some(id) && docs.output != Some(id));
        self.toolkit_dismiss(keep);
    }

    /// 返回工具在工具页中是否带标签（只有 JSON 格式化器有独立工具标签）。
    pub(crate) fn tool_has_tab(tool: ToolId) -> bool {
        matches!(tool, ToolId::JsonFormatter)
    }

    /// 处理工具箱面板、工具标签与工具页上的点击。
    pub(in crate::app) fn toolkit_click(&mut self, hit: ToolkitHit) {
        if self.toolkit.format_open
            && !matches!(hit, ToolkitHit::FormatMenu | ToolkitHit::FormatPick(_))
        {
            self.toolkit.format_open = false;
        }
        match hit {
            ToolkitHit::Editor => {
                if self.toolkit.active.is_some() {
                    self.toolkit_dismiss(None);
                    self.relayout();
                }
                self.set_focus(Focus::Editor);
            }
            ToolkitHit::Group(index) => {
                if let Some(collapsed) = self.toolkit.collapsed.get_mut(index) {
                    *collapsed = !*collapsed;
                }
            }
            ToolkitHit::Tool(tool) => self.toolkit_open(tool),
            ToolkitHit::ToolTab(tool) => {
                if self.toolkit.active != Some(tool) {
                    self.toolkit_open(tool);
                }
            }
            ToolkitHit::CloseTab => {
                self.toolkit_dismiss(None);
                self.set_focus(Focus::Editor);
                self.relayout();
            }
            ToolkitHit::Indent(indent) => self.toolkit.indent = indent,
            ToolkitHit::Format => self.toolkit_format(false),
            ToolkitHit::Minify => self.toolkit_format(true),
            ToolkitHit::Escape => self.toolkit_escape(),
            ToolkitHit::Unescape => self.toolkit_unescape(),
            ToolkitHit::ErrorChip => self.toolkit_jump_to_error(),
            ToolkitHit::Action(action) => self.toolkit.action = action,
            ToolkitHit::UrlSafe => self.toolkit.url_safe = !self.toolkit.url_safe,
            ToolkitHit::Strict => self.toolkit.strict = !self.toolkit.strict,
            ToolkitHit::FormatMenu => self.toolkit.format_open = !self.toolkit.format_open,
            ToolkitHit::FormatPick(format) => {
                self.toolkit.format = format;
                self.toolkit.format_open = false;
            }
            ToolkitHit::Run => self.toolkit_run(),
            ToolkitHit::Copy => self.toolkit_copy(),
        }
        self.request_redraw();
    }

    /// 返回工具文档槽位的副本。
    fn docs(&self, tool: ToolId) -> ToolDocs {
        match tool {
            ToolId::JsonFormatter => self.toolkit.json.clone(),
            ToolId::Base64Codec => self.toolkit.base64.clone(),
            ToolId::TextCompare => self.toolkit.compare.clone(),
        }
    }

    /// 返回工具文档槽位的可变借用。
    fn docs_mut(&mut self, tool: ToolId) -> &mut ToolDocs {
        match tool {
            ToolId::JsonFormatter => &mut self.toolkit.json,
            ToolId::Base64Codec => &mut self.toolkit.base64,
            ToolId::TextCompare => &mut self.toolkit.compare,
        }
    }

    /// 打开工具页：保存并关闭其他工具页的文档，再为 `tool` 建立输入、输出文档。
    fn toolkit_open(&mut self, tool: ToolId) {
        if !self.tools_enabled() {
            return;
        }
        if self.toolkit.active == Some(tool) {
            // 再次点击当前工具：关闭工具页，回到编辑器。
            self.toolkit_dismiss(None);
            self.set_focus(Focus::Editor);
            self.relayout();
            return;
        }
        if self.toolkit.active.is_some() {
            self.toolkit_dismiss(None);
        }
        self.toolkit.active = Some(tool);
        self.toolkit.message = None;
        self.toolkit.format_open = false;
        match tool {
            ToolId::JsonFormatter => {
                let language = self.editor.find_language("json");
                self.toolkit_open_pair(
                    tool,
                    t!("tools-json-input-title"),
                    t!("tools-json-output-title"),
                    language,
                );
            }
            ToolId::Base64Codec => {
                self.toolkit_open_pair(
                    tool,
                    t!("tools-base64-input-title"),
                    t!("tools-base64-output-title"),
                    None,
                );
            }
            ToolId::TextCompare => self.toolkit_open_compare(),
        }
        self.set_focus(Focus::Editor);
        self.relayout();
    }

    /// 打开输入、输出成对的工具页：左边是可编辑的未命名文档，右边是只读输出标签，左右并排。
    fn toolkit_open_pair(
        &mut self,
        tool: ToolId,
        input_title: &str,
        output_title: &str,
        language: Option<&'static Language>,
    ) {
        let docs = self.docs(tool);
        let input_index = self
            .editor
            .open_untitled_with(input_title, &docs.saved_input);
        if let Some(language) = language {
            self.editor.choose_active_language(language);
        }
        let input_id = self.editor.documents[input_index].id;
        let front = self.editor.panes.focused;
        let right = self.editor.split(Axis::Row);
        let output_id = self
            .editor
            .show_output_at(None, output_title, &docs.saved_output);
        if let Some(right) = right {
            self.editor.remove_from_pane(right, input_id);
            self.editor.focus_pane(front);
        }
        if let Some(language) = language
            && let Some(index) = self.editor.index_of(output_id)
        {
            self.editor.documents[index].choose_language(language);
        }
        if let Some(index) = self
            .editor
            .index_of(input_id)
            .filter(|&i| i < self.editor.tab_count())
        {
            self.editor.active = Some(index);
        }
        *self.docs_mut(tool) = ToolDocs {
            input: Some(input_id),
            output: Some(output_id),
            ..docs
        };
    }

    /// 打开文本比较页：左右两篇可编辑的未命名文档。
    fn toolkit_open_compare(&mut self) {
        let docs = self.docs(ToolId::TextCompare);
        let left_index = self
            .editor
            .open_untitled_with(t!("tools-compare-a-title"), &docs.saved_input);
        let left = self.editor.documents[left_index].id;
        let front = self.editor.panes.focused;
        let right = self.editor.split(Axis::Row);
        let right_index = self
            .editor
            .open_untitled_with(t!("tools-compare-b-title"), &docs.saved_output);
        let right_id = self.editor.documents[right_index].id;
        if let Some(right_pane) = right {
            self.editor.remove_from_pane(right_pane, left);
            self.editor.focus_pane(front);
        }
        if let Some(index) = self
            .editor
            .index_of(left)
            .filter(|&i| i < self.editor.tab_count())
        {
            self.editor.active = Some(index);
        }
        *self.docs_mut(ToolId::TextCompare) = ToolDocs {
            input: Some(left),
            output: Some(right_id),
            ..docs
        };
    }

    /// 关闭当前工具页：保存并关闭工具文档，活动标签恢复为 `keep`（若仍在编辑器中）。
    fn toolkit_dismiss(&mut self, keep: Option<DocumentId>) {
        let Some(tool) = self.toolkit.active.take() else {
            return;
        };
        self.toolkit_save_text(tool);
        let docs = self.docs(tool);
        for id in [docs.input, docs.output].into_iter().flatten() {
            if self.editor.index_of(id).is_some() {
                self.editor.close_everywhere(id);
            }
        }
        let docs_mut = self.docs_mut(tool);
        docs_mut.input = None;
        docs_mut.output = None;
        if let Some(id) = keep
            && let Some(index) = self.editor.index_of(id)
            && index < self.editor.tab_count()
        {
            self.editor.active = Some(index);
        }
        self.toolkit.message = None;
        self.toolkit.format_open = false;
    }

    /// 把工具文档当前的内容存回状态，供下次打开时恢复。
    fn toolkit_save_text(&mut self, tool: ToolId) {
        let docs = self.docs(tool);
        let saved_input = docs.input.and_then(|id| self.doc_text(id));
        let saved_output = docs.output.and_then(|id| self.doc_text(id));
        let docs_mut = self.docs_mut(tool);
        if let Some(text) = saved_input {
            docs_mut.saved_input = text;
        }
        if let Some(text) = saved_output {
            docs_mut.saved_output = text;
        }
    }

    /// 返回文档的全文；大文件或已关闭时为 `None`。
    fn doc_text(&self, id: DocumentId) -> Option<String> {
        let doc = self.editor.documents.iter().find(|d| d.id == id)?;
        doc.text().rope().map(|rope| rope.to_string())
    }

    /// 返回工具输入文档的全文。
    fn toolkit_docs_text(&self, tool: ToolId) -> Option<String> {
        self.docs(tool).input.and_then(|id| self.doc_text(id))
    }

    /// 运行当前工具。
    fn toolkit_run(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        match tool {
            ToolId::JsonFormatter => self.toolkit_format(false),
            ToolId::Base64Codec => {
                let Some(text) = self.toolkit_docs_text(tool) else {
                    self.toolkit.message =
                        Some(toolkit_error(t!("tools-error-no-input").to_owned()));
                    return;
                };
                match base64::run(
                    &text,
                    self.toolkit.action,
                    self.toolkit.url_safe,
                    self.toolkit.strict,
                    self.toolkit.format,
                ) {
                    Ok(out) => {
                        self.toolkit.message = None;
                        self.toolkit_write_output(
                            tool,
                            t!("tools-base64-output-title"),
                            &out,
                            None,
                        );
                    }
                    Err(err) => self.toolkit.message = Some(toolkit_error(base64_error(err))),
                }
            }
            ToolId::TextCompare => self.toolkit_compare(),
        }
    }

    /// 格式化 JSON：`compact` 为真时压缩为单行。结果写入输出文档，并记录结构统计或错误位置；
    /// 失败时把错误信息写入输出文档（与 qraft 一致）。
    fn toolkit_format(&mut self, compact: bool) {
        let Some(text) = self.toolkit_docs_text(ToolId::JsonFormatter) else {
            self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            return;
        };
        let started = Instant::now();
        let analysis = json::analyze(&text);
        let title = t!("tools-json-output-title");
        self.toolkit.message = None;
        match json::format(&text, self.toolkit.indent, compact) {
            Ok(out) => {
                self.toolkit.json_report = JsonReport {
                    stats: analysis.ok(),
                    error: None,
                    input_bytes: text.len(),
                    output_bytes: out.len(),
                    elapsed_ms: started.elapsed().as_millis() as u64,
                };
                let language = self.editor.find_language("json");
                self.toolkit_write_output(ToolId::JsonFormatter, title, &out, language);
            }
            Err(err) => {
                self.toolkit.json_report = JsonReport {
                    stats: None,
                    error: analysis.err(),
                    input_bytes: text.len(),
                    output_bytes: err.len(),
                    elapsed_ms: started.elapsed().as_millis() as u64,
                };
                self.toolkit_write_output(ToolId::JsonFormatter, title, &err, None);
            }
        }
    }

    /// 把输入转义为 JSON 字符串字面量，写入输出文档。
    fn toolkit_escape(&mut self) {
        let Some(text) = self.toolkit_docs_text(ToolId::JsonFormatter) else {
            self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            return;
        };
        let out = json::escape(&text);
        self.toolkit.json_report = JsonReport::default();
        self.toolkit.message = None;
        let language = self.editor.find_language("json");
        self.toolkit_write_output(
            ToolId::JsonFormatter,
            t!("tools-json-output-title"),
            &out,
            language,
        );
    }

    /// 去除输入中的转义，写入输出文档；失败时把原因写入输出文档。
    fn toolkit_unescape(&mut self) {
        let Some(text) = self.toolkit_docs_text(ToolId::JsonFormatter) else {
            self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            return;
        };
        let (out, language) = match json::unescape(&text) {
            Ok(out) => (out, self.editor.find_language("json")),
            Err(_) => (t!("tools-json-unescape-failed").to_owned(), None),
        };
        self.toolkit.json_report = JsonReport::default();
        self.toolkit.message = None;
        self.toolkit_write_output(
            ToolId::JsonFormatter,
            t!("tools-json-output-title"),
            &out,
            language,
        );
    }

    /// 跳到输入文档中出错的行列（点击错误定位按钮）。
    fn toolkit_jump_to_error(&mut self) {
        let Some(input) = self.toolkit.json.input else {
            return;
        };
        let Some(json::JsonError::Syntax { line, column }) = self.toolkit.json_report.error else {
            return;
        };
        if let Some(pane) = self.pane_of_doc(input)
            && pane != self.editor.panes.focused
        {
            self.focus_pane(pane);
        }
        let Some(index) = self.editor.documents.iter().position(|d| d.id == input) else {
            return;
        };
        let position = self.editor.documents[index].text().rope().map(|rope| {
            let line_index = line
                .saturating_sub(1)
                .min(rope.len_lines().saturating_sub(1));
            let start = rope.line_to_char(line_index);
            let len = rope.line(line_index).len_chars();
            start + column.saturating_sub(1).min(len)
        });
        if let Some(position) = position {
            self.editor.documents[index].selection = Selection::point(position);
        }
        self.activate_tab(index);
    }

    /// 返回文档 `id` 所在的窗格。
    fn pane_of_doc(&self, id: DocumentId) -> Option<PaneId> {
        let focused = self.editor.panes.focused;
        if self.editor.pane_tabs(focused).0.contains(&id) {
            return Some(focused);
        }
        self.editor
            .panes
            .others
            .iter()
            .find(|p| p.tabs.contains(&id))
            .map(|p| p.id)
    }

    /// 把结果写进输出标签（按 `language` 着色）；输出标签已关闭时新建一个，再回到输入文档。
    fn toolkit_write_output(
        &mut self,
        tool: ToolId,
        title: &str,
        text: &str,
        language: Option<&'static Language>,
    ) {
        let docs = self.docs(tool);
        let id = if let Some(id) = docs.output
            && self.editor.refresh_output_at(id, title, None, text)
        {
            id
        } else {
            let id = self.editor.show_output_at(None, title, text);
            self.docs_mut(tool).output = Some(id);
            if let Some(input) = docs.input
                && let Some(index) = self.editor.documents.iter().position(|d| d.id == input)
            {
                self.editor.active = Some(index);
            }
            id
        };
        if let Some(language) = language
            && let Some(index) = self.editor.documents.iter().position(|d| d.id == id)
        {
            self.editor.documents[index].choose_language(language);
        }
    }

    /// 比较文本 A 与文本 B：内容相同时只提示，否则关闭工具页并在编辑器中打开差异标签。
    fn toolkit_compare(&mut self) {
        let docs = self.docs(ToolId::TextCompare);
        let (Some(left), Some(right)) = (
            docs.input.and_then(|id| self.doc_text(id)),
            docs.output.and_then(|id| self.doc_text(id)),
        ) else {
            self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            return;
        };
        if left == right {
            self.toolkit.message = Some(ToolMessage {
                text: t!("tools-compare-identical").to_owned(),
                error: false,
            });
            return;
        }
        let Some(language) = winc_syntax::by_id("text") else {
            return;
        };
        let old = DiffSide::new(t!("tools-compare-a-title"), &left, None, language);
        let new = DiffSide::new(t!("tools-compare-b-title"), &right, None, language);
        let view = DiffView::new_with(old, new, self.editor.diff_indent_heuristic);
        // 保存输入文本并关闭工具文档，再打开差异标签。
        self.toolkit_dismiss(None);
        let index = self.editor.show_diff(t!("tools-compare-diff-title"), view);
        self.set_focus(Focus::Editor);
        self.relayout();
        self.show_first_hunk(index);
        self.request_redraw();
    }

    /// 复制当前工具的输出文档到剪贴板。
    fn toolkit_copy(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let output = match tool {
            ToolId::JsonFormatter => self.toolkit.json.output,
            ToolId::Base64Codec => self.toolkit.base64.output,
            ToolId::TextCompare => None,
        };
        let Some(text) = output.and_then(|id| self.doc_text(id)) else {
            return;
        };
        self.set_clipboard(text, false);
        self.flash(t!("tools-copied"));
    }
}

/// 一条错误提示。
fn toolkit_error(text: String) -> ToolMessage {
    ToolMessage { text, error: true }
}

/// 把 Base64 错误换成界面文案。
fn base64_error(err: base64::Base64Error) -> String {
    match err {
        base64::Base64Error::InvalidCharacter { ch, index } => t!(
            "tools-error-invalid-base64-char",
            ch = ch.to_string(),
            index = (index + 1) as u64,
        ),
        base64::Base64Error::InvalidPadding => t!("tools-error-invalid-base64-padding").to_owned(),
        base64::Base64Error::InvalidLength => t!("tools-error-invalid-base64-length").to_owned(),
        base64::Base64Error::NonCanonical => {
            t!("tools-error-invalid-base64-noncanonical").to_owned()
        }
        base64::Base64Error::InvalidUtf8 => t!("tools-error-invalid-base64-utf8").to_owned(),
    }
}
