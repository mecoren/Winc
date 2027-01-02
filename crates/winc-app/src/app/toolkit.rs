//! 开发者工具箱：工具状态、打开与运行。
//!
//! 工具是独立页面而不是编辑器标签：选中工具后主区域显示工具页，编辑器的文件标签栏隐藏；JSON
//! 格式化器在顶部有自己的工具标签栏，Base64 转换器与文本比较整页显示、没有标签。工具页关闭或
//! 用户切回文件时，关闭工具文档并恢复编辑器视图；各工具的输入、输出文本保存在状态里，再次打开
//! 时恢复。工具页的文本区仍是 Winc 的可编辑 / 只读文档，绘制与输入复用编辑器。

mod auto;
mod catalog;
mod clipboard;
pub(crate) use clipboard::detection_reason_text;
mod codec;
mod compare_docs;
mod docx_pages;
mod files;
mod history;
mod json_docs;
mod json_formatter;
mod markdown_docs;
pub(crate) use markdown_docs::markdown_headings as markdown_doc_headings;
pub(super) mod media;
mod pdf_workspace;
mod pptx_preview;
mod prefs;
pub(crate) mod simple;
mod text_compare;
pub(crate) use docx_pages::{
    DOCX_LINE_H, DOCX_PAD, DOCX_PAGE_H, DOCX_PAGE_W, DocxLineKind, DocxPages,
};
pub(crate) use pdf_workspace::{PdfMode, PdfWorkspace};
pub(crate) use pptx_preview::PptxWorkspace;
use simple::SimpleToolState;
use std::collections::{HashMap, HashSet};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use winc_core::Selection;
use winc_editor::diff_view::{DiffSide, DiffView};
use winc_editor::panes::Axis;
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
use winc_toolkit::catalog::Category;

pub(crate) use catalog::{toolkit_category_slot, toolkit_search_tools, toolkit_visible_categories};

/// 工具页输入、输出两手栏头部的高度（逻辑像素）：与 qraft 的编辑器标题栏同高（26，含 1 像素底线）。
pub(crate) const TOOL_HEADER_H: f32 = 26.0;
/// 顶栏每工具菜单按钮的宽度（逻辑像素）。
pub(crate) const TOOL_MENU_W: f32 = 48.0;
/// 文本编辑器顶栏「文件」「视图」两个菜单按钮占用的总宽度（逻辑像素）。
pub(crate) const EDITOR_MENU_W: f32 = TOOL_MENU_W * 2.0 + 2.0;
/// JSON 修复报告 / 精度警示条的高度（逻辑像素）。
pub(crate) const JSON_BANNER_H: f32 = 24.0;
/// Base64 工具页配置面板的高度（逻辑像素）：从卡片顶部（原标签栏位置）开始，包含标题与两行选项。
pub(crate) const BASE64_CONFIG_H: f32 = 114.0;

/// 侧栏工具箱的分类数量，与 `winc_toolkit::catalog::Category::ALL` 一致。
pub(crate) const TOOL_GROUP_COUNT: usize = Category::ALL.len();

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

/// Regex Lab 右侧面板的类型：快速参考或常用模板。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RegexPanel {
    /// 快速参考：按分类列出 token，点击插入 pattern。
    Reference,
    /// 常用模板：按分类列出模板，点击应用 pattern / flags / 样例。
    Templates,
}

/// 通用工具输出区的原生表格预览（对应 qraft 的表格面板）。
#[derive(Debug, Clone)]
pub(crate) struct SimpleTable {
    /// 表头文字。
    pub headers: Vec<String>,
    /// 数据行（每行与表头等长）。
    pub rows: Vec<Vec<String>>,
    /// 顶部汇总文字（行数列数 / 重复统计）。
    pub summary: String,
    /// 是否支持点击表头排序（`json_array_table`）。
    pub sortable: bool,
}

/// Office 工作簿网格预览中的一张工作表。
#[derive(Debug, Clone)]
pub(crate) struct WorkbookSheet {
    /// 工作表名称。
    pub name: String,
    /// 行 × 列单元格文本。
    pub rows: Vec<Vec<String>>,
    /// 原工作簿中的合并单元格区域（按输出 TSV 的表名对应）。
    pub merges: Vec<winc_preview::table::Area>,
}

/// 通用工具输出区的原生工作簿网格预览（对应 qraft 的 `ExcelView`）。
#[derive(Debug, Clone)]
pub(crate) struct WorkbookPreview {
    /// 全部工作表。
    pub sheets: Vec<WorkbookSheet>,
    /// 当前激活的工作表下标。
    pub active: usize,
    /// 当前选中的单元格（行、列，从 0 起）。
    pub selected: Option<(usize, usize)>,
    /// 底部工作表状态摘要。
    pub summary: String,
    /// 当前工作表是否超出可编辑上限（2000 行或 100 列）。
    pub read_only: bool,
    /// 本次会话是否编辑过单元格（底部显示已编辑提示）。
    pub edited: bool,
}

/// 正在编辑的工作簿单元格状态。
#[derive(Debug)]
pub(crate) struct WorkbookCellEdit {
    /// 行下标（从 0 起）。
    pub row: usize,
    /// 列下标（从 0 起）。
    pub col: usize,
    /// 编辑前的单元格文本（Esc 取消时恢复）。
    pub original: String,
    /// 单元格输入框。
    pub field: TextField,
}

/// 通用工具输出区的原生预览（对应 qraft 的图片卡片 / 表格面板）。
#[derive(Debug, Clone)]
pub(crate) enum SimplePreview {
    /// 二维码生成结果的预览位图。
    QrCode(winc_preview::image::Pixels),
    /// 色盲模拟预览：原图与三种色觉缺陷，选中全色盲时追加第五格。
    ColorBlindness {
        /// 原图（已限制预览尺寸）。
        original: winc_preview::image::Pixels,
        /// 红色盲。
        protanopia: winc_preview::image::Pixels,
        /// 绿色盲。
        deuteranopia: winc_preview::image::Pixels,
        /// 蓝色盲。
        tritanopia: winc_preview::image::Pixels,
        /// 全色盲（仅选中该预设时显示）。
        achromatopsia: Option<winc_preview::image::Pixels>,
    },
    /// PNG 压缩前后对比。
    PngCompare {
        /// 压缩前位图。
        before: winc_preview::image::Pixels,
        /// 压缩前字节数。
        before_bytes: u64,
        /// 压缩后位图。
        after: winc_preview::image::Pixels,
        /// 压缩后字节数。
        after_bytes: u64,
        /// 节省百分比。
        saving: f64,
        /// 有损模式实际使用的颜色数。
        colors_used: Option<usize>,
    },
    /// 颜色转换结果：色样、明暗梯度与逐项取值（点击行复制）。
    Color {
        /// 主色值（`#rrggbb` 或 `#rrggbbaa`）。
        hex: String,
        /// 11 阶明暗梯度（从暗到亮）。
        shades: Vec<String>,
        /// 取值行（标签、值）。
        rows: Vec<(String, String)>,
    },
    /// 原生表格预览：JSON 数组表格与重复检测统计表。
    Table(SimpleTable),
    /// Office 工作簿网格预览：多个工作表与可编辑单元格。
    Workbook(WorkbookPreview),
    /// 结构化字段卡片：标签与值成对展示，点击行复制值。
    Rows {
        /// 字段行（标签、值）。
        rows: Vec<(String, String)>,
    },
    /// 图像元数据：输入窗格显示源图预览。
    SourceImage(winc_preview::image::Pixels),
    /// 图像转换：源图与转换结果对比及结果信息。
    ImageCompare {
        /// 源图。
        before: winc_preview::image::Pixels,
        /// 转换结果。
        after: winc_preview::image::Pixels,
        /// 格式、尺寸与体积信息。
        info: String,
    },
    /// 单个结果图预览：视频转 GIF 首帧与统计信息。
    SingleImage {
        /// 结果图。
        pixels: winc_preview::image::Pixels,
        /// 统计信息（帧数 / FPS / 范围）。
        info: String,
    },
    /// PDF 工具页的页级可视化工作区（详细状态在 `ToolkitState::pdf_workspace`）。
    Pdf,
    /// PPTX 工具页的幻灯片预览（详细状态在 `ToolkitState::pptx_workspace`）。
    Pptx,
    /// DOCX 工具页的分页预览（详细状态在 `ToolkitState::docx_pages`）。
    Docx,
}

