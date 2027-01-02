//! 开发者工具箱：JSON 格式化器的操作、树形视图、JSONPath 查询与「发送到」。

use super::*;

impl App {
    /// 格式化 JSON：先做智能解析（JSON / JSON5 / YAML / TOML / XML / Properties / URL 参数），
    /// 再按当前缩进输出；`compact` 为真时压缩为单行。结果写入输出文档，并记录统计或错误位置。
    pub(super) fn toolkit_format(&mut self, compact: bool) {
        self.json_sync_active_content();
        self.json_mark_input_synced();
        let Some(text) = self.toolkit_docs_text(ToolId::JsonFormatter) else {
            self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            return;
        };
        let started = Instant::now();
        let title = t!("tools-json-output-title");
        self.toolkit.message = None;
        if text.trim().is_empty() {
            self.toolkit.json_report = JsonReport::default();
            self.toolkit.json_precision.clear();
            let language = self.editor.find_language("json");
            self.toolkit_write_output(ToolId::JsonFormatter, title, "", language);
            return;
        }
        match json_ops::parse_smart(&text) {
            Ok(value) => {
                let rendered = if compact {
                    serde_json::to_string(&value)
                } else {
                    pretty_value(&value, self.json_resolved_indent())
                };
                match rendered {
                    Ok(out) => {
                        let precision = json_ops::find_json_precision_issues(&text);
                        self.toolkit.json_report = JsonReport {
                            stats: Some(collect_stats(&value)),
                            error: None,
                            diagnostic: None,
                            input_bytes: text.len(),
                            output_bytes: out.len(),
                            elapsed_ms: started.elapsed().as_millis() as u64,
                        };
                        self.toolkit.json_precision = precision;
                        self.toolkit.json_precision_open = false;
                        self.toolkit.json_precision_anchor = None;
                        let language = self.editor.find_language("json");
                        self.toolkit_write_output(ToolId::JsonFormatter, title, &out, language);
                        self.toolkit_record_history(&text);
                    }
                    Err(err) => {
                        let err = err.to_string();
                        let prefix = t!("tools-json-format-failed");
                        let message = format!("{prefix}{err}");
                        self.toolkit.json_precision.clear();
                        self.toolkit.json_report = JsonReport {
                            stats: None,
                            error: parse_error_location(&err)
                                .map(|(line, column)| json::JsonError::Syntax { line, column }),
                            diagnostic: None,
                            input_bytes: text.len(),
                            output_bytes: message.len(),
                            elapsed_ms: started.elapsed().as_millis() as u64,
                        };
                        self.toolkit_write_output(ToolId::JsonFormatter, title, &message, None);
                    }
                }
            }
            Err(err) => {
                let prefix = t!("tools-json-format-failed");
                let message = format!("{prefix}{err}");
                let diagnostic = json_repair::locate_json_error(&text);
                let error = diagnostic
                    .as_ref()
                    .map(|found| json::JsonError::Syntax {
                        line: found.line as usize,
                        column: found.column as usize,
                    })
                    .or_else(|| {
                        parse_error_location(&err)
                            .map(|(line, column)| json::JsonError::Syntax { line, column })
                    });
                self.toolkit.json_precision.clear();
                self.toolkit.json_report = JsonReport {
                    stats: None,
                    error,
                    diagnostic: diagnostic.as_ref().map(|found| found.kind),
                    input_bytes: text.len(),
                    output_bytes: message.len(),
                    elapsed_ms: started.elapsed().as_millis() as u64,
                };
                self.toolkit_write_output(ToolId::JsonFormatter, title, &message, None);
            }
        }
    }

    /// 显式「修复 JSON」：只做语法确定的变换，修不动时如实报告。
    pub(super) fn toolkit_repair(&mut self) {
        let Some(text) = self.toolkit_docs_text(ToolId::JsonFormatter) else {
            self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            return;
        };
        if text.trim().is_empty() {
            return;
        }
        if !json_ops::is_json_like(&text) {
            self.toolkit.message = None;
            self.toolkit.json_repair_report = Some(t!("tools-json-repair-not-json").to_owned());
            return;
        }
        let result = json_repair::repair_json(&text);
        if result.fixed {
            if result.text != text
                && let Some(input) = self.toolkit.json.input
            {
                self.doc_replace(input, &result.text);
                self.json_mark_input_synced();
            }
            let count: usize = result.actions.iter().map(|action| action.count).sum();
            self.toolkit_format(false);
            self.toolkit.message = None;
            self.toolkit.json_repair_report = (count > 0)
                .then(|| t!("tools-json-repair-applied", count = count as u64).to_owned());
        } else {
            self.toolkit.message = None;
            self.toolkit.json_repair_report = Some(t!("tools-json-repair-failed").to_owned());
        }
    }

