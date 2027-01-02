//! 开发者工具箱：Base64 转换器的运行、自动执行、文件读写、错误定位与预览数据。

use std::path::Path;
use std::time::Duration;

use super::*;
use crate::app::Focus;

/// Base64 文本 / 文件解码输入变化后的自动执行防抖窗口（毫秒），与 qraft 一致。
pub(crate) const BASE64_AUTO_DELAY: Duration = Duration::from_millis(400);

impl App {
    /// 返回 Base64 当前方向对应的模式。
    pub(crate) fn toolkit_base64_mode(&self) -> base64::Mode {
        match self.toolkit.action {
            base64::Action::Encode => self.toolkit.mode_encode,
            base64::Action::Decode => self.toolkit.mode_decode,
        }
    }

    /// 当前是否为文件类编码（左侧显示拖放区，不自动执行）。
    pub(crate) fn base64_is_file_encode(&self) -> bool {
        self.toolkit.action == base64::Action::Encode && self.toolkit_base64_mode().is_file()
    }

    /// 当前是否为文件类解码（右侧显示二进制预览面板）。
    pub(crate) fn base64_is_file_decode(&self) -> bool {
        self.toolkit.action == base64::Action::Decode && self.toolkit_base64_mode().is_file()
    }

    /// 当前模式是否由自动执行驱动（文本类编解码与文件类解码；文件编码靠选文件触发）。
    pub(super) fn base64_auto_enabled(&self) -> bool {
        !self.base64_is_file_encode()
    }

    /// 把输入文档当前修订号记为已同步，取消待执行的自动执行。
    pub(super) fn toolkit_base64_mark_synced(&mut self) {
        let revision = self
            .toolkit
            .base64
            .input
            .and_then(|id| self.editor.documents.iter().find(|doc| doc.id == id))
            .map(|doc| doc.revision);
        self.toolkit.base64_seen_revision = revision;
        self.toolkit.base64_auto_due = None;
    }

    /// 安排一次 400ms 后的自动执行（方向 / 模式 / 选项变化后调用）。
    pub(super) fn toolkit_base64_schedule_auto(&mut self) {
        if self.toolkit_page() == Some(ToolId::Base64Codec) && self.base64_auto_enabled() {
            self.toolkit.base64_auto_due = Some(Instant::now() + BASE64_AUTO_DELAY);
        }
    }

    /// 清空输出、二进制结果、已选文件与错误 / 告警（保留输入文本），
    /// 对应 qraft 切换方向 / 模式时的 `resetWorkspace`。
    pub(super) fn toolkit_base64_reset_workspace(&mut self) {
        self.toolkit.binary = None;
        self.toolkit.base64_image = None;
        self.toolkit.file_bytes = None;
        self.toolkit.file_name = None;
        self.toolkit.base64_error = None;
        self.toolkit.base64_error_offset = None;
        self.toolkit.base64_alert = None;
        self.toolkit.base64_report = Base64Report::default();
        self.toolkit.message = None;
        if self.toolkit_page() == Some(ToolId::Base64Codec) {
            self.toolkit_write_output(
                ToolId::Base64Codec,
                t!("tools-base64-output-title"),
                "",
                None,
            );
        }
        self.toolkit_base64_mark_synced();
    }

