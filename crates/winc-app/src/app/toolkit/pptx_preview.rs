//! Office 工具页的 PPTX 幻灯片预览：按需在后台渲染当前幻灯片（对应 qraft `PowerPointView` 的画布与翻页）。

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use winc_preview::image::Pixels;
use winc_preview::pdf::PageSize;

use super::*;

/// PPTX 工具页的幻灯片预览状态。
#[derive(Debug)]
pub(crate) struct PptxWorkspace {
    /// 源文件路径。
    pub path: String,
    /// 演示文稿字节（后台渲染时共享）。
    pub bytes: Arc<Vec<u8>>,
    /// 各页尺寸（点）。
    pub pages: Vec<PageSize>,
    /// 代次（切换文档时丢弃旧结果）。
    pub generation: u64,
    /// 当前幻灯片下标（从 0 起）。
    pub current: usize,
    /// 已渲染幻灯片：(页下标, 位图宽度) → 位图。
    pub rendered: HashMap<(usize, u32), Arc<Pixels>>,
    /// 渲染失败的原因。
    pub failed: HashMap<(usize, u32), String>,
    /// 正在渲染的请求。
    pub pending: HashSet<(usize, u32)>,
    /// 整个预览区矩形（绘制时更新）。
    pub pane_rect: Option<Rect>,
}

/// 返回文件扩展名（小写）。
fn office_ext(path: &str) -> String {
    std::path::Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

impl App {
    /// 为当前 Office 工具页同步 PPTX 预览：源路径变化时重新读取页数并重置缓存。
    pub(super) fn pptx_sync_workspace(&mut self) {
        if self.toolkit_page() != Some(ToolId::Generic("office_editor")) {
            self.toolkit.pptx_workspace = None;
            return;
        }
        let source = self.toolkit.simple.fields[0].text().trim().to_owned();
        if !matches!(office_ext(&source).as_str(), "pptx" | "pptm") {
            self.toolkit.pptx_workspace = None;
            return;
        }
        if self
            .toolkit
            .pptx_workspace
            .as_ref()
            .is_some_and(|workspace| workspace.path == source)
        {
            return;
        }
        self.toolkit.pptx_workspace = None;
        let Ok(bytes) = std::fs::read(&source) else {
            return;
        };
        if bytes.len() > 256 * 1024 * 1024 {
            return;
        }
        let glyphs = crate::app::preview::images::system_glyphs();
        let Ok(deck) = winc_preview::pptx::Deck::from_bytes(bytes.clone(), glyphs) else {
            return;
        };
        let pages = deck.pages().to_vec();
        drop(deck);
        self.toolkit.pptx_generation = self.toolkit.pptx_generation.wrapping_add(1);
        self.toolkit.pptx_workspace = Some(PptxWorkspace {
            path: source,
            bytes: Arc::new(bytes),
            pages,
            generation: self.toolkit.pptx_generation,
            current: 0,
            rendered: HashMap::new(),
            failed: HashMap::new(),
            pending: HashSet::new(),
            pane_rect: None,
        });
        self.request_redraw();
    }

    /// 请求后台渲染一页幻灯片；已有缓存或进行中时跳过。
    pub(crate) fn pptx_request_slide(&mut self, page: usize, width: u32) {
        let width = width.clamp(1, winc_preview::pdf::MAX_SIDE);
        let Some(workspace) = self.toolkit.pptx_workspace.as_mut() else {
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
        let event = UserEvent::ToolkitPptxSlide {
            generation,
            page,
            width,
            result: Arc::clone(&slot),
        };
        self.spawn_then(event, move || {
            let glyphs = crate::app::preview::images::system_glyphs();
            let result = winc_preview::pptx::Deck::from_bytes(bytes.as_ref().clone(), glyphs)
                .and_then(|deck| deck.render(page, width, height))
                .map(Arc::new);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(result);
            }
        });
    }

    /// 后台幻灯片渲染完成：写回缓存并重绘。
    pub(in crate::app) fn pptx_slide_rendered(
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
            .unwrap_or_else(|| Err("slide render did not produce a result".into()));
        let mut changed = false;
        if let Some(workspace) = self.toolkit.pptx_workspace.as_mut()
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

    /// 处理 PPTX 预览的翻页与空白点击。
    pub(in crate::app) fn pptx_click(&mut self, hit: ToolkitHit) {
        match hit {
            ToolkitHit::PptxPrev | ToolkitHit::PptxNext => {
                let delta = if matches!(hit, ToolkitHit::PptxNext) {
                    1
                } else {
                    -1
                };
                if let Some(workspace) = self.toolkit.pptx_workspace.as_mut()
                    && !workspace.pages.is_empty()
                {
                    let max = workspace.pages.len() - 1;
                    let next = (workspace.current as isize + delta).clamp(0, max as isize) as usize;
                    workspace.current = next;
                }
                self.request_redraw();
            }
            ToolkitHit::PptxPane => {}
            _ => {}
        }
    }
}
