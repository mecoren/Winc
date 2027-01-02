//! 工具箱的定时任务：输入变化后的 400ms 自动执行（与 qraft 一致），以及偏好的
//! 防抖写回。由事件循环的 `App::tick` 统一驱动，返回下一次需要唤醒的时刻。

use super::*;

impl App {
    /// 驱动工具箱定时任务 `now`：检测输入文档修订号、到点自动格式化、到点写回偏好。
    /// 返回下一次需要唤醒的时刻；没有待办时返回 `None`。
    pub(crate) fn toolkit_tick(&mut self, now: Instant) -> Option<Instant> {
        let mut wake: Option<Instant> = None;
        if let Some(media) = self.toolkit.base64_media.as_mut()
            && media.is_video
            && media.playing
            && !media.frames.is_empty()
        {
            let due = media.next_frame.unwrap_or(now);
            if now >= due {
                media.frame_index = (media.frame_index + 1) % media.frames.len();
                let next = now + media.frame_delay;
                media.next_frame = Some(next);
                wake = Some(wake.map_or(next, |current| current.min(next)));
                self.request_redraw();
            } else {
                wake = Some(wake.map_or(due, |current| current.min(due)));
            }
        }
        if let Some(progress) = self.toolkit.simple_progress.clone()
            && let Ok(guard) = progress.lock()
        {
            let text = guard.clone();
            drop(guard);
            if self
                .toolkit
                .message
                .as_ref()
                .is_none_or(|message| message.text != text)
            {
                self.toolkit.message = Some(ToolMessage { text, error: false });
                self.request_redraw();
            }
        }
        if self.tools_enabled() && self.toolkit.active == Some(ToolId::JsonFormatter) {
            let revision = self
                .toolkit
                .json
                .input
                .and_then(|id| self.editor.documents.iter().find(|doc| doc.id == id))
                .map(|doc| doc.revision);
            if let Some(revision) = revision
                && self.toolkit.json_seen_revision != Some(revision)
            {
                self.toolkit.json_seen_revision = Some(revision);
                self.json_sync_active_content();
                self.toolkit.json_repair_report = None;
                self.toolkit.json_auto_due = Some(now + json_docs::AUTO_FORMAT_DELAY);
                super::prefs::schedule_save(self);
            }
            if let Some(due) = self.toolkit.json_auto_due {
                if now >= due {
                    self.toolkit.json_auto_due = None;
                    self.toolkit_format(false);
                } else {
                    wake = Some(wake.map_or(due, |current| current.min(due)));
                }
            }
            // JSONPath 查询随输入、表达式与引擎变化实时重算（与 qraft 的派生结果一致）。
            if self.toolkit.json_view == JsonView::JsonPath {
                self.toolkit_refresh_query();
            }
        }
        if self.tools_enabled() && self.toolkit.active == Some(ToolId::Base64Codec) {
            let revision = self
                .toolkit
                .base64
                .input
                .and_then(|id| self.editor.documents.iter().find(|doc| doc.id == id))
                .map(|doc| doc.revision);
            if let Some(revision) = revision
                && self.toolkit.base64_seen_revision != Some(revision)
            {
                self.toolkit.base64_seen_revision = Some(revision);
                if self.base64_auto_enabled() {
                    self.toolkit.base64_auto_due = Some(now + super::codec::BASE64_AUTO_DELAY);
                }
            }
            if let Some(due) = self.toolkit.base64_auto_due {
                if now >= due {
                    self.toolkit.base64_auto_due = None;
                    self.toolkit_base64_run();
                } else {
                    wake = Some(wake.map_or(due, |current| current.min(due)));
                }
            }
        }
        if self.tools_enabled() && self.toolkit.active == Some(ToolId::TextCompare) {
            let revision = |id: Option<DocumentId>| {
                id.and_then(|id| self.editor.documents.iter().find(|doc| doc.id == id))
                    .map_or(0, |doc| doc.revision)
            };
            let revisions = (
                revision(self.toolkit.compare.input),
                revision(self.toolkit.compare.output),
            );
            if self.toolkit.compare_seen_revisions != Some(revisions) {
                self.toolkit.compare_seen_revisions = Some(revisions);
                self.compare_sync_active_content();
                self.toolkit.compare_auto_due = Some(now + super::compare_docs::COMPARE_AUTO_DELAY);
                super::prefs::schedule_save(self);
            }
            if let Some(due) = self.toolkit.compare_auto_due {
                if now >= due {
                    self.toolkit.compare_auto_due = None;
                    self.toolkit_compare_refresh();
                } else {
                    wake = Some(wake.map_or(due, |current| current.min(due)));
                }
            }
        }
        if self.tools_enabled()
            && let Some(ToolId::Generic(id)) = self.toolkit.active
            && super::simple::auto_run(id)
        {
            let revision = |id: Option<DocumentId>| {
                id.and_then(|id| self.editor.documents.iter().find(|doc| doc.id == id))
                    .map(|doc| doc.revision)
            };
            let revision = revision(self.toolkit.generic.input)
                .map(|input| (input, revision(self.toolkit.generic.aux).unwrap_or(0)));
            if let Some(revision) = revision
                && self.toolkit.simple_seen_revision != Some(revision)
            {
                self.toolkit.simple_seen_revision = Some(revision);
                self.toolkit.simple_auto_due = Some(now + super::json_docs::AUTO_FORMAT_DELAY);
                if id == "markdown_editor" {
                    self.markdown_sync_active_content();
                    super::prefs::schedule_save(self);
                }
                if id == "regex_tester" {
                    self.regex_sync_session();
                }
                if id == "json_array_table" {
                    let input = self
                        .toolkit
                        .generic
                        .input
                        .and_then(|doc| self.doc_text(doc))
                        .unwrap_or_default();
                    let matrix = winc_toolkit::converter_tools::json_array_table_is_matrix(&input);
                    if self.toolkit.simple_matrix != matrix {
                        self.toolkit.simple_matrix = matrix;
                        self.relayout();
                        self.request_redraw();
                    }
                }
            }
            if let Some(due) = self.toolkit.simple_auto_due {
                if now >= due {
                    self.toolkit.simple_auto_due = None;
                    self.simple_auto_run();
                } else {
                    wake = Some(wake.map_or(due, |current| current.min(due)));
                }
            }
        }
        if self.tools_enabled()
            && self.toolkit.active == Some(ToolId::Generic("otp_generator"))
            && self.toolkit.simple.choices[0] == 0
            && !self.toolkit.simple.fields[0].text().trim().is_empty()
            && winc_toolkit::crypto_tools::totp_now_with(
                self.toolkit.simple.fields[0].text().trim(),
                0,
                6,
            )
            .is_ok()
        {
            if let Some(due) = self.toolkit.otp_due {
                if now >= due {
                    self.toolkit.otp_due = Some(now + std::time::Duration::from_secs(1));
                    self.simple_run_impl(false);
                } else {
                    wake = Some(wake.map_or(due, |current| current.min(due)));
                }
            } else {
                self.toolkit.otp_due = Some(now + std::time::Duration::from_secs(1));
                wake = Some(
                    wake.map_or(now + std::time::Duration::from_secs(1), |current| {
                        current.min(now + std::time::Duration::from_secs(1))
                    }),
                );
            }
        }
        if self.tools_enabled()
            && self.toolkit.active == Some(ToolId::Generic("timestamp_converter"))
        {
            let now_ms = now_millis();
            let second = now_ms.div_euclid(1000);
            if self.toolkit.timestamp_second != Some(second) {
                self.toolkit.timestamp_second = Some(second);
                self.request_redraw();
            }
            let next =
                now + std::time::Duration::from_millis((1000 - now_ms.rem_euclid(1000)) as u64);
            wake = Some(wake.map_or(next, |current| current.min(next)));
        }
        if let Some(due) = self.toolkit.prefs_due {
            if now >= due {
                super::prefs::save_prefs(self);
                self.link
                    .shared
                    .request(crate::winc::Request::ToolkitPrefsChanged(self.link.key));
            } else {
                wake = Some(wake.map_or(due, |current| current.min(due)));
            }
        }
        wake
    }

