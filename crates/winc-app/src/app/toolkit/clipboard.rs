//! JSON 剪贴板填充候选：智能检测开启、当前文档为空时，在输入区顶部给出显式确认条。

use super::*;

impl App {
    /// 返回当前可填入的剪贴板 JSON；智能检测关闭、文档非空或内容已忽略时为 `None`。
    pub(crate) fn json_clipboard_candidate(&self) -> Option<&str> {
        if self.toolkit_page() != Some(ToolId::JsonFormatter)
            || self.config.tools_smart_detection != Some(true)
        {
            return None;
        }
        let candidate = self.toolkit.json_clipboard_fill.as_deref()?;
        if self.toolkit.json_clipboard_dismissed.contains(candidate) {
            return None;
        }
        let doc = self.json_active_doc()?;
        doc.content.trim().is_empty().then_some(candidate)
    }

    /// 窗口获得焦点或打开 JSON 工具时读取剪贴板：仅当内容可解析为 JSON 容器且当前文档为空时保留候选。
    pub(in crate::app) fn toolkit_check_clipboard(&mut self) {
        if self.toolkit_page() != Some(ToolId::JsonFormatter)
            || self.config.tools_smart_detection != Some(true)
        {
            self.toolkit.json_clipboard_fill = None;
            return;
        }
        if self
            .json_active_doc()
            .is_none_or(|doc| !doc.content.trim().is_empty())
        {
            self.toolkit.json_clipboard_fill = None;
            return;
        }
        let Some(text) = self.clipboard_text() else {
            self.toolkit.json_clipboard_fill = None;
            return;
        };
        let trimmed = text.trim();
        if trimmed.is_empty() || self.toolkit.json_clipboard_dismissed.contains(trimmed) {
            self.toolkit.json_clipboard_fill = None;
            return;
        }
        let is_container = winc_toolkit::json_ops::parse_smart(trimmed)
            .is_ok_and(|value| value.is_object() || value.is_array());
        self.toolkit.json_clipboard_fill = is_container.then(|| trimmed.to_owned());
    }

    /// 确认填入当前 JSON 文档，并安排 400ms 后自动格式化。
    pub(super) fn json_clipboard_accept(&mut self) {
        let Some(candidate) = self.json_clipboard_candidate().map(str::to_owned) else {
            return;
        };
        self.toolkit.json_clipboard_dismissed.remove(&candidate);
        if let Some(input) = self.toolkit.json.input {
            self.doc_replace(input, &candidate);
        }
        self.json_sync_active_content();
        self.json_mark_input_synced();
        self.toolkit.json_clipboard_dismissed.insert(candidate);
        self.toolkit.json_clipboard_fill = None;
        self.toolkit.json_auto_due = Some(Instant::now() + json_docs::AUTO_FORMAT_DELAY);
        self.request_redraw();
    }

    /// 忽略当前候选：同一内容本会话不再询问。
    pub(super) fn json_clipboard_dismiss(&mut self) {
        if let Some(candidate) = self.toolkit.json_clipboard_fill.take() {
            self.toolkit.json_clipboard_dismissed.insert(candidate);
        }
        self.request_redraw();
    }
}
