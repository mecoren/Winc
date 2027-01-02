//! PDF 工具页的页级可视化工作区：预览页渲染、表单面板与点击放置标注（对齐 qraft `PdfEditor`）。
//!
//! PDF 工具页在输出区上覆盖一层原生工作区：左侧连续渲染各页（按需在后台线程渲染并缓存），
//! 右侧面板列出 `AcroForm` 表单域与叠加标注；工具栏可切换标注模式、输入标注文字、缩放与保存。
//! 坐标与 qraft 一致：标注使用页内归一化比例（x/宽度相对页宽，y/高度相对页高），缩放后不漂移。
//! 表单值与标注同步写入通用工具的 JSON 字段，保存 / 导出继续复用 `pdf_form` / `pdf_overlay`。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use winc_preview::image::Pixels;
use winc_preview::pdf::PageSize;
use winc_toolkit::pdf_form::{self, FieldKind, FormField};
use winc_toolkit::pdf_overlay::{self, OverlayItem, OverlayKind};

use super::*;

/// PDF 预览中的标注模式（与 qraft `mode` 一致：选择 / 文本 / 便签 / 高亮 / 删除线）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PdfMode {
    /// 选择已有标注。
    Select,
    /// 放置文本。
    Text,
    /// 放置便签。
    Note,
    /// 放置高亮矩形。
    Highlight,
    /// 放置删除线。
    Strike,
}

impl PdfMode {
    /// 返回该模式对应的叠加类型；选择模式返回 `None`。
    pub(crate) const fn kind(self) -> Option<OverlayKind> {
        match self {
            Self::Select => None,
            Self::Text => Some(OverlayKind::Text),
            Self::Note => Some(OverlayKind::Note),
            Self::Highlight => Some(OverlayKind::Highlight),
            Self::Strike => Some(OverlayKind::Strike),
        }
    }
}

/// 正在编辑的 PDF 文本表单域。
#[derive(Debug)]
pub(crate) struct PdfFormEdit {
    /// 表单域下标。
    pub index: usize,
    /// 开始编辑前的文本（Esc 取消时恢复）。
    pub original: String,
    /// 输入框。
    pub field: TextField,
}

/// PDF 工具页的页级工作区状态。
#[derive(Debug)]
pub(crate) struct PdfWorkspace {
    /// 当前源文件路径（用于判断是否切换了文档）。
    pub path: String,
    /// 载入的 PDF 字节（后台渲染页时共享）。
    pub bytes: Arc<Vec<u8>>,
    /// 各页尺寸（点）。
    pub pages: Vec<PageSize>,
    /// 本次工作区的代次，丢弃切换文档后的渲染结果。
    pub generation: u64,
    /// 已渲染页：(页下标, 位图宽度) → 位图。
    pub rendered: HashMap<(usize, u32), Arc<Pixels>>,
    /// 渲染失败的页与原因。
    pub failed: HashMap<(usize, u32), String>,
    /// 已请求、尚未返回的页。
    pub pending: HashSet<(usize, u32)>,
    /// 预览区纵向滚动位置（逻辑像素）。
    pub scroll: f32,
    /// 最大纵向滚动量（绘制时更新）。
    pub max_scroll: f32,
    /// 缩放倍数（0.5–3.0，步进 0.25）。
    pub zoom: f32,
    /// 当前标注模式。
    pub mode: PdfMode,
    /// 新标注文字输入框。
    pub pending_text: TextField,
    /// 表单域列表。
    pub form_fields: Vec<FormField>,
    /// 表单当前值（域名 → 值）。
    pub form_values: BTreeMap<String, String>,
    /// 正在编辑的文本表单域。
    pub form_edit: Option<PdfFormEdit>,
    /// 叠加标注列表。
    pub overlays: Vec<OverlayItem>,
    /// 当前选中的标注下标。
    pub selected_overlay: Option<usize>,
    /// 选中文本/便签标注的文字编辑框。
    pub overlay_text_field: Option<TextField>,
    /// 下一条标注的序号。
    pub next_overlay_id: u32,
    /// 预览区矩形（绘制时更新，滚轮命中用）。
    pub viewer_rect: Option<Rect>,
    /// 右侧面板矩形（绘制时更新，滚轮命中用）。
    pub panel_rect: Option<Rect>,
    /// 整个工作区矩形（绘制时更新，滚轮命中用）。
    pub pane_rect: Option<Rect>,
    /// 上一帧各页的屏幕矩形（与 `pages` 等长；用于点击换算页内归一化坐标）。
    pub page_rects: Vec<Rect>,
    /// 当前页码（从 0 起，绘制时按视口中线更新）。
    pub current_page: usize,
    /// 右侧面板的滚动位置。
    pub panel_scroll: f32,
    /// 面板最大滚动量（绘制时更新）。
    pub panel_max_scroll: f32,
}