/// 后台渲染结果槽位：渲染线程写入，界面线程取走。
pub(crate) type RenderSlot = std::sync::Arc<
    std::sync::Mutex<Option<Result<std::sync::Arc<winc_preview::image::Pixels>, String>>>,
>;

/// 「发送到」菜单的目标工具。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SendTarget {
    /// JSON 格式化器。
    JsonFormatter,
    /// Base64 转换器。
    Base64Codec,
    /// 哈希 / 校验和生成器。
    HashCalculator,
    /// 文本处理工具。
    TextMinifier,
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
    /// 文本编辑器顶栏「文件」菜单按钮。
    EditorFileMenu,
    /// 文本编辑器顶栏「视图」菜单按钮。
    EditorViewMenu,
    /// Markdown 工具顶栏「文件」菜单按钮。
    MarkdownFileMenu,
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
    /// JSON：展开或收起精度问题完整列表。
    PrecisionDetails,
    /// JSON：清除当前文档的缩进覆盖，恢复跟随全局。
    IndentFollow,
    /// JSON 精度问题列表：遮挡下方内容，不触发动作。
    PrecisionPanelBlock,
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
    /// JSON：确认把检测到的剪贴板内容填入当前空文档。
    JsonClipboardFill,
    /// JSON：忽略当前剪贴板填充候选。
    JsonClipboardDismiss,
    /// 全局剪贴板检测条：点击第 `index` 条建议工具，打开并预填剪贴板原文。
    ClipboardDetect(usize),
    /// 全局剪贴板检测条：关闭提示。
    ClipboardDismiss,
    /// 全局剪贴板检测条的空白区域：遮挡下方内容，不触发动作。
    ClipboardBar,
    /// 工具页顶部当前工具标识（悬停显示工具说明）。
    ToolIdentity,
    /// 工具页顶部当前工具标识旁的新窗口打开按钮。
    PopOutTool,
    /// SQL 格式化器配置下拉按钮：0 方言、1 缩进。
    SqlSelect(usize),
    /// SQL 格式化器下拉选项：`(0 方言 / 1 缩进, 选项下标)`。
    SqlPick(usize, usize),
    /// SQL 格式化器下拉菜单外的遮罩：关闭菜单。
    SqlMenuDismiss,
    /// 通用工具页的分段选项：选项下标与选中项。
    SimpleOption(usize, usize),
    /// 通用工具页的单行文本选项。
    SimpleField(usize),
    /// 通用工具页的开关选项。
    SimpleToggle(usize),
    /// 通用工具页：选择输入文件 / 文件夹。
    SimplePick,
    /// 颜色转换工具：打开取色器。
    SimpleColorPicker,
    /// 文件类工具标签栏：切换到对应标签。
    SimpleTab(usize),
    /// 文件类工具标签栏：关闭对应标签。
    SimpleTabClose(usize),
    /// 通用工具页：导出输出文件。
    SimpleSave,
    /// 通用工具页：取消正在运行的后台长任务。
    SimpleCancel,
    /// Base64 解码的音频/视频结果：用系统默认播放器打开。
    Base64MediaOpen,
    /// Base64 内嵌媒体预览：播放 / 暂停。
    Base64MediaToggle,
    /// 通用工具页的按钮动作（文本处理等）。
    SimpleAction(usize),
    /// Regex Lab 右侧面板：切换页签（快速参考 / 常用模板）。
    RegexPanelTab(RegexPanel),
    /// Regex Lab 快速参考 / 模板面板：展开或折叠分类。
    RegexPanelCategory(usize),
    /// Regex Lab 快速参考 / 模板面板：选择分类下的一条。
    RegexPanelPick(usize, usize),
    /// Regex Lab 右侧面板：关闭。
    RegexPanelClose,
    /// Regex Lab 右侧面板空白区域：遮挡下方内容，不触发动作。
    RegexPanelBlock,
    /// 通用工具图片预览卡片：遮挡输出区，不触发动作。
    SimplePreviewPane,
    /// 颜色转换预览：点击取值行复制对应文本。
    SimplePreviewCopy(usize),
    /// 工作簿网格：切换工作表。
    WorkbookSheet(usize),
    /// 工作簿网格：选中/编辑单元格（行、列）。
    WorkbookCell(usize, usize),
    /// 时间戳转换器：复制当前毫秒时间戳。
    TimestampCopyNow,
    /// 表格预览：点击第 `col` 列表头排序（升序 → 降序 → 取消）。
    SimpleTableSort(usize),
    /// 表格预览：复制当前排序后的表格为 TSV。
    SimpleTableCopyTsv,
    /// 表格预览：复制当前排序后的表格为 Markdown。
    SimpleTableCopyMarkdown,
    /// 表格预览：按当前排序导出 CSV。
    SimpleTableExportCsv,
    /// PDF 预览：切换标注模式。
    PdfMode(PdfMode),
    /// PDF 预览：聚焦新标注文字输入框。
    PdfInput,
    /// PDF 预览：缩小。
    PdfZoomOut,
    /// PDF 预览：放大。
    PdfZoomIn,
    /// PDF 预览：保存表单值与标注。
    PdfSave,
    /// PDF 预览：点击页面（坐标为当前指针位置换算）。
    PdfPage(usize),
    /// PDF 预览：选中一条标注。
    PdfOverlaySelect(usize),
    /// PDF 预览：删除一条标注。
    PdfOverlayRemove(usize),
    /// PDF 预览：聚焦选中标注的文字编辑框。
    PdfOverlayTextInput,
    /// PDF 表单：聚焦并编辑文本域。
    PdfFormEdit(usize),
    /// PDF 表单：切换复选框或循环切换选项。
    PdfFormToggle(usize),
    /// PDF 预览空白区域：遮挡与滚动。
    PdfPane,
    /// PPTX 预览：上一张幻灯片。
    PptxPrev,
    /// PPTX 预览：下一张幻灯片。
    PptxNext,
    /// PPTX 预览空白区域：遮挡。
    PptxPane,
    /// Markdown 文档标签：切换到对应文档。
    MarkdownTab(usize),
    /// Markdown 文档标签的关闭按钮。
    MarkdownTabClose(usize),
    /// Markdown 文档标签栏的「+」：新建文档。
    MarkdownTabNew,
    /// Markdown 标签右键菜单：重命名。
    MarkdownTabMenuRename(usize),
    /// Markdown 标签右键菜单：固定或取消固定。
    MarkdownTabMenuPin(usize),
    /// Markdown 标签右键菜单：关闭。
    MarkdownTabMenuClose(usize),
    /// Markdown 标签右键菜单：点击菜单外关闭。
    MarkdownTabMenuDismiss,
    /// Markdown 标签右键菜单：激活文档。
    MarkdownTabMenuActivate(usize),
    /// Markdown 工具栏格式动作（0 粗体 … 10 表格）。
    MarkdownFormat(usize),
    /// Markdown 大纲面板：展开或收起。
    MarkdownOutlineToggle,
    /// Markdown 大纲面板：点击第 `index` 个标题跳转。
    MarkdownOutlineItem(usize),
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
    /// 文本比较：粘贴剪贴板到文本 A。
    ComparePasteA,
    /// 文本比较：粘贴剪贴板到文本 B。
    ComparePasteB,
    /// 文本比较：清空文本 A。
    CompareClearA,
    /// 文本比较：清空文本 B。
    CompareClearB,
    /// 文本比较：切换页内实时差异面板。
    CompareInline,
    /// 文本比较：实时差异面板空白区域（遮挡下方编辑区，不触发动作）。
    CompareInlinePanel,
    /// 文本比较：实时差异面板里把差异块复制到对侧。
    CompareBlockCopy(usize, compare::BlockSide),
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

