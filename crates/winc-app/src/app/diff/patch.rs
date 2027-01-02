//! 文件比较差异视图的交换两侧与导出补丁（`.patch`）。

use super::*;
use winc_toolkit::compare::{self, DiffOptions};

impl App {
    /// 交换当前文件比较差异的左右两侧；不是文件比较时不做事。
    pub(in crate::app) fn swap_diff_sides(&mut self) {
        let Some(index) = self.editor.active else {
            return;
        };
        let Some(view) = self.editor.documents[index].diff.as_deref_mut() else {
            return;
        };
        if view.file_pair.is_none() {
            return;
        }
        view.swap_file_pair_sides();
        self.request_redraw();
    }

    /// 返回当前文件比较的补丁默认文件名与统一格式补丁文本。
    pub(in crate::app) fn diff_patch(&self) -> Option<(String, String)> {
        let view = self.editor.active()?.diff.as_deref()?;
        view.file_pair.as_ref()?;
        let old = view.old.text.to_string();
        let new = view.new.text.to_string();
        let old_name = file_label(&view.old.title);
        let new_name = file_label(&view.new.title);
        let result = compare::compute_diff_with_names(
            &old,
            &new,
            DiffOptions {
                ignore_whitespace: false,
                ignore_case: false,
                ignore_eol: false,
            },
            &old_name,
            &new_name,
        );
        Some((
            format!("{}-{}.patch", name_part(&old_name), name_part(&new_name)),
            result.patch,
        ))
    }

    /// 导出当前文件比较的统一格式补丁：选择保存位置后写入 `.patch` 文件。
    pub(in crate::app) fn export_diff_patch(&mut self) {
        let Some(view) = self.editor.active().and_then(|doc| doc.diff.as_deref()) else {
            return;
        };
        if view.file_pair.is_none() {
            return;
        }
        if view.old.text.chars().all(char::is_whitespace)
            && view.new.text.chars().all(char::is_whitespace)
        {
            self.flash(t!("tools-compare-patch-empty"));
            return;
        }
        let Some((name, patch)) = self.diff_patch() else {
            return;
        };
        self.pick(crate::app::Pick::SavePatch {
            name: name.into_boxed_str(),
            text: patch.into_boxed_str(),
        });
    }

    /// 补丁保存位置已选：写入补丁文本并提示结果。
    pub(in crate::app) fn diff_patch_saved(&mut self, path: &Path, text: &str) {
        match winc_config::files::write_private(path, text) {
            Ok(()) => {
                let message = t!("tools-base64-saved-to", path = path.display().to_string());
                self.flash(message);
            }
            Err(error) => {
                let prefix = t!("tools-base64-save-failed");
                self.flash(format!("{prefix}{error}"));
            }
        }
        self.request_redraw();
    }
}

/// 补丁头使用的单侧名称：标题中带版本说明时只取文件名部分。
fn file_label(title: &str) -> String {
    title.split(" · ").next().unwrap_or(title).trim().to_owned()
}

/// 默认补丁文件名中的单侧名字：去掉路径分隔符并替换文件系统不允许的字符。
fn name_part(label: &str) -> String {
    label
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(label)
        .chars()
        .map(|ch| match ch {
            ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            other => other,
        })
        .collect()
}
