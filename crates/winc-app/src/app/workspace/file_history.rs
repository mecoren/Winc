//! 文本编辑器的本地文件历史：保存前快照、历史版本对话框与对比 / 恢复 / 清空动作。

use std::path::{Path, PathBuf};

use super::*;
use winc_i18n::t;
use winc_toolkit::file_history::{FileHistoryStore, FileSnapshotMeta};

/// 历史版本对话框最多同时显示的行数。
pub(crate) const LOCAL_HISTORY_VISIBLE_ROWS: usize = 8;
/// 历史版本列表每行高度（逻辑像素）。
pub(crate) const LOCAL_HISTORY_ROW_H: f32 = 26.0;

/// 历史版本对话框的状态。
#[derive(Debug, Clone)]
pub(crate) struct LocalHistoryDialog {
    /// 对话框对应的原文档。
    pub doc_id: DocumentId,
    /// 原文档的本机路径。
    pub path: PathBuf,
    /// 文件名（对话框说明使用）。
    pub title: String,
    /// 快照列表（新 → 旧）。
    pub snapshots: Vec<FileSnapshotMeta>,
    /// 当前选中的快照下标。
    pub selected: usize,
    /// 「清空历史」是否处于二次确认状态。
    pub clear_armed: bool,
}

/// 历史版本对话框各部件的矩形。
#[derive(Debug, Clone)]
pub(crate) struct LocalHistoryLayout {
    pub panel: Rect,
    pub close: Rect,
    pub list: Rect,
    pub rows: Vec<Rect>,
    pub compare: Rect,
    pub restore: Rect,
    pub clear: Rect,
    pub cancel: Rect,
}

/// 返回列表当前第一行对应的快照下标，保证选中项在可见范围内。
pub(crate) fn local_history_row_start(selected: usize, count: usize) -> usize {
    if count <= LOCAL_HISTORY_VISIBLE_ROWS {
        0
    } else {
        (selected + 1)
            .saturating_sub(LOCAL_HISTORY_VISIBLE_ROWS)
            .min(count - LOCAL_HISTORY_VISIBLE_ROWS)
    }
}

impl LocalHistoryLayout {
    /// 按窗口大小、快照数量与选中项计算布局。
    pub(crate) fn compute(window: Rect, count: usize, selected: usize) -> Self {
        let pad = 14.0;
        let width = (window.w - 32.0)
            .clamp(320.0, 540.0)
            .min(window.w)
            .max(280.0);
        let visible = count.min(LOCAL_HISTORY_VISIBLE_ROWS);
        let blank_h = 48.0_f32;
        let list_h = if visible == 0 {
            blank_h
        } else {
            visible as f32 * LOCAL_HISTORY_ROW_H + 8.0
        };
        let header_h = 20.0;
        let desc_h = 18.0;
        let footer_h = 28.0;
        let height = pad + header_h + 6.0 + desc_h + 10.0 + list_h + 12.0 + footer_h + pad;
        let x = ((window.w - width) / 2.0).max(8.0).round();
        let y = ((window.h - height) / 2.0).max(8.0).round();
        let panel = Rect::new(x, y, width, height);
        let inner_x = x + pad;
        let inner_w = (width - 2.0 * pad).max(1.0);
        let close = Rect::new(panel.right() - pad - 20.0, y + pad, 20.0, 20.0);
        let list_y = y + pad + header_h + 6.0 + desc_h + 10.0;
        let list = Rect::new(inner_x, list_y, inner_w, list_h);
        let start = local_history_row_start(selected, count);
        let rows = (0..visible)
            .map(|row| {
                let _ = start;
                Rect::new(
                    inner_x + 4.0,
                    list_y + 4.0 + row as f32 * LOCAL_HISTORY_ROW_H,
                    (inner_w - 8.0).max(1.0),
                    LOCAL_HISTORY_ROW_H,
                )
            })
            .collect();
        let footer_y = list.bottom() + 12.0;
        let gap = 8.0;
        let button_w = ((inner_w - 3.0 * gap) / 4.0).clamp(72.0, 118.0);
        let cancel = Rect::new(panel.right() - pad - button_w, footer_y, button_w, footer_h);
        let clear = Rect::new(cancel.x - gap - button_w, footer_y, button_w, footer_h);
        let restore = Rect::new(clear.x - gap - button_w, footer_y, button_w, footer_h);
        let compare = Rect::new(restore.x - gap - button_w, footer_y, button_w, footer_h);
        Self {
            panel,
            close,
            list,
            rows,
            compare,
            restore,
            clear,
            cancel,
        }
    }
}

