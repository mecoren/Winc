//! 开发者工具箱：工具状态、打开与运行。
//!
//! 工具是独立页面而不是编辑器标签：选中工具后主区域显示工具页，编辑器的文件标签栏隐藏；JSON
//! 格式化器在顶部有自己的工具标签栏，Base64 转换器与文本比较整页显示、没有标签。工具页关闭或
//! 用户切回文件时，关闭工具文档并恢复编辑器视图；各工具的输入、输出文本保存在状态里，再次打开
//! 时恢复。工具页的文本区仍是 Winc 的可编辑 / 只读文档，绘制与输入复用编辑器。

mod auto;
mod codec;
mod compare_docs;
mod json_docs;
mod json_formatter;
mod prefs;
mod text_compare;
use std::collections::HashSet;
use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use winc_core::Selection;
use winc_editor::diff_view::{DiffSide, DiffView};
use winc_editor::panes::{Axis, PaneId};
use winc_i18n::t;
use winc_syntax::Language;
use winc_toolkit::compare::{self, DiffOptions};
use winc_toolkit::json_entity::{self, EntityLanguage};
use winc_toolkit::json_formats::{self, DataFormat};
use winc_toolkit::json_ops::{self, SortMode};
use winc_toolkit::json_query::{self, QueryEngine};
use winc_toolkit::json_repair::{self, JsonErrorKind};
use winc_toolkit::json_tree;
use winc_toolkit::{ToolId, base64, json};
use winit::event::MouseScrollDelta;

use super::*;

/// 工具页输入、输出两手栏头部的高度（逻辑像素）：与 qraft 的编辑器标题栏同高（26，含 1 像素底线）。
pub(crate) const TOOL_HEADER_H: f32 = 26.0;
/// JSON 修复报告 / 精度警示条的高度（逻辑像素）。
pub(crate) const JSON_BANNER_H: f32 = 24.0;
/// Base64 工具页配置面板的高度（逻辑像素）：从卡片顶部（原标签栏位置）开始，包含标题与两行选项。
pub(crate) const BASE64_CONFIG_H: f32 = 114.0;

/// 侧栏工具箱中的分类数量，与视图中的分组顺序一致。
pub(crate) const TOOL_GROUP_COUNT: usize = 3;

/// JSON 格式化器页头的下拉菜单。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JsonMenu {
    /// 键排序。
    Sort,
    /// 转换为实体类或数据格式。
    Convert,
    /// 时间戳互转。
    Timestamp,
}

/// JSON 历史面板里等待确认的操作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JsonHistoryConfirm {
    /// 清空全部未固定历史。
    Clear,
    /// 删除指定历史条目（原始下标）。
    Delete(usize),
}

/// 「转换为」菜单的目标。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JsonConvert {
    /// 生成实体类代码。
    Entity(EntityLanguage),
    /// 转换为目标数据格式。
    Data(DataFormat),
}

/// JSON 格式化器的输出视图。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum JsonView {
    /// 文本视图：只读输出文档。
    #[default]
    Text,
    /// 树形视图：可折叠的 JSON 树。
    Tree,
    /// `JSONPath` / `JMESPath` 查询视图。
    JsonPath,
}

/// 「发送到」菜单的目标工具。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SendTarget {
    /// JSON 格式化器。
    JsonFormatter,
    /// Base64 转换器。
    Base64Codec,
    /// 文本比较工具 · 文本 A。
    CompareA,
    /// 文本比较工具 · 文本 B。
    CompareB,
    /// 文本编辑器：作为新的未命名文档打开。
    Editor,
}

/// 树形视图复制的内容。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TreeCopyKind {
    /// 节点路径。
    Path,
    /// 节点完整 JSON 值。
    Value,
    /// 推断标签的原始字符串值。
    Inferred,
}

/// 侧栏工具箱、工具标签与工具页上的可点击目标。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolkitHit {
    /// 侧栏工具列表中的「文本编辑器」：回到编辑器视图。
    Editor,
    /// 侧栏工具列表中的一个分类标题：展开或折叠子工具。
    Group(usize),
    /// 侧栏工具列表中的一项工具。
    Tool(ToolId),
    /// JSON 文档 Tab：切换到对应下标（`json_docs` 下标）。
    JsonDocTab(usize),
    /// JSON 文档 Tab 的关闭按钮：关闭对应文档。
    JsonDocClose(usize),
    /// JSON 文档 Tab 栏的「+」：新建空白文档。
    JsonDocNew,
    /// JSON 文档 Tab 右键菜单：重命名。
    JsonTabMenuRename(usize),
    /// JSON 文档 Tab 右键菜单：固定或取消固定。
    JsonTabMenuPin(usize),
    /// JSON 文档 Tab 右键菜单：关闭。
    JsonTabMenuClose(usize),
    /// JSON 文档 Tab 右键菜单：点击菜单外关闭（`action` 为选择项时为 `None`）。
    JsonTabMenuDismiss,
    /// JSON 的缩进方式。
    Indent(json::Indent),
    /// JSON：格式化输入。
    Format,
    /// JSON：修复常见语法错误并写回输入。
    Repair,
    /// JSON：压缩为单行。
    Minify,
    /// JSON：转义为字符串字面量。
    Escape,
    /// JSON：去除转义。
    Unescape,
    /// JSON：展开嵌套 JSON 字符串并写回输入。
    ExpandNested,
    /// JSON：打开某个下拉菜单（排序 / 转换 / 时间戳）。
    JsonMenuOpen(JsonMenu),
    /// JSON：关闭修复报告条。
    RepairReportClose,
    /// JSON：关闭精度警示条。
    PrecisionClose,
    /// JSON：选择一种键排序。
    SortPick(SortMode, bool),
    /// JSON：选择一种转换目标。
    ConvertPick(JsonConvert),
    /// JSON：时间戳转换方向（`true` 为时间戳转可读时间）。
    TimestampPick(bool),
    /// JSON：打开或关闭历史面板。
    History,
    /// JSON：关闭历史面板。
    HistoryClose,
    /// JSON：保存当前输入到历史。
    HistorySave,
    /// JSON：请求清空历史（弹确认）。
    HistoryClear,
    /// JSON：确认清空历史。
    HistoryConfirmOk,
    /// JSON：取消历史确认。
    HistoryConfirmCancel,
    /// JSON：恢复一条历史。
    HistoryRestore(usize),
    /// JSON：固定或取消固定一条历史。
    HistoryPin(usize),
    /// JSON：请求删除一条历史（弹确认）。
    HistoryDelete(usize),
    /// JSON：打开本地文件到输入。
    OpenFile,
    /// JSON：切换输出视图（文本 / 树形 / `JSONPath`）。
    JsonView(JsonView),
    /// JSON 树形视图：折叠或展开一行。
    TreeToggle(usize),
    /// JSON 树形视图：展开全部。
    TreeExpandAll,
    /// JSON 树形视图：收起全部。
    TreeCollapseAll,
    /// JSON 树形视图：复制节点路径。
    TreeCopyPath(usize),
    /// JSON 树形视图：复制节点值。
    TreeCopyValue(usize),
    /// JSON 树形视图：复制推断标签的原始值。
    TreeCopyInferred(usize),
    /// JSON 查询视图：切换查询引擎。
    QueryEnginePick(QueryEngine),
    /// 输出区：展开或收起「发送到」菜单。
    SendMenu,
    /// 「发送到」菜单：选择目标。
    SendPick(SendTarget),
    /// 文本比较文档 Tab：切换到对应下标（`compare_docs` 下标）。
    CompareDocTab(usize),
    /// 文本比较文档 Tab 的关闭按钮。
    CompareDocClose(usize),
    /// 文本比较文档 Tab 栏的「+」：新建对比文档。
    CompareDocNew,
    /// 文本比较文档 Tab 右键菜单：重命名。
    CompareTabMenuRename(usize),
    /// 文本比较文档 Tab 右键菜单：固定或取消固定。
    CompareTabMenuPin(usize),
    /// 文本比较文档 Tab 右键菜单：关闭。
    CompareTabMenuClose(usize),
    /// 文本比较文档 Tab 右键菜单：点击菜单外关闭。
    CompareTabMenuDismiss,
    /// 文本比较：打开文件到文本 A。
    CompareOpenA,
    /// 文本比较：打开文件到文本 B。
    CompareOpenB,
    /// 文本比较：清空文本 A。
    CompareClearA,
    /// 文本比较：清空文本 B。
    CompareClearB,
    /// JSON：跳到输入文档中出错的行列。
    ErrorChip,
    /// Base64 的转换方向。
    Action(base64::Action),
    /// Base64 是否使用 URL 安全字母表。
    UrlSafe,
    /// Base64 是否使用严格模式。
    Strict,
    /// Base64：解码 Hex 输出使用大写字母。
    HexUpper,
    /// Base64：编码文件时输出带 Data URL 前缀。
    DataUrl,
    /// Base64：跳到输入文档中出错的行列。
    Base64ErrorChip,
    /// Base64 文件编码拖放区 / 二进制预览面板：拦截落点，不切换窗格。
    Base64Pane,
    /// Base64：展开或收起模式菜单。
    ModeMenu,
    /// Base64：选择一种模式。
    ModePick(base64::Mode),
    /// Base64：选择要编码的文件。
    PickFile,
    /// Base64：把解码得到的二进制数据另存为文件。
    SaveBinary,
    /// 文本比较：忽略空白差异。
    CompareWhitespace,
    /// 文本比较：忽略大小写。
    CompareCase,
    /// 文本比较：忽略换行符差异。
    CompareEol,
    /// 文本比较：交换两侧内容。
    CompareSwap,
    /// 文本比较：导出补丁文件。
    ComparePatch,
    /// Base64：选择文件。
    /// 运行当前工具（Base64 的执行、文本比较的运行）。
    Run,
    /// 复制输出。
    Copy,
    /// 工具箱右键菜单：在新窗口打开。
    MenuOpenWindow,
    /// 工具箱右键菜单：收藏或取消收藏。
    MenuFavorite,
    /// 工具箱右键菜单：收藏上移。
    MenuMoveUp,
    /// 工具箱右键菜单：收藏下移。
    MenuMoveDown,
    /// 工具箱右键菜单：点击菜单以外区域，关闭菜单。
    MenuDismiss,
}