/// 把叠加类型转为 JSON 中的 kind 文本。
const fn overlay_kind_name(kind: OverlayKind) -> &'static str {
    match kind {
        OverlayKind::Text => "text",
        OverlayKind::Note => "note",
        OverlayKind::Highlight => "highlight",
        OverlayKind::Strike => "strike",
    }
}

impl App {
    /// 为当前 PDF 工具页同步可视化工作区：源路径或工具切换后重新载入页面、表单域与标注。
    pub(super) fn pdf_sync_workspace(&mut self) {
        if self.toolkit_page() != Some(ToolId::Generic("pdf_editor")) {
            self.toolkit.pdf_workspace = None;
            return;
        }
        let source = self.toolkit.simple.fields[0].text().trim().to_owned();
        if source.is_empty() {
            self.toolkit.pdf_workspace = None;
            return;
        }
        if self
            .toolkit
            .pdf_workspace
            .as_ref()
            .is_some_and(|workspace| workspace.path == source)
        {
            return;
        }
        self.toolkit.pdf_workspace = None;
        let Ok(bytes) = std::fs::read(&source) else {
            return;
        };
        if bytes.len() > 256 * 1024 * 1024 {
            return;
        }
        let Ok(document) = winc_preview::pdf::Document::from_bytes(&bytes) else {
            return;
        };
        let pages = document.pages().to_vec();
        drop(document);
        let form_fields = pdf_form::extract_fields(&bytes).unwrap_or_default();
        let form_values = pdf_form::initial_values(&form_fields);
        let overlay_json = self.toolkit.simple.fields[5].text().trim().to_owned();
        let overlays = if overlay_json.is_empty() {
            Vec::new()
        } else {
            pdf_overlay::parse_overlay_json(&overlay_json).unwrap_or_default()
        };
        let next_overlay_id = overlays
            .iter()
            .filter_map(|item| {
                item.id
                    .rsplit('-')
                    .next()
                    .and_then(|suffix| suffix.parse::<u32>().ok())
            })
            .max()
            .unwrap_or(0)
            + 1;
        if !form_fields.is_empty()
            && let Ok(json) = serde_json::to_string_pretty(&form_values)
        {
            self.toolkit.simple.fields[4].set_text(&json);
        }
        self.toolkit.pdf_generation = self.toolkit.pdf_generation.wrapping_add(1);
        self.toolkit.pdf_workspace = Some(PdfWorkspace {
            path: source,
            bytes: Arc::new(bytes),
            pages,
            generation: self.toolkit.pdf_generation,
            rendered: HashMap::new(),
            failed: HashMap::new(),
            pending: HashSet::new(),
            scroll: 0.0,
            max_scroll: 0.0,
            zoom: 1.0,
            mode: PdfMode::Select,
            pending_text: TextField::default(),
            form_fields,
            form_values,
            form_edit: None,
            overlays,
            selected_overlay: None,
            overlay_text_field: None,
            next_overlay_id,
            viewer_rect: None,
            panel_rect: None,
            pane_rect: None,
            page_rects: Vec::new(),
            current_page: 0,
            panel_scroll: 0.0,
            panel_max_scroll: 0.0,
        });
        self.request_redraw();
    }

    /// 标记当前 PDF 标签有未保存的表单 / 标注修改。
    pub(super) fn mark_pdf_tab_dirty(&mut self) {
        if let Some(tab) = self
            .toolkit
            .simple_file_tabs
            .get_mut("pdf_editor")
            .and_then(|tabs| tabs.tabs.get_mut(tabs.active))
        {
            tab.dirty = true;
        }
    }

    /// 清除当前 PDF 标签的未保存标记（保存成功后）。
    pub(super) fn clear_pdf_tab_dirty(&mut self) {
        if let Some(tab) = self
            .toolkit
            .simple_file_tabs
            .get_mut("pdf_editor")
            .and_then(|tabs| tabs.tabs.get_mut(tabs.active))
        {
            tab.dirty = false;
        }
    }

