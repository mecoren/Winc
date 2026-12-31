//! 工具箱目录与收藏 / 最近使用。

use super::*;
use winc_toolkit::catalog::{self, Category};

/// 返回按 qraft 目录顺序排列、且至少有一个已接入工具的分类。
pub(crate) fn toolkit_visible_categories() -> Vec<Category> {
    Category::ALL
        .into_iter()
        .filter(|&category| catalog::implemented_in(category).next().is_some())
        .collect()
}

/// 返回分类在折叠状态数组中的槽位。
pub(crate) fn toolkit_category_slot(category: Category) -> usize {
    Category::ALL
        .iter()
        .position(|&item| item == category)
        .unwrap_or(0)
}

impl App {
    /// 返回按收藏顺序排列的收藏工具。
    pub(crate) fn toolkit_favorites(&self) -> Vec<ToolId> {
        let mut favorites = Vec::new();
        for id in &self.config.tools_favorites {
            if let Some(tool) = ToolId::from_id(id)
                && !favorites.contains(&tool)
            {
                favorites.push(tool);
            }
        }
        favorites
    }

    /// 返回工具是否已收藏。
    pub(crate) fn toolkit_is_favorite(&self, tool: ToolId) -> bool {
        self.toolkit_favorites().contains(&tool)
    }

    /// 写回收藏列表并保存配置。
    fn toolkit_set_favorites(&mut self, favorites: &[ToolId]) {
        self.config.tools_favorites = favorites.iter().map(|tool| tool.id().to_owned()).collect();
        self.save_config();
    }

    /// 切换工具收藏状态；新收藏排在末尾。
    pub(super) fn toolkit_toggle_favorite(&mut self, tool: ToolId) {
        let mut favorites = self.toolkit_favorites();
        if let Some(index) = favorites.iter().position(|item| *item == tool) {
            favorites.remove(index);
        } else {
            favorites.push(tool);
        }
        self.toolkit_set_favorites(&favorites);
    }

    /// 收藏列表中上移或下移一项；越界时忽略。
    pub(super) fn toolkit_move_favorite(&mut self, tool: ToolId, delta: isize) {
        let mut favorites = self.toolkit_favorites();
        let Some(index) = favorites.iter().position(|item| *item == tool) else {
            return;
        };
        let Some(next) = index.checked_add_signed(delta) else {
            return;
        };
        if next < favorites.len() && next != index {
            favorites.swap(index, next);
            self.toolkit_set_favorites(&favorites);
        }
    }

    /// 返回最近使用的工具，最新的在前，最多 [`winc_config::TOOLS_RECENTS_MAX`] 项。
    pub(crate) fn toolkit_recents(&self) -> Vec<ToolId> {
        let mut recents = Vec::new();
        for id in &self.config.tools_recents {
            if let Some(tool) = ToolId::from_id(id)
                && !recents.contains(&tool)
            {
                recents.push(tool);
            }
            if recents.len() == winc_config::TOOLS_RECENTS_MAX {
                break;
            }
        }
        recents
    }

    /// 记录一次工具打开：置顶、去重并截断，然后保存配置。
    pub(super) fn toolkit_record_recent(&mut self, tool: ToolId) {
        let mut recents = self.toolkit_recents();
        recents.retain(|item| *item != tool);
        recents.insert(0, tool);
        recents.truncate(winc_config::TOOLS_RECENTS_MAX);
        self.config.tools_recents = recents.iter().map(|tool| tool.id().to_owned()).collect();
        self.save_config();
    }

    /// 在新窗口中打开工具。
    pub(super) fn toolkit_open_in_new_window(&mut self, tool: ToolId) {
        self.link
            .shared
            .request(crate::winc::Request::NewWindowTool(tool));
    }

    /// 打开指定工具；已显示同一工具时保持不变。供命令面板与执行历史使用。
    pub(crate) fn toolkit_open_tool(&mut self, tool: ToolId) {
        if self.toolkit.active == Some(tool) {
            return;
        }
        self.toolkit_open(tool);
    }

    /// 启动新窗口时直接打开指定工具；独立工具窗口不显示侧栏，专注当前工具。
    pub(crate) fn toolkit_open_external(&mut self, tool: ToolId) {
        self.toolkit_open(tool);
        self.toolkit.standalone = true;
        self.panels.sidebar.visible = false;
        self.relayout();
    }

    /// 当前窗口是否是该工具的独立弹窗。
    pub(crate) fn is_tool_window(&self, tool: ToolId) -> bool {
        self.toolkit.standalone && self.toolkit.active == Some(tool)
    }
}