/// 通用工具关闭后的快照：保留各自输入、输出与配置，切换工具时互不串用。
#[derive(Debug, Clone)]
pub(crate) struct GenericToolSnapshot {
    /// 上次关闭时的输入文本。
    pub saved_input: String,
    /// 上次关闭时的第二输入文本（列表比较的 B 列表）。
    pub saved_aux: String,
    /// 上次关闭时的输出文本。
    pub saved_output: String,
    /// 分段选项、单行输入与开关状态。
    pub simple: SimpleToolState,
}

/// 工具及其输入、输出文档，以及文档关闭后保留的文本。
#[derive(Debug, Default, Clone)]
pub(crate) struct ToolDocs {
    /// 输入文档（文本比较为左侧的文本 A；列表比较为列表 A）。
    pub input: Option<DocumentId>,
    /// 附加输入文档（列表比较为列表 B），其余工具为 `None`。
    pub aux: Option<DocumentId>,
    /// 输出文档（文本比较为右侧的文本 B；列表比较为结果）。
    pub output: Option<DocumentId>,
    /// 上次关闭时的输入文本。
    pub saved_input: String,
    /// 上次关闭时的附加输入文本。
    pub saved_aux: String,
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
    /// 菜单作用的工具；`None` 表示固定的「文本编辑器」入口。
    pub tool: Option<ToolId>,
    /// 菜单左上角位置（逻辑像素）。
    pub x: f32,
    /// 菜单左上角位置（逻辑像素）。
    pub y: f32,
}