/// JSON 格式化器最近一次运行的结果摘要，显示在输出栏头部。
#[derive(Debug, Clone, Default)]
pub(crate) struct JsonReport {
    /// 输出 JSON 的结构统计；格式化失败或最近一次是转义类操作时为 `None`。
    pub stats: Option<json::Stats>,
    /// 输入中的语法错误位置；没有错误时为 `None`。
    pub error: Option<json::JsonError>,
    /// 输入错误的语法诊断类别。
    pub diagnostic: Option<JsonErrorKind>,
    /// 输入字节数。
    pub input_bytes: usize,
    /// 输出字节数。
    pub output_bytes: usize,
    /// 耗时（毫秒）。
    pub elapsed_ms: u64,
}

/// 工具及其输入、输出文档，以及文档关闭后保留的文本。
#[derive(Debug, Default, Clone)]
pub(crate) struct ToolDocs {
    /// 输入文档（文本比较为左侧的文本 A）。
    pub input: Option<DocumentId>,
    /// 输出文档（文本比较为右侧的文本 B）。
    pub output: Option<DocumentId>,
    /// 上次关闭时的输入文本。
    pub saved_input: String,
    /// 上次关闭时的输出文本。
    pub saved_output: String,
}

/// Base64 工具页的运行状态摘要。
#[derive(Debug, Clone, Default)]
pub(crate) struct Base64Report {
    /// 输入字节数。
    pub input_bytes: usize,
    /// 输出字节数。
    pub output_bytes: usize,
    /// 耗时（毫秒）。
    pub elapsed_ms: u64,
}

/// 工具箱面板底部的一条提示。
#[derive(Debug, Clone)]
pub(crate) struct ToolMessage {
    /// 提示文字。
    pub text: String,
    /// 是否为错误。
    pub error: bool,
}

/// 工具箱侧栏的行右键菜单。
#[derive(Debug, Clone, Copy)]
pub(crate) struct ToolkitContextMenu {
    /// 菜单作用的工具。
    pub tool: ToolId,
    /// 菜单左上角位置（逻辑像素）。
    pub x: f32,
    /// 菜单左上角位置（逻辑像素）。
    pub y: f32,
}

/// JSON 文档 Tab 的右键菜单。
#[derive(Debug, Clone, Copy)]
pub(crate) struct JsonTabMenu {
    /// 菜单作用的文档下标。
    pub index: usize,
    /// 菜单左上角位置（逻辑像素）。
    pub x: f32,
    /// 菜单左上角位置（逻辑像素）。
    pub y: f32,
}