    /// 运行 Base64 转换：文本类走多模式执行，文件类编码读取已选文件字节；
    /// 文件类解码输出二进制预览数据。
    pub(super) fn toolkit_base64_run(&mut self) {
        let action = self.toolkit.action;
        let mode = self.toolkit_base64_mode();
        let started = Instant::now();
        self.toolkit_base64_mark_synced();
        if action == base64::Action::Encode && mode.is_file() {
            let Some(bytes) = self.toolkit.file_bytes.clone() else {
                self.toolkit.message = Some(toolkit_error(t!("tools-base64-no-file").to_owned()));
                return;
            };
            let name = self.toolkit.file_name.clone().unwrap_or_default();
            let mime = base64::mime_for_name(&name);
            let out =
                base64::encode_bytes(&bytes, self.toolkit.url_safe, self.toolkit.data_url, mime);
            self.toolkit.binary = None;
            self.toolkit.base64_image = None;
            self.toolkit.base64_error = None;
            self.toolkit.base64_error_offset = None;
            self.toolkit.base64_alert = None;
            self.toolkit.message = None;
            self.toolkit.base64_report = Base64Report::default();
            self.toolkit_write_output(
                ToolId::Base64Codec,
                t!("tools-base64-output-title"),
                &out,
                None,
            );
            return;
        }
        let Some(text) = self.toolkit_docs_text(ToolId::Base64Codec) else {
            self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            return;
        };
        // 空输入：与 qraft 的自动路径一致，清空输出与预览但不报错。
        if text.trim().is_empty() {
            self.toolkit.binary = None;
            self.toolkit.base64_image = None;
            self.toolkit.base64_error = None;
            self.toolkit.base64_error_offset = None;
            self.toolkit.base64_alert = None;
            self.toolkit.base64_report = Base64Report::default();
            self.toolkit.message = None;
            self.toolkit_write_output(
                ToolId::Base64Codec,
                t!("tools-base64-output-title"),
                "",
                None,
            );
            return;
        }
        match base64::execute(
            &text,
            action,
            mode,
            self.toolkit.url_safe,
            self.toolkit.strict,
            self.toolkit.hex_upper,
        ) {
            Ok(outcome) => {
                let output_len = outcome
                    .binary
                    .as_ref()
                    .map_or(outcome.text.len(), |binary| binary.bytes.len());
                self.toolkit.base64_report = Base64Report {
                    input_bytes: text.len(),
                    output_bytes: output_len,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                };
                self.toolkit.base64_error = None;
                self.toolkit.base64_error_offset = None;
                self.toolkit.base64_alert = outcome.alert;
                self.toolkit.message = None;
                self.toolkit_base64_reset_media();
                if let Some(binary) = outcome.binary {
                    let summary = format!(
                        "{} · {}",
                        binary.mime,
                        base64::format_bytes(binary.bytes.len()),
                    );
                    self.toolkit.base64_image = base64_preview(&binary);
                    self.toolkit_base64_prepare_media(&binary);
                    self.toolkit.binary = Some(binary);
                    self.toolkit_write_output(
                        ToolId::Base64Codec,
                        t!("tools-base64-output-title"),
                        &summary,
                        None,
                    );
                } else {
                    self.toolkit.binary = None;
                    self.toolkit.base64_image = None;
                    self.toolkit_write_output(
                        ToolId::Base64Codec,
                        t!("tools-base64-output-title"),
                        &outcome.text,
                        None,
                    );
                }
            }
            Err(err) => {
                let prefix = if action == base64::Action::Decode {
                    t!("tools-base64-decode-failed")
                } else {
                    t!("tools-base64-execute-failed")
                };
                let message = format!("{prefix}{}", base64_error(err.clone()));
                self.toolkit.base64_error_offset = base64_error_offset(&err, &text);
                self.toolkit.base64_error = Some(message.clone());
                self.toolkit.base64_alert = None;
                self.toolkit.binary = None;
                self.toolkit.base64_image = None;
                self.toolkit_base64_reset_media();
                self.toolkit.base64_report = Base64Report::default();
                self.toolkit.message = None;
                self.toolkit_write_output(
                    ToolId::Base64Codec,
                    t!("tools-base64-output-title"),
                    &message,
                    None,
                );
            }
        }
    }