/// 页内差异面板的一行：文本与所属差异块下标（块首行绘制复制到对侧按钮）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CompareInlineLine {
    /// 行文字（带 `+` / `-` / `~` 前缀）。
    pub text: String,
    /// 所属差异块下标；未变更行或省略提示为 `None`。
    pub block: Option<usize>,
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
    /// 当前显示的工具页；回到编辑器时为 `None`。
    pub active: Option<ToolId>,
    /// 当前窗口是否是通过“在新窗口打开”创建的工具弹窗。
    pub standalone: bool,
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
    /// 上次加载/保存时本窗口已知的偏好槽位快照；保存时据此只覆盖本窗口改过的槽位。
    pub prefs_baseline: Option<serde_json::Map<String, serde_json::Value>>,
    /// 侧栏各分类是否已折叠，槽位与 `winc_toolkit::catalog::Category::ALL` 对齐。
    pub collapsed: [bool; TOOL_GROUP_COUNT],
    /// 侧栏右键菜单。
    pub menu: Option<ToolkitContextMenu>,
    /// 侧栏搜索框。
    pub search: TextField,
    /// 正则测试工具跨重启保留的会话。
    pub regex_session: winc_toolkit::prefs::RegexSession,
    /// JSON 的缩进方式。
    pub indent: json::Indent,
    /// JSON 使用空格缩进时的空格数（1..=8）；切换到制表符后再切回时沿用。
    pub indent_size: u32,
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
    /// 精度警示条是否展开了完整问题列表。
    pub json_precision_open: bool,
    /// 精度警示条的屏幕矩形（绘制时更新，供问题列表定位）。
    pub json_precision_anchor: Option<Rect>,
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
    /// Regex Lab 右侧面板（快速参考 / 常用模板）；`None` 时收起。
    pub regex_panel: Option<RegexPanel>,
    /// Regex Lab 面板中各分类的折叠状态。
    pub regex_panel_collapsed: [bool; 9],
    /// Regex Lab 面板的滚动位置（逻辑像素）。
    pub regex_panel_scroll: f32,
    /// Regex Lab 面板的最大滚动量（绘制时更新）。
    pub regex_panel_max_scroll: f32,
    /// Regex Lab 面板的矩形（绘制时更新，滚轮命中用）。
    pub regex_panel_rect: Option<Rect>,
    /// 输入区匹配高亮的缓存键：文档、修订号、表达式与标志。
    pub regex_highlight_key: Option<(DocumentId, u64, String, String)>,
    /// 输入区当前匹配区间（字符偏移），供编辑器绘制高亮。
    pub regex_highlight_marks: Vec<Selection>,
    /// 颜色转换工具取色器按钮的矩形（绘制时更新，作为取色器浮窗锚点）。
    pub simple_color_picker_anchor: Option<Rect>,
    /// SQL 格式化器下拉菜单：`(0 方言 / 1 缩进, 锚点 x, 锚点 y)`；`None` 时收起。
    pub sql_menu: Option<(usize, f32, f32)>,
    /// 文件类工具（PDF / Office）的多文档标签。
    pub simple_file_tabs: HashMap<&'static str, simple::SimpleFileTabs>,
    /// 通用工具输出区的原生图片预览（二维码 / 色盲四宫格 / PNG 压缩对比）。
    pub simple_preview: Option<SimplePreview>,
    /// PDF 工具页的页级可视化工作区（预览渲染、表单面板与标注）。
    pub pdf_workspace: Option<PdfWorkspace>,
    /// PDF 工作区代次计数（切换文档时递增以丢弃旧渲染结果）。
    pub pdf_generation: u64,
    /// Office 工具页的 PPTX 幻灯片预览工作区。
    pub pptx_workspace: Option<PptxWorkspace>,
    /// PPTX 工作区代次计数。
    pub pptx_generation: u64,
    /// Office 工具页的 DOCX 分页预览工作区。
    pub docx_pages: Option<DocxPages>,
    /// 通用工具最近一次成功执行的输出元信息（输入/输出字节数与耗时）。
    pub simple_meta: Option<String>,
    /// 表格预览当前排序列与方向：`(列下标, true 为降序)`。
    pub simple_table_sort: Option<(usize, bool)>,
    /// 当前 `json_array_table` 输入是否为二维数组（决定「首行作表头」开关显隐）。
    pub simple_matrix: bool,
    /// 表格预览「导出 CSV」的另存为标记。
    pub simple_table_export: bool,
    /// 表格预览的纵向滚动位置（逻辑像素）。
    pub simple_table_scroll: f32,
    /// 表格预览最大滚动量（绘制时更新）。
    pub simple_table_max_scroll: f32,
    /// 表格预览的横向滚动位置（逻辑像素）。
    pub simple_table_scroll_x: f32,
    /// 表格预览最大横向滚动量（绘制时更新）。
    pub simple_table_max_scroll_x: f32,
    /// 表格预览的屏幕矩形（绘制时更新，滚轮命中用）。
    pub simple_table_rect: Option<Rect>,
    /// Office 工作簿网格当前激活的工作表下标。
    pub workbook_sheet: usize,
    /// Office 工作簿网格当前选中的单元格。
    pub workbook_selected: Option<(usize, usize)>,
    /// 正在编辑的单元格（输入框、原始值与坐标）。
    pub workbook_edit: Option<WorkbookCellEdit>,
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
    /// `GZip` 文件模式最近一次产物：建议文件名与原始字节。
    pub gzip_result: Option<(String, Vec<u8>)>,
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
    /// Base64 音频/视频结果的内嵌播放状态。
    pub base64_media: Option<media::MediaPreview>,
    /// 最近一次运行的提示。
    pub message: Option<ToolMessage>,
    /// 文本比较选项。
    pub compare_options: DiffOptions,
    /// 文本比较统计（新增 / 删除 / 未变更行数）。
    pub compare_stats: Option<compare::DiffStats>,
    /// 文本比较相似度（0 到 1）。
    pub compare_similarity: Option<f32>,
    /// 文本比较是否显示页内实时差异面板。
    pub compare_inline: bool,
    /// 文本比较文档标签条的横向滚动偏移。
    pub compare_tab_scroll: f32,
    /// 文本比较文档标签条的最大横向滚动量（绘制时更新）。
    pub compare_tab_max_scroll: f32,
    /// 上一次已自动滚入视野的文本比较激活文档下标。
    pub compare_tab_seen_active: Option<usize>,
    /// 文本比较文档标签条的矩形（绘制时更新，滚轮命中用）。
    pub compare_tab_rect: Option<Rect>,
    /// 页内实时差异面板的文本内容。
    pub compare_inline_text: String,
    /// 页内差异面板的行（含所属差异块下标）。
    pub compare_inline_lines: Vec<CompareInlineLine>,
    /// 当前比较的差异块列表（页内差异面板逐块复制用）。
    pub compare_blocks: Vec<compare::DiffBlock>,
    /// 等待保存的补丁文本。
    pub compare_patch: Option<String>,
    /// JSON 格式化器的文档。
    pub json: ToolDocs,
    /// Base64 转换器的文档。
    pub base64: ToolDocs,
    /// 文本比较的文档。
    pub compare: ToolDocs,
    /// 统一执行历史，最新的在前。
    pub history: Vec<winc_toolkit::history::HistoryEntry>,
    /// JSON 剪贴板填充候选：仅在智能检测开启且当前文档为空时保留。
    pub json_clipboard_fill: Option<String>,
    /// 本会话中已经忽略过的剪贴板内容。
    pub json_clipboard_dismissed: HashSet<String>,
    /// 全局智能检测得到的建议工具（置信度降序，最多 3 条）。
    pub detect_tools: Vec<winc_toolkit::clipboard_detect::Detection>,
    /// 与 `detect_tools` 对应的剪贴板原文，点击建议时用于预填目标工具。
    pub detect_text: String,
    /// 当前提示是否已被用户关闭；下一次窗口聚焦或打开工具时重置。
    pub detect_dismissed: bool,
    /// TOTP 倒计时刷新时间。
    pub otp_due: Option<Instant>,
    /// 时间戳页面当前显示的墙钟秒（用于每秒重绘当前时间横幅）。
    pub timestamp_second: Option<i64>,
    /// 通用纯文本工具页的当前状态。
    pub simple: SimpleToolState,
    /// 通用工具输入变化后等待自动执行的时刻（400ms 防抖）。
    pub simple_auto_due: Option<Instant>,
    /// 最近一次已同步的通用工具输入文档修订号（输入 + 附加输入）。
    pub simple_seen_revision: Option<(u64, u64)>,
    /// 正在运行的后台长任务取消标记。
    pub simple_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// 后台长任务的进度文本（后台线程更新，tick 同步到提示）。
    pub simple_progress: Option<std::sync::Arc<std::sync::Mutex<String>>>,
    /// 通用纯文本工具的输入、输出文档。
    pub generic: ToolDocs,
    /// 各通用工具上次关闭时的输入、输出与配置，按工具标识隔离。
    pub generic_states: HashMap<&'static str, GenericToolSnapshot>,
    /// Markdown 工具的多文档工作区。
    pub markdown_docs: Vec<winc_toolkit::prefs::MarkdownDoc>,
    /// 当前激活 Markdown 文档的标识。
    pub markdown_active: Option<String>,
    /// 新 Markdown 文档标识的递增序号。
    pub markdown_doc_seq: u64,
    /// 当前另存为是否用于保存 Markdown 文档内容（而非输出 HTML）。
    pub markdown_save_doc: bool,
    /// Markdown 导出（HTML / Markdown）待写入的文本，选择保存位置后写出。
    pub markdown_export_text: Option<String>,
    /// 保存完成后需要关闭的 Markdown 文档标识。
    pub markdown_pending_close: Option<String>,
    /// Markdown 文档标签的右键菜单。
    pub markdown_tab_menu: Option<JsonTabMenu>,
    /// 正在重命名的 Markdown 文档标签（下标与输入框）。
    pub markdown_tab_rename: Option<(usize, TextField)>,
    /// Markdown 标签条的横向滚动偏移。
    pub markdown_tab_scroll: f32,
    /// Markdown 标签条最大横向滚动量（绘制时更新）。
    pub markdown_tab_max_scroll: f32,
    /// Markdown 标签条矩形（绘制时更新，滚轮命中用）。
    pub markdown_tab_rect: Option<Rect>,
    /// 上一次自动滚入视野的 Markdown 激活文档下标。
    pub markdown_tab_seen_active: Option<usize>,
    /// Markdown 大纲面板是否展开。
    pub markdown_outline: bool,
    /// Markdown 大纲面板滚动位置。
    pub markdown_outline_scroll: f32,
    /// Markdown 大纲面板最大滚动量（绘制时更新）。
    pub markdown_outline_max_scroll: f32,
    /// Markdown 大纲面板矩形（绘制时更新，滚轮命中用）。
    pub markdown_outline_rect: Option<Rect>,
}

impl ToolkitState {
    /// 新建工具箱状态：Base64 的 Data URL 前缀默认开启（与 qraft 的默认勾选一致）。
    pub(crate) fn new() -> Self {
        Self {
            data_url: true,
            indent_size: 2,
            ..Self::default()
        }
    }
}

impl App {
    /// 开发者工具箱模块是否启用（`tools.enabled`，默认为否）。
    pub(crate) fn tools_enabled(&self) -> bool {
        self.config.tools_enabled == Some(true)
    }

    /// 安排一次工具箱偏好写回（供设置页修改工具默认设置时调用）。
    pub(crate) fn toolkit_schedule_prefs_save(&mut self) {
        prefs::schedule_save(self);
    }