/// 工具箱的状态。
#[derive(Debug, Default)]
pub(crate) struct ToolkitState {
    // 字段见下；`new` 里给 Base64 的 Data URL 前缀设与 qraft 一致的默认开启。
    /// 当前显示的工具页；回到编辑器时为 `None`。
    pub active: Option<ToolId>,
    /// JSON 多文档工作区的文档，按创建顺序排列。
    pub json_docs: Vec<winc_toolkit::prefs::JsonDoc>,
    /// 当前激活的 JSON 文档标识。
    pub json_active: Option<String>,
    /// JSON 文档 Tab 的右键菜单。
    pub json_tab_menu: Option<JsonTabMenu>,
    /// 正在重命名的 JSON 文档 Tab（下标与输入框）。
    pub json_tab_rename: Option<(usize, TextField)>,
    /// 文本比较多文档工作区的文档，按创建顺序排列。
    pub compare_docs: Vec<winc_toolkit::prefs::CompareDoc>,
    /// 当前激活的文本比较文档标识。
    pub compare_active: Option<String>,
    /// 文本比较文档 Tab 的右键菜单。
    pub compare_tab_menu: Option<JsonTabMenu>,
    /// 正在重命名的文本比较文档 Tab（下标与输入框）。
    pub compare_tab_rename: Option<(usize, TextField)>,
    /// 新文本比较文档标识的递增序号。
    pub compare_doc_seq: u64,
    /// 文本比较输入变化后等待刷新统计的时刻。
    pub compare_auto_due: Option<Instant>,
    /// 最近一次同步的文本比较两侧文档修订号。
    pub compare_seen_revisions: Option<(u64, u64)>,
    /// 新 JSON 文档标识的递增序号。
    pub json_doc_seq: u64,
    /// JSON 输入变化后等待自动格式化的时刻（400ms 防抖）。
    pub json_auto_due: Option<Instant>,
    /// 最近一次已同步的 JSON 输入文档修订号，用于检测用户编辑。
    pub json_seen_revision: Option<u64>,
    /// 工具偏好文件路径（`tool_prefs.json`）；`None` 时不写盘（测试）。
    pub prefs_path: Option<std::path::PathBuf>,
    /// 偏好写回的到期时刻（500ms 防抖）。
    pub prefs_due: Option<Instant>,
    /// 侧栏各分类是否已折叠。
    pub collapsed: [bool; TOOL_GROUP_COUNT],
    /// 侧栏右键菜单。
    pub menu: Option<ToolkitContextMenu>,
    /// 侧栏搜索框。
    pub search: TextField,
    /// JSON 的缩进方式。
    pub indent: json::Indent,
    /// JSON 页头打开的下拉菜单。
    pub json_menu: Option<JsonMenu>,
    /// 下拉菜单锚点（触发按钮的矩形）。
    pub json_menu_anchor: Option<Rect>,
    /// 「更多」菜单的滚动位置（逻辑像素）。
    pub json_menu_scroll: f32,
    /// 「更多」菜单的最大滚动量（绘制时更新）。
    pub json_menu_max_scroll: f32,
    /// 「更多」菜单的矩形（绘制时更新，滚轮命中用）。
    pub json_menu_rect: Option<Rect>,
    /// JSON 历史记录，最新的在前。
    pub json_history: Vec<json_ops::JsonHistoryEntry>,
    /// 下一条历史记录标识的序号。
    pub json_history_next: u64,
    /// JSON 历史面板是否展开。
    pub json_history_open: bool,
    /// JSON 历史面板里等待确认的清空 / 删除操作。
    pub json_history_confirm: Option<JsonHistoryConfirm>,
    /// JSON 格式化器最近一次运行的结果摘要。
    pub json_report: JsonReport,
    /// JSON 显式操作后的报告条文字（修复、展开嵌套、时间戳等）。
    pub json_repair_report: Option<String>,
    /// 最近一次格式化发现的大数字精度问题；为空时不显示警示条。
    pub json_precision: Vec<json_ops::PrecisionIssue>,
    /// 输入被识别为 JSON 之外的格式时的提示（如「已识别 YAML」）。
    pub json_format_hint: Option<String>,
    /// 输入是转义后的 JSON 字符串（显示一键去除转义提示）。
    pub json_escaped_hint: bool,
    /// 最近一次查询使用的输入修订号、表达式与引擎，用于输入或表达式变化后重算。
    pub json_query_key: Option<(u64, String, QueryEngine)>,
    /// JSON 输出视图。
    pub json_view: JsonView,
    /// JSON 树形视图的折叠路径。
    pub tree_collapsed: HashSet<String>,
    /// 用户是否手动折叠或展开过树节点。
    pub tree_touched: bool,
    /// JSON 树形视图的可见行缓存；输出变化时置空。
    pub tree: Option<json_tree::TreeData>,
    /// JSON 树形视图的滚动位置（逻辑像素）。
    pub tree_scroll: f32,
    /// JSON 树形视图的最大滚动量（绘制时更新）。
    pub tree_max_scroll: f32,
    /// JSON 查询引擎。
    pub query_engine: QueryEngine,
    /// `JSONPath` 表达式输入框。
    pub query_field: TextField,
    /// 查询结果文本。
    pub query_result: String,
    /// 查询错误（已本地化）。
    pub query_error: Option<String>,
    /// 是否运行过查询。
    pub query_ran: bool,
    /// 查询结果条数。
    pub query_count: usize,
    /// 查询结果的滚动位置（逻辑像素）。
    pub query_scroll: f32,
    /// 查询结果的最大滚动量（绘制时更新）。
    pub query_max_scroll: f32,
    /// 「发送到」菜单是否展开。
    pub send_open: bool,
    /// 「发送到」菜单锚点（触发按钮的矩形）。
    pub send_anchor: Option<Rect>,
    /// 文本比较打开文件的目标侧：`true` 为文本 B。
    pub compare_open_side: Option<bool>,
    /// Base64 的转换方向。
    pub action: base64::Action,
    /// Base64 编码模式。
    pub mode_encode: base64::Mode,
    /// Base64 解码模式。
    pub mode_decode: base64::Mode,
    /// Base64 模式菜单是否展开。
    pub mode_open: bool,
    /// Base64 是否使用 URL 安全字母表。
    pub url_safe: bool,
    /// Base64 是否使用严格模式。
    pub strict: bool,
    /// Base64 解码 Hex 输出是否使用大写字母。
    pub hex_upper: bool,
    /// Base64 编码文件是否带 Data URL 前缀。
    pub data_url: bool,
    /// Base64 最近一次解码得到的二进制数据。
    pub binary: Option<base64::Binary>,
    /// Base64 文件类编码选中的文件内容和文件名。
    pub file_bytes: Option<Vec<u8>>,
    /// Base64 文件类编码选中的文件名。
    pub file_name: Option<String>,
    /// Base64 最近一次运行的状态摘要（输入、输出字节与耗时）。
    pub base64_report: Base64Report,
    /// Base64 输入变化后等待自动执行的时刻（400ms 防抖）。
    pub base64_auto_due: Option<Instant>,
    /// 最近一次已同步的 Base64 输入文档修订号。
    pub base64_seen_revision: Option<u64>,
    /// Base64 最近一次解码错误的完整文案（预览面板显示）。
    pub base64_error: Option<String>,
    /// Base64 解码错误在输入中的字节偏移（用于错误定位 chip）。
    pub base64_error_offset: Option<usize>,
    /// Base64 宽松回退等提示（输出头部显示）。
    pub base64_alert: Option<String>,
    /// Base64 二进制结果为图片时解码出的位图（预览面板绘制）。
    pub base64_image: Option<winc_preview::image::Pixels>,
    /// 最近一次运行的提示。
    pub message: Option<ToolMessage>,
    /// 文本比较选项。
    pub compare_options: DiffOptions,
    /// 文本比较统计（新增 / 删除 / 未变更行数）。
    pub compare_stats: Option<compare::DiffStats>,
    /// 文本比较相似度（0 到 1）。
    pub compare_similarity: Option<f32>,
    /// 等待保存的补丁文本。
    pub compare_patch: Option<String>,
    /// JSON 格式化器的文档。
    pub json: ToolDocs,
    /// Base64 转换器的文档。
    pub base64: ToolDocs,
    /// 文本比较的文档。
    pub compare: ToolDocs,
}

impl ToolkitState {
    /// 新建工具箱状态：Base64 的 Data URL 前缀默认开启（与 qraft 的默认勾选一致）。
    pub(crate) fn new() -> Self {
        Self {
            data_url: true,
            ..Self::default()
        }
    }
}

impl App {
    /// 开发者工具箱模块是否启用（`tools.enabled`，默认为否）。
    pub(crate) fn tools_enabled(&self) -> bool {
        self.config.tools_enabled == Some(true)
    }

    /// 当前显示的工具页；回到编辑器或模块关闭时为 `None`。
    pub(crate) fn toolkit_page(&self) -> Option<ToolId> {
        self.tools_enabled()
            .then_some(self.toolkit.active)
            .flatten()
    }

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
    fn toolkit_toggle_favorite(&mut self, tool: ToolId) {
        let mut favorites = self.toolkit_favorites();
        if let Some(index) = favorites.iter().position(|item| *item == tool) {
            favorites.remove(index);
        } else {
            favorites.push(tool);
        }
        self.toolkit_set_favorites(&favorites);
    }