    /// 立即写回尚未保存的工具偏好（退出前调用）。
    pub(crate) fn toolkit_flush_prefs(&mut self) {
        if self.tools_enabled() && self.toolkit.prefs_path.is_some() && self.toolkit_used() {
            super::prefs::save_prefs(self);
        }
    }

    /// 工具箱是否已经产生需要写盘的偏好：启用但从未使用时不创建偏好文件。
    fn toolkit_used(&self) -> bool {
        self.toolkit.active.is_some()
            || self.toolkit.prefs_due.is_some()
            || !self.toolkit.history.is_empty()
            || !self.toolkit.json_docs.is_empty()
            || !self.toolkit.compare_docs.is_empty()
            || !self.toolkit.markdown_docs.is_empty()
            || !self.toolkit.json.saved_input.is_empty()
            || !self.toolkit.json.saved_output.is_empty()
            || !self.toolkit.base64.saved_input.is_empty()
            || !self.toolkit.base64.saved_output.is_empty()
            || !self.toolkit.compare.saved_input.is_empty()
            || !self.toolkit.compare.saved_output.is_empty()
    }

    /// 从 `tool_prefs.json` 还原工具偏好；路径未设置或文件不存在时保持默认。
    pub(crate) fn toolkit_load_prefs(&mut self) {
        super::prefs::load_prefs(self);
    }
}