    /// 开发者工具箱执行历史保留的最大条数；0 表示不限制。
    pub(crate) fn tools_history_limit(&self) -> usize {
        self.config
            .tools_history_max
            .unwrap_or(winc_config::Config::TOOLS_HISTORY_MAX_DEFAULT)
    }

    /// 主窗口的文本编辑器是否在顶栏显示「文件」「视图」菜单。
    pub(crate) fn editor_tool_menus_shown(&self) -> bool {
        self.toolkit_page().is_none()
            && self.editor.active().is_some()
            && !self.is_settings_window()
    }

    /// 打开工具在顶栏贡献的菜单（锚定在对应菜单按钮下方）。
    pub(crate) fn open_tool_menu(&mut self, kind: crate::app::ToolMenuKind) {
        let hit = match kind {
            crate::app::ToolMenuKind::EditorFile => ToolkitHit::EditorFileMenu,
            crate::app::ToolMenuKind::EditorView => ToolkitHit::EditorViewMenu,
            crate::app::ToolMenuKind::MarkdownFile => ToolkitHit::MarkdownFileMenu,
        };
        let Some(rect) = self
            .hits
            .toolkit
            .iter()
            .find_map(|(rect, entry)| (*entry == hit).then_some(*rect))
        else {
            return;
        };
        let at = crate::app::input::context_menu::menu_below(rect);
        self.open_button_menu(
            crate::app::MenuButton::ToolMenu(kind),
            crate::app::input::context_menu::MenuTarget::ToolMenu(kind),
            at,
        );
    }

    /// JSON 使用空格缩进时的空格数（1..=8）。
    pub(crate) fn json_indent_size(&self) -> u32 {
        if (1..=8).contains(&self.toolkit.indent_size) {
            self.toolkit.indent_size
        } else {
            2
        }
    }

    /// 命名风格循环中启用的风格；配置为空时使用 qraft 默认的四种。
    pub(crate) fn naming_enabled(&self) -> Vec<winc_core::transform::NamingConvention> {
        let parsed: Vec<_> = self
            .config
            .naming_convention_enabled
            .iter()
            .filter_map(|id| winc_core::transform::NamingConvention::from_id(id))
            .collect();
        if parsed.is_empty() {
            winc_core::transform::NamingConvention::DEFAULT_ENABLED.to_vec()
        } else {
            parsed
        }
    }

    /// 命名风格循环顺序；配置为空时使用 qraft 默认顺序。
    pub(crate) fn naming_order(&self) -> Vec<winc_core::transform::NamingConvention> {
        let parsed: Vec<_> = self
            .config
            .naming_convention_order
            .iter()
            .filter_map(|id| winc_core::transform::NamingConvention::from_id(id))
            .collect();
        if parsed.is_empty() {
            winc_core::transform::NamingConvention::DEFAULT_ORDER.to_vec()
        } else {
            parsed
        }
    }