    /// 收藏列表中上移或下移一项；越界时忽略。
    fn toolkit_move_favorite(&mut self, tool: ToolId, delta: isize) {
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

    /// 在新窗口中打开工具。
    fn toolkit_open_in_new_window(&mut self, tool: ToolId) {
        self.link
            .shared
            .request(crate::winc::Request::NewWindowTool(tool));
    }

    /// 启动新窗口时直接打开指定工具。
    pub(crate) fn toolkit_open_external(&mut self, tool: ToolId) {
        self.toolkit_open(tool);
    }

    /// 在侧栏工具箱或 JSON 文档 Tab 上右键：弹出自定义菜单，其他位置关闭菜单；
    /// 返回是否已被工具箱处理。
    pub(crate) fn toolkit_context_click(&mut self, x: f32, y: f32) -> bool {
        if self.toolkit_page() == Some(ToolId::JsonFormatter)
            && let Some(ToolkitHit::JsonDocTab(index)) = winc_layout::hit(&self.hits.toolkit, x, y)
        {
            self.toolkit.menu = None;
            self.toolkit.json_tab_menu = Some(JsonTabMenu { index, x, y });
            self.request_redraw();
            return true;
        }
        if self.toolkit.json_tab_menu.take().is_some() {
            self.request_redraw();
        }
        if self.toolkit_page() == Some(ToolId::TextCompare)
            && let Some(ToolkitHit::CompareDocTab(index)) =
                winc_layout::hit(&self.hits.toolkit, x, y)
        {
            self.toolkit.menu = None;
            self.toolkit.compare_tab_menu = Some(JsonTabMenu { index, x, y });
            self.request_redraw();
            return true;
        }
        if self.toolkit.compare_tab_menu.take().is_some() {
            self.request_redraw();
        }
        if self.tools_enabled()
            && self.panels.sidebar.visible
            && self.panels.sidebar.view == winc_layout::SidebarView::Tools
            && let Some(hit) = winc_layout::hit(&self.hits.toolkit, x, y)
        {
            self.toolkit.menu = match hit {
                ToolkitHit::Tool(tool) => Some(ToolkitContextMenu { tool, x, y }),
                _ => None,
            };
            self.request_redraw();
            return true;
        }
        if self.toolkit.menu.take().is_some() {
            self.request_redraw();
        }
        false
    }

    /// 返回工具输入 / 输出文档所在窗格的编辑区矩形（不含上方头部与配置区）。
    pub(crate) fn toolkit_tool_pane_rect(
        &self,
        _tool: ToolId,
        doc: Option<DocumentId>,
        _input: bool,
    ) -> Option<Rect> {
        let id = doc?;
        self.panes
            .rects
            .iter()
            .find(|pane| self.editor.pane_tabs(pane.id).0.contains(&id))
            .map(|pane| pane.editor)
    }

    /// 工具页里窗格分隔线的上端（逻辑像素）：从头部行开始，不穿过标签栏或配置面板。
    pub(crate) fn toolkit_split_top(&self) -> Option<f32> {
        let l = &self.layout;
        match self.toolkit_page()? {
            ToolId::JsonFormatter => {
                Some(l.top_bar.bottom() + TOOL_HEADER_H + self.toolkit_banner_h())
            }
            ToolId::TextCompare => Some(l.top_bar.bottom()),
            ToolId::Base64Codec => Some(l.top_bar.y + BASE64_CONFIG_H),
        }
    }

    /// JSON 页是否有修复报告或精度警示条（占一行高度，左右两半各显示一条）。
    pub(crate) fn toolkit_banner_h(&self) -> f32 {
        if self.toolkit_page() == Some(ToolId::JsonFormatter)
            && (self.toolkit.json_repair_report.is_some()
                || !self.toolkit.json_precision.is_empty())
        {
            JSON_BANNER_H
        } else {
            0.0
        }
    }

    /// 工具页在顶栏下方额外占用的高度（逻辑像素），窗格的编辑区随之下移。
    pub(crate) fn toolkit_editor_shift(&self) -> f32 {
        match self.toolkit_page() {
            None => 0.0,
            Some(ToolId::JsonFormatter) => TOOL_HEADER_H + self.toolkit_banner_h(),
            Some(ToolId::TextCompare) => TOOL_HEADER_H,
            Some(ToolId::Base64Codec) => {
                (BASE64_CONFIG_H + TOOL_HEADER_H - self.layout.top_bar.h).max(0.0)
            }
        }
    }

    /// 重新排版前同步工具页：活动标签已不是工具文档（用户打开文件、关闭工具标签或模块关闭）时
    /// 保存文本、关闭工具文档并恢复编辑器视图。
    pub(crate) fn toolkit_sync(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        if !self.tools_enabled() {
            self.toolkit_dismiss(None);
            return;
        }
        let docs = self.docs(tool);
        let live = |id: Option<DocumentId>| id.is_some_and(|id| self.editor.index_of(id).is_some());
        let active_id = self.editor.active().map(|d| d.id);
        let on_tool_doc =
            active_id.is_some_and(|id| docs.input == Some(id) || docs.output == Some(id));
        if live(docs.input) && live(docs.output) && on_tool_doc {
            return;
        }
        let keep = active_id.filter(|&id| docs.input != Some(id) && docs.output != Some(id));
        self.toolkit_dismiss(keep);
    }

    /// 处理开发者工具箱 `JSONPath` 输入框中的按键：回车执行查询，Esc 回到编辑区，其余交给输入框。
    pub(in crate::app) fn on_key_toolkit_field(
        &mut self,
        event: &winit::event::KeyEvent,
        base: &str,
        cmd: bool,
    ) {
        use winit::keyboard::{Key, NamedKey};

        if !self.toolkit_query_field_shown() {
            self.set_focus(Focus::Editor);
            return;
        }
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.set_focus(Focus::Editor),
            Key::Named(NamedKey::Enter) if self.ime.field_preedit.is_empty() => {
                self.toolkit_run_query_key();
            }
            _ => self.on_key_field(event, base, cmd),
        }
    }

