//! 工具箱的文件读写、历史记录、输入替换与输出复制等公共操作。

use std::path::Path;

use winc_editor::panes::PaneId;

use super::*;

/// 路径扩展名是否在允许列表内（大小写不敏感）。
fn extension_allowed(path: &Path, extensions: &[&str]) -> bool {
    let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
        return false;
    };
    extensions
        .iter()
        .any(|allowed| ext.eq_ignore_ascii_case(allowed))
}

/// 从窗口外打开的文件按扩展名映射到对应工具（与 qraft 的 `open-file-routing` 同口径）。
///
/// `allow_markdown` 为 `false` 时 `.md` 不映射，留在编辑器中打开（拖入编辑区时用户意图直接编辑）。
fn external_tool_for_path(path: &Path, allow_markdown: bool) -> Option<ToolId> {
    let ext = path.extension().and_then(|ext| ext.to_str())?;
    let ext = ext.to_ascii_lowercase();
    let id = match ext.as_str() {
        "md" | "markdown" | "mdx" if allow_markdown => "markdown_editor",
        "pdf" => "pdf_editor",
        "docx" | "docm" | "xlsx" | "xlsm" | "pptx" | "pptm" | "doc" | "xls" | "ppt" => {
            "office_editor"
        }
        _ => return None,
    };
    ToolId::from_id(id)
}

impl App {
    /// 图片 / 视频类通用工具：把剪贴板中的图片文件或原始图片粘贴为工具输入源。
    ///
    /// 与 qraft 一致，仅拦截支持图片/视频的工具；剪贴板中有文本时仍按普通文本粘贴。
    /// 返回是否已作为工具输入处理。
    pub(in crate::app) fn toolkit_paste_media(&mut self) -> bool {
        let Some(ToolId::Generic(id)) = self.toolkit_page() else {
            return false;
        };
        if !matches!(
            id,
            "color_blindness_simulator"
                | "image_converter"
                | "image_metadata"
                | "png_compressor"
                | "qrcode_tool"
                | "video_to_gif"
        ) {
            return false;
        }
        let Some(pick) = super::simple::extras(id).pick else {
            return false;
        };
        if pick.folder {
            return false;
        }
        let batch = matches!(id, "image_converter" | "png_compressor");
        let mut paths: Vec<PathBuf> = Vec::new();
        for file in self.clipboard_files() {
            if !extension_allowed(&file, pick.extensions) {
                continue;
            }
            paths.push(file);
            if !batch {
                break;
            }
        }
        if paths.is_empty() {
            // 与编辑器粘贴一致：同时有文本和图片时优先文本。
            if self.clipboard_text().is_some_and(|text| !text.is_empty()) {
                return false;
            }
            if !extension_allowed(Path::new("clipboard.png"), pick.extensions) {
                return false;
            }
            let Some(png) = self.clipboard.png() else {
                return false;
            };
            let Some(path) = self.save_pasted_png(png) else {
                return false;
            };
            paths.push(path);
        }
        if id == "qrcode_tool" {
            self.toolkit.simple.choices[0] = 1;
        }
        let value = if batch {
            paths
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(";")
        } else {
            paths[0].to_string_lossy().into_owned()
        };
        self.toolkit.simple.fields[pick.field].set_text(&value);
        self.toolkit.message = None;
        if pick.auto_run {
            self.simple_run();
        }
        self.request_redraw();
        true
    }

