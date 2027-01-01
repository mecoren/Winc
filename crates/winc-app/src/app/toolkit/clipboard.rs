//! 剪贴板智能检测：窗口聚焦时本地探测剪贴板，给出全局建议工具条与 JSON 空文档填充候选。

use super::*;

/// 全局剪贴板检测提示条的高度（逻辑像素）。
pub(crate) const CLIPBOARD_BAR_H: f32 = 30.0;

/// 把检测原因键映射为当前语言的提示文字（命令面板与全局提示条共用）。
pub(crate) fn detection_reason_text(reason: &str) -> &'static str {
    match reason {
        "chrome.detect.reason_pem" => t!("tools-detect-reason-pem"),
        "chrome.detect.reason_key_pem" => t!("tools-detect-reason-key-pem"),
        "chrome.detect.reason_jwt" => t!("tools-detect-reason-jwt"),
        "chrome.detect.reason_json" => t!("tools-detect-reason-json"),
        "chrome.detect.reason_base64" => t!("tools-detect-reason-base64"),
        "chrome.detect.reason_url_encoded" => t!("tools-detect-reason-url-encoded"),
        "chrome.detect.reason_timestamp" => t!("tools-detect-reason-timestamp"),
        "chrome.detect.reason_hash" => t!("tools-detect-reason-hash"),
        "chrome.detect.reason_url" => t!("tools-detect-reason-url"),
        _ => t!("tools-detect-bar-label"),
    }
}

impl App {
    /// 全局剪贴板检测提示条是否显示。
    pub(crate) fn clipboard_bar_visible(&self) -> bool {
        self.tools_enabled()
            && !self.toolkit.standalone
            && self.config.tools_smart_detection == Some(true)
            && !self.toolkit.detect_dismissed
            && !self.toolkit.detect_tools.is_empty()
    }

    /// 全局剪贴板检测提示条占用的布局高度；不显示时为 `0`。
    pub(crate) fn clipboard_bar_h(&self) -> f32 {
        if self.clipboard_bar_visible() {
            CLIPBOARD_BAR_H
        } else {
            0.0
        }
    }

    /// 全局剪贴板检测提示条的矩形：位于工具页配置/头部之下、编辑区之上。
    pub(crate) fn clipboard_bar_rect(&self) -> Option<Rect> {
        let h = self.clipboard_bar_h();
        if h <= 0.0 {
            return None;
        }
        let editor = self.layout.editor;
        Some(Rect::new(
            editor.x,
            (editor.y - h).max(self.layout.top_bar.bottom()),
            editor.w,
            h,
        ))
    }

    /// 返回当前可填入的剪贴板 JSON；智能检测关闭、文档非空或内容已忽略时为 `None`。
    pub(crate) fn json_clipboard_candidate(&self) -> Option<&str> {
        if self.toolkit_page() != Some(ToolId::JsonFormatter)
            || self.toolkit.standalone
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

    /// 窗口获得焦点或设置重新探测时读取剪贴板：刷新全局建议工具条；JSON 工具空文档时
    /// 同时保留容器内容作为显式填充候选。智能检测关闭时不读取剪贴板。
    /// 切换工具不重新读取剪贴板，也不重置已关闭状态（与 qraft 一致）。
    pub(in crate::app) fn toolkit_check_clipboard(&mut self) {
        self.toolkit.json_clipboard_fill = None;
        self.toolkit.detect_tools.clear();
        self.toolkit.detect_text.clear();
        self.toolkit.detect_dismissed = false;
        if !self.tools_enabled()
            || self.toolkit.standalone
            || self.config.tools_smart_detection != Some(true)
        {
            return;
        }
        let Some(text) = self.clipboard_text() else {
            return;
        };
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        let detections = winc_toolkit::clipboard_detect::detect(&text);
        if self.toolkit_page() == Some(ToolId::JsonFormatter)
            && self
                .json_active_doc()
                .is_none_or(|doc| doc.content.trim().is_empty())
            && detections
                .iter()
                .any(|item| item.tool_id == ToolId::JsonFormatter.id())
            && !self.toolkit.json_clipboard_dismissed.contains(trimmed)
        {
            let is_container = winc_toolkit::json_ops::parse_smart(trimmed)
                .is_ok_and(|value| value.is_object() || value.is_array());
            self.toolkit.json_clipboard_fill = is_container.then(|| trimmed.to_owned());
        }
        self.toolkit.detect_tools = detections;
        self.toolkit.detect_text = text;
    }

    /// 点击全局检测条中的建议工具：打开工具并把剪贴板原文填入输入。
    pub(crate) fn toolkit_detect_open(&mut self, index: usize) {
        let Some(detection) = self.toolkit.detect_tools.get(index).copied() else {
            return;
        };
        let Some(tool) = ToolId::from_id(detection.tool_id) else {
            return;
        };
        let text = self.toolkit.detect_text.clone();
        if self.toolkit.active != Some(tool) {
            self.toolkit_open(tool);
        }
        if self.toolkit.active != Some(tool) {
            return;
        }
        self.toolkit_prefill_input(tool, &text);
        self.request_redraw();
    }

    /// 把跨工具投递的文本填入当前工具的输入，并按工具契约安排自动执行。
    fn toolkit_prefill_input(&mut self, tool: ToolId, text: &str) {
        match tool {
            ToolId::JsonFormatter => {
                self.json_set_active_content(text);
                self.toolkit.json_auto_due = Some(Instant::now() + json_docs::AUTO_FORMAT_DELAY);
            }
            ToolId::Base64Codec => {
                if let Some(input) = self.toolkit.base64.input {
                    self.doc_replace(input, text);
                }
                self.toolkit_base64_mark_synced();
                self.toolkit_base64_schedule_auto();
            }
            ToolId::Generic(id) => {
                if let Some(input) = self.toolkit.generic.input {
                    self.doc_replace(input, text);
                }
                self.toolkit.simple_seen_revision = None;
                if simple::auto_run(id) && !simple::config_only(id) {
                    self.toolkit.simple_auto_due =
                        Some(Instant::now() + json_docs::AUTO_FORMAT_DELAY);
                }
            }
            ToolId::TextCompare => {}
        }
        prefs::schedule_save(self);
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