    /// 当前显示的工具页；回到编辑器或模块关闭时为 `None`。
    pub(crate) fn toolkit_page(&self) -> Option<ToolId> {
        self.tools_enabled()
            .then_some(self.toolkit.active)
            .flatten()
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
        if self.toolkit_page() == Some(ToolId::Generic("markdown_editor"))
            && let Some(ToolkitHit::MarkdownTab(index)) = winc_layout::hit(&self.hits.toolkit, x, y)
        {
            self.toolkit.menu = None;
            self.toolkit.markdown_tab_menu = Some(JsonTabMenu { index, x, y });
            self.request_redraw();
            return true;
        }
        if self.toolkit.compare_tab_menu.take().is_some() {
            self.request_redraw();
        }
        if self.toolkit.markdown_tab_menu.take().is_some() {
            self.request_redraw();
        }
        if self.tools_enabled()
            && self.panels.sidebar.visible
            && self.panels.sidebar.view == winc_layout::SidebarView::Tools
            && let Some(hit) = winc_layout::hit(&self.hits.toolkit, x, y)
        {
            self.toolkit.menu = match hit {
                ToolkitHit::Tool(tool) => Some(ToolkitContextMenu {
                    tool: Some(tool),
                    x,
                    y,
                }),
                ToolkitHit::Editor => Some(ToolkitContextMenu { tool: None, x, y }),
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
            ToolId::Generic(id) => {
                let config = simple::config_h(
                    id,
                    &self.toolkit.simple.choices,
                    &self.toolkit.simple.toggles,
                    self.toolkit.simple_matrix,
                );
                if config > 0.0 {
                    Some(l.top_bar.y + config)
                } else {
                    Some(l.top_bar.bottom() + TOOL_HEADER_H)
                }
            }
        }
    }

    /// JSON 页是否有修复报告或精度警示条（占一行高度，左右两半各显示一条）。
    pub(crate) fn toolkit_banner_h(&self) -> f32 {
        if self.toolkit_page() == Some(ToolId::JsonFormatter)
            && (self.toolkit.json_repair_report.is_some()
                || !self.toolkit.json_precision.is_empty()
                || self.json_clipboard_candidate().is_some())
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
            Some(ToolId::Generic(id)) => {
                let config = simple::config_h(
                    id,
                    &self.toolkit.simple.choices,
                    &self.toolkit.simple.toggles,
                    self.toolkit.simple_matrix,
                );
                if config > 0.0 {
                    (config + TOOL_HEADER_H - self.layout.top_bar.h).max(0.0)
                } else {
                    TOOL_HEADER_H
                }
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
        let on_tool_doc = active_id.is_some_and(|id| {
            docs.input == Some(id) || docs.aux == Some(id) || docs.output == Some(id)
        });
        if live(docs.input)
            && (docs.aux.is_none() || live(docs.aux))
            && live(docs.output)
            && on_tool_doc
        {
            return;
        }
        let keep = active_id.filter(|&id| {
            docs.input != Some(id) && docs.aux != Some(id) && docs.output != Some(id)
        });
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
            (_, "l", false)
                if matches!(
                    tool,
                    ToolId::JsonFormatter | ToolId::Base64Codec | ToolId::Generic(_)
                ) =>
            {
                self.toolkit_clear_input();
                true
            }
            (_, "c", true)
                if matches!(
                    tool,
                    ToolId::JsonFormatter | ToolId::Base64Codec | ToolId::Generic(_)
                ) =>
            {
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
            Some(ToolId::Generic(_)) => self.simple_clear_input(),
            _ => {}
        }
    }

    /// 处理工具箱面板、工具标签与工具页上的点击。
    pub(in crate::app) fn toolkit_click(&mut self, hit: ToolkitHit) {
        if self.focus == Focus::ToolkitCell
            && !matches!(
                hit,
                ToolkitHit::WorkbookCell(..) | ToolkitHit::WorkbookSheet(_)
            )
        {
            self.workbook_commit_edit(None);
        }
        if matches!(self.focus, Focus::ToolkitPdfForm(_))
            && !matches!(hit, ToolkitHit::PdfFormEdit(_))
        {
            self.pdf_form_commit_edit(None);
        }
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
        if self.toolkit.markdown_tab_menu.is_some()
            && !matches!(
                hit,
                ToolkitHit::MarkdownTabMenuRename(_)
                    | ToolkitHit::MarkdownTabMenuPin(_)
                    | ToolkitHit::MarkdownTabMenuClose(_)
                    | ToolkitHit::MarkdownTabMenuDismiss
            )
        {
            self.toolkit.markdown_tab_menu = None;
        }
        if self.focus == Focus::ToolkitTabRename
            && (self.toolkit.json_tab_rename.is_some()
                || self.toolkit.compare_tab_rename.is_some()
                || self.toolkit.markdown_tab_rename.is_some())
            && !matches!(
                hit,
                ToolkitHit::JsonTabMenuRename(_)
                    | ToolkitHit::CompareTabMenuRename(_)
                    | ToolkitHit::MarkdownTabMenuRename(_)
            )
        {
            self.finish_toolkit_tab_rename(true);
        }
        if self.toolkit.send_open && !matches!(hit, ToolkitHit::SendMenu | ToolkitHit::SendPick(_))
        {
            self.toolkit.send_open = false;
        }
        if self.toolkit.sql_menu.is_some()
            && !matches!(hit, ToolkitHit::SqlSelect(_) | ToolkitHit::SqlPick(..))
        {
            self.toolkit.sql_menu = None;
        }
        if self.toolkit.regex_panel.is_some()
            && !matches!(
                hit,
                ToolkitHit::RegexPanelTab(_)
                    | ToolkitHit::RegexPanelCategory(_)
                    | ToolkitHit::RegexPanelPick(..)
                    | ToolkitHit::RegexPanelClose
                    | ToolkitHit::RegexPanelBlock
                    | ToolkitHit::SimpleAction(_)
            )
        {
            self.toolkit.regex_panel = None;
        }
        match hit {
            ToolkitHit::MenuOpenWindow => {
                if let Some(menu) = self.toolkit.menu.take() {
                    match menu.tool {
                        Some(tool) => self.toolkit_open_in_new_window(tool),
                        None => self
                            .link
                            .shared
                            .request(crate::winc::Request::NewWindowEditor),
                    }
                }
            }
            ToolkitHit::MenuFavorite => {
                if let Some(menu) = self.toolkit.menu.take()
                    && let Some(tool) = menu.tool
                {
                    self.toolkit_toggle_favorite(tool);
                }
            }
            ToolkitHit::MenuMoveUp => {
                if let Some(menu) = self.toolkit.menu.take()
                    && let Some(tool) = menu.tool
                {
                    self.toolkit_move_favorite(tool, -1);
                }
            }
            ToolkitHit::MenuMoveDown => {
                if let Some(menu) = self.toolkit.menu.take()
                    && let Some(tool) = menu.tool
                {
                    self.toolkit_move_favorite(tool, 1);
                }
            }
            ToolkitHit::MenuDismiss => {}
            ToolkitHit::Editor => {
                if self.toolkit.standalone {
                    return;
                }
                if self.toolkit.active.is_some() {
                    self.toolkit_dismiss(None);
                    self.relayout();
                }
                self.set_focus(Focus::Editor);
            }
            ToolkitHit::Group(index) => {
                if let Some(category) = toolkit_visible_categories().get(index)
                    && let Some(collapsed) = self
                        .toolkit
                        .collapsed
                        .get_mut(toolkit_category_slot(*category))
                {
                    *collapsed = !*collapsed;
                }
                prefs::schedule_save(self);
            }
            ToolkitHit::Tool(tool) => self.toolkit_open(tool),
            ToolkitHit::PopOutTool => {
                if let Some(tool) = self.toolkit_page() {
                    self.toolkit_open_in_new_window(tool);
                }
            }
            ToolkitHit::ToolIdentity => {}
            ToolkitHit::EditorFileMenu => self.open_tool_menu(crate::app::ToolMenuKind::EditorFile),
            ToolkitHit::EditorViewMenu => self.open_tool_menu(crate::app::ToolMenuKind::EditorView),
            ToolkitHit::MarkdownFileMenu => {
                self.open_tool_menu(crate::app::ToolMenuKind::MarkdownFile);
            }
            ToolkitHit::JsonDocTab(index) => self.json_switch_doc(index),
            ToolkitHit::JsonDocClose(index) => self.json_request_close_doc(index),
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
                self.json_request_close_doc(index);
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
            ToolkitHit::PrecisionClose => {
                self.toolkit.json_precision.clear();
                self.toolkit.json_precision_open = false;
            }
            ToolkitHit::PrecisionDetails => {
                if !self.toolkit.json_precision.is_empty() {
                    self.toolkit.json_precision_open = !self.toolkit.json_precision_open;
                }
            }
            ToolkitHit::IndentFollow => self.json_follow_global_indent(),
            ToolkitHit::PrecisionPanelBlock => {}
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
            ToolkitHit::JsonClipboardFill => self.json_clipboard_accept(),
            ToolkitHit::JsonClipboardDismiss => self.json_clipboard_dismiss(),
            ToolkitHit::ClipboardDetect(index) => self.toolkit_detect_open(index),
            ToolkitHit::ClipboardDismiss => self.toolkit.detect_dismissed = true,
            ToolkitHit::ClipboardBar => {}
            ToolkitHit::SqlSelect(kind) => self.simple_sql_select(kind),
            ToolkitHit::SqlPick(kind, value) => self.simple_sql_pick(kind, value),
            ToolkitHit::SqlMenuDismiss => {
                self.toolkit.sql_menu = None;
                self.request_redraw();
            }
            ToolkitHit::SimpleOption(option, value) => self.simple_choose_option(option, value),
            ToolkitHit::SimpleField(index) => self.set_focus(Focus::ToolkitOption(index)),
            ToolkitHit::SimpleToggle(index) => self.simple_toggle(index),
            ToolkitHit::SimplePick => self.simple_pick_file(),
            ToolkitHit::SimpleColorPicker => self.simple_open_color_picker(),
            ToolkitHit::SimpleTab(index) => self.simple_file_tab_switch(index),
            ToolkitHit::SimpleTabClose(index) => self.simple_file_tab_close(index),
            ToolkitHit::SimpleSave => self.simple_save_file(),
            ToolkitHit::SimpleCancel => self.simple_cancel_task(),
            ToolkitHit::Base64MediaOpen => self.toolkit_base64_open_media(),
            ToolkitHit::Base64MediaToggle => self.toolkit_base64_toggle_media(),
            ToolkitHit::SimpleAction(index) => self.simple_action(index),
            ToolkitHit::RegexPanelTab(panel) => self.regex_panel_tab(panel),
            ToolkitHit::RegexPanelCategory(index) => self.regex_panel_toggle_category(index),
            ToolkitHit::RegexPanelPick(category, item) => self.regex_panel_pick(category, item),
            ToolkitHit::RegexPanelClose => {
                self.toolkit.regex_panel = None;
            }
            ToolkitHit::RegexPanelBlock => {}
            ToolkitHit::SimplePreviewPane => {}
            ToolkitHit::SimplePreviewCopy(index) => self.simple_preview_copy(index),
            ToolkitHit::WorkbookSheet(index) => self.workbook_select_sheet(index),
            ToolkitHit::WorkbookCell(row, col) => self.workbook_select_cell(row, col),
            ToolkitHit::TimestampCopyNow => self.timestamp_copy_now(),
            ToolkitHit::SimpleTableSort(index) => self.simple_preview_sort(index),
            ToolkitHit::SimpleTableCopyTsv => self.simple_table_copy(false),
            ToolkitHit::SimpleTableCopyMarkdown => self.simple_table_copy(true),
            ToolkitHit::SimpleTableExportCsv => self.simple_table_export_csv(),
            ToolkitHit::PdfMode(_)
            | ToolkitHit::PdfInput
            | ToolkitHit::PdfZoomOut
            | ToolkitHit::PdfZoomIn
            | ToolkitHit::PdfSave
            | ToolkitHit::PdfPage(_)
            | ToolkitHit::PdfOverlaySelect(_)
            | ToolkitHit::PdfOverlayRemove(_)
            | ToolkitHit::PdfOverlayTextInput
            | ToolkitHit::PdfFormEdit(_)
            | ToolkitHit::PdfFormToggle(_)
            | ToolkitHit::PdfPane => self.pdf_click(hit),
            ToolkitHit::PptxPrev | ToolkitHit::PptxNext | ToolkitHit::PptxPane => {
                self.pptx_click(hit);
            }
            ToolkitHit::MarkdownTab(index) => self.markdown_switch_doc(index),
            ToolkitHit::MarkdownTabClose(index) => self.markdown_request_close_doc(index),
            ToolkitHit::MarkdownTabNew => self.markdown_new_doc(),
            ToolkitHit::MarkdownTabMenuRename(index) => {
                self.toolkit.markdown_tab_menu = None;
                self.markdown_start_rename(index);
            }
            ToolkitHit::MarkdownTabMenuPin(index) => {
                self.toolkit.markdown_tab_menu = None;
                self.markdown_toggle_pin_doc(index);
            }
            ToolkitHit::MarkdownTabMenuClose(index) => {
                self.toolkit.markdown_tab_menu = None;
                self.markdown_request_close_doc(index);
            }
            ToolkitHit::MarkdownTabMenuDismiss => {
                self.toolkit.markdown_tab_menu = None;
            }
            ToolkitHit::MarkdownTabMenuActivate(index) => {
                self.toolkit.markdown_tab_menu = None;
                self.markdown_switch_doc(index);
            }
            ToolkitHit::MarkdownFormat(op) => self.markdown_format(op),
            ToolkitHit::MarkdownOutlineToggle => {
                self.toolkit.markdown_outline = !self.toolkit.markdown_outline;
                self.toolkit.markdown_outline_scroll = 0.0;
                self.toolkit.markdown_outline_rect = None;
                self.request_redraw();
            }
            ToolkitHit::MarkdownOutlineItem(index) => self.markdown_outline_jump(index),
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
            ToolkitHit::CompareDocClose(index) => self.compare_request_close_doc(index),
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
                self.compare_request_close_doc(index);
            }
            ToolkitHit::CompareTabMenuDismiss => {
                self.toolkit.compare_tab_menu = None;
            }
            ToolkitHit::CompareOpenA => self.toolkit_pick_compare_file(false),
            ToolkitHit::CompareOpenB => self.toolkit_pick_compare_file(true),
            ToolkitHit::ComparePasteA => self.compare_paste(true),
            ToolkitHit::ComparePasteB => self.compare_paste(false),
            ToolkitHit::CompareClearA => self.compare_set_side(true, "", None),
            ToolkitHit::CompareClearB => self.compare_set_side(false, "", None),
            ToolkitHit::CompareInline => {
                self.toolkit.compare_inline = !self.toolkit.compare_inline;
                if self.toolkit.compare_inline {
                    self.toolkit_compare_refresh();
                }
                self.request_redraw();
            }
            ToolkitHit::CompareInlinePanel => {}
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
            ToolkitHit::CompareBlockCopy(index, side) => self.compare_copy_block(index, side),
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
            ToolId::Generic(_) => self.toolkit.generic.clone(),
        }
    }

    /// 返回工具文档槽位的可变借用。
    fn docs_mut(&mut self, tool: ToolId) -> &mut ToolDocs {
        match tool {
            ToolId::JsonFormatter => &mut self.toolkit.json,
            ToolId::Base64Codec => &mut self.toolkit.base64,
            ToolId::TextCompare => &mut self.toolkit.compare,
            ToolId::Generic(_) => &mut self.toolkit.generic,
        }
    }

    /// 打开工具页：保存并关闭其他工具页的文档，再为 `tool` 建立输入、输出文档。
    fn toolkit_open(&mut self, tool: ToolId) {
        if !self.tools_enabled() {
            return;
        }
        // 独立工具窗口固定显示启动时指定的工具，不接受外部导航或关闭。
        if self.toolkit.standalone {
            if self.toolkit.active == Some(tool) {
                self.set_focus(Focus::Editor);
            }
            return;
        }
        if self.toolkit.active == Some(tool) {
            // 再次点击当前工具保持打开，避免误触关闭工具页。
            self.set_focus(Focus::Editor);
            return;
        }
        if self.toolkit.active.is_some() {
            self.toolkit_dismiss(None);
        }
        self.toolkit.active = Some(tool);
        self.toolkit_record_recent(tool);
        self.toolkit.message = None;
        self.toolkit.mode_open = false;
        self.toolkit.base64_error = None;
        self.toolkit.base64_error_offset = None;
        self.toolkit.base64_alert = None;
        self.toolkit.json_menu = None;
        self.toolkit.json_history_open = false;
        self.toolkit.send_open = false;
        self.toolkit.sql_menu = None;
        self.toolkit.regex_panel_rect = None;
        self.reset_workbook_state();
        self.toolkit.simple_preview = None;
        self.toolkit.pdf_workspace = None;
        self.toolkit.pptx_workspace = None;
        self.toolkit.docx_pages = None;
        self.toolkit.simple_meta = None;
        self.toolkit.simple_table_max_scroll = 0.0;
        self.toolkit.simple_table_rect = None;
        self.toolkit.simple_matrix = false;
        self.toolkit.simple_table_export = false;
        self.toolkit.compare_tab_rect = None;
        self.toolkit.compare_tab_max_scroll = 0.0;
        self.toolkit.json_repair_report = None;
        self.toolkit.json_precision.clear();
        self.toolkit.json_precision_open = false;
        self.toolkit.json_precision_anchor = None;
        self.toolkit.json_format_hint = None;
        self.toolkit.json_escaped_hint = false;
        self.toolkit.json_query_key = None;
        self.toolkit.json_history_confirm = None;
        self.toolkit.tree = None;
        self.toolkit.tree_max_scroll = 0.0;
        self.toolkit.query_error = None;
        self.toolkit.query_ran = false;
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
                match self.toolkit.json_view {
                    JsonView::Tree => self.toolkit_rebuild_tree(),
                    JsonView::JsonPath => self.toolkit_refresh_query(),
                    JsonView::Text => {}
                }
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
            ToolId::Generic(_) => self.simple_open(tool),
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
        // Office 输出是可编辑的文本/TSV，编辑后再由保存/导出动作写回 docx/xlsx。
        if tool == ToolId::Generic("office_editor") {
            self.editor.make_output_editable(output_id);
        }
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

    /// 打开列表比较页：列表 A、列表 B 两篇可编辑文档与只读结果三栏并排。
    fn toolkit_open_three_pane(&mut self, tool: ToolId) {
        let (title_a, title_b, title_result) = if tool.id() == "xml_xsd_tester" {
            (
                t!("tools-xsd-xml"),
                t!("tools-xsd-schema"),
                t!("tools-xsd-result"),
            )
        } else {
            (
                t!("tools-list-a"),
                t!("tools-list-b"),
                t!("tools-list-result-title"),
            )
        };
        let docs = self.docs(tool);
        let a_index = self.editor.open_untitled_with(title_a, &docs.saved_input);
        let a = self.editor.documents[a_index].id;
        let front = self.editor.panes.focused;
        let second = self.editor.split(Axis::Row);
        let b_index = self.editor.open_untitled_with(title_b, &docs.saved_aux);
        let b = self.editor.documents[b_index].id;
        if let Some(second) = second {
            self.editor.focus_pane(front);
            self.editor.remove_from_pane(second, a);
        }
        let mut result = None;
        if let Some(second) = second {
            self.editor.focus_pane(second);
            let third = self.editor.split(Axis::Row);
            let output = self
                .editor
                .show_output_at(None, title_result, &docs.saved_output);
            if third.is_some()
                && let Some(index) = self
                    .editor
                    .index_of(b)
                    .filter(|index| *index < self.editor.tab_count())
            {
                // 新结果窗格是前台窗格，`remove_from_pane` 只处理后台窗格；在前台关掉 B 的
                // 重复标签即可，B 仍留在中间窗格。
                self.editor.close(index);
            }
            result = Some(output);
            self.editor.focus_pane(front);
        }
        // 三栏拆分失败（窗口宽度不足等）时退化为普通双栏，至少保留 A 与结果。
        let output = result.unwrap_or_else(|| {
            self.editor
                .show_output_at(None, title_result, &docs.saved_output)
        });
        if let Some(index) = self.editor.index_of(a) {
            self.editor.active = Some(index);
        }
        *self.docs_mut(tool) = ToolDocs {
            input: Some(a),
            aux: Some(b),
            output: Some(output),
            ..docs
        };
    }

    /// 关闭当前工具页：保存并关闭工具文档，活动标签恢复为 `keep`（若仍在编辑器中）。
    fn toolkit_dismiss(&mut self, keep: Option<DocumentId>) {
        if self.toolkit.standalone {
            return;
        }
        let Some(tool) = self.toolkit.active.take() else {
            return;
        };
        if tool == ToolId::JsonFormatter && self.json_active_index().is_some() {
            self.json_sync_active_content();
        }
        if tool == ToolId::TextCompare && self.compare_active_index().is_some() {
            self.compare_sync_active_content();
        }
        if tool == ToolId::Generic("markdown_editor") && self.markdown_active_index().is_some() {
            self.markdown_sync_active_content();
        }
        if tool == ToolId::Generic("regex_tester") {
            self.regex_sync_session();
        }
        self.toolkit_save_text(tool);
        let docs = self.docs(tool);
        for id in [docs.input, docs.aux, docs.output].into_iter().flatten() {
            if self.editor.index_of(id).is_some() {
                self.editor.close_everywhere(id);
            }
        }
        match tool {
            ToolId::JsonFormatter => self.json_mark_input_synced(),
            ToolId::TextCompare => self.compare_mark_synced(),
            _ => {}
        }
        if matches!(
            tool,
            ToolId::JsonFormatter
                | ToolId::TextCompare
                | ToolId::Generic("markdown_editor" | "regex_tester")
        ) {
            prefs::save_prefs(self);
        }
        let docs_mut = self.docs_mut(tool);
        docs_mut.input = None;
        docs_mut.aux = None;
        docs_mut.output = None;
        if let ToolId::Generic(id) = tool {
            let snapshot = GenericToolSnapshot {
                saved_input: self.toolkit.generic.saved_input.clone(),
                saved_aux: self.toolkit.generic.saved_aux.clone(),
                saved_output: self.toolkit.generic.saved_output.clone(),
                simple: self.toolkit.simple.clone(),
            };
            self.toolkit.generic_states.insert(id, snapshot);
        }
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
        self.toolkit.sql_menu = None;
        self.toolkit.regex_panel_rect = None;
        self.reset_workbook_state();
        self.toolkit.simple_preview = None;
        self.toolkit.pdf_workspace = None;
        self.toolkit.pptx_workspace = None;
        self.toolkit.docx_pages = None;
        self.toolkit.simple_meta = None;
        self.toolkit.simple_table_max_scroll = 0.0;
        self.toolkit.simple_table_rect = None;
        self.toolkit.simple_matrix = false;
        self.toolkit.simple_table_export = false;
        self.toolkit.compare_tab_rect = None;
        self.toolkit.compare_tab_max_scroll = 0.0;
        self.toolkit.markdown_save_doc = false;
        self.toolkit.markdown_export_text = None;
        self.toolkit.markdown_pending_close = None;
        self.toolkit.markdown_tab_menu = None;
        self.toolkit.markdown_tab_rename = None;
        self.toolkit.json_precision_open = false;
        self.toolkit.json_precision_anchor = None;
        if self.focus == Focus::Toolkit {
            self.set_focus(Focus::Editor);
        }
    }

    /// 把工具文档当前的内容存回状态，供下次打开时恢复。
    fn toolkit_save_text(&mut self, tool: ToolId) {
        if tool == ToolId::Generic("markdown_editor") {
            self.markdown_sync_active_content();
        }
        let docs = self.docs(tool);
        let saved_input = docs.input.and_then(|id| self.doc_text(id));
        let saved_aux = docs.aux.and_then(|id| self.doc_text(id));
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
        if let Some(text) = saved_aux {
            docs_mut.saved_aux = text;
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
    pub(crate) fn toolkit_docs_text(&self, tool: ToolId) -> Option<String> {
        self.docs(tool).input.and_then(|id| self.doc_text(id))
    }

    /// 运行当前工具。
    fn toolkit_run(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let record = matches!(tool, ToolId::JsonFormatter | ToolId::Base64Codec);
        let input = record
            .then(|| self.toolkit_docs_text(tool))
            .flatten()
            .unwrap_or_default();
        let started = Instant::now();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match tool {
            ToolId::JsonFormatter => self.toolkit_format(false),
            ToolId::Base64Codec => self.toolkit_base64_run(),
            ToolId::TextCompare => self.toolkit_compare(),
            ToolId::Generic(_) => self.simple_run(),
        }));
        if let Err(payload) = outcome {
            let text = format!("internal error: {}", panic_text(payload.as_ref()));
            self.toolkit.message = Some(toolkit_error(text));
            self.request_redraw();
            return;
        }
        let failed = self
            .toolkit
            .message
            .as_ref()
            .is_some_and(|message| message.error)
            || (tool == ToolId::JsonFormatter && self.toolkit.json_report.stats.is_none())
            || (tool == ToolId::Base64Codec && self.toolkit.base64_error.is_some());
        if record && !failed {
            let output = self.toolkit_output_text(tool);
            if !output.is_empty() {
                self.toolkit_record_execution_history(tool, &input, &output, started.elapsed());
                prefs::schedule_save(self);
            }
        }
    }
}

/// 当前毫秒时间戳（用于历史记录）。
pub(crate) fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// 一条错误提示。
fn toolkit_error(text: String) -> ToolMessage {
    ToolMessage { text, error: true }
}

/// 从 `catch_unwind` 捕获的 panic 载荷中提取可读消息。
pub(crate) fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "unknown panic".to_owned()
    }
}