    /// 关闭确认框确认后按标签下标关闭 PDF 文档。
    pub(in crate::app) fn toolkit_pdf_close_by_index(&mut self, index: usize) {
        self.simple_file_tab_close_now(index);
        self.request_redraw();
    }

    /// 关闭确认框选择「保存并关闭」：先写回原文件，成功后再关闭标签。
    pub(in crate::app) fn toolkit_pdf_save_close_by_index(&mut self, index: usize) {
        if self.toolkit.active != Some(ToolId::Generic("pdf_editor")) {
            return;
        }
        self.simple_file_tab_sync("pdf_editor");
        let Some(tabs) = self.toolkit.simple_file_tabs.get("pdf_editor") else {
            return;
        };
        if index >= tabs.tabs.len() {
            return;
        }
        if let Some(tabs) = self.toolkit.simple_file_tabs.get_mut("pdf_editor") {
            tabs.active = index;
        }
        self.simple_file_tab_apply("pdf_editor");
        self.pdf_save_in_place();
        if self
            .toolkit
            .message
            .as_ref()
            .is_none_or(|message| !message.error)
        {
            self.simple_file_tab_close_now(index);
        }
        self.request_redraw();
    }

    /// 把当前标注列表同步回「标注 JSON 数组」字段，保持与保存 / 导出动作一致。
    fn pdf_sync_overlay_json(&mut self) {
        let Some(workspace) = self.toolkit.pdf_workspace.as_ref() else {
            return;
        };
        let values: Vec<serde_json::Value> = workspace
            .overlays
            .iter()
            .map(|item| {
                let mut object = serde_json::Map::new();
                object.insert("id".into(), serde_json::json!(item.id));
                object.insert(
                    "kind".into(),
                    serde_json::json!(overlay_kind_name(item.kind)),
                );
                object.insert("page".into(), serde_json::json!(item.page));
                object.insert("x".into(), serde_json::json!(item.x));
                object.insert("y".into(), serde_json::json!(item.y));
                object.insert("text".into(), serde_json::json!(item.text));
                if let Some(value) = item.font_size {
                    object.insert("fontSize".into(), serde_json::json!(value));
                }
                if let Some(value) = item.width {
                    object.insert("width".into(), serde_json::json!(value));
                }
                if let Some(value) = item.height {
                    object.insert("height".into(), serde_json::json!(value));
                }
                if let Some(value) = &item.color {
                    object.insert("color".into(), serde_json::json!(value));
                }
                serde_json::Value::Object(object)
            })
            .collect();
        if let Ok(json) = serde_json::to_string_pretty(&values) {
            self.toolkit.simple.fields[5].set_text(&json);
            self.mark_pdf_tab_dirty();
        }
    }

    /// 把当前表单值同步回「表单值 JSON」字段。
    fn pdf_sync_form_json(&mut self) {
        let Some(workspace) = self.toolkit.pdf_workspace.as_ref() else {
            return;
        };
        if workspace.form_fields.is_empty() {
            return;
        }
        if let Ok(json) = serde_json::to_string_pretty(&workspace.form_values) {
            self.toolkit.simple.fields[4].set_text(&json);
            self.mark_pdf_tab_dirty();
        }
    }