    /// 处理开发者工具箱侧栏搜索框中的按键：Esc 清空并离开，其余交给输入框。
    pub(in crate::app) fn on_key_toolkit_search(
        &mut self,
        event: &winit::event::KeyEvent,
        base: &str,
        cmd: bool,
    ) {
        use winit::keyboard::{Key, NamedKey};

        if self.focus != Focus::ToolkitSearch || !self.toolkit_search_shown() {
            self.set_focus(Focus::Editor);
            return;
        }
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.toolkit_clear_search(),
            _ => self.on_key_field(event, base, cmd),
        }
    }

    /// 清空工具箱搜索框并回到编辑器焦点。
    pub(crate) fn toolkit_clear_search(&mut self) {
        self.toolkit.search.set_text("");
        self.set_focus(Focus::Editor);
        self.request_redraw();
    }

    /// 工具箱侧栏搜索框当前是否显示。
    pub(crate) fn toolkit_search_shown(&self) -> bool {
        self.tools_enabled()
            && self.panels.sidebar.visible
            && self.panels.sidebar.view == winc_layout::SidebarView::Tools
            && self.layout.sidebar_header.w > 0.0
    }

    /// 处理工具页的全局快捷键（Ctrl/Cmd+Enter 执行、Ctrl/Cmd+L 清空输入、
    /// Ctrl/Cmd+Shift+C 复制输出），与 qraft 的工具快捷键契约一致。
    pub(in crate::app) fn toolkit_shortcut_key(
        &mut self,
        logical: &winit::keyboard::Key,
        base: &str,
        cmd: bool,
        shift: bool,
    ) -> bool {
        use winit::keyboard::{Key, NamedKey};

        let Some(tool) = self.toolkit_page() else {
            return false;
        };
        if !cmd || self.pointer.modifiers.alt_key() {
            return false;
        }
        let handled = match (logical, base, shift) {
            (Key::Named(NamedKey::Enter), _, false) if tool != ToolId::TextCompare => {
                self.toolkit_run();
                true
            }
            (_, "l", false) if matches!(tool, ToolId::JsonFormatter | ToolId::Base64Codec) => {
                self.toolkit_clear_input();
                true
            }
            (_, "c", true) if matches!(tool, ToolId::JsonFormatter | ToolId::Base64Codec) => {
                self.toolkit_copy();
                true
            }
            _ => false,
        };
        if handled {
            self.request_redraw();
        }
        handled
    }

    /// 清空当前工具的输入与输出（Ctrl/Cmd+L，JSON 与 Base64 使用）。
    fn toolkit_clear_input(&mut self) {
        match self.toolkit.active {
            Some(ToolId::JsonFormatter) => self.toolkit_clear(),
            Some(ToolId::Base64Codec) => {
                if let Some(input) = self.toolkit.base64.input {
                    self.doc_replace(input, "");
                }
                self.toolkit.binary = None;
                self.toolkit.file_bytes = None;
                self.toolkit.file_name = None;
                self.toolkit.base64_report = Base64Report::default();
                self.toolkit.message = None;
                self.toolkit_write_output(
                    ToolId::Base64Codec,
                    t!("tools-base64-output-title"),
                    "",
                    None,
                );
            }
            _ => {}
        }
    }

    /// 处理工具箱面板、工具标签与工具页上的点击。
    pub(in crate::app) fn toolkit_click(&mut self, hit: ToolkitHit) {
        if self.toolkit.mode_open && !matches!(hit, ToolkitHit::ModeMenu | ToolkitHit::ModePick(_))
        {
            self.toolkit.mode_open = false;
        }
        let menu_item = matches!(
            hit,
            ToolkitHit::MenuOpenWindow
                | ToolkitHit::MenuFavorite
                | ToolkitHit::MenuMoveUp
                | ToolkitHit::MenuMoveDown
        );
        if !menu_item {
            self.toolkit.menu = None;
        }
        let json_menu_pick = matches!(
            hit,
            ToolkitHit::SortPick(..) | ToolkitHit::ConvertPick(..) | ToolkitHit::TimestampPick(..)
        );
        if self.toolkit.json_menu.is_some()
            && !matches!(hit, ToolkitHit::JsonMenuOpen(_))
            && !json_menu_pick
        {
            self.toolkit.json_menu = None;
        }
        if self.toolkit.json_history_open
            && !matches!(
                hit,
                ToolkitHit::History
                    | ToolkitHit::HistoryClose
                    | ToolkitHit::HistorySave
                    | ToolkitHit::HistoryClear
                    | ToolkitHit::HistoryConfirmOk
                    | ToolkitHit::HistoryConfirmCancel
                    | ToolkitHit::HistoryRestore(_)
                    | ToolkitHit::HistoryPin(_)
                    | ToolkitHit::HistoryDelete(_)
            )
        {
            self.toolkit.json_history_open = false;
            self.toolkit.json_history_confirm = None;
        }
        if self.toolkit.json_tab_menu.is_some()
            && !matches!(
                hit,
                ToolkitHit::JsonTabMenuRename(_)
                    | ToolkitHit::JsonTabMenuPin(_)
                    | ToolkitHit::JsonTabMenuClose(_)
                    | ToolkitHit::JsonTabMenuDismiss
            )
        {
            self.toolkit.json_tab_menu = None;
        }
        if self.toolkit.compare_tab_menu.is_some()
            && !matches!(
                hit,
                ToolkitHit::CompareTabMenuRename(_)
                    | ToolkitHit::CompareTabMenuPin(_)
                    | ToolkitHit::CompareTabMenuClose(_)
                    | ToolkitHit::CompareTabMenuDismiss
            )
        {
            self.toolkit.compare_tab_menu = None;
        }
        if self.focus == Focus::ToolkitTabRename
            && (self.toolkit.json_tab_rename.is_some() || self.toolkit.compare_tab_rename.is_some())
            && !matches!(
                hit,
                ToolkitHit::JsonTabMenuRename(_) | ToolkitHit::CompareTabMenuRename(_)
            )
        {
            self.finish_toolkit_tab_rename(true);
        }
        if self.toolkit.send_open && !matches!(hit, ToolkitHit::SendMenu | ToolkitHit::SendPick(_))
        {
            self.toolkit.send_open = false;
        }
        match hit {
            ToolkitHit::MenuOpenWindow => {
                if let Some(menu) = self.toolkit.menu.take() {
                    self.toolkit_open_in_new_window(menu.tool);
                }
            }
            ToolkitHit::MenuFavorite => {
                if let Some(menu) = self.toolkit.menu.take() {
                    self.toolkit_toggle_favorite(menu.tool);
                }
            }
            ToolkitHit::MenuMoveUp => {
                if let Some(menu) = self.toolkit.menu.take() {
                    self.toolkit_move_favorite(menu.tool, -1);
                }
            }
            ToolkitHit::MenuMoveDown => {
                if let Some(menu) = self.toolkit.menu.take() {
                    self.toolkit_move_favorite(menu.tool, 1);
                }
            }
            ToolkitHit::MenuDismiss => {}
            ToolkitHit::Editor => {
                if self.toolkit.active.is_some() {
                    self.toolkit_dismiss(None);
                    self.relayout();
                }
                self.set_focus(Focus::Editor);
            }
            ToolkitHit::Group(index) => {
                if let Some(collapsed) = self.toolkit.collapsed.get_mut(index) {
                    *collapsed = !*collapsed;
                }
                prefs::schedule_save(self);
            }
            ToolkitHit::Tool(tool) => self.toolkit_open(tool),
            ToolkitHit::JsonDocTab(index) => self.json_switch_doc(index),
            ToolkitHit::JsonDocClose(index) => self.json_close_doc(index),
            ToolkitHit::JsonDocNew => self.json_new_doc(""),
            ToolkitHit::JsonTabMenuRename(index) => {
                self.toolkit.json_tab_menu = None;
                self.json_start_rename(index);
            }
            ToolkitHit::JsonTabMenuPin(index) => {
                self.toolkit.json_tab_menu = None;
                self.json_toggle_pin_doc(index);
            }
            ToolkitHit::JsonTabMenuClose(index) => {
                self.toolkit.json_tab_menu = None;
                self.json_close_doc(index);
            }
            ToolkitHit::JsonTabMenuDismiss => {
                self.toolkit.json_tab_menu = None;
            }
            ToolkitHit::Indent(indent) => self.json_set_indent(indent),
            ToolkitHit::Format => self.toolkit_format(false),
            ToolkitHit::Repair => self.toolkit_repair(),
            ToolkitHit::Minify => self.toolkit_format(true),
            ToolkitHit::Escape => self.toolkit_escape(),
            ToolkitHit::Unescape => self.toolkit_unescape(),
            ToolkitHit::ExpandNested => self.toolkit_expand_nested(),
            ToolkitHit::JsonMenuOpen(menu) => self.toolkit_open_json_menu(menu),
            ToolkitHit::RepairReportClose => self.toolkit.json_repair_report = None,
            ToolkitHit::PrecisionClose => self.toolkit.json_precision.clear(),
            ToolkitHit::SortPick(mode, descending) => {
                self.toolkit.json_menu = None;
                self.toolkit_sort_by(mode, descending);
            }
            ToolkitHit::ConvertPick(target) => {
                self.toolkit.json_menu = None;
                self.toolkit_convert(target);
            }
            ToolkitHit::TimestampPick(to_date) => {
                self.toolkit.json_menu = None;
                self.toolkit_convert_timestamps(to_date);
            }
            ToolkitHit::History => {
                self.toolkit.json_history_open = !self.toolkit.json_history_open;
                self.toolkit.json_history_confirm = None;
            }
            ToolkitHit::HistoryClose => {
                self.toolkit.json_history_open = false;
                self.toolkit.json_history_confirm = None;
            }
            ToolkitHit::HistorySave => self.toolkit_history_save(),
            ToolkitHit::HistoryClear => {
                self.toolkit.json_history_confirm = Some(JsonHistoryConfirm::Clear);
            }
            ToolkitHit::HistoryConfirmOk => {
                if let Some(confirm) = self.toolkit.json_history_confirm.take() {
                    match confirm {
                        JsonHistoryConfirm::Clear => {
                            self.toolkit.json_history.retain(|entry| entry.pinned);
                        }
                        JsonHistoryConfirm::Delete(index) => {
                            if index < self.toolkit.json_history.len() {
                                self.toolkit.json_history.remove(index);
                            }
                        }
                    }
                    prefs::schedule_save(self);
                }
            }
            ToolkitHit::HistoryConfirmCancel => self.toolkit.json_history_confirm = None,
            ToolkitHit::HistoryRestore(index) => self.toolkit_history_restore(index),
            ToolkitHit::HistoryPin(index) => {
                if let Some(entry) = self.toolkit.json_history.get_mut(index) {
                    entry.pinned = !entry.pinned;
                }
                prefs::schedule_save(self);
            }
            ToolkitHit::HistoryDelete(index) => {
                if index < self.toolkit.json_history.len() {
                    self.toolkit.json_history_confirm = Some(JsonHistoryConfirm::Delete(index));
                }
            }
            ToolkitHit::OpenFile => self.toolkit_pick_json_file(),
            ToolkitHit::JsonView(view) => self.toolkit_set_json_view(view),
            ToolkitHit::TreeToggle(index) => self.toolkit_tree_toggle(index),
            ToolkitHit::TreeExpandAll => self.toolkit_tree_expand_all(),
            ToolkitHit::TreeCollapseAll => self.toolkit_tree_collapse_all(),
            ToolkitHit::TreeCopyPath(index) => self.toolkit_tree_copy(index, TreeCopyKind::Path),
            ToolkitHit::TreeCopyValue(index) => self.toolkit_tree_copy(index, TreeCopyKind::Value),
            ToolkitHit::TreeCopyInferred(index) => {
                self.toolkit_tree_copy(index, TreeCopyKind::Inferred);
            }
            ToolkitHit::QueryEnginePick(engine) => {
                if self.toolkit.query_engine != engine {
                    self.toolkit.query_engine = engine;
                    self.toolkit.query_result.clear();
                    self.toolkit.query_error = None;
                    self.toolkit.query_ran = false;
                    self.toolkit.query_count = 0;
                    self.toolkit.query_scroll = 0.0;
                    self.toolkit.json_query_key = None;
                    self.toolkit_refresh_query();
                }
            }
            ToolkitHit::SendMenu => self.toolkit_toggle_send_menu(),
            ToolkitHit::SendPick(target) => {
                self.toolkit.send_open = false;
                self.toolkit_send_to(target);
            }
            ToolkitHit::CompareDocTab(index) => self.compare_switch_doc(index),
            ToolkitHit::CompareDocClose(index) => self.compare_close_doc(index),
            ToolkitHit::CompareDocNew => self.compare_new_doc(),
            ToolkitHit::CompareTabMenuRename(index) => {
                self.toolkit.compare_tab_menu = None;
                self.compare_start_rename(index);
            }
            ToolkitHit::CompareTabMenuPin(index) => {
                self.toolkit.compare_tab_menu = None;
                self.compare_toggle_pin_doc(index);
            }
            ToolkitHit::CompareTabMenuClose(index) => {
                self.toolkit.compare_tab_menu = None;
                self.compare_close_doc(index);
            }
            ToolkitHit::CompareTabMenuDismiss => {
                self.toolkit.compare_tab_menu = None;
            }
            ToolkitHit::CompareOpenA => self.toolkit_pick_compare_file(false),
            ToolkitHit::CompareOpenB => self.toolkit_pick_compare_file(true),
            ToolkitHit::CompareClearA => self.compare_set_side(true, "", None),
            ToolkitHit::CompareClearB => self.compare_set_side(false, "", None),
            ToolkitHit::ErrorChip => self.toolkit_jump_to_error(),
            ToolkitHit::Base64ErrorChip => self.toolkit_base64_jump_to_error(),
            ToolkitHit::Base64Pane => {}
            ToolkitHit::Action(action) => {
                if self.toolkit.action != action {
                    self.toolkit.action = action;
                    self.toolkit.mode_open = false;
                    match action {
                        base64::Action::Encode => self.toolkit.mode_encode = base64::Mode::Text,
                        base64::Action::Decode => self.toolkit.mode_decode = base64::Mode::Text,
                    }
                    self.toolkit_base64_reset_workspace();
                    self.toolkit_base64_schedule_auto();
                }
            }
            ToolkitHit::UrlSafe => {
                self.toolkit.url_safe = !self.toolkit.url_safe;
                self.toolkit_base64_schedule_auto();
            }
            ToolkitHit::Strict => {
                self.toolkit.strict = !self.toolkit.strict;
                self.toolkit_base64_schedule_auto();
            }
            ToolkitHit::HexUpper => {
                self.toolkit.hex_upper = !self.toolkit.hex_upper;
                self.toolkit_base64_schedule_auto();
            }
            ToolkitHit::DataUrl => {
                self.toolkit.data_url = !self.toolkit.data_url;
                self.toolkit_base64_schedule_auto();
            }
            ToolkitHit::ModeMenu => self.toolkit.mode_open = !self.toolkit.mode_open,
            ToolkitHit::ModePick(mode) => {
                if self.toolkit_base64_mode() != mode {
                    match self.toolkit.action {
                        base64::Action::Encode => self.toolkit.mode_encode = mode,
                        base64::Action::Decode => self.toolkit.mode_decode = mode,
                    }
                    self.toolkit.mode_open = false;
                    self.toolkit_base64_reset_workspace();
                    self.toolkit_base64_schedule_auto();
                } else {
                    self.toolkit.mode_open = false;
                }
            }
            ToolkitHit::PickFile => self.toolkit_pick_file(),
            ToolkitHit::SaveBinary => self.toolkit_save_binary(),
            ToolkitHit::CompareWhitespace => {
                self.toolkit_compare_toggle(|options| {
                    options.ignore_whitespace = !options.ignore_whitespace;
                });
                prefs::schedule_save(self);
            }
            ToolkitHit::CompareCase => {
                self.toolkit_compare_toggle(|options| {
                    options.ignore_case = !options.ignore_case;
                });
                prefs::schedule_save(self);
            }
            ToolkitHit::CompareEol => {
                self.toolkit_compare_toggle(|options| {
                    options.ignore_eol = !options.ignore_eol;
                });
                prefs::schedule_save(self);
            }
            ToolkitHit::CompareSwap => self.toolkit_compare_swap(),
            ToolkitHit::ComparePatch => self.toolkit_compare_export_patch(),
            ToolkitHit::Run => self.toolkit_run(),
            ToolkitHit::Copy => self.toolkit_copy(),
        }
        self.request_redraw();
    }

    /// 返回工具文档槽位的副本。
    fn docs(&self, tool: ToolId) -> ToolDocs {
        match tool {
            ToolId::JsonFormatter => self.toolkit.json.clone(),
            ToolId::Base64Codec => self.toolkit.base64.clone(),
            ToolId::TextCompare => self.toolkit.compare.clone(),
        }
    }

    /// 返回工具文档槽位的可变借用。
    fn docs_mut(&mut self, tool: ToolId) -> &mut ToolDocs {
        match tool {
            ToolId::JsonFormatter => &mut self.toolkit.json,
            ToolId::Base64Codec => &mut self.toolkit.base64,
            ToolId::TextCompare => &mut self.toolkit.compare,
        }
    }

    /// 打开工具页：保存并关闭其他工具页的文档，再为 `tool` 建立输入、输出文档。
    fn toolkit_open(&mut self, tool: ToolId) {
        if !self.tools_enabled() {
            return;
        }
        if self.toolkit.active == Some(tool) {
            // 再次点击当前工具：关闭工具页，回到编辑器。
            self.toolkit_dismiss(None);
            self.set_focus(Focus::Editor);
            self.relayout();
            return;
        }
        if self.toolkit.active.is_some() {
            self.toolkit_dismiss(None);
        }
        self.toolkit.active = Some(tool);
        self.toolkit.message = None;
        self.toolkit.mode_open = false;
        self.toolkit.base64_error = None;
        self.toolkit.base64_error_offset = None;
        self.toolkit.base64_alert = None;
        self.toolkit.json_menu = None;
        self.toolkit.json_history_open = false;
        self.toolkit.send_open = false;
        self.toolkit.json_view = JsonView::Text;
        self.toolkit.json_repair_report = None;
        self.toolkit.json_precision.clear();
        self.toolkit.json_format_hint = None;
        self.toolkit.json_escaped_hint = false;
        self.toolkit.json_query_key = None;
        self.toolkit.json_history_confirm = None;
        self.toolkit.tree = None;
        self.toolkit.tree_touched = false;
        self.toolkit.tree_collapsed.clear();
        self.toolkit.tree_scroll = 0.0;
        self.toolkit.tree_max_scroll = 0.0;
        self.toolkit.query_result.clear();
        self.toolkit.query_error = None;
        self.toolkit.query_ran = false;
        self.toolkit.query_count = 0;
        self.toolkit.query_scroll = 0.0;
        self.toolkit.query_max_scroll = 0.0;
        self.toolkit.compare_open_side = None;
        self.toolkit.compare_tab_menu = None;
        self.toolkit.compare_tab_rename = None;
        match tool {
            ToolId::JsonFormatter => {
                self.json_ensure_docs();
                let content = self
                    .json_active_doc()
                    .map(|doc| doc.content.clone())
                    .unwrap_or_default();
                let docs = self.docs(ToolId::JsonFormatter);
                *self.docs_mut(ToolId::JsonFormatter) = ToolDocs {
                    saved_input: content.clone(),
                    saved_output: String::new(),
                    ..docs
                };
                let language = self.editor.find_language("json");
                self.toolkit_open_pair(
                    tool,
                    t!("tools-json-input-title"),
                    t!("tools-json-output-title"),
                    language,
                );
                self.json_mark_input_synced();
                if !content.trim().is_empty() {
                    self.toolkit.json_auto_due =
                        Some(Instant::now() + json_docs::AUTO_FORMAT_DELAY);
                }
            }
            ToolId::Base64Codec => {
                self.toolkit_open_pair(
                    tool,
                    t!("tools-base64-input-title"),
                    t!("tools-base64-output-title"),
                    None,
                );
                self.toolkit_base64_mark_synced();
                if self
                    .toolkit_docs_text(ToolId::Base64Codec)
                    .is_some_and(|text| !text.trim().is_empty())
                {
                    self.toolkit_base64_schedule_auto();
                }
            }
            ToolId::TextCompare => self.toolkit_open_compare(),
        }
        self.set_focus(Focus::Editor);
        self.relayout();
    }

    /// 打开输入、输出成对的工具页：左边是可编辑的未命名文档，右边是只读输出标签，左右并排。
    fn toolkit_open_pair(
        &mut self,
        tool: ToolId,
        input_title: &str,
        output_title: &str,
        language: Option<&'static Language>,
    ) {
        let docs = self.docs(tool);
        let input_index = self
            .editor
            .open_untitled_with(input_title, &docs.saved_input);
        if let Some(language) = language {
            self.editor.choose_active_language(language);
        }
        let input_id = self.editor.documents[input_index].id;
        let front = self.editor.panes.focused;
        let right = self.editor.split(Axis::Row);
        let output_id = self
            .editor
            .show_output_at(None, output_title, &docs.saved_output);
        if let Some(right) = right {
            // 先切回原窗格，右侧新窗格才会进入 `others`，移除重复打开在右侧的输入文档。
            self.editor.focus_pane(front);
            self.editor.remove_from_pane(right, input_id);
        }
        if let Some(language) = language
            && let Some(index) = self.editor.index_of(output_id)
        {
            self.editor.documents[index].choose_language(language);
        }
        if let Some(index) = self
            .editor
            .index_of(input_id)
            .filter(|&i| i < self.editor.tab_count())
        {
            self.editor.active = Some(index);
        }
        *self.docs_mut(tool) = ToolDocs {
            input: Some(input_id),
            output: Some(output_id),
            ..docs
        };
    }

    /// 打开文本比较页：左右两篇可编辑的未命名文档。
    fn toolkit_open_compare(&mut self) {
        self.compare_ensure_docs();
        let (original, modified) = self
            .compare_active_doc()
            .map(|doc| (doc.original.clone(), doc.modified.clone()))
            .unwrap_or_default();
        let docs = ToolDocs {
            saved_input: original,
            saved_output: modified,
            ..self.docs(ToolId::TextCompare)
        };
        let left_index = self
            .editor
            .open_untitled_with(t!("tools-compare-a-title"), &docs.saved_input);
        let left = self.editor.documents[left_index].id;
        let front = self.editor.panes.focused;
        let right = self.editor.split(Axis::Row);
        let right_index = self
            .editor
            .open_untitled_with(t!("tools-compare-b-title"), &docs.saved_output);
        let right_id = self.editor.documents[right_index].id;
        if let Some(right_pane) = right {
            self.editor.focus_pane(front);
            self.editor.remove_from_pane(right_pane, left);
        }
        if let Some(index) = self
            .editor
            .index_of(left)
            .filter(|&i| i < self.editor.tab_count())
        {
            self.editor.active = Some(index);
        }
        *self.docs_mut(ToolId::TextCompare) = ToolDocs {
            input: Some(left),
            output: Some(right_id),
            ..docs
        };
        self.compare_mark_synced();
        self.toolkit_compare_refresh();
    }

    /// 关闭当前工具页：保存并关闭工具文档，活动标签恢复为 `keep`（若仍在编辑器中）。
    fn toolkit_dismiss(&mut self, keep: Option<DocumentId>) {
        let Some(tool) = self.toolkit.active.take() else {
            return;
        };
        if tool == ToolId::JsonFormatter && self.json_active_index().is_some() {
            self.json_sync_active_content();
        }
        if tool == ToolId::TextCompare && self.compare_active_index().is_some() {
            self.compare_sync_active_content();
        }
        self.toolkit_save_text(tool);
        let docs = self.docs(tool);
        for id in [docs.input, docs.output].into_iter().flatten() {
            if self.editor.index_of(id).is_some() {
                self.editor.close_everywhere(id);
            }
        }
        if tool == ToolId::JsonFormatter {
            self.json_mark_input_synced();
            prefs::save_prefs(self);
        } else if tool == ToolId::TextCompare {
            self.compare_mark_synced();
            prefs::save_prefs(self);
        }
        let docs_mut = self.docs_mut(tool);
        docs_mut.input = None;
        docs_mut.output = None;
        if let Some(id) = keep
            && let Some(index) = self.editor.index_of(id)
            && index < self.editor.tab_count()
        {
            self.editor.active = Some(index);
        }
        self.toolkit.message = None;
        self.toolkit.mode_open = false;
        self.toolkit.base64_auto_due = None;
        self.toolkit.json_menu = None;
        self.toolkit.json_history_open = false;
        self.toolkit.send_open = false;
        if self.focus == Focus::Toolkit {
            self.set_focus(Focus::Editor);
        }
    }

    /// 把工具文档当前的内容存回状态，供下次打开时恢复。
    fn toolkit_save_text(&mut self, tool: ToolId) {
        let docs = self.docs(tool);
        let saved_input = docs.input.and_then(|id| self.doc_text(id));
        let saved_output = docs.output.and_then(|id| self.doc_text(id));
        if tool == ToolId::JsonFormatter {
            self.json_sync_active_content();
        }
        if tool == ToolId::TextCompare {
            self.compare_sync_active_content();
        }
        let docs_mut = self.docs_mut(tool);
        if let Some(text) = saved_input {
            docs_mut.saved_input = text;
        }
        if let Some(text) = saved_output {
            docs_mut.saved_output = text;
        }
    }

    /// 返回文档的全文；大文件或已关闭时为 `None`。
    fn doc_text(&self, id: DocumentId) -> Option<String> {
        let doc = self.editor.documents.iter().find(|d| d.id == id)?;
        doc.text().rope().map(|rope| rope.to_string())
    }

    /// 返回工具输入文档的全文。
    fn toolkit_docs_text(&self, tool: ToolId) -> Option<String> {
        self.docs(tool).input.and_then(|id| self.doc_text(id))
    }

    /// 运行当前工具。
    fn toolkit_run(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        match tool {
            ToolId::JsonFormatter => self.toolkit_format(false),
            ToolId::Base64Codec => self.toolkit_base64_run(),
            ToolId::TextCompare => self.toolkit_compare(),
        }
    }

    /// 文件选择完成：JSON 读入文本、Base64 读入字节并立即编码。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：工具箱的文件来自本机文件对话框"
    )]
    pub(in crate::app) fn toolkit_file_opened(&mut self, path: &Path) {
        match self.toolkit.active {
            Some(ToolId::JsonFormatter) => match std::fs::read_to_string(path) {
                Ok(text) => {
                    if let Some(input) = self.toolkit.json.input {
                        self.doc_replace(input, &text);
                        self.json_mark_input_synced();
                    }
                    self.toolkit.message = None;
                    self.toolkit_format(false);
                    self.request_redraw();
                }
                Err(error) => {
                    let prefix = t!("tools-json-parse-failed");
                    self.toolkit.message = Some(toolkit_error(format!("{prefix}{error}")));
                }
            },
            Some(ToolId::Base64Codec) => self.toolkit_base64_load_file(path),
            Some(ToolId::TextCompare) => match std::fs::read_to_string(path) {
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
            _ => {}
        }
    }

    /// 另存为完成：把补丁或 Base64 解码得到的二进制数据写入文件。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：工具箱的保存路径来自本机文件对话框"
    )]
    pub(in crate::app) fn toolkit_file_saved(&mut self, path: &Path) {
        if self.toolkit.active == Some(ToolId::TextCompare)
            && let Some(patch) = self.toolkit.compare_patch.take()
        {
            match std::fs::write(path, patch) {
                Ok(()) => {
                    let text = t!("tools-base64-saved-to", path = path.display().to_string());
                    self.toolkit.message = Some(ToolMessage { text, error: false });
                }
                Err(error) => {
                    let prefix = t!("tools-base64-save-failed");
                    self.toolkit.message = Some(toolkit_error(format!("{prefix}{error}")));
                }
            }
            self.request_redraw();
            return;
        }
        let Some(binary) = self.toolkit.binary.as_ref() else {
            return;
        };
        match std::fs::write(path, &binary.bytes) {
            Ok(()) => {
                let text = t!("tools-base64-saved-to", path = path.display().to_string());
                self.toolkit.message = Some(ToolMessage { text, error: false });
            }
            Err(error) => {
                let prefix = t!("tools-base64-save-failed");
                self.toolkit.message = Some(toolkit_error(format!("{prefix}{error}")));
            }
        }
        self.request_redraw();
    }

    /// 把输入文档整体替换为 `text`。
    fn doc_replace(&mut self, id: DocumentId, text: &str) -> bool {
        let Some(doc) = self.editor.documents.iter_mut().find(|doc| doc.id == id) else {
            return false;
        };
        let end = doc.text().rope().map(|rope| rope.len_chars()).unwrap_or(0);
        let after = Selection::point(text.chars().count());
        doc.replace_text_range(0..end, text.to_owned(), after)
    }

    /// 记录一条 JSON 历史（自动格式化成功后、保存当前或关闭前）。
    fn toolkit_record_history(&mut self, content: &str) {
        let now = now_millis();
        self.toolkit.json_history_next = self.toolkit.json_history_next.wrapping_add(1);
        let id = format!("{now}-{}", self.toolkit.json_history_next);
        if json_ops::record_history(&mut self.toolkit.json_history, content, now, id) {
            prefs::schedule_save(self);
        }
    }

    /// 把当前输入保存为一条历史记录。
    fn toolkit_history_save(&mut self) {
        if let Some(text) = self.toolkit_docs_text(ToolId::JsonFormatter)
            && !text.trim().is_empty()
        {
            self.toolkit_record_history(&text);
        }
    }

    /// 恢复一条历史：当前文档为空（或没有文档）时填入当前文档，否则新建 Tab 承载，
    /// 避免覆盖未保存内容；随后立即格式化并关闭历史面板。
    fn toolkit_history_restore(&mut self, index: usize) {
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
    fn toolkit_jump_to_error(&mut self) {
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
    fn pane_of_doc(&self, id: DocumentId) -> Option<PaneId> {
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
    fn toolkit_write_output(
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
        if tool == ToolId::JsonFormatter {
            self.toolkit.tree = None;
            self.toolkit.tree_touched = false;
            self.toolkit.tree_collapsed.clear();
            self.toolkit.tree_scroll = 0.0;
            self.toolkit.tree_max_scroll = 0.0;
            if self.toolkit.json_view == JsonView::Tree {
                self.toolkit_rebuild_tree();
            }
        }
    }

    /// 复制当前工具的输出到剪贴板；JSONPath 视图复制查询结果。
    fn toolkit_copy(&mut self) {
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
        };
        let Some(text) = output.and_then(|id| self.doc_text(id)) else {
            return;
        };
        self.set_clipboard(text, false);
        self.flash(t!("tools-copied"));
    }
}

/// 当前毫秒时间戳（用于历史记录）。
fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// 一条错误提示。
fn toolkit_error(text: String) -> ToolMessage {
    ToolMessage { text, error: true }
}