    /// 把输入转义为 JSON 字符串字面量，写入输出文档。
    pub(super) fn toolkit_escape(&mut self) {
        let Some(text) = self.toolkit_docs_text(ToolId::JsonFormatter) else {
            self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            return;
        };
        if text.trim().is_empty() {
            return;
        }
        let out = json_ops::escape_json_string(&text);
        self.toolkit.json_report = JsonReport::default();
        self.toolkit.json_precision.clear();
        self.toolkit.json_query_key = None;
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
    pub(super) fn toolkit_unescape(&mut self) {
        let Some(text) = self.toolkit_docs_text(ToolId::JsonFormatter) else {
            self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            return;
        };
        if text.trim().is_empty() {
            return;
        }
        let (out, language) = match json_ops::unescape_json_string(&text) {
            Ok(out) => (out, self.editor.find_language("json")),
            Err(_) => (t!("tools-json-unescape-failed").to_owned(), None),
        };
        self.toolkit.json_report = JsonReport::default();
        self.toolkit.json_precision.clear();
        self.toolkit.json_query_key = None;
        self.toolkit.message = None;
        self.toolkit_write_output(
            ToolId::JsonFormatter,
            t!("tools-json-output-title"),
            &out,
            language,
        );
    }

    /// 展开字符串叶子里的嵌套 JSON，写回输入后再格式化。
    pub(super) fn toolkit_expand_nested(&mut self) {
        let Some(text) = self.toolkit_docs_text(ToolId::JsonFormatter) else {
            self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            return;
        };
        if text.trim().is_empty() {
            return;
        }
        let parsed = match json_ops::parse_smart(&text) {
            Ok(value) => value,
            Err(error) => {
                let prefix = t!("tools-json-parse-failed");
                self.toolkit.message = None;
                self.toolkit.json_repair_report = Some(format!("{prefix}{error}"));
                return;
            }
        };
        let (expanded, count) = json_ops::expand_nested_json(&parsed);
        if count == 0 {
            self.toolkit.message = None;
            self.toolkit.json_repair_report = Some(t!("tools-json-expand-none").to_owned());
            return;
        }
        if let Ok(pretty) = pretty_value(&expanded, self.json_resolved_indent())
            && let Some(input) = self.toolkit.json.input
        {
            self.doc_replace(input, &pretty);
            self.json_mark_input_synced();
        }
        self.toolkit_format(false);
        self.toolkit.message = None;
        self.toolkit.json_repair_report =
            Some(t!("tools-json-expand-applied", count = count as u64).to_owned());
    }

    /// 按指定模式排序键；结果写入输出框。
    pub(super) fn toolkit_sort_by(&mut self, mode: SortMode, descending: bool) {
        let Some(text) = self.toolkit_docs_text(ToolId::JsonFormatter) else {
            self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            return;
        };
        if text.trim().is_empty() {
            return;
        }
        let value = match json_ops::parse_smart(&text) {
            Ok(value) => value,
            Err(error) => {
                self.toolkit.json_report = JsonReport::default();
                self.toolkit.json_precision.clear();
                self.toolkit.json_query_key = None;
                let prefix = t!("tools-json-sort-failed");
                let message = format!("{prefix}{error}");
                self.toolkit_write_output(
                    ToolId::JsonFormatter,
                    t!("tools-json-output-title"),
                    &message,
                    None,
                );
                return;
            }
        };
        let sorted = json_ops::sort_json_keys_by(&value, mode, descending);
        if let Ok(pretty) = pretty_value(&sorted, self.json_resolved_indent()) {
            self.toolkit.json_report = JsonReport::default();
            self.toolkit.json_precision.clear();
            self.toolkit.json_query_key = None;
            self.toolkit.message = None;
            let language = self.editor.find_language("json");
            self.toolkit_write_output(
                ToolId::JsonFormatter,
                t!("tools-json-output-title"),
                &pretty,
                language,
            );
        }
    }

    /// 时间戳批量互转：写回输入框后重新格式化。
    pub(super) fn toolkit_convert_timestamps(&mut self, to_date: bool) {
        let Some(text) = self.toolkit_docs_text(ToolId::JsonFormatter) else {
            self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            return;
        };
        if text.trim().is_empty() {
            return;
        }
        let value = match json_ops::parse_smart(&text) {
            Ok(value) => value,
            Err(error) => {
                let prefix = t!("tools-json-parse-failed");
                self.toolkit.message = None;
                self.toolkit.json_repair_report = Some(format!("{prefix}{error}"));
                return;
            }
        };
        let (converted, count) = if to_date {
            json_ops::timestamps_to_dates(&value)
        } else {
            json_ops::dates_to_timestamps(&value)
        };
        if count == 0 {
            self.toolkit.message = None;
            self.toolkit.json_repair_report = Some(t!("tools-json-timestamp-none").to_owned());
            return;
        }
        if let Ok(pretty) = pretty_value(&converted, self.json_resolved_indent())
            && let Some(input) = self.toolkit.json.input
        {
            self.doc_replace(input, &pretty);
            self.json_mark_input_synced();
        }
        self.toolkit_format(false);
        self.toolkit.message = None;
        self.toolkit.json_repair_report =
            Some(t!("tools-json-timestamp-applied", count = count as u64).to_owned());
    }

    /// 转换为数据格式或实体类代码；结果写入输出框。
    pub(super) fn toolkit_convert(&mut self, target: JsonConvert) {
        let Some(text) = self.toolkit_docs_text(ToolId::JsonFormatter) else {
            self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            return;
        };
        if text.trim().is_empty() {
            return;
        }
        self.toolkit.json_report = JsonReport::default();
        self.toolkit.json_precision.clear();
        self.toolkit.json_query_key = None;
        self.toolkit.message = None;
        let value = match json_ops::parse_smart(&text) {
            Ok(value) => value,
            Err(error) => {
                let prefix = match target {
                    JsonConvert::Entity(language) => t!(
                        "tools-json-convert-failed",
                        language = entity_label(language),
                    ),
                    JsonConvert::Data(format) => t!(
                        "tools-json-convert-format-failed",
                        format = data_format_label(format),
                    ),
                };
                let message = format!("{prefix}{error}");
                self.toolkit_write_output(
                    ToolId::JsonFormatter,
                    t!("tools-json-output-title"),
                    &message,
                    None,
                );
                return;
            }
        };
        let (out, language_id) = match target {
            JsonConvert::Entity(language) => {
                let entity_lang = if winc_i18n::locale() == winc_i18n::Locale::ZhCn {
                    json_entity::EntityLang::ZhCn
                } else {
                    json_entity::EntityLang::EnUs
                };
                let code = json_entity::generate_entity_code(&value, language, "Root", entity_lang);
                let lang_id = match language {
                    EntityLanguage::TypeScript => "typescript",
                    EntityLanguage::Java => "java",
                    EntityLanguage::Go => "go",
                    EntityLanguage::Rust => "rust",
                    EntityLanguage::Python => "python",
                    EntityLanguage::CSharp => "csharp",
                };
                (code, Some(lang_id))
            }
            JsonConvert::Data(format) => match json_formats::convert(&value, format) {
                Ok(text) => {
                    let lang_id = match format {
                        DataFormat::Xml => Some("xml"),
                        DataFormat::Yaml => Some("yaml"),
                        DataFormat::Toml => Some("toml"),
                        DataFormat::Json5 => Some("json"),
                        DataFormat::Properties => Some("ini"),
                        DataFormat::UrlParams => None,
                        DataFormat::Csv => None,
                    };
                    (text, lang_id)
                }
                Err(key) => {
                    let message = match key.as_str() {
                        "tools.json_formatter.toml_root_not_object" => {
                            t!("tools-json-toml-root-not-object").to_owned()
                        }
                        "tools.json_formatter.properties_root_not_object" => {
                            t!("tools-json-properties-root-not-object").to_owned()
                        }
                        "tools.json_formatter.csv_root_not_object_array" => {
                            t!("tools-json-csv-root-not-object-array").to_owned()
                        }
                        _ => key,
                    };
                    self.toolkit_write_output(
                        ToolId::JsonFormatter,
                        t!("tools-json-output-title"),
                        &message,
                        None,
                    );
                    return;
                }
            },
        };
        let language = language_id.and_then(|id| self.editor.find_language(id));
        self.toolkit_write_output(
            ToolId::JsonFormatter,
            t!("tools-json-output-title"),
            &out,
            language,
        );
    }

    /// 打开或收起 JSON 页头的下拉菜单，锚定在当前触发按钮下方。
    pub(super) fn toolkit_open_json_menu(&mut self, menu: JsonMenu) {
        if self.toolkit.json_menu == Some(menu) {
            self.toolkit.json_menu = None;
            return;
        }
        let hit = ToolkitHit::JsonMenuOpen(menu);
        self.toolkit.json_menu_anchor = self
            .hits
            .toolkit
            .iter()
            .find(|(_, target)| *target == hit)
            .map(|(rect, _)| *rect);
        self.toolkit.json_history_open = false;
        self.toolkit.json_menu_scroll = 0.0;
        self.toolkit.json_menu_max_scroll = 0.0;
        self.toolkit.json_menu_rect = None;
        self.toolkit.json_menu = Some(menu);
    }

    /// `JSONPath` 表达式输入框当前是否显示并可用。
    pub(crate) fn toolkit_query_field_shown(&self) -> bool {
        self.toolkit_page() == Some(ToolId::JsonFormatter)
            && self.toolkit.json_view == JsonView::JsonPath
    }

    /// 返回工具输出文档的全文；文档不存在或过大时返回空串。
    pub(crate) fn toolkit_output_text(&self, tool: ToolId) -> String {
        self.docs(tool)
            .output
            .and_then(|id| self.doc_text(id))
            .unwrap_or_default()
    }

    /// 返回 JSON 输出窗格的编辑区矩形；输出窗格不可见时退回整个编辑区。
    pub(crate) fn toolkit_json_output_rect(&self) -> Option<Rect> {
        let id = self.toolkit.json.output?;
        Some(
            self.panes
                .rects
                .iter()
                .find(|pane| self.editor.pane_tabs(pane.id).0.contains(&id))
                .map_or(self.layout.editor, |pane| pane.editor),
        )
    }

    /// 工具箱页的头部、浮层与输出视图覆盖区不切换前台窗格，避免只读输出标签变成活动文档。
    pub(in crate::app) fn toolkit_blocks_pane_switch(&self, x: f32, y: f32) -> bool {
        let Some(tool) = self.toolkit_page() else {
            return false;
        };
        if self
            .hits
            .toolkit
            .iter()
            .any(|(rect, _)| rect.contains(x, y))
            || self
                .hits
                .toolkit_overlay
                .iter()
                .any(|(rect, _)| rect.contains(x, y))
        {
            return true;
        }
        let l = &self.layout;
        let header_bottom = match tool {
            ToolId::JsonFormatter => l.top_bar.bottom() + TOOL_HEADER_H + self.toolkit_banner_h(),
            ToolId::TextCompare => l.top_bar.bottom() + TOOL_HEADER_H,
            ToolId::Base64Codec => l.top_bar.y + BASE64_CONFIG_H + TOOL_HEADER_H,
            ToolId::Generic(id) => {
                let config = super::simple::config_h(
                    id,
                    &self.toolkit.simple.choices,
                    &self.toolkit.simple.toggles,
                    self.toolkit.simple_matrix,
                );
                if config > 0.0 {
                    l.top_bar.y + config + TOOL_HEADER_H
                } else {
                    l.top_bar.bottom() + TOOL_HEADER_H
                }
            }
        };
        if y >= l.top_bar.y && y < header_bottom {
            return true;
        }
        if tool == ToolId::Base64Codec {
            if self.base64_is_file_encode()
                && self
                    .toolkit_tool_pane_rect(tool, self.toolkit.base64.input, true)
                    .is_some_and(|rect| rect.contains(x, y))
            {
                return true;
            }
            if self.base64_is_file_decode()
                && self
                    .toolkit_tool_pane_rect(tool, self.toolkit.base64.output, false)
                    .is_some_and(|rect| rect.contains(x, y))
            {
                return true;
            }
        }
        tool == ToolId::JsonFormatter
            && self.toolkit.json_view != JsonView::Text
            && self
                .toolkit_json_output_rect()
                .is_some_and(|rect| rect.contains(x, y))
    }

    /// 切换 JSON 输出视图；切到树形时重建行，切到 `JSONPath` 时已有表达式则立即执行。
    pub(super) fn toolkit_set_json_view(&mut self, view: JsonView) {
        if self.toolkit.json_view == view {
            return;
        }
        self.toolkit.json_view = view;
        self.toolkit.tree_scroll = 0.0;
        self.toolkit.tree_max_scroll = 0.0;
        self.toolkit.query_scroll = 0.0;
        self.toolkit.query_max_scroll = 0.0;
        self.toolkit.json_query_key = None;
        self.toolkit.send_open = false;
        match view {
            JsonView::Tree => self.toolkit_rebuild_tree(),
            JsonView::JsonPath => {
                if self.toolkit.query_field.text().trim().is_empty() {
                    self.toolkit.query_field.set_text("$.");
                }
                self.toolkit_refresh_query();
                self.set_focus(Focus::Toolkit);
            }
            JsonView::Text => {}
        }
        if view != JsonView::JsonPath && self.focus == Focus::Toolkit {
            self.set_focus(Focus::Editor);
        }
    }

    /// 按当前输出文本重建 JSON 树形视图的可见行；解析失败时清空树。
    pub(super) fn toolkit_rebuild_tree(&mut self) {
        let output = self.toolkit_output_text(ToolId::JsonFormatter);
        let Ok(value) = json_ops::parse_smart(&output) else {
            self.toolkit.tree = None;
            self.toolkit.tree_max_scroll = 0.0;
            return;
        };
        let collapsed = self
            .toolkit
            .tree_touched
            .then(|| self.toolkit.tree_collapsed.clone());
        self.toolkit.tree = Some(json_tree::TreeData::collect(&value, collapsed.as_ref()));
    }

    /// 折叠或展开树形视图中的一行；首次操作以默认折叠状态为起点。
    pub(super) fn toolkit_tree_toggle(&mut self, index: usize) {
        let Some(row) = self
            .toolkit
            .tree
            .as_ref()
            .and_then(|tree| tree.rows.get(index))
        else {
            return;
        };
        if !row.expandable {
            return;
        }
        let path = row.path.clone();
        if !self.toolkit.tree_touched {
            let output = self.toolkit_output_text(ToolId::JsonFormatter);
            if let Ok(value) = json_ops::parse_smart(&output) {
                self.toolkit.tree_collapsed = json_tree::TreeData::default_collapsed(&value);
            }
            self.toolkit.tree_touched = true;
        }
        if !self.toolkit.tree_collapsed.remove(&path) {
            self.toolkit.tree_collapsed.insert(path);
        }
        self.toolkit_rebuild_tree();
    }

    /// 展开树形视图中的全部容器。
    pub(super) fn toolkit_tree_expand_all(&mut self) {
        self.toolkit.tree_touched = true;
        self.toolkit.tree_collapsed.clear();
        self.toolkit_rebuild_tree();
    }

    /// 收起树形视图中的全部容器（只保留根节点）。
    pub(super) fn toolkit_tree_collapse_all(&mut self) {
        if self.toolkit.tree.is_none() {
            self.toolkit_rebuild_tree();
        }
        self.toolkit.tree_touched = true;
        self.toolkit.tree_collapsed = self
            .toolkit
            .tree
            .as_ref()
            .map(|tree| tree.all_paths.iter().cloned().collect())
            .unwrap_or_default();
        self.toolkit_rebuild_tree();
    }

    /// 复制树形视图中某一行的路径、值或推断标签原始值。
    pub(super) fn toolkit_tree_copy(&mut self, index: usize, kind: TreeCopyKind) {
        let Some(row) = self
            .toolkit
            .tree
            .as_ref()
            .and_then(|tree| tree.rows.get(index))
        else {
            return;
        };
        let text = match kind {
            TreeCopyKind::Path => row.path.clone(),
            TreeCopyKind::Value => row.raw.clone(),
            TreeCopyKind::Inferred => row
                .inferred
                .as_ref()
                .map(|tag| tag.value.clone())
                .unwrap_or_default(),
        };
        if text.is_empty() {
            return;
        }
        self.set_clipboard(text, false);
        self.flash(t!("tools-copied"));
    }

    /// 实时刷新 `JSONPath` 查询：输入修订号、表达式或引擎变化时重新执行；
    /// 与 qraft 的派生查询结果一致，不需要单独点击「运行」。
    pub(crate) fn toolkit_refresh_query(&mut self) {
        if self.toolkit_page() != Some(ToolId::JsonFormatter)
            || self.toolkit.json_view != JsonView::JsonPath
        {
            return;
        }
        let revision = self
            .toolkit
            .json
            .input
            .and_then(|id| self.editor.documents.iter().find(|doc| doc.id == id))
            .map_or(0, |doc| doc.revision);
        let expression = self.toolkit.query_field.text().to_owned();
        let key = (revision, expression, self.toolkit.query_engine);
        if self.toolkit.json_query_key.as_ref() == Some(&key) {
            return;
        }
        self.toolkit.json_query_key = Some(key);
        self.toolkit_run_query();
    }

    /// 在输入原文上执行当前 `JSONPath` / `JMESPath` 表达式，结果或错误文本写入查询视图状态。
    pub(super) fn toolkit_run_query(&mut self) {
        let expression = self.toolkit.query_field.text().to_owned();
        let source = self
            .toolkit_docs_text(ToolId::JsonFormatter)
            .unwrap_or_default();
        self.toolkit.query_ran = true;
        self.toolkit.query_error = None;
        self.toolkit.query_result.clear();
        self.toolkit.query_count = 0;
        self.toolkit.query_scroll = 0.0;
        self.toolkit.query_max_scroll = 0.0;
        if source.trim().is_empty() || expression.trim().is_empty() {
            return;
        }
        let value = match json_ops::parse_smart(&source) {
            Ok(value) => value,
            Err(message) => {
                self.toolkit.query_result =
                    format!("{}{message}", t!("tools-json-query-parse-failed"));
                return;
            }
        };
        match json_query::run(&value, &expression, self.toolkit.query_engine) {
            Ok(outcome) => {
                self.toolkit.query_count = outcome.count;
                self.toolkit.query_result = outcome.text;
            }
            Err(error) => {
                let prefix = if self.toolkit.query_engine == QueryEngine::JmesPath {
                    t!("tools-json-jmespath-expression-error")
                } else {
                    t!("tools-json-jsonpath-expression-error")
                };
                self.toolkit.query_result = format!("{prefix}{}", error.message);
            }
        }
    }

    /// 在 `JSONPath` 输入框中按回车时执行查询（供键盘处理调用）。
    pub(in crate::app) fn toolkit_run_query_key(&mut self) {
        if self.toolkit_query_field_shown() {
            self.toolkit_run_query();
            self.request_redraw();
        }
    }

    /// 弹出文件选择框，为 JSON 格式化器读入 JSON / JSONC / JSON5 文件。
    pub(super) fn toolkit_pick_json_file(&mut self) {
        let extensions: Vec<String> = ["json", "jsonc", "json5"].map(str::to_owned).to_vec();
        self.pick(crate::app::Pick::ToolkitOpen {
            extensions: extensions.into_boxed_slice(),
        });
    }

    /// 弹出文件选择框，为文本比较的 A 或 B 侧读入任意文本文件。
    pub(super) fn toolkit_pick_compare_file(&mut self, side_b: bool) {
        self.toolkit.compare_open_side = Some(side_b);
        self.pick(crate::app::Pick::ToolkitOpen {
            extensions: Box::default(),
        });
    }

    /// 展开或收起「发送到」菜单，锚定在当前触发按钮下方。
    pub(super) fn toolkit_toggle_send_menu(&mut self) {
        if self.toolkit.send_open {
            self.toolkit.send_open = false;
            return;
        }
        self.toolkit.send_anchor = self
            .hits
            .toolkit
            .iter()
            .find(|(_, target)| *target == ToolkitHit::SendMenu)
            .map(|(rect, _)| *rect);
        self.toolkit.json_menu = None;
        self.toolkit.json_history_open = false;
        self.toolkit.send_open = true;
    }

    /// 返回「发送到」应传递的文本：`JSONPath` 视图取查询结果，二进制解码结果不可发送。
    pub(super) fn toolkit_send_text(&self) -> Option<String> {
        let tool = self.toolkit.active?;
        if tool == ToolId::JsonFormatter && self.toolkit.json_view == JsonView::JsonPath {
            return (!self.toolkit.query_result.is_empty())
                .then(|| self.toolkit.query_result.clone());
        }
        if tool == ToolId::Base64Codec && self.toolkit.binary.is_some() {
            return None;
        }
        let output = self.docs(tool).output.and_then(|id| self.doc_text(id))?;
        (!output.is_empty()).then_some(output)
    }

    /// 把当前输出发送到目标工具或编辑器。
    pub(super) fn toolkit_send_to(&mut self, target: SendTarget) {
        let Some(text) = self.toolkit_send_text() else {
            return;
        };
        match target {
            SendTarget::Editor => {
                self.toolkit_dismiss(None);
                let index = self.editor.open_untitled_with(t!("tools-editor"), &text);
                self.editor.active = Some(index);
                self.set_focus(Focus::Editor);
                self.relayout();
            }
            SendTarget::JsonFormatter => {
                self.toolkit_dismiss(None);
                self.toolkit_open(ToolId::JsonFormatter);
                self.json_ensure_docs();
                self.json_set_active_content(&text);
                self.toolkit_format(false);
            }
            SendTarget::Base64Codec => {
                self.toolkit_dismiss(None);
                // 发往 Base64 的文本按「编码为 Base64」处理；避免默认解码方向直接把文本当编码拒绝。
                self.toolkit.action = base64::Action::Encode;
                self.toolkit.mode_encode = base64::Mode::Text;
                self.toolkit_open(ToolId::Base64Codec);
                self.toolkit_set_input(ToolId::Base64Codec, &text);
                self.toolkit_base64_run();
            }
            SendTarget::HashCalculator => {
                self.toolkit_dismiss(None);
                self.toolkit_open(ToolId::Generic("hash_calculator"));
                self.toolkit.simple.choices[1] = 0;
                self.toolkit_set_input(ToolId::Generic("hash_calculator"), &text);
            }
            SendTarget::TextMinifier => {
                self.toolkit_dismiss(None);
                self.toolkit_open(ToolId::Generic("json_minifier"));
                self.toolkit_set_input(ToolId::Generic("json_minifier"), &text);
            }
            SendTarget::CompareA | SendTarget::CompareB => {
                if self.toolkit.active != Some(ToolId::TextCompare) {
                    self.toolkit_dismiss(None);
                    self.toolkit_open(ToolId::TextCompare);
                }
                let docs = self.docs(ToolId::TextCompare);
                let id = if target == SendTarget::CompareA {
                    docs.input
                } else {
                    docs.output
                };
                if let Some(id) = id {
                    self.doc_replace(id, &text);
                }
                self.toolkit_compare_refresh();
            }
        }
        self.request_redraw();
    }

    /// 把工具输入文档整体替换为 `text`。
    pub(super) fn toolkit_set_input(&mut self, tool: ToolId, text: &str) {
        if let Some(id) = self.docs(tool).input {
            self.doc_replace(id, text);
        }
    }

    /// 滚轮位于 JSON 树形视图或查询结果上时，滚动对应视图而不是下方的输出编辑器。
    pub(in crate::app) fn toolkit_scroll_wheel(
        &mut self,
        x: f32,
        y: f32,
        delta: MouseScrollDelta,
    ) -> bool {
        if self.toolkit_page() == Some(winc_toolkit::ToolId::Generic("markdown_editor")) {
            let (dx, dy) = self.wheel_distance(delta, false);
            if self
                .toolkit
                .markdown_tab_rect
                .is_some_and(|rect| rect.contains(x, y))
            {
                let step = if dx.abs() > dy.abs() { dx } else { dy };
                let max = self.toolkit.markdown_tab_max_scroll.max(0.0);
                self.toolkit.markdown_tab_scroll =
                    (self.toolkit.markdown_tab_scroll - step).clamp(0.0, max);
                self.request_redraw();
                return true;
            }
            if self.toolkit.markdown_outline
                && self
                    .toolkit
                    .markdown_outline_rect
                    .is_some_and(|rect| rect.contains(x, y))
            {
                let max = self.toolkit.markdown_outline_max_scroll.max(0.0);
                self.toolkit.markdown_outline_scroll =
                    (self.toolkit.markdown_outline_scroll - dy).clamp(0.0, max);
                self.request_redraw();
                return true;
            }
        }
        if matches!(self.toolkit.simple_preview, Some(SimplePreview::Docx)) {
            let (_, dy) = self.wheel_distance(delta, false);
            if self
                .toolkit
                .docx_pages
                .as_ref()
                .is_some_and(|pages| pages.rect.is_some_and(|rect| rect.contains(x, y)))
            {
                if let Some(pages) = self.toolkit.docx_pages.as_mut() {
                    pages.scroll = (pages.scroll - dy).clamp(0.0, pages.max_scroll.max(0.0));
                }
                self.request_redraw();
                return true;
            }
        }
        if matches!(self.toolkit.simple_preview, Some(SimplePreview::Pdf)) {
            let (dx, dy) = self.wheel_distance(delta, false);
            let mut handled = false;
            if let Some(workspace) = self.toolkit.pdf_workspace.as_mut() {
                if workspace.panel_rect.is_some_and(|rect| rect.contains(x, y)) {
                    workspace.panel_scroll = (workspace.panel_scroll - dy)
                        .clamp(0.0, workspace.panel_max_scroll.max(0.0));
                    handled = true;
                } else if workspace
                    .viewer_rect
                    .is_some_and(|rect| rect.contains(x, y))
                    || workspace.pane_rect.is_some_and(|rect| rect.contains(x, y))
                {
                    let scroll_delta = if dx.abs() > dy.abs() { dx } else { dy };
                    workspace.scroll =
                        (workspace.scroll - scroll_delta).clamp(0.0, workspace.max_scroll.max(0.0));
                    handled = true;
                }
            }
            if handled {
                self.request_redraw();
                return true;
            }
        }
        if matches!(
            self.toolkit.simple_preview,
            Some(SimplePreview::Table(_) | SimplePreview::Rows { .. } | SimplePreview::Workbook(_))
        ) && self
            .toolkit
            .simple_table_rect
            .is_some_and(|rect| rect.contains(x, y))
        {
            let (dx, dy) = self.wheel_distance(delta, false);
            if matches!(
                self.toolkit.simple_preview,
                Some(SimplePreview::Table(_) | SimplePreview::Workbook(_))
            ) && (self.pointer.modifiers.shift_key() || dx.abs() > dy.abs())
            {
                let delta = if self.pointer.modifiers.shift_key() && dy != 0.0 {
                    dy
                } else {
                    dx
                };
                let max = self.toolkit.simple_table_max_scroll_x.max(0.0);
                self.toolkit.simple_table_scroll_x =
                    (self.toolkit.simple_table_scroll_x - delta).clamp(0.0, max);
            } else {
                let max = self.toolkit.simple_table_max_scroll.max(0.0);
                self.toolkit.simple_table_scroll =
                    (self.toolkit.simple_table_scroll - dy).clamp(0.0, max);
            }
            self.request_redraw();
            return true;
        }
        if self
            .toolkit
            .compare_tab_rect
            .is_some_and(|rect| rect.contains(x, y))
        {
            let (dx, dy) = self.wheel_distance(delta, false);
            let delta = if dx.abs() > dy.abs() { dx } else { dy };
            let max = self.toolkit.compare_tab_max_scroll.max(0.0);
            self.toolkit.compare_tab_scroll =
                (self.toolkit.compare_tab_scroll - delta).clamp(0.0, max);
            self.request_redraw();
            return true;
        }
        if self.toolkit.regex_panel.is_some()
            && self
                .toolkit
                .regex_panel_rect
                .is_some_and(|rect| rect.contains(x, y))
        {
            let (_, dy) = self.wheel_distance(delta, false);
            let max = self.toolkit.regex_panel_max_scroll.max(0.0);
            self.toolkit.regex_panel_scroll =
                (self.toolkit.regex_panel_scroll - dy).clamp(0.0, max);
            self.request_redraw();
            return true;
        }
        // 「更多」菜单打开且指针在菜单上：滚动菜单。
        if self.toolkit.json_menu.is_some()
            && self
                .toolkit
                .json_menu_rect
                .is_some_and(|rect| rect.contains(x, y))
        {
            let (_, dy) = self.wheel_distance(delta, false);
            let max = self.toolkit.json_menu_max_scroll.max(0.0);
            self.toolkit.json_menu_scroll = (self.toolkit.json_menu_scroll - dy).clamp(0.0, max);
            self.request_redraw();
            return true;
        }
        if self.toolkit_page() != Some(ToolId::JsonFormatter)
            || !matches!(self.toolkit.json_view, JsonView::Tree | JsonView::JsonPath)
        {
            return false;
        }
        let Some(rect) = self.toolkit_json_output_rect() else {
            return false;
        };
        if !rect.contains(x, y) {
            return false;
        }
        let (_, dy) = self.wheel_distance(delta, false);
        match self.toolkit.json_view {
            JsonView::Tree => {
                let max = self.toolkit.tree_max_scroll.max(0.0);
                self.toolkit.tree_scroll = (self.toolkit.tree_scroll - dy).clamp(0.0, max);
            }
            JsonView::JsonPath => {
                let max = self.toolkit.query_max_scroll.max(0.0);
                self.toolkit.query_scroll = (self.toolkit.query_scroll - dy).clamp(0.0, max);
            }
            JsonView::Text => {}
        }
        self.request_redraw();
        true
    }
}

/// 按缩进档位把 JSON 值序列化为带缩进的多行文本。
fn pretty_value(
    value: &serde_json::Value,
    indent: json::Indent,
) -> Result<String, serde_json::Error> {
    let pretty = serde_json::to_string_pretty(value)?;
    let pad = indent.text();
    if pad == "  " {
        return Ok(pretty);
    }
    let mut output = String::with_capacity(pretty.len());
    for (index, line) in pretty.split('\n').enumerate() {
        if index > 0 {
            output.push('\n');
            let depth = line.len() - line.trim_start_matches(' ').len();
            for _ in 0..depth / 2 {
                output.push_str(pad);
            }
            output.push_str(line.trim_start_matches(' '));
        } else {
            output.push_str(line);
        }
    }
    Ok(output)
}

/// 统计 JSON 值的结构（对象、数组、键、叶子与最大深度）。
fn collect_stats(value: &serde_json::Value) -> json::Stats {
    let mut stats = json::Stats::default();
    if let serde_json::Value::Object(map) = value {
        stats.top_level_keys = map.keys().take(100).cloned().collect();
    }
    let mut stack: Vec<(&serde_json::Value, usize)> = vec![(value, 1)];
    while let Some((node, depth)) = stack.pop() {
        stats.max_depth = stats.max_depth.max(depth);
        match node {
            serde_json::Value::Object(map) => {
                stats.objects += 1;
                stats.keys += map.len();
                for child in map.values() {
                    stack.push((child, depth + 1));
                }
            }
            serde_json::Value::Array(items) => {
                stats.arrays += 1;
                for child in items {
                    stack.push((child, depth + 1));
                }
            }
            _ => stats.leaves += 1,
        }
    }
    stats
}

/// 从 `serde_json` 错误文本中提取 1 基的 `(行, 列)` 位置。
fn parse_error_location(message: &str) -> Option<(usize, usize)> {
    let (_, after_line) = message.rsplit_once("line ")?;
    let (line, after_column) = after_line.split_once(" column ")?;
    let line = line.trim().parse::<usize>().ok()?;
    let column = after_column
        .trim_start()
        .split(|ch: char| !ch.is_ascii_digit())
        .next()?
        .parse::<usize>()
        .ok()?;
    Some((line, column))
}

/// 返回实体类语言的显示名。
fn entity_label(language: EntityLanguage) -> &'static str {
    match language {
        EntityLanguage::TypeScript => t!("tools-json-entity-lang-ts"),
        EntityLanguage::Java => t!("tools-json-entity-lang-java"),
        EntityLanguage::Go => t!("tools-json-entity-lang-go"),
        EntityLanguage::Rust => t!("tools-json-entity-lang-rust"),
        EntityLanguage::Python => "Python",
        EntityLanguage::CSharp => t!("tools-json-entity-lang-csharp"),
    }
}

/// 返回数据格式的显示名。
fn data_format_label(format: DataFormat) -> &'static str {
    match format {
        DataFormat::Xml => "XML",
        DataFormat::Yaml => "YAML",
        DataFormat::Toml => "TOML",
        DataFormat::Json5 => "JSON5",
        DataFormat::Properties => "Properties",
        DataFormat::UrlParams => t!("tools-json-format-urlparams"),
        DataFormat::Csv => "CSV",
    }
}
