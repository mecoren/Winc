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

/// 返回工具用于搜索的文本：中英文名称、描述与关键词，附带下划线拆成空格的标识。
fn tool_search_text(tool: ToolId) -> String {
    let entry = catalog::find(tool.id()).expect("已接入的工具必须在目录中");
    format!(
        "{} {} {} {} {} {}",
        entry.name.zh,
        entry.name.en,
        entry.description.zh,
        entry.description.en,
        entry.keywords.join(" "),
        tool.id().replace('_', " "),
    )
}

/// 在工具目录中按模糊匹配返回搜索结果（得分高的在前，同分保持目录顺序）。
pub(crate) fn toolkit_search_tools(query: &str) -> Vec<ToolId> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(i32, ToolId)> = catalog::implemented()
        .filter_map(|entry| ToolId::from_id(entry.id))
        .filter_map(|tool| {
            let target = tool_search_text(tool).to_lowercase();
            winc_toolkit::fuzzy::fuzzy_score(&query, &target).map(|score| (score, tool))
        })
        .collect();
    scored.sort_by_key(|a| std::cmp::Reverse(a.0));
    scored.into_iter().map(|(_, tool)| tool).collect()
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

    /// 侧栏显示的最近使用工具（最多 5 项）。
    pub(crate) fn toolkit_recent_rows(&self) -> Vec<ToolId> {
        self.toolkit_recents().into_iter().take(5).collect()
    }

    /// 返回工具箱侧栏内容的总高度（逻辑像素），供滚轮与滚动范围计算。
    pub(crate) fn toolkit_sidebar_content_height(&self) -> f32 {
        const ROW: f32 = 30.0;
        const GAP: f32 = 2.0;
        const TOP: f32 = 6.0;
        const BOTTOM: f32 = 8.0;
        let query = self.toolkit.search.text().trim().to_owned();
        if !query.is_empty() {
            let count = toolkit_search_tools(&query).len();
            if count == 0 {
                return self.layout.tree.h;
            }
            return TOP + count as f32 * (ROW + GAP) + BOTTOM;
        }
        let mut height = TOP;
        height += ROW + GAP;
        height += 16.0;
        height += self.toolkit_favorites().len() as f32 * (ROW + GAP);
        for category in toolkit_visible_categories() {
            let count = catalog::implemented_in(category)
                .filter_map(|entry| ToolId::from_id(entry.id))
                .count();
            let slot = toolkit_category_slot(category);
            let collapsed = self.toolkit.collapsed.get(slot).copied().unwrap_or(false);
            height += ROW + GAP;
            if !collapsed {
                height += count as f32 * (ROW + GAP);
            }
            height += 4.0;
        }
        height += 22.0;
        height += self.toolkit_recent_rows().len() as f32 * (ROW + GAP);
        height + BOTTOM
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
    pub(crate) fn toolkit_open_in_new_window(&mut self, tool: ToolId) {
        if self.toolkit.standalone {
            return;
        }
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