    /// 读取一个本地文件到文件类编码模式并立即编码（文件对话框与拖放共用）。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：工具箱的文件来自本机文件对话框或拖放"
    )]
    pub(super) fn toolkit_base64_load_file(&mut self, path: &Path) {
        match std::fs::read(path) {
            Ok(bytes) => {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.toolkit.file_bytes = Some(bytes);
                self.toolkit.file_name = Some(name.clone());
                self.toolkit.binary = None;
                self.toolkit.base64_image = None;
                self.toolkit_base64_reset_media();
                self.toolkit.base64_error = None;
                self.toolkit.base64_error_offset = None;
                self.toolkit.base64_alert = None;
                self.toolkit.message = None;
                self.toolkit_base64_run();
                self.flash(t!("tools-base64-encoded-file", name = name));
                self.request_redraw();
            }
            Err(error) => {
                let prefix = t!("tools-base64-load-failed");
                self.flash(format!("{prefix}{error}"));
                self.toolkit.message = Some(toolkit_error(format!("{prefix}{error}")));
                self.request_redraw();
            }
        }
    }

    /// 批量拖放：图像转换 / PNG 压缩一次拖入多个文件时写入以 `;` 分隔的批量路径并执行。
    pub(crate) fn toolkit_drop_files(&mut self, paths: &[PathBuf], x: f32, y: f32) -> bool {
        if paths.len() > 1
            && matches!(
                self.toolkit_page(),
                Some(ToolId::Generic("image_converter" | "png_compressor"))
            )
            && self.layout.editor.contains(x, y)
        {
            let joined = paths
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(";");
            self.toolkit.simple.fields[0].set_text(&joined);
            self.toolkit.message = None;
            self.simple_run();
            self.request_redraw();
            return true;
        }
        false
    }

    /// 拖放文件到工具页：文本比较按落点窗格装入 A/B 侧；Base64 文件编码读取并立即编码。
    /// 返回是否已处理。
    pub(crate) fn toolkit_drop_file(&mut self, path: &Path, x: f32, y: f32) -> bool {
        if self.toolkit_page() == Some(ToolId::TextCompare) {
            let side = if self
                .toolkit_tool_pane_rect(ToolId::TextCompare, self.toolkit.compare.input, true)
                .is_some_and(|rect| rect.contains(x, y))
            {
                Some(true)
            } else if self
                .toolkit_tool_pane_rect(ToolId::TextCompare, self.toolkit.compare.output, false)
                .is_some_and(|rect| rect.contains(x, y))
            {
                Some(false)
            } else {
                None
            };
            let Some(original) = side else {
                return false;
            };
            if let Ok(text) = read_toolkit_text(path) {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned());
                self.compare_set_side(original, &text, name.as_deref());
                self.request_redraw();
            }
            return true;
        }
        if let Some(ToolId::Generic(id)) = self.toolkit_page() {
            if id == "markdown_editor" {
                if self.layout.editor.w > 0.0 && self.layout.editor.contains(x, y) {
                    let image_ext = path
                        .extension()
                        .and_then(|extension| extension.to_str())
                        .map(str::to_ascii_lowercase)
                        .filter(|ext| matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp"));
                    if let Some(ext) = image_ext
                        && let Ok(bytes) = winc_backend::fs::read(path)
                    {
                        self.markdown_insert_asset(&ext, bytes);
                        return true;
                    }
                    self.markdown_open_path(path);
                    return true;
                }
                return false;
            }
            let extras = super::simple::extras(id);
            if extras.pick.is_none()
                || self.layout.editor.w <= 0.0
                || !self.layout.editor.contains(x, y)
            {
                return false;
            }
            // XML / XSD 测试器：拖入 XML 读入输入文档，拖入 XSD 走路径字段。
            if id == "xml_xsd_tester"
                && path
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("xml"))
            {
                if let Ok(text) = read_toolkit_text(path) {
                    if let Some(input) = self.toolkit.generic.input {
                        self.doc_replace(input, &text);
                    }
                    self.simple_run();
                    self.request_redraw();
                    return true;
                }
                return false;
            }
            self.toolkit_file_opened(path);
            return true;
        }
        if self.toolkit_page() != Some(ToolId::Base64Codec) || !self.base64_is_file_encode() {
            return false;
        }
        let Some(rect) =
            self.toolkit_tool_pane_rect(ToolId::Base64Codec, self.toolkit.base64.input, true)
        else {
            return false;
        };
        if !rect.contains(x, y) {
            return false;
        }
        self.toolkit_base64_load_file(path);
        true
    }

    /// 解码错误的行列（1 基）：由错误字节偏移换算到输入原文。
    pub(crate) fn base64_error_location(&self) -> Option<(usize, usize)> {
        let offset = self.toolkit.base64_error_offset?;
        let input = self.toolkit.base64.input?;
        let text = self.doc_text(input)?;
        Some(offset_to_line_column(&text, offset))
    }

    /// 点击错误定位 chip：聚焦输入窗格并跳到出错的行列。
    pub(super) fn toolkit_base64_jump_to_error(&mut self) {
        let Some(offset) = self.toolkit.base64_error_offset else {
            return;
        };
        let Some(input) = self.toolkit.base64.input else {
            return;
        };
        let Some(text) = self.doc_text(input) else {
            return;
        };
        let mut byte = offset.min(text.len());
        while byte > 0 && !text.is_char_boundary(byte) {
            byte -= 1;
        }
        let position = text[..byte].chars().count();
        if let Some(pane) = self.pane_of_doc(input)
            && pane != self.editor.panes.focused
        {
            self.focus_pane(pane);
        }
        if let Some(index) = self.editor.documents.iter().position(|d| d.id == input) {
            self.editor.documents[index].selection = Selection::point(position);
            self.activate_tab(index);
        }
        self.set_focus(Focus::Editor);
    }

    /// 弹出文件选择框，为 Base64 文件类编码选择文件。
    pub(super) fn toolkit_pick_file(&mut self) {
        let mode = self.toolkit_base64_mode();
        let extensions: Vec<String> = match mode {
            base64::Mode::Image => ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "ico"]
                .map(str::to_owned)
                .to_vec(),
            base64::Mode::Audio => ["mp3", "wav", "ogg", "m4a", "flac", "aac"]
                .map(str::to_owned)
                .to_vec(),
            base64::Mode::Video => ["mp4", "webm", "mov", "mkv", "avi"]
                .map(str::to_owned)
                .to_vec(),
            base64::Mode::Pdf => vec!["pdf".to_owned()],
            _ => Vec::new(),
        };
        self.pick(crate::app::Pick::ToolkitOpen {
            extensions: extensions.into_boxed_slice(),
        });
    }

    /// 弹出保存对话框，把 Base64 解码得到的二进制数据另存为文件。
    pub(super) fn toolkit_save_binary(&mut self) {
        let Some(binary) = self.toolkit.binary.as_ref() else {
            return;
        };
        let name = format!("decoded.{}", mime_ext(binary.mime));
        self.pick(crate::app::Pick::ToolkitSave {
            name: name.into_boxed_str(),
        });
    }

    /// 释放内嵌媒体预览状态（关闭音频设备）。
    pub(super) fn toolkit_base64_reset_media(&mut self) {
        if self
            .toolkit
            .base64_media
            .as_ref()
            .is_some_and(|media| !media.is_video && media.audio_opened)
        {
            media::audio_close();
        }
        self.toolkit.base64_media = None;
    }

    /// 为音频 / 视频解码结果准备内嵌预览（写临时文件并解码视频帧）。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：媒体文件来自用户解码结果，写到临时目录"
    )]
    pub(super) fn toolkit_base64_prepare_media(&mut self, binary: &base64::Binary) {
        if !(binary.mime.starts_with("audio/") || binary.mime.starts_with("video/")) {
            return;
        }
        let dir = std::env::temp_dir().join("winc-toolkit-media");
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let path = dir.join(format!("decoded.{}", mime_ext(binary.mime)));
        if winc_config::files::write_private(&path, &binary.bytes).is_err() {
            return;
        }
        if binary.mime.starts_with("video/") {
            match media::decode_video(&path, 5, 24, 480) {
                Ok((frames, frame_delay)) => {
                    self.toolkit.base64_media = Some(media::MediaPreview {
                        is_video: true,
                        frames,
                        frame_delay,
                        frame_index: 0,
                        playing: false,
                        next_frame: None,
                        audio_playing: false,
                        audio_opened: false,
                        temp_path: path,
                    });
                }
                Err(_) => {
                    // 解码失败仍保留系统播放入口。
                    self.toolkit.base64_media = Some(media::MediaPreview {
                        is_video: false,
                        frames: Vec::new(),
                        frame_delay: std::time::Duration::from_millis(100),
                        frame_index: 0,
                        playing: false,
                        next_frame: None,
                        audio_playing: false,
                        audio_opened: false,
                        temp_path: path,
                    });
                }
            }
        } else {
            self.toolkit.base64_media = Some(media::MediaPreview::audio(path));
        }
    }

    /// 切换内嵌媒体预览的播放 / 暂停。
    pub(super) fn toolkit_base64_toggle_media(&mut self) {
        let Some(media) = self.toolkit.base64_media.as_mut() else {
            self.toolkit_base64_open_media();
            return;
        };
        if media.is_video {
            if media.frames.is_empty() {
                self.toolkit_base64_open_media();
                return;
            }
            media.playing = !media.playing;
            media.next_frame = media.playing.then(std::time::Instant::now);
            self.request_redraw();
            return;
        }
        let result = if media.audio_playing {
            media::audio_pause()
        } else {
            media::audio_play(&media.temp_path, media.audio_opened)
        };
        match result {
            Ok(()) => {
                media.audio_opened = true;
                media.audio_playing = !media.audio_playing;
                self.toolkit.message = None;
            }
            Err(error) => {
                self.toolkit.message = Some(toolkit_error(format!("media playback: {error}")));
            }
        }
        self.request_redraw();
    }

    /// 音频 / 视频解码结果：写出到临时目录并用系统默认播放器打开。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：媒体文件来自用户解码结果，写到临时目录"
    )]
    pub(super) fn toolkit_base64_open_media(&mut self) {
        let Some(binary) = self.toolkit.binary.clone() else {
            return;
        };
        let dir = std::env::temp_dir().join("winc-toolkit-media");
        if let Err(error) = std::fs::create_dir_all(&dir) {
            self.toolkit.message = Some(toolkit_error(format!("create media dir: {error}")));
            self.request_redraw();
            return;
        }
        let path = dir.join(format!("decoded.{}", mime_ext(binary.mime)));
        if let Err(error) = winc_config::files::write_private(&path, &binary.bytes) {
            self.toolkit.message = Some(toolkit_error(format!("write media: {error}")));
            self.request_redraw();
            return;
        }
        match crate::system::open_with_default_app(&path) {
            Ok(()) => {
                self.toolkit.message = Some(ToolMessage {
                    text: format!("Opened in system player: {}", path.display()),
                    error: false,
                });
            }
            Err(error) => {
                self.toolkit.message = Some(toolkit_error(format!("open media player: {error}")));
            }
        }
        self.request_redraw();
    }
}