    /// 请求后台渲染一页（位图宽度 `width` 像素）；已有缓存或进行中时跳过。
    pub(crate) fn pdf_request_page(&mut self, page: usize, width: u32) {
        let width = width.clamp(1, winc_preview::pdf::MAX_SIDE);
        let Some(workspace) = self.toolkit.pdf_workspace.as_mut() else {
            return;
        };
        let key = (page, width);
        if workspace.rendered.contains_key(&key)
            || workspace.failed.contains_key(&key)
            || workspace.pending.contains(&key)
        {
            return;
        }
        let Some(size) = workspace.pages.get(page).copied() else {
            return;
        };
        let ratio = size.height / size.width.max(1.0);
        let height =
            ((ratio * f64::from(width)).round() as u32).clamp(1, winc_preview::pdf::MAX_SIDE);
        let generation = workspace.generation;
        let bytes = Arc::clone(&workspace.bytes);
        workspace.pending.insert(key);
        let slot: Arc<Mutex<Option<Result<Arc<Pixels>, String>>>> = Arc::new(Mutex::new(None));
        let event = UserEvent::ToolkitPdfPage {
            generation,
            page,
            width,
            result: Arc::clone(&slot),
        };
        self.spawn_then(event, move || {
            let result = winc_preview::pdf::Document::from_bytes(&bytes)
                .and_then(|document| document.render(page, width, height))
                .map(Arc::new);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(result);
            }
        });
    }

    /// 后台一页渲染完成：写回缓存并重绘。
    pub(in crate::app) fn pdf_page_rendered(
        &mut self,
        generation: u64,
        page: usize,
        width: u32,
        slot: Arc<Mutex<Option<Result<Arc<Pixels>, String>>>>,
    ) {
        let result = slot
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
            .unwrap_or_else(|| Err("page render did not produce a result".into()));
        let mut changed = false;
        if let Some(workspace) = self.toolkit.pdf_workspace.as_mut()
            && workspace.generation == generation
        {
            workspace.pending.remove(&(page, width));
            match result {
                Ok(pixels) => {
                    workspace.failed.remove(&(page, width));
                    workspace.rendered.insert((page, width), pixels);
                }
                Err(error) => {
                    workspace.failed.insert((page, width), error);
                }
            }
            changed = true;
        }
        if changed {
            self.request_redraw();
        }
    }

    /// 处理 PDF 工作区的点击命中。
    pub(in crate::app) fn pdf_click(&mut self, hit: ToolkitHit) {
        match hit {
            ToolkitHit::PdfMode(mode) => {
                if let Some(workspace) = self.toolkit.pdf_workspace.as_mut() {
                    workspace.mode = mode;
                    self.request_redraw();
                }
            }
            ToolkitHit::PdfInput => self.set_focus(Focus::ToolkitPdfInput(0)),
            ToolkitHit::PdfOverlayTextInput => {
                if let Some(workspace) = self.toolkit.pdf_workspace.as_mut()
                    && workspace.selected_overlay.is_some()
                {
                    self.set_focus(Focus::ToolkitPdfInput(1));
                }
            }
            ToolkitHit::PdfZoomIn | ToolkitHit::PdfZoomOut => {
                let delta = if matches!(hit, ToolkitHit::PdfZoomIn) {
                    0.25
                } else {
                    -0.25
                };
                if let Some(workspace) = self.toolkit.pdf_workspace.as_mut() {
                    workspace.zoom = (workspace.zoom + delta).clamp(0.5, 3.0);
                    workspace.rendered.clear();
                    workspace.failed.clear();
                    workspace.pending.clear();
                }
                self.request_redraw();
            }
            ToolkitHit::PdfSave => {
                self.pdf_sync_form_json();
                self.pdf_sync_overlay_json();
                self.pdf_save_in_place();
            }
            ToolkitHit::PdfPane => {}
            ToolkitHit::PdfPage(page) => {
                self.pdf_page_clicked(page);
            }
            ToolkitHit::PdfOverlaySelect(index) => {
                self.pdf_select_overlay(index);
            }
            ToolkitHit::PdfOverlayRemove(index) => {
                self.pdf_remove_overlay(index);
            }
            ToolkitHit::PdfFormEdit(index) => {
                self.pdf_form_start_edit(index);
            }
            ToolkitHit::PdfFormToggle(index) => {
                self.pdf_form_toggle(index);
            }
            _ => {}
        }
    }

    /// 点击预览页：选择模式取消选中；标注模式按点击位置创建标注。
    fn pdf_page_clicked(&mut self, page: usize) {
        if self.focus == Focus::ToolkitPdfForm(0) || matches!(self.focus, Focus::ToolkitPdfForm(_))
        {
            self.pdf_form_commit_edit(None);
        }
        let (mouse_x, mouse_y) = self.pointer.mouse;
        let Some(workspace) = self.toolkit.pdf_workspace.as_mut() else {
            return;
        };
        if workspace.mode == PdfMode::Select {
            workspace.selected_overlay = None;
            workspace.overlay_text_field = None;
            self.request_redraw();
            return;
        }
        let Some(rect) = workspace.page_rects.get(page).copied() else {
            return;
        };
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let kind = workspace.mode.kind().unwrap_or(OverlayKind::Text);
        if matches!(kind, OverlayKind::Text | OverlayKind::Note)
            && workspace.pending_text.text().trim().is_empty()
        {
            self.toolkit.message = Some(ToolMessage {
                text: t!("tools-pdf-text-required").to_owned(),
                error: true,
            });
            return;
        }
        let x = ((mouse_x - rect.x) / rect.w).clamp(0.0, 1.0);
        let y = ((mouse_y - rect.y) / rect.h).clamp(0.0, 1.0);
        let id = format!("overlay-{}", workspace.next_overlay_id);
        workspace.next_overlay_id = workspace.next_overlay_id.wrapping_add(1);
        let mut item = OverlayItem::new(id, kind, (page + 1) as u32, x, y);
        item.font_size = Some(14.0 / rect.w.max(1.0));
        item.width = Some(120.0 / rect.w.max(1.0));
        item.height = Some(20.0 / rect.h.max(1.0));
        if matches!(kind, OverlayKind::Text | OverlayKind::Note) {
            let text = workspace.pending_text.text().to_owned();
            item.text = text;
            workspace.pending_text.set_text("");
            let mut field = TextField::default();
            field.set_text(&item.text);
            workspace.overlay_text_field = Some(field);
        } else {
            workspace.overlay_text_field = None;
        }
        workspace.overlays.push(item);
        workspace.selected_overlay = Some(workspace.overlays.len() - 1);
        self.toolkit.message = None;
        self.pdf_sync_overlay_json();
        self.request_redraw();
    }

    /// 选中一条标注并同步文字编辑框。
    fn pdf_select_overlay(&mut self, index: usize) {
        let Some(workspace) = self.toolkit.pdf_workspace.as_mut() else {
            return;
        };
        let Some(item) = workspace.overlays.get(index).cloned() else {
            return;
        };
        workspace.selected_overlay = Some(index);
        if matches!(item.kind, OverlayKind::Text | OverlayKind::Note) {
            let mut field = TextField::default();
            field.set_text(&item.text);
            workspace.overlay_text_field = Some(field);
        } else {
            workspace.overlay_text_field = None;
        }
        if self.focus == Focus::ToolkitPdfInput(1) {
            self.set_focus(Focus::Editor);
        }
        self.request_redraw();
    }

    /// 删除一条标注。
    fn pdf_remove_overlay(&mut self, index: usize) {
        let Some(workspace) = self.toolkit.pdf_workspace.as_mut() else {
            return;
        };
        if index >= workspace.overlays.len() {
            return;
        }
        workspace.overlays.remove(index);
        workspace.selected_overlay = match workspace.selected_overlay {
            Some(selected) if selected == index => None,
            Some(selected) if selected > index => Some(selected - 1),
            other => other,
        };
        workspace.overlay_text_field = None;
        if self.focus == Focus::ToolkitPdfInput(1) {
            self.set_focus(Focus::Editor);
        }
        self.pdf_sync_overlay_json();
        self.request_redraw();
    }

    /// 选中标注文字输入框内容变化：写回选中标注并刷新 JSON。
    pub(in crate::app) fn pdf_overlay_text_edited(&mut self) {
        let Some(workspace) = self.toolkit.pdf_workspace.as_mut() else {
            return;
        };
        let Some(index) = workspace.selected_overlay else {
            return;
        };
        let Some(field) = workspace.overlay_text_field.as_ref() else {
            return;
        };
        let text = field.text().to_owned();
        let Some(item) = workspace.overlays.get_mut(index) else {
            return;
        };
        if item.text == text {
            return;
        }
        item.text = text;
        self.pdf_sync_overlay_json();
    }

    /// 新标注文字输入变化：无需持久化，仅重绘。
    pub(in crate::app) fn pdf_pending_text_edited(&mut self) {}

    /// 开始编辑第 `index` 个文本表单域。
    fn pdf_form_start_edit(&mut self, index: usize) {
        let Some(workspace) = self.toolkit.pdf_workspace.as_mut() else {
            return;
        };
        let Some(field) = workspace.form_fields.get(index) else {
            return;
        };
        if field.read_only || field.kind != FieldKind::Text {
            return;
        }
        if workspace
            .form_edit
            .as_ref()
            .is_some_and(|edit| edit.index == index)
        {
            self.set_focus(Focus::ToolkitPdfForm(index));
            return;
        }
        let value = workspace
            .form_values
            .get(&field.name)
            .cloned()
            .unwrap_or_default();
        if workspace.form_edit.is_some() {
            self.pdf_form_commit_edit(None);
            let Some(workspace) = self.toolkit.pdf_workspace.as_mut() else {
                return;
            };
            let Some(field) = workspace.form_fields.get(index) else {
                return;
            };
            if field.read_only || field.kind != FieldKind::Text {
                return;
            }
            let value = workspace
                .form_values
                .get(&field.name)
                .cloned()
                .unwrap_or_default();
            let mut edit_field = TextField::default();
            edit_field.set_text(&value);
            edit_field.select_all();
            workspace.form_edit = Some(PdfFormEdit {
                index,
                original: value,
                field: edit_field,
            });
            self.set_focus(Focus::ToolkitPdfForm(index));
            self.request_redraw();
            return;
        }
        let mut edit_field = TextField::default();
        edit_field.set_text(&value);
        edit_field.select_all();
        workspace.form_edit = Some(PdfFormEdit {
            index,
            original: value,
            field: edit_field,
        });
        self.set_focus(Focus::ToolkitPdfForm(index));
        self.request_redraw();
    }

    /// 表单文本域输入变化：即时写回 `form_values` 与 JSON 字段。
    pub(in crate::app) fn pdf_form_field_edited(&mut self) {
        let Some(workspace) = self.toolkit.pdf_workspace.as_mut() else {
            return;
        };
        let Some(edit) = workspace.form_edit.as_ref() else {
            return;
        };
        let Some(field) = workspace.form_fields.get(edit.index) else {
            return;
        };
        let name = field.name.clone();
        let value = edit.field.text().to_owned();
        if workspace.form_values.get(&name) == Some(&value) {
            return;
        }
        workspace.form_values.insert(name, value);
        self.pdf_sync_form_json();
    }

    /// 提交文本表单域编辑；`next` 为 Tab 切换到下一个文本域。
    pub(in crate::app) fn pdf_form_commit_edit(&mut self, next: Option<isize>) {
        let taken = {
            let Some(workspace) = self.toolkit.pdf_workspace.as_mut() else {
                return;
            };
            workspace.form_edit.take()
        };
        let Some(edit) = taken else {
            return;
        };
        if self.focus == Focus::ToolkitPdfForm(edit.index) {
            self.set_focus(Focus::Editor);
        }
        if let Some(step) = next {
            let candidate = self.toolkit.pdf_workspace.as_ref().and_then(|workspace| {
                let count = workspace.form_fields.len();
                if count == 0 {
                    return None;
                }
                let start = edit.index as isize;
                (0..count)
                    .map(|offset| {
                        ((start + step * offset as isize).rem_euclid(count as isize)) as usize
                    })
                    .find(|&candidate| {
                        workspace
                            .form_fields
                            .get(candidate)
                            .is_some_and(|field| !field.read_only && field.kind == FieldKind::Text)
                    })
            });
            if let Some(candidate) = candidate {
                self.pdf_form_start_edit(candidate);
            }
        }
        self.request_redraw();
    }

    /// 取消文本表单域编辑并恢复原值。
    pub(in crate::app) fn pdf_form_cancel_edit(&mut self) {
        let Some(workspace) = self.toolkit.pdf_workspace.as_mut() else {
            return;
        };
        let Some(edit) = workspace.form_edit.take() else {
            return;
        };
        if let Some(field) = workspace.form_fields.get(edit.index) {
            let name = field.name.clone();
            workspace.form_values.insert(name, edit.original);
        }
        if matches!(self.focus, Focus::ToolkitPdfForm(_)) {
            self.set_focus(Focus::Editor);
        }
        self.pdf_sync_form_json();
        self.request_redraw();
    }

    /// 切换复选框或循环切换单选 / 下拉 / 选项列表取值。
    fn pdf_form_toggle(&mut self, index: usize) {
        let Some(workspace) = self.toolkit.pdf_workspace.as_mut() else {
            return;
        };
        let Some(field) = workspace.form_fields.get(index).cloned() else {
            return;
        };
        if field.read_only || matches!(field.kind, FieldKind::Button | FieldKind::Signature) {
            return;
        }
        let updated = match field.kind {
            FieldKind::Checkbox => {
                let next = if workspace
                    .form_values
                    .get(&field.name)
                    .is_some_and(|v| v == "true")
                {
                    "false"
                } else {
                    "true"
                };
                next.to_owned()
            }
            FieldKind::Radio | FieldKind::Dropdown | FieldKind::OptionList => {
                if field.options.is_empty() {
                    return;
                }
                let current = workspace
                    .form_values
                    .get(&field.name)
                    .cloned()
                    .unwrap_or_default();
                let position = field.options.iter().position(|option| option == &current);
                let next = position.map_or(0, |pos| (pos + 1) % field.options.len());
                field.options[next].clone()
            }
            _ => return,
        };
        workspace.form_values.insert(field.name, updated);
        self.pdf_sync_form_json();
        self.request_redraw();
    }
}