    /// 把剪贴板原始图片（PNG）保存到应用数据目录下的 `pasted-images/`。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：剪贴板图片写入应用自己的数据目录"
    )]
    fn save_pasted_png(&mut self, png: Vec<u8>) -> Option<PathBuf> {
        let base = self
            .toolkit
            .prefs_path
            .as_ref()
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| std::env::temp_dir().join("winc-toolkit"));
        let dir = base.join("pasted-images");
        if let Err(error) = std::fs::create_dir_all(&dir) {
            self.toolkit.message = Some(toolkit_error(format!("create images dir: {error}")));
            return None;
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_millis());
        let path = dir.join(format!("pasted-{stamp}.png"));
        if let Err(error) = winc_config::files::write_private(&path, &png) {
            self.toolkit.message = Some(toolkit_error(format!("save pasted image: {error}")));
            return None;
        }
        Some(path)
    }

    /// 从窗口外打开的文件按扩展名分流到 Markdown / PDF / Office 工具。
    ///
    /// `allow_markdown` 为 `false` 时 `.md` 仍交给编辑器（拖入编辑区时用户意图直接编辑）；
    /// 远端路径与未启用工具箱时不分流，保持原有编辑器打开路径。返回是否已交给工具打开。
    pub(in crate::app) fn toolkit_open_external_path(
        &mut self,
        path: &Path,
        allow_markdown: bool,
    ) -> bool {
        if !self.tools_enabled() || self.toolkit.standalone || winc_backend::is_remote(path) {
            return false;
        }
        let Some(tool) = external_tool_for_path(path, allow_markdown) else {
            return false;
        };
        if !winc_backend::fs::is_file(path) {
            return false;
        }
        if self.toolkit.active != Some(tool) {
            self.toolkit_open(tool);
        }
        self.toolkit_file_opened(path);
        self.relayout();
        self.request_redraw();
        true
    }

    /// 文件选择完成：JSON 读入文本、Base64 读入字节并立即编码。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：工具箱的文件来自本机文件对话框"
    )]
    pub(in crate::app) fn toolkit_file_opened(&mut self, path: &Path) {
        match self.toolkit.active {
            Some(ToolId::JsonFormatter) => match codec::read_toolkit_text(path) {
                Ok(text) => {
                    if let Some(input) = self.toolkit.json.input {
                        self.doc_replace(input, &text);
                        self.json_mark_input_synced();
                    }
                    self.toolkit.message = None;
                    self.toolkit.json_repair_report = None;
                    self.toolkit_format(false);
                    self.request_redraw();
                }
                Err(error) => {
                    let prefix = t!("tools-json-parse-failed");
                    self.toolkit.json_repair_report = Some(format!("{prefix}{error}"));
                    self.request_redraw();
                }
            },
            Some(ToolId::Base64Codec) => self.toolkit_base64_load_file(path),
            Some(ToolId::TextCompare) => match codec::read_toolkit_text(path) {
                Ok(text) => {
                    let side_b = self.toolkit.compare_open_side.take().unwrap_or(false);
                    let name = path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned());
                    self.compare_set_side(!side_b, &text, name.as_deref());
                    self.toolkit.message = None;
                    self.request_redraw();
                }
                Err(error) => {
                    self.toolkit.message = Some(toolkit_error(format!("{error}")));
                    self.request_redraw();
                }
            },
            Some(ToolId::Generic("gzip_codec")) => self.gzip_open_file(path),
            Some(ToolId::Generic("markdown_editor")) => self.markdown_open_path(path),
            Some(ToolId::Generic(id)) if super::simple::uses_file_tabs(id) => {
                self.simple_file_tab_open(id, path);
            }
            Some(ToolId::Generic(id)) => {
                let Some(pick) = super::simple::extras(id).pick else {
                    return;
                };
                // 二维码工具拖入图片时自动切到扫描模式（与 qraft 一致）。
                if id == "qrcode_tool" {
                    self.toolkit.simple.choices[0] = 1;
                }
                let value = path.to_string_lossy();
                self.toolkit.simple.fields[pick.field].set_text(&value);
                self.toolkit.message = None;
                if pick.auto_run {
                    self.simple_run();
                }
                self.request_redraw();
            }
            _ => {}
        }
    }

    /// `GZip` 文件模式：压缩任意文件为 `.gz`，或解压 `.gz` 为 UTF-8 文本字节。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：GZip 文件来自本机文件对话框/拖放"
    )]
    fn gzip_open_file(&mut self, path: &Path) {
        let tool = ToolId::Generic("gzip_codec");
        if self.toolkit.active != Some(tool) {
            return;
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".to_owned());
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                let message = format!("read file: {error}");
                self.toolkit.message = Some(toolkit_error(message.clone()));
                self.toolkit_write_output(tool, t!("tools-output"), &message, None);
                self.request_redraw();
                return;
            }
        };
        let compress = self.toolkit.simple.choices[0] == 0;
        let result: Result<(String, Vec<u8>, String), String> = if compress {
            winc_toolkit::codec_tools::gzip_encode_bytes(&bytes).map(|out| {
                let before = bytes.len();
                let after = out.len();
                let saving = if before == 0 {
                    0.0
                } else {
                    (1.0 - after as f64 / before as f64) * 100.0
                };
                let out_name = format!("{name}.gz");
                let report = format!(
                    "File: {out_name}\nBefore: {before} bytes\nAfter: {after} bytes\nSaving: {saving:.1}%"
                );
                (out_name, out, report)
            })
        } else if bytes.is_empty() {
            Err("empty file".into())
        } else {
            winc_toolkit::codec_tools::gzip_decode_bytes_text(&bytes).map(|text| {
                let out_name = if name.to_ascii_lowercase().ends_with(".gz") {
                    name[..name.len() - 3].to_owned()
                } else {
                    format!("{name}.out")
                };
                let out = text.into_bytes();
                let report = format!(
                    "File: {out_name}\nBefore: {} bytes\nAfter: {} bytes",
                    bytes.len(),
                    out.len()
                );
                (out_name, out, report)
            })
        };
        match result {
            Ok((out_name, out, report)) => {
                self.toolkit.gzip_result = Some((out_name, out));
                self.toolkit.simple.fields[0].set_text(&path.to_string_lossy());
                self.toolkit.message = None;
                self.toolkit_write_output(tool, t!("tools-output"), &report, None);
            }
            Err(error) => {
                self.toolkit.gzip_result = None;
                self.toolkit.message = Some(toolkit_error(error.clone()));
                self.toolkit_write_output(tool, t!("tools-output"), &error, None);
            }
        }
        self.request_redraw();
    }

    /// 另存为完成：把补丁、Base64 二进制或通用工具输出写入文件。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：工具箱的保存路径来自本机文件对话框"
    )]
    pub(in crate::app) fn toolkit_file_saved(&mut self, path: &Path) {
        if let Some(text) = self.toolkit.markdown_export_text.take() {
            match winc_config::files::write_private(path, &text) {
                Ok(()) => {
                    let text = t!("tools-base64-saved-to", path = path.display().to_string());
                    self.flash(text.clone());
                    self.toolkit.message = Some(ToolMessage { text, error: false });
                }
                Err(error) => {
                    let prefix = t!("tools-base64-save-failed");
                    self.flash(format!("{prefix}{error}"));
                    self.toolkit.message = Some(toolkit_error(format!("{prefix}{error}")));
                }
            }
            self.request_redraw();
            return;
        }
        if let Some(ToolId::Generic(id)) = self.toolkit.active {
            if id == "markdown_editor" && self.toolkit.markdown_save_doc {
                self.markdown_file_saved(path);
                return;
            }
            // 表格预览「导出 CSV」：按当前排序与完整行写出，不经过输出文本。
            if self.toolkit.simple_table_export {
                self.toolkit.simple_table_export = false;
                let content = if let Some(SimplePreview::Table(table)) =
                    self.toolkit.simple_preview.as_ref()
                {
                    Some(simple::simple_table_delimited(table, ','))
                } else {
                    None
                };
                if let Some(content) = content {
                    let result = winc_config::files::write_private(path, &content)
                        .map_err(|error| error.to_string());
                    match result {
                        Ok(()) => {
                            let text =
                                t!("tools-base64-saved-to", path = path.display().to_string());
                            self.flash(text.clone());
                            self.toolkit.message = Some(ToolMessage { text, error: false });
                        }
                        Err(error) => {
                            let prefix = t!("tools-base64-save-failed");
                            self.flash(format!("{prefix}{error}"));
                            self.toolkit.message = Some(toolkit_error(format!("{prefix}{error}")));
                        }
                    }
                    self.request_redraw();
                    return;
                }
            }
            // 图像 / 视频工具：另存为复制已生成的产物文件（源文件旁的结果文件）。
            if matches!(
                id,
                "image_converter" | "png_compressor" | "color_blindness_simulator" | "video_to_gif"
            ) {
                let source = self.toolkit.simple.fields[0].text().trim().to_owned();
                // 批量结果：每个产物按自身文件名写入所选保存路径所在目录（对应 qraft 的“全部下载”）。
                let batch: Vec<&str> = source
                    .split(';')
                    .map(str::trim)
                    .filter(|item| !item.is_empty())
                    .collect();
                if batch.len() > 1 && matches!(id, "image_converter" | "png_compressor") {
                    let dir = path
                        .parent()
                        .filter(|parent| !parent.as_os_str().is_empty())
                        .unwrap_or_else(|| Path::new("."))
                        .to_path_buf();
                    let (mut saved, mut failed) = (0_usize, Vec::new());
                    for item in &batch {
                        let generated = if id == "image_converter" {
                            winc_toolkit::extra_tools::image_converter_output_path(
                                item,
                                self.toolkit.simple.choices[0],
                            )
                        } else {
                            Some(winc_toolkit::extra_tools::png_compressor_output_path(
                                item,
                                self.toolkit.simple.choices[0] == 1,
                            ))
                        };
                        let Some(generated) = generated else {
                            failed.push(format!("{item}: unsupported output format"));
                            continue;
                        };
                        let Some(name) = generated.file_name() else {
                            failed.push(format!("{item}: missing output file"));
                            continue;
                        };
                        let target = dir.join(name);
                        match std::fs::read(&generated)
                            .map_err(|error| error.to_string())
                            .and_then(|bytes| {
                                winc_config::files::write_private(&target, &bytes)
                                    .map_err(|error| error.to_string())
                            }) {
                            Ok(()) => saved += 1,
                            Err(error) => {
                                failed.push(format!("{}: {error}", name.to_string_lossy()))
                            }
                        }
                    }
                    let text = if failed.is_empty() {
                        t!(
                            "tools-batch-saved",
                            count = saved as u64,
                            dir = dir.display().to_string()
                        )
                    } else {
                        t!(
                            "tools-batch-save-partial",
                            count = saved as u64,
                            dir = dir.display().to_string(),
                            failed = failed.join("; ")
                        )
                    };
                    if failed.is_empty() {
                        self.flash(text.clone());
                        self.toolkit.message = Some(ToolMessage { text, error: false });
                    } else {
                        self.flash(text.clone());
                        self.toolkit.message = Some(toolkit_error(text));
                    }
                    self.request_redraw();
                    return;
                }
                let generated = match id {
                    "image_converter" => winc_toolkit::extra_tools::image_converter_output_path(
                        &source,
                        self.toolkit.simple.choices[0],
                    ),
                    "png_compressor" => {
                        Some(winc_toolkit::extra_tools::png_compressor_output_path(
                            &source,
                            self.toolkit.simple.choices[0] == 1,
                        ))
                    }
                    "color_blindness_simulator" => Some(
                        winc_toolkit::extra_tools::color_blindness_output_path(&source),
                    ),
                    _ => Some(winc_toolkit::extra_tools::video_gif_output_path(&source)),
                };
                let result = match generated {
                    Some(generated) => std::fs::read(&generated)
                        .map_err(|error| format!("read result: {error}"))
                        .and_then(|bytes| {
                            winc_config::files::write_private(path, &bytes)
                                .map_err(|error| format!("write result: {error}"))
                        }),
                    None => Err("unsupported image output format".to_owned()),
                };
                match result {
                    Ok(()) => {
                        let text = t!("tools-base64-saved-to", path = path.display().to_string());
                        self.flash(text.clone());
                        self.toolkit.message = Some(ToolMessage { text, error: false });
                    }
                    Err(error) => {
                        let prefix = t!("tools-base64-save-failed");
                        self.flash(format!("{prefix}{error}"));
                        self.toolkit.message = Some(toolkit_error(format!("{prefix}{error}")));
                    }
                }
                self.request_redraw();
                return;
            }
            // 二维码生成结果保存为 .png 时写出真实 PNG 字节；其余扩展名仍保存文本 SVG。
            let png = id == "qrcode_tool"
                && self.toolkit.simple.choices[0] == 0
                && path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
            let result = if let Some((_, bytes)) = self.toolkit.gzip_result.as_ref() {
                winc_config::files::write_private(path, bytes)
                    .map_err(|error| format!("write gzip: {error}"))
            } else if png {
                let input = self
                    .toolkit
                    .generic
                    .input
                    .and_then(|id| self.doc_text(id))
                    .unwrap_or_default();
                let ec = winc_toolkit::utility_tools::QrEcLevel::from_index(
                    self.toolkit.simple.choices[1],
                );
                winc_toolkit::utility_tools::qrcode_png_with(&input, ec, 1024).and_then(|bytes| {
                    winc_config::files::write_private(path, &bytes)
                        .map_err(|error| format!("write image: {error}"))
                })
            } else {
                let Some(text) = self.toolkit.generic.output.and_then(|id| self.doc_text(id))
                else {
                    return;
                };
                // 重复检测导出与 qraft 一致：UTF-8 BOM + `Value\tCount` 表头，便于表格软件直接打开。
                let content = if id == "json_array_table"
                    && let Some(SimplePreview::Table(table)) = self.toolkit.simple_preview.as_ref()
                {
                    match self.toolkit.simple.choices[0] {
                        0 => simple::simple_table_markdown(table),
                        1 => simple::simple_table_delimited(table, '\t'),
                        _ => simple::simple_table_delimited(table, ','),
                    }
                } else if id == "duplicate_detector" && !text.is_empty() {
                    format!("\u{feff}Value\tCount\n{text}")
                } else {
                    text
                };
                winc_config::files::write_private(path, &content).map_err(|error| error.to_string())
            };
            match result {
                Ok(()) => {
                    let text = t!("tools-base64-saved-to", path = path.display().to_string());
                    self.flash(text.clone());
                    self.toolkit.message = Some(ToolMessage { text, error: false });
                }
                Err(error) => {
                    let prefix = t!("tools-base64-save-failed");
                    self.flash(format!("{prefix}{error}"));
                    self.toolkit.message = Some(toolkit_error(format!("{prefix}{error}")));
                }
            }
            self.request_redraw();
            return;
        }
        if self.toolkit.active == Some(ToolId::TextCompare)
            && let Some(patch) = self.toolkit.compare_patch.take()
        {
            match winc_config::files::write_private(path, patch) {
                Ok(()) => {
                    let text = t!("tools-base64-saved-to", path = path.display().to_string());
                    self.flash(text.clone());
                    self.toolkit.message = Some(ToolMessage { text, error: false });
                }
                Err(error) => {
                    let prefix = t!("tools-base64-save-failed");
                    self.flash(format!("{prefix}{error}"));
                    self.toolkit.message = Some(toolkit_error(format!("{prefix}{error}")));
                }
            }
            self.request_redraw();
            return;
        }
        let Some(binary) = self.toolkit.binary.as_ref() else {
            return;
        };
        match winc_config::files::write_private(path, &binary.bytes) {
            Ok(()) => {
                let text = t!("tools-base64-saved-to", path = path.display().to_string());
                self.flash(text.clone());
                self.toolkit.message = Some(ToolMessage { text, error: false });
            }
            Err(error) => {
                let prefix = t!("tools-base64-save-failed");
                self.flash(format!("{prefix}{error}"));
                self.toolkit.message = Some(toolkit_error(format!("{prefix}{error}")));
            }
        }
        self.request_redraw();
    }

    /// 把输入文档整体替换为 `text`。
    pub(super) fn doc_replace(&mut self, id: DocumentId, text: &str) -> bool {
        let Some(doc) = self.editor.documents.iter_mut().find(|doc| doc.id == id) else {
            return false;
        };
        let end = doc.text().rope().map(|rope| rope.len_chars()).unwrap_or(0);
        let after = Selection::point(text.chars().count());
        doc.replace_text_range(0..end, text.to_owned(), after)
    }

    /// 记录一条 JSON 历史（自动格式化成功后、保存当前或关闭前）。
    pub(super) fn toolkit_record_history(&mut self, content: &str) {
        let now = now_millis();
        self.toolkit.json_history_next = self.toolkit.json_history_next.wrapping_add(1);
        let id = format!("{now}-{}", self.toolkit.json_history_next);
        if json_ops::record_history(&mut self.toolkit.json_history, content, now, id) {
            prefs::schedule_save(self);
        }
    }

    /// 把当前输入保存为一条历史记录。
    pub(super) fn toolkit_history_save(&mut self) {
        if let Some(text) = self.toolkit_docs_text(ToolId::JsonFormatter)
            && !text.trim().is_empty()
        {
            self.toolkit_record_history(&text);
        }
    }

    /// 恢复一条历史：当前文档为空（或没有文档）时填入当前文档，否则新建 Tab 承载，
    /// 避免覆盖未保存内容；随后立即格式化并关闭历史面板。
    pub(super) fn toolkit_history_restore(&mut self, index: usize) {
        let Some(entry) = self.toolkit.json_history.get(index).cloned() else {
            return;
        };
        self.json_ensure_docs();
        let current_empty = self
            .json_active_doc()
            .is_none_or(|doc| doc.content.trim().is_empty());
        if current_empty {
            self.json_set_active_content(&entry.content);
        } else {
            self.json_new_doc(&entry.content);
        }
        self.toolkit.json_history_open = false;
        self.toolkit.json_history_confirm = None;
        self.toolkit_format(false);
    }

    /// 清空 JSON 输入、输出与查询结果。
    pub(super) fn toolkit_clear(&mut self) {
        if let Some(input) = self.toolkit.json.input {
            self.doc_replace(input, "");
            self.json_mark_input_synced();
        }
        if let Some(index) = self.json_active_index() {
            self.toolkit.json_docs[index].update_content("");
            self.toolkit.json_docs[index].content.clear();
            prefs::schedule_save(self);
        }
        self.toolkit.json_report = JsonReport::default();
        self.toolkit.json_repair_report = None;
        self.toolkit.json_precision.clear();
        self.toolkit.json_query_key = None;
        self.toolkit.message = None;
        self.toolkit.query_result.clear();
        self.toolkit.query_error = None;
        self.toolkit.query_ran = false;
        self.toolkit.query_count = 0;
        self.toolkit.query_scroll = 0.0;
        self.toolkit.query_max_scroll = 0.0;
        let language = self.editor.find_language("json");
        self.toolkit_write_output(
            ToolId::JsonFormatter,
            t!("tools-json-output-title"),
            "",
            language,
        );
    }

    /// 跳到输入文档中出错的行列（点击错误定位按钮）。
    pub(super) fn toolkit_jump_to_error(&mut self) {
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
    pub(super) fn pane_of_doc(&self, id: DocumentId) -> Option<PaneId> {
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
    pub(super) fn toolkit_write_output(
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
        if tool == ToolId::Generic("office_editor") {
            self.editor.make_output_editable(id);
        }
        if tool == ToolId::JsonFormatter {
            self.toolkit.tree = None;
            self.toolkit.tree_scroll = 0.0;
            self.toolkit.tree_max_scroll = 0.0;
            if self.toolkit.json_view == JsonView::Tree {
                self.toolkit_rebuild_tree();
            }
        }
    }

    /// 复制当前工具的输出到剪贴板；JSONPath 视图复制查询结果。
    pub(super) fn toolkit_copy(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        if tool == ToolId::JsonFormatter && self.toolkit.json_view == JsonView::JsonPath {
            if self.toolkit.query_result.is_empty() {
                return;
            }
            let text = self.toolkit.query_result.clone();
            self.set_clipboard(text, false);
            self.flash(t!("tools-copied"));
            return;
        }
        let output = match tool {
            ToolId::JsonFormatter => self.toolkit.json.output,
            ToolId::Base64Codec => self.toolkit.base64.output,
            ToolId::TextCompare => None,
            ToolId::Generic(_) => self.toolkit.generic.output,
        };
        let Some(text) = output.and_then(|id| self.doc_text(id)) else {
            return;
        };
        self.set_clipboard(text, false);
        self.flash(t!("tools-copied"));
    }
}