/// 读取工具箱使用的文本文件：沿用编辑器的编码识别（UTF-8/UTF-16/GBK/Big5 等），
/// 与 Tauri 参考壳经 `fs_read_text_file_encoded` 读取的容错一致。
#[allow(
    clippy::disallowed_methods,
    reason = "只访问本机：工具箱的文件来自本机文件对话框或拖放"
)]
pub(super) fn read_toolkit_text(path: &Path) -> Result<String, std::io::Error> {
    let bytes = std::fs::read(path)?;
    let (text, _) = winc_editor::encoding::decode_unknown(&bytes);
    Ok(text)
}

/// 把 UTF-8 字节偏移换算为 1 基的 `(行, 列)`。
pub(crate) fn offset_to_line_column(text: &str, offset: usize) -> (usize, usize) {
    let mut byte = offset.min(text.len());
    while byte > 0 && !text.is_char_boundary(byte) {
        byte -= 1;
    }
    let before = &text[..byte];
    let line = before.bytes().filter(|&b| b == b'\n').count() + 1;
    let column = before
        .rsplit_once('\n')
        .map_or(before, |(_, tail)| tail)
        .chars()
        .count()
        + 1;
    (line, column)
}

/// 从 Base64 错误中提取原始输入中的字节偏移（供错误定位 chip 使用）。
fn base64_error_offset(err: &base64::Base64Error, input: &str) -> Option<usize> {
    match err {
        base64::Base64Error::InvalidCharacter { index, .. } => {
            input.char_indices().nth(*index).map(|(offset, _)| offset)
        }
        base64::Base64Error::InvalidBase64(message) => {
            let (_, offset) = message.rsplit_once("[offset=")?;
            offset.trim_end_matches(']').parse().ok()
        }
        _ => None,
    }
}