/// 保存前快照的当前毫秒时间戳。
pub(crate) fn history_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}

/// 格式化字节数（`B` / `KB` / `MB`）。
pub(crate) fn history_size_text(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

impl App {
    /// 返回本地文件历史存储（应用状态目录下的 `file-history/`）。
    pub(crate) fn file_history_store(&self) -> Option<FileHistoryStore> {
        let base = self
            .store
            .state_path
            .as_deref()
            .and_then(Path::parent)
            .or_else(|| self.toolkit.prefs_path.as_deref().and_then(Path::parent))?;
        Some(FileHistoryStore::new(base.join("file-history")))
    }

    /// 覆盖保存前为 `path` 的磁盘旧内容留存快照（尽力而为，失败不阻塞保存）。
    pub(crate) fn snapshot_file_history_before_write(&self, path: &Path) {
        if winc_backend::is_remote(path) {
            return;
        }
        let Some(store) = self.file_history_store() else {
            return;
        };
        let _ = store.snapshot_before_write(path, history_now_ms());
    }

    /// 打开文档 `id` 对应的本地历史版本对话框。
    pub(in crate::app) fn open_local_history(&mut self, doc_id: DocumentId) {
        let Some(path) = self
            .editor
            .document(doc_id)
            .and_then(|doc| doc.path.clone())
            .filter(|path| !winc_backend::is_remote(path))
        else {
            return;
        };
        let Some(store) = self.file_history_store() else {
            return;
        };
        let snapshots = store.list_snapshots(&path);
        let title = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| path.display().to_string());
        self.overlays.local_history = Some(LocalHistoryDialog {
            doc_id,
            path,
            title,
            snapshots,
            selected: 0,
            clear_armed: false,
        });
        self.request_redraw();
    }

    /// 关闭历史版本对话框。
    pub(in crate::app) fn close_local_history(&mut self) {
        if self.overlays.local_history.take().is_some() {
            self.request_redraw();
        }
    }

    /// 点击历史版本对话框：选中版本或执行按钮动作。
    pub(in crate::app) fn press_local_history_dialog(&mut self, x: f32, y: f32, double: bool) {
        let Some(dialog) = self.overlays.local_history.as_ref() else {
            return;
        };
        let layout = LocalHistoryLayout::compute(
            self.layout.window,
            dialog.snapshots.len(),
            dialog.selected,
        );
        if !layout.panel.contains(x, y)
            || layout.close.contains(x, y)
            || layout.cancel.contains(x, y)
        {
            self.close_local_history();
            return;
        }
        let count = dialog.snapshots.len();
        if count == 0 {
            return;
        }
        if layout.compare.contains(x, y) {
            self.local_history_open_snapshot(true);
            return;
        }
        if layout.restore.contains(x, y) {
            self.local_history_open_snapshot(false);
            return;
        }
        if layout.clear.contains(x, y) {
            self.local_history_request_clear();
            return;
        }
        if let Some(row) = layout.rows.iter().position(|rect| rect.contains(x, y)) {
            let start = local_history_row_start(dialog.selected, count);
            let index = start + row;
            if index < count {
                if let Some(dialog) = self.overlays.local_history.as_mut() {
                    dialog.selected = index;
                    dialog.clear_armed = false;
                }
                if double {
                    self.local_history_open_snapshot(false);
                } else {
                    self.request_redraw();
                }
            }
        }
    }

    /// 清空当前文件全部历史：第一次点击进入确认态，再次点击执行。
    pub(in crate::app) fn local_history_request_clear(&mut self) {
        let Some((path, armed)) = self
            .overlays
            .local_history
            .as_ref()
            .map(|dialog| (dialog.path.clone(), dialog.clear_armed))
        else {
            return;
        };
        if !armed {
            if let Some(dialog) = self.overlays.local_history.as_mut() {
                dialog.clear_armed = true;
            }
            self.request_redraw();
            return;
        }
        if let Some(store) = self.file_history_store() {
            let _ = store.clear_snapshots(&path);
        }
        if let Some(dialog) = self.overlays.local_history.as_mut() {
            dialog.clear_armed = false;
            dialog.snapshots.clear();
            dialog.selected = 0;
        }
        self.request_redraw();
    }

    /// 把选中的历史快照读成新标签；`compare` 为真时再与当前文档打开对比。
    fn local_history_open_snapshot(&mut self, compare: bool) {
        let Some(dialog) = self.overlays.local_history.clone() else {
            return;
        };
        let Some(meta) = dialog.snapshots.get(dialog.selected).cloned() else {
            return;
        };
        let Some(store) = self.file_history_store() else {
            return;
        };
        let bytes = match store.read_snapshot(&dialog.path, &meta.id) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.notify(
                    NoticeKind::Error,
                    t!(
                        "workspace-local-history-load-failed",
                        error = error.to_string()
                    ),
                );
                return;
            }
        };
        let (text, _) = winc_editor::encoding::decode_unknown(&bytes);
        let time = winc_toolkit::generator_tools::format_local_datetime(
            i64::try_from(meta.saved_at_ms).unwrap_or(i64::MAX),
        );
        let title = t!(
            "workspace-local-history-snapshot-title",
            name = dialog.title.as_str(),
            time = time.as_str()
        );
        let index = self.editor.open_untitled_with(&title, &text);
        let snapshot_id = self.editor.documents[index].id;
        self.close_local_history();
        if compare && self.editor.document(dialog.doc_id).is_some() {
            self.compare_tabs([dialog.doc_id, snapshot_id]);
        }
        self.request_redraw();
    }

    /// 历史版本对话框打开期间的键盘操作：Esc 关闭，↑/↓ 选择版本，回车对比当前。
    pub(in crate::app) fn local_history_key(&mut self, key: &winit::keyboard::Key) {
        use winit::keyboard::{Key, NamedKey};

        let Some(dialog) = self.overlays.local_history.as_mut() else {
            return;
        };
        let count = dialog.snapshots.len();
        match key {
            Key::Named(NamedKey::Escape) => self.close_local_history(),
            Key::Named(NamedKey::Home) if count > 0 => {
                dialog.selected = 0;
                dialog.clear_armed = false;
                self.request_redraw();
            }
            Key::Named(NamedKey::End) if count > 0 => {
                dialog.selected = count - 1;
                dialog.clear_armed = false;
                self.request_redraw();
            }
            Key::Named(NamedKey::ArrowUp) if count > 0 => {
                dialog.selected = if dialog.selected == 0 {
                    count - 1
                } else {
                    dialog.selected.saturating_sub(1).min(count - 1)
                };
                dialog.clear_armed = false;
                self.request_redraw();
            }
            Key::Named(NamedKey::ArrowDown) if count > 0 => {
                dialog.selected = (dialog.selected + 1) % count;
                dialog.clear_armed = false;
                self.request_redraw();
            }
            Key::Named(NamedKey::Enter) if count > 0 => {
                self.local_history_open_snapshot(true);
            }
            _ => {}
        }
    }
}
