//! 开发者工具箱：Base64 转换器的运行、文件读写与错误文案。

use super::*;

impl App {
    /// 返回 Base64 当前方向对应的模式。
    pub(crate) fn toolkit_base64_mode(&self) -> base64::Mode {
        match self.toolkit.action {
            base64::Action::Encode => self.toolkit.mode_encode,
            base64::Action::Decode => self.toolkit.mode_decode,
        }
    }

    /// 运行 Base64 转换：文本类走多模式执行，文件类编码读取已选文件字节。
    pub(super) fn toolkit_base64_run(&mut self) {
        let action = self.toolkit.action;
        let mut mode = self.toolkit_base64_mode();
        if action == base64::Action::Decode
            && matches!(
                mode,
                base64::Mode::Text | base64::Mode::Url | base64::Mode::Css | base64::Mode::Html
            )
            && self.toolkit.format == base64::OutputFormat::Hex
        {
            mode = base64::Mode::Hex;
        }
        let started = Instant::now();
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
            self.toolkit.message = None;
            self.toolkit.base64_report = Base64Report {
                input_bytes: bytes.len(),
                output_bytes: out.len(),
                elapsed_ms: started.elapsed().as_millis() as u64,
            };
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
                let alert = outcome.alert.map(|text| ToolMessage { text, error: false });
                if let Some(binary) = outcome.binary {
                    let summary = format!(
                        "{} · {}",
                        binary.mime,
                        base64::format_bytes(binary.bytes.len()),
                    );
                    self.toolkit.binary = Some(binary);
                    self.toolkit.message = alert;
                    self.toolkit_write_output(
                        ToolId::Base64Codec,
                        t!("tools-base64-output-title"),
                        &summary,
                        None,
                    );
                } else {
                    self.toolkit.binary = None;
                    self.toolkit.message = alert;
                    self.toolkit_write_output(
                        ToolId::Base64Codec,
                        t!("tools-base64-output-title"),
                        &outcome.text,
                        None,
                    );
                }
            }
            Err(err) => self.toolkit.message = Some(toolkit_error(base64_error(err))),
        }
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
}

/// 返回 MIME 对应的默认扩展名（二进制解码另存为时使用）。
fn mime_ext(mime: &str) -> &'static str {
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