/// 返回 MIME 对应的默认扩展名（二进制解码另存为时使用）。
pub(crate) fn mime_ext(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/bmp" => "bmp",
        "image/svg+xml" => "svg",
        "image/x-icon" => "ico",
        "application/pdf" => "pdf",
        "audio/mpeg" => "mp3",
        "audio/wav" => "wav",
        "audio/ogg" => "ogg",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        _ => "bin",
    }
}

/// 解码二进制结果的预览位图：图片直接解码，PDF 渲染第一页，其他类型退回文件卡片。
fn base64_preview(binary: &base64::Binary) -> Option<winc_preview::image::Pixels> {
    if binary.mime.starts_with("image/") {
        return winc_preview::image::decode_bytes(&binary.bytes).ok();
    }
    if binary.mime != "application/pdf" {
        return None;
    }
    let document = winc_preview::pdf::Document::from_bytes(&binary.bytes).ok()?;
    let page = document.pages().first()?;
    if page.width <= 0.0 || page.height <= 0.0 {
        return None;
    }
    let width = 900_u32;
    let height = ((f64::from(width) * page.height / page.width).round() as u32).clamp(1, 1600);
    document.render(0, width, height).ok()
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
        base64::Base64Error::InvalidHex(message)
        | base64::Base64Error::InvalidData(message)
        | base64::Base64Error::InvalidBase64(message) => message,
    }
}
