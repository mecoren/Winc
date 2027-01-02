//! 通用纯文本工具页：选项由目录声明，输入/输出复用编辑文档，执行函数按工具标识分派。

use super::*;
use winc_toolkit::catalog::Localized;

/// 一个分段选择选项。
pub(crate) struct SimpleOption {
    /// 各选项的本地化名称。
    pub labels: &'static [Localized],
    /// 默认选中的下标。
    pub default: usize,
}

/// 一个单行文本输入选项。
pub(crate) struct SimpleField {
    /// 占位文字。
    pub label: Localized,
    /// 默认值。
    pub default: &'static str,
}

/// 一个通用工具的配置。
pub(crate) struct SimpleSpec {
    /// 顶部的分段选择选项。
    pub options: &'static [SimpleOption],
    /// 顶部的单行文本输入。
    pub fields: &'static [SimpleField],
}

/// 一个开关选项。
pub(crate) struct SimpleToggle {
    /// 开关文字。
    pub label: Localized,
    /// 默认是否开启。
    pub default: bool,
}

/// 一个原生文件选择按钮的配置。
#[derive(Debug, Clone, Copy)]
pub(crate) struct SimplePick {
    /// 是否选择文件夹（否则选择文件）。
    pub folder: bool,
    /// 选中路径写入的字段下标。
    pub field: usize,
    /// 允许的扩展名；空时不筛选。
    pub extensions: &'static [&'static str],
    /// 选中后是否立即执行。
    pub auto_run: bool,
}

/// 通用工具页的附加配置：开关、文件选择与导出。
#[derive(Clone, Copy)]
pub(crate) struct SimpleExtras {
    /// 顶部的开关选项。
    pub toggles: &'static [SimpleToggle],
    /// 原生文件 / 文件夹选择按钮。
    pub pick: Option<SimplePick>,
    /// 输出结果的默认保存文件名；为 `None` 时不显示导出按钮。
    pub save: Option<&'static str>,
}

/// 空的附加配置。
const NO_EXTRAS: SimpleExtras = SimpleExtras {
    toggles: &[],
    pick: None,
    save: None,
};

/// 通用工具页的按钮动作（用于文本处理等按钮驱动的工具）。
pub(crate) struct SimpleAction {
    /// 按钮文字。
    pub label: Localized,
    /// 动作标识（由各工具的 run 解释）。
    pub op: usize,
}

/// 每个配置行最多显示的动作按钮数量。
pub(crate) const ACTIONS_PER_ROW: usize = 6;

/// 通用工具配置面板的一行高度（逻辑像素）。
pub(crate) const SIMPLE_ROW_H: f32 = 30.0;
/// 通用工具配置面板的上下留白（逻辑像素）。
pub(crate) const SIMPLE_PAD_Y: f32 = 8.0;
/// 每个配置行的开关数量上限。
pub(crate) const TOGGLES_PER_ROW: usize = 3;
/// 每个配置行的单行输入数量上限。
pub(crate) const FIELDS_PER_ROW: usize = 2;

/// 分段选项的最大数量。
pub(crate) const MAX_CHOICES: usize = 8;
/// 单行文本输入的最大数量。
pub(crate) const MAX_FIELDS: usize = 6;
/// 开关选项的最大数量。
pub(crate) const MAX_TOGGLES: usize = 8;

/// 工作簿网格可编辑的最大行数（超出后只读）。
pub(crate) const WORKBOOK_MAX_ROWS: usize = 2_000;
/// 工作簿网格可编辑的最大列数（超出后只读）。
pub(crate) const WORKBOOK_MAX_COLS: usize = 100;

/// 分段选项当前是否显示（部分工具在特定模式下隐藏无关配置行）。
pub(crate) fn option_visible(tool_id: &str, index: usize, choices: &[usize; MAX_CHOICES]) -> bool {
    match tool_id {
        "html_codec" => !(index == 1 && choices[0] == 1),
        "regex_tester" => match index {
            0 => choices[1] == 0,
            2 => choices[1] == 3,
            _ => true,
        },
        "markdown_editor" => !(index == 1 && choices[0] == 0),
        "qrcode_tool" => match index {
            1 | 2 => choices[0] == 0,
            _ => true,
        },
        _ => true,
    }
}

/// 开关当前是否显示（JSON/CSV 按方向只显示相关选项，文本处理进阶区默认折叠）。
pub(crate) fn toggle_visible(
    tool_id: &str,
    index: usize,
    choices: &[usize; MAX_CHOICES],
    toggles: &[bool; MAX_TOGGLES],
    matrix: bool,
) -> bool {
    match tool_id {
        "json_csv_converter" if choices[0] == 0 => index == 2,
        "json_csv_converter" => index != 2,
        "json_minifier" => matches!(index, 2 | 3) || toggles[3],
        "json_array_table" if index == 1 => matrix,
        // 背景合成只对 JPEG / WebP 有意义（PNG / BMP 保留透明或无损）。
        "image_converter" if index == 0 => matches!(choices[0], 1 | 2),
        // 搜索模式才显示正则 / 忽略大小写；文件检查不显示任何开关。
        "folder_analyzer" => match index {
            0 => choices[0] != 2,
            1 | 2 => choices[0] == 1,
            _ => true,
        },
        _ => true,
    }
}

/// 按钮动作当前是否显示：文本处理的进阶动作随「进阶」开关折叠。
pub(crate) fn action_visible(
    tool_id: &str,
    index: usize,
    _choices: &[usize; MAX_CHOICES],
    toggles: &[bool; MAX_TOGGLES],
) -> bool {
    match tool_id {
        "json_minifier" => toggles[3] || matches!(index, 0..=15 | 31 | 32),
        _ => true,
    }
}

/// 单行输入当前是否显示（SQL 压缩时隐藏缩进，OTP 按模式/校验开关显示计数器与校验码，
/// 文本处理进阶字段随「进阶」开关折叠）。
pub(crate) fn field_visible(
    tool_id: &str,
    index: usize,
    choices: &[usize; MAX_CHOICES],
    toggles: &[bool; MAX_TOGGLES],
) -> bool {
    match tool_id {
        "sql_formatter" => !(index == 1 && toggles[0]),
        "otp_generator" => match index {
            1 => choices[0] == 1,
            2 => toggles[0],
            _ => true,
        },
        "json_minifier" => toggles[3],
        "regex_tester" => !(index == 2 && choices[1] != 4),
        "basic_auth_generator" => choices[0] == 0,
        // JPEG / WebP 才有损：PNG / BMP 隐藏质量与背景字段；WebP 仅在合成背景开启时显示背景色。
        "image_converter" => match index {
            3 => matches!(choices[0], 1 | 2),
            4 => matches!(choices[0], 1 | 2) && (choices[0] == 1 || toggles[0]),
            _ => true,
        },
        // 文件夹分析器：搜索模式才显示搜索字段；文件检查仅保留路径。
        "folder_analyzer" => match index {
            1..=3 => choices[0] == 1,
            _ => true,
        },
        _ => true,
    }
}

/// 返回工具配置面板的行数：每个分段选项一行，开关按三个一行，文件选择一行，输入框按两个一行。
pub(crate) fn config_rows(
    tool_id: &str,
    choices: &[usize; MAX_CHOICES],
    toggles: &[bool; MAX_TOGGLES],
    matrix: bool,
) -> usize {
    let Some(spec) = spec(tool_id) else {
        return 0;
    };
    let extras = extras(tool_id);
    let visible_options = spec
        .options
        .iter()
        .enumerate()
        .filter(|(index, _)| option_visible(tool_id, *index, choices))
        .count();
    let visible_actions = actions(tool_id)
        .iter()
        .enumerate()
        .filter(|(index, _)| action_visible(tool_id, *index, choices, toggles))
        .count();
    let visible_toggles = extras
        .toggles
        .iter()
        .enumerate()
        .filter(|(index, _)| toggle_visible(tool_id, *index, choices, toggles, matrix))
        .count();
    let visible_fields = spec
        .fields
        .iter()
        .enumerate()
        .filter(|(index, _)| field_visible(tool_id, *index, choices, toggles))
        .count();
    visible_options
        + visible_actions.div_ceil(ACTIONS_PER_ROW)
        + visible_toggles.div_ceil(TOGGLES_PER_ROW)
        + usize::from(extras.pick.is_some())
        + visible_fields.div_ceil(FIELDS_PER_ROW)
        + usize::from(tool_id == "color_converter")
        + usize::from(tool_id == "timestamp_converter")
        + 2 * usize::from(tool_id == "markdown_editor")
        + usize::from(uses_file_tabs(tool_id))
}

/// 返回工具的按钮动作列表；没有时返回空切片。
pub(crate) fn actions(tool_id: &str) -> &'static [SimpleAction] {
    match tool_id {
        "json_minifier" => TEXT_ACTIONS,
        "duplicate_detector" => DUPLICATE_ACTIONS,
        "lorem_ipsum" => LOREM_ACTIONS,
        "cron_parser" => CRON_ACTIONS,
        "timestamp_converter" => TIMESTAMP_ACTIONS,
        "ip_parser" => IP_ACTIONS,
        "pdf_editor" => PDF_ACTIONS,
        "markdown_editor" => MARKDOWN_ACTIONS,
        "office_editor" => OFFICE_ACTIONS,
        "regex_tester" => REGEX_ACTIONS,
        "color_blindness_simulator" => COLOR_BLIND_ACTIONS,
        "image_converter" | "png_compressor" | "video_to_gif" => OPEN_IN_EDITOR_ACTIONS,
        _ => &[],
    }
}

/// Cron 常用表达式预设（与 qraft 一致）。
pub(crate) const CRON_PRESETS: [&str; 8] = [
    "* * * * *",
    "*/5 * * * *",
    "0 * * * *",
    "0 0 * * *",
    "0 9 * * 1-5",
    "0 0 * * 0",
    "0 0 1 * *",
    "0 0 1 1 *",
];

const CRON_ACTIONS: &[SimpleAction] = &[
    SimpleAction {
        label: Localized {
            zh: "每分钟",
            en: "Every minute",
        },
        op: 0,
    },
    SimpleAction {
        label: Localized {
            zh: "每 5 分钟",
            en: "Every 5 min",
        },
        op: 1,
    },
    SimpleAction {
        label: Localized {
            zh: "每小时",
            en: "Hourly",
        },
        op: 2,
    },
    SimpleAction {
        label: Localized {
            zh: "每天",
            en: "Daily",
        },
        op: 3,
    },
    SimpleAction {
        label: Localized {
            zh: "工作日 9 点",
            en: "Weekdays 9:00",
        },
        op: 4,
    },
    SimpleAction {
        label: Localized {
            zh: "每周日",
            en: "Sundays",
        },
        op: 5,
    },
    SimpleAction {
        label: Localized {
            zh: "每月",
            en: "Monthly",
        },
        op: 6,
    },
    SimpleAction {
        label: Localized {
            zh: "每年",
            en: "Yearly",
        },
        op: 7,
    },
];

const TIMESTAMP_ACTIONS: &[SimpleAction] = &[
    SimpleAction {
        label: Localized {
            zh: "现在 (毫秒)",
            en: "Now (ms)",
        },
        op: 0,
    },
    SimpleAction {
        label: Localized {
            zh: "现在 (秒)",
            en: "Now (s)",
        },
        op: 1,
    },
];

const IP_ACTIONS: &[SimpleAction] = &[SimpleAction {
    label: Localized {
        zh: "查询归属地",
        en: "Lookup Geo",
    },
    op: 0,
}];

const LOREM_ACTIONS: &[SimpleAction] = &[SimpleAction {
    label: Localized {
        zh: "重新生成",
        en: "Regenerate",
    },
    op: 0,
}];

const OPEN_IN_EDITOR_ACTIONS: &[SimpleAction] = &[SimpleAction {
    label: Localized {
        zh: "在编辑器中打开",
        en: "Open in editor",
    },
    op: 0,
}];

const COLOR_BLIND_ACTIONS: &[SimpleAction] = &[
    SimpleAction {
        label: Localized {
            zh: "在编辑器中打开",
            en: "Open in editor",
        },
        op: 0,
    },
    SimpleAction {
        label: Localized {
            zh: "导出全部变体",
            en: "Export all variants",
        },
        op: 1,
    },
];

/// Regex Lab 的右侧面板入口：快速参考与常用模板。
const REGEX_ACTIONS: &[SimpleAction] = &[
    SimpleAction {
        label: Localized {
            zh: "快速参考",
            en: "Quick reference",
        },
        op: 0,
    },
    SimpleAction {
        label: Localized {
            zh: "常用模板",
            en: "Templates",
        },
        op: 1,
    },
];

const OFFICE_ACTIONS: &[SimpleAction] = &[
    SimpleAction {
        label: Localized {
            zh: "在编辑器中打开",
            en: "Open in editor",
        },
        op: 0,
    },
    SimpleAction {
        label: Localized {
            zh: "导出为 xlsx",
            en: "Export as xlsx",
        },
        op: 1,
    },
    SimpleAction {
        label: Localized {
            zh: "导出为 docx",
            en: "Export as docx",
        },
        op: 2,
    },
    SimpleAction {
        label: Localized {
            zh: "保存回原文件",
            en: "Save in place",
        },
        op: 3,
    },
    SimpleAction {
        label: Localized {
            zh: "编辑段落",
            en: "Edit paragraphs",
        },
        op: 4,
    },
];

const MARKDOWN_ACTIONS: &[SimpleAction] = &[
    SimpleAction {
        label: Localized {
            zh: "在编辑器中打开",
            en: "Open in editor",
        },
        op: 0,
    },
    SimpleAction {
        label: Localized {
            zh: "分栏实时编辑",
            en: "Live split editor",
        },
        op: 1,
    },
    SimpleAction {
        label: Localized {
            zh: "粘贴图片资源",
            en: "Paste image asset",
        },
        op: 2,
    },
    SimpleAction {
        label: Localized {
            zh: "新建文档",
            en: "New document",
        },
        op: 3,
    },
    SimpleAction {
        label: Localized {
            zh: "打开 Markdown",
            en: "Open Markdown",
        },
        op: 4,
    },
    SimpleAction {
        label: Localized {
            zh: "保存",
            en: "Save",
        },
        op: 5,
    },
    SimpleAction {
        label: Localized {
            zh: "另存为",
            en: "Save as",
        },
        op: 6,
    },
    SimpleAction {
        label: Localized {
            zh: "关闭文档",
            en: "Close document",
        },
        op: 7,
    },
    SimpleAction {
        label: Localized {
            zh: "复制富文本",
            en: "Copy rich text",
        },
        op: 8,
    },
    SimpleAction {
        label: Localized {
            zh: "复制 HTML 源码",
            en: "Copy HTML source",
        },
        op: 9,
    },
    SimpleAction {
        label: Localized {
            zh: "导出 HTML",
            en: "Export HTML",
        },
        op: 10,
    },
    SimpleAction {
        label: Localized {
            zh: "导出 Markdown",
            en: "Export Markdown",
        },
        op: 11,
    },
    SimpleAction {
        label: Localized {
            zh: "打印",
            en: "Print",
        },
        op: 12,
    },
];

const PDF_ACTIONS: &[SimpleAction] = &[
    SimpleAction {
        label: Localized {
            zh: "在编辑器中打开",
            en: "Open in editor",
        },
        op: 0,
    },
    SimpleAction {
        label: Localized {
            zh: "导出页面图片",
            en: "Export pages as images",
        },
        op: 1,
    },
    SimpleAction {
        label: Localized {
            zh: "提取页面",
            en: "Extract pages",
        },
        op: 2,
    },
    SimpleAction {
        label: Localized {
            zh: "合并 PDF",
            en: "Merge PDFs",
        },
        op: 3,
    },
    SimpleAction {
        label: Localized {
            zh: "读取表单",
            en: "Read form",
        },
        op: 4,
    },
    SimpleAction {
        label: Localized {
            zh: "填写表单",
            en: "Fill form",
        },
        op: 5,
    },
    SimpleAction {
        label: Localized {
            zh: "添加标注",
            en: "Add annotations",
        },
        op: 6,
    },
    SimpleAction {
        label: Localized {
            zh: "写回原文件",
            en: "Save in place",
        },
        op: 7,
    },
    SimpleAction {
        label: Localized {
            zh: "导出文本",
            en: "Export text",
        },
        op: 8,
    },
];

/// 工具是否在输入或配置变化后自动执行（与 qraft 的实时预览一致）。
pub(crate) fn auto_run(tool_id: &str) -> bool {
    matches!(
        tool_id,
        "gzip_codec"
            | "html_codec"
            | "jwt_parser"
            | "certificate_decoder"
            | "public_key_decoder"
            | "basic_auth_generator"
            | "hmac_generator"
            | "aes_crypto"
            | "qrcode_tool"
            | "sql_formatter"
            | "xml_formatter"
            | "yaml_formatter"
            | "toml_formatter"
            | "regex_tester"
            | "lorem_ipsum"
            | "otp_generator"
            | "number_base_converter"
            | "timestamp_converter"
            | "color_converter"
            | "ip_parser"
            | "ipv4_subnet_calculator"
            | "json_csv_converter"
            | "json_array_table"
            | "duplicate_detector"
            | "list_comparer"
            | "xml_xsd_tester"
            | "cron_parser"
            | "markdown_editor"
            | "folder_analyzer"
            | "image_metadata"
            | "image_converter"
            | "png_compressor"
            | "color_blindness_simulator"
            | "video_to_gif"
            | "pdf_editor"
            | "office_editor"
    )
}

/// 工具是否不需要输入文本（只根据配置生成结果）。
pub(crate) fn config_only(tool_id: &str) -> bool {
    matches!(
        tool_id,
        "lorem_ipsum"
            | "basic_auth_generator"
            | "otp_generator"
            | "password_generator"
            | "uuid_generator"
            | "ulid_generator"
            | "nanoid_generator"
            | "folder_analyzer"
            | "image_metadata"
            | "image_converter"
            | "png_compressor"
            | "color_blindness_simulator"
            | "video_to_gif"
            | "pdf_editor"
            | "office_editor"
    )
}

/// 返回工具配置面板的高度（逻辑像素）；没有配置控件时为 `0`。
pub(crate) fn config_h(
    tool_id: &str,
    choices: &[usize; MAX_CHOICES],
    toggles: &[bool; MAX_TOGGLES],
    matrix: bool,
) -> f32 {
    let rows = config_rows(tool_id, choices, toggles, matrix);
    if rows == 0 {
        0.0
    } else {
        rows as f32 * SIMPLE_ROW_H + SIMPLE_PAD_Y * 2.0
    }
}

/// 返回工具的附加配置；没有时返回空配置。
pub(crate) fn extras(tool_id: &str) -> SimpleExtras {
    match tool_id {
        "gzip_codec" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &[],
                auto_run: false,
            }),
            save: Some("output.gz"),
        },
        "folder_analyzer" => SimpleExtras {
            toggles: FOLDER_TOGGLES,
            pick: Some(SimplePick {
                folder: true,
                field: 0,
                extensions: &[],
                auto_run: true,
            }),
            save: None,
        },
        "hash_calculator" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &[],
                auto_run: true,
            }),
            save: None,
        },
        "image_metadata" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &["png", "jpg", "jpeg", "gif", "bmp", "webp"],
                auto_run: true,
            }),
            save: None,
        },
        "image_converter" => SimpleExtras {
            toggles: IMAGE_TOGGLES,
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &["png", "jpg", "jpeg", "webp", "bmp", "gif", "svg"],
                auto_run: true,
            }),
            save: Some("output.png"),
        },
        "png_compressor" => SimpleExtras {
            toggles: PNG_TOGGLES,
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &["png"],
                auto_run: true,
            }),
            save: Some("compressed.png"),
        },
        "color_blindness_simulator" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &["png", "jpg", "jpeg", "webp", "bmp", "gif", "svg"],
                auto_run: true,
            }),
            save: Some("simulated.png"),
        },
        "pdf_editor" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &["pdf"],
                auto_run: true,
            }),
            save: None,
        },
        "office_editor" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &[
                    "docx", "docm", "dotx", "xlsx", "xlsm", "pptx", "pptm", "doc", "xls", "ppt",
                ],
                auto_run: true,
            }),
            save: Some("output.txt"),
        },
        "video_to_gif" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &["mp4", "webm", "mov", "mkv", "avi", "gif"],
                auto_run: true,
            }),
            save: Some("output.gif"),
        },
        "xml_xsd_tester" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &["xsd"],
                auto_run: true,
            }),
            save: None,
        },
        "password_generator" => SimpleExtras {
            toggles: PASSWORD_TOGGLES,
            pick: None,
            save: None,
        },
        "uuid_generator" => SimpleExtras {
            toggles: UUID_TOGGLES,
            pick: None,
            save: None,
        },
        "lorem_ipsum" => SimpleExtras {
            toggles: LOREM_TOGGLES,
            pick: None,
            save: None,
        },
        "otp_generator" => SimpleExtras {
            toggles: OTP_TOGGLES,
            pick: None,
            save: None,
        },
        "number_base_converter" => SimpleExtras {
            toggles: NUMBER_BASE_TOGGLES,
            pick: None,
            save: None,
        },
        "qrcode_tool" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &["png", "jpg", "jpeg", "gif", "bmp", "webp"],
                auto_run: true,
            }),
            save: Some("qrcode.svg"),
        },
        "markdown_editor" => SimpleExtras {
            toggles: &[],
            pick: None,
            save: Some("output.html"),
        },
        "json_minifier" => SimpleExtras {
            toggles: TEXT_TOGGLES,
            pick: None,
            save: None,
        },
        "sql_formatter" => SimpleExtras {
            toggles: SQL_TOGGLES,
            pick: None,
            save: None,
        },
        "xml_formatter" => SimpleExtras {
            toggles: XML_TOGGLES,
            pick: None,
            save: Some("output.xml"),
        },
        "yaml_formatter" => SimpleExtras {
            toggles: YAML_TOGGLES,
            pick: None,
            save: Some("output.yaml"),
        },
        "toml_formatter" => SimpleExtras {
            toggles: TOML_TOGGLES,
            pick: None,
            save: Some("output.toml"),
        },
        "regex_tester" => SimpleExtras {
            toggles: REGEX_TOGGLES,
            pick: None,
            save: None,
        },
        "json_csv_converter" => SimpleExtras {
            toggles: JSON_CSV_TOGGLES,
            pick: None,
            save: Some("output.csv"),
        },
        "duplicate_detector" => SimpleExtras {
            toggles: DUPLICATE_TOGGLES,
            pick: None,
            save: Some("duplicates.tsv"),
        },
        "json_array_table" => SimpleExtras {
            toggles: JSON_TABLE_TOGGLES,
            pick: None,
            save: Some("table.csv"),
        },
        "cron_parser" => SimpleExtras {
            toggles: CRON_TOGGLES,
            pick: None,
            save: None,
        },
        "list_comparer" => SimpleExtras {
            toggles: LIST_COMPARE_TOGGLES,
            pick: None,
            save: None,
        },
        _ => NO_EXTRAS,
    }
}

/// 通用工具页的当前状态。
#[derive(Debug, Clone, Default)]
pub(crate) struct SimpleToolState {
    /// 当前显示的工具标识。
    pub tool: Option<&'static str>,
    /// 分段选项的选中下标。
    pub choices: [usize; MAX_CHOICES],
    /// 单行文本输入。
    pub fields: [TextField; MAX_FIELDS],
    /// 开关状态。
    pub toggles: [bool; MAX_TOGGLES],
    /// 当前选中的按钮动作（`None` 时由工具决定默认动作）。
    pub action: Option<usize>,
}

impl SimpleToolState {
    /// 重置指定工具的选项为默认值。
    fn reset(&mut self, tool: &'static str) {
        self.tool = Some(tool);
        self.choices = [0; MAX_CHOICES];
        self.fields = std::array::from_fn(|_| TextField::default());
        self.toggles = [false; MAX_TOGGLES];
        self.action = None;
        if let Some(spec) = spec(tool) {
            for (index, option) in spec.options.iter().take(MAX_CHOICES).enumerate() {
                self.choices[index] = option.default;
            }
            for (index, field) in spec.fields.iter().take(MAX_FIELDS).enumerate() {
                if matches!(
                    (tool, index),
                    ("aes_crypto", 0) | ("basic_auth_generator", 1) | ("hmac_generator", 0)
                ) {
                    self.fields[index] = TextField::masked();
                }
                self.fields[index].set_text(field.default);
            }
        }
        for (index, toggle) in extras(tool).toggles.iter().take(MAX_TOGGLES).enumerate() {
            self.toggles[index] = toggle.default;
        }
    }
}

/// 文件类工具（PDF / Office）是否使用多文档标签。
pub(crate) fn uses_file_tabs(tool_id: &str) -> bool {
    matches!(tool_id, "pdf_editor" | "office_editor")
}

/// 文件类工具的一个标签页：路径、该文档的配置字段与最近一次输出。
#[derive(Debug, Clone)]
pub(crate) struct SimpleFileTab {
    /// 文件的规范显示路径。
    pub path: String,
    /// 打开该文档时的配置字段快照。
    pub fields: [TextField; MAX_FIELDS],
    /// 该文档最近一次输出文本。
    pub output: String,
    /// Word 文档是否处于「编辑段落」模式（每行一个真实段落）。
    pub paragraph_mode: bool,
    /// 是否有未保存的表单 / 标注修改（PDF 关闭前确认）。
    pub dirty: bool,
}

/// 文件类工具的多文档工作区。
#[derive(Debug, Clone, Default)]
pub(crate) struct SimpleFileTabs {
    /// 打开的文档，按打开顺序排列。
    pub tabs: Vec<SimpleFileTab>,
    /// 当前激活标签的下标。
    pub active: usize,
}

/// 文件路径比较：分隔符与大小写不敏感（Windows 同一文件可能两种写法）。
fn same_file_path(left: &str, right: &str) -> bool {
    left.replace('/', "\\").to_lowercase() == right.replace('/', "\\").to_lowercase()
}

/// 返回工具的配置；未接入通用页或不需要选项时返回 `None`。
pub(crate) fn spec(tool_id: &str) -> Option<&'static SimpleSpec> {
    match tool_id {
        "gzip_codec" => Some(&GZIP),
        "html_codec" => Some(&HTML),
        "jwt_parser" => Some(&JWT),
        "basic_auth_generator" => Some(&BASIC_AUTH),
        "hash_calculator" => Some(&HASH),
        "hmac_generator" => Some(&HMAC),
        "certificate_decoder" => Some(&PLAIN),
        "public_key_decoder" => Some(&PLAIN),
        "aes_crypto" => Some(&AES),
        "otp_generator" => Some(&OTP),
        "json_minifier" => Some(&TEXT),
        "sql_formatter" => Some(&SQL),
        "xml_formatter" => Some(&XML),
        "yaml_formatter" => Some(&YAML),
        "toml_formatter" => Some(&TOML),
        "regex_tester" => Some(&REGEX),
        "lorem_ipsum" => Some(&LOREM),
        "password_generator" => Some(&PASSWORD),
        "uuid_generator" => Some(&UUID),
        "ulid_generator" => Some(&ULID),
        "nanoid_generator" => Some(&NANOID),
        "number_base_converter" => Some(&NUMBER_BASE),
        "timestamp_converter" => Some(&TIMESTAMP),
        "color_converter" => Some(&COLOR),
        "ip_parser" => Some(&PLAIN),
        "ipv4_subnet_calculator" => Some(&IPV4_SUBNET),
        "json_csv_converter" => Some(&JSON_CSV),
        "json_array_table" => Some(&JSON_TABLE),
        "duplicate_detector" => Some(&DUPLICATE),
        "qrcode_tool" => Some(&QRCODE),
        "cron_parser" => Some(&CRON),
        "folder_analyzer" => Some(&FOLDER),
        "image_metadata" => Some(&PATH),
        "markdown_editor" => Some(&MARKDOWN),
        "list_comparer" => Some(&LIST_COMPARE),
        "image_converter" => Some(&IMAGE),
        "png_compressor" => Some(&PNG),
        "color_blindness_simulator" => Some(&COLOR_BLIND),
        "pdf_editor" => Some(&PDF),
        "office_editor" => Some(&OFFICE),
        "xml_xsd_tester" => Some(&XSD),
        "video_to_gif" => Some(&VIDEO),
        _ => None,
    }
}

const PLAIN: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[],
};

const VIDEO: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "视频 / GIF 路径",
                en: "Video / GIF path",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "输出宽度",
                en: "Output width",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "FPS (可选)",
                en: "FPS (optional)",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "开始 (秒)",
                en: "Start (s)",
            },
            default: "0",
        },
        SimpleField {
            label: Localized {
                zh: "结束 (秒，可选)",
                en: "End (s, optional)",
            },
            default: "3",
        },
    ],
};

const PDF: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "PNG",
                en: "PNG",
            },
            Localized {
                zh: "JPEG",
                en: "JPEG",
            },
        ],
        default: 0,
    }],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "PDF 文件路径",
                en: "PDF file path",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "页面范围 (如 1-3,5 空=全部)",
                en: "Page range (e.g. 1-3,5, empty = all)",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "输出倍率 (0.25-4)",
                en: "Output scale (0.25-4)",
            },
            default: "1",
        },
        SimpleField {
            label: Localized {
                zh: "输出文件 (可选)",
                en: "Output file (optional)",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "表单值 JSON (域名→值)",
                en: "Form values JSON (field → value)",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "标注 JSON 数组",
                en: "Annotations JSON array",
            },
            default: "",
        },
    ],
};

const OFFICE: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "Office 文件路径",
                en: "Office file path",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "输出文件 (可选)",
                en: "Output file (optional)",
            },
            default: "",
        },
    ],
};

const XSD: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[SimpleField {
        label: Localized {
            zh: "XSD 文件路径",
            en: "XSD file path",
        },
        default: "",
    }],
};

const PATH: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[SimpleField {
        label: Localized {
            zh: "文件或文件夹路径",
            en: "File or folder path",
        },
        default: "",
    }],
};

const FOLDER: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "扫描",
                en: "Scan",
            },
            Localized {
                zh: "搜索",
                en: "Search",
            },
            Localized {
                zh: "文件检查",
                en: "File inspect",
            },
        ],
        default: 0,
    }],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "文件 / 文件夹路径",
                en: "File / folder path",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "搜索模式 / 关键词",
                en: "Search pattern / keyword",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "扩展名过滤 (txt,rs)",
                en: "Extensions (txt,rs)",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "匹配上限",
                en: "Match limit",
            },
            default: "5000",
        },
    ],
};

const FOLDER_TOGGLES: &[SimpleToggle] = &[
    SimpleToggle {
        label: Localized {
            zh: "包含隐藏文件",
            en: "Include hidden",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "正则模式",
            en: "Regex",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "忽略大小写",
            en: "Case insensitive",
        },
        default: false,
    },
];

const GZIP: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "压缩",
                en: "Compress",
            },
            Localized {
                zh: "解压",
                en: "Decompress",
            },
        ],
        default: 0,
    }],
    fields: &[],
};

const HTML: SimpleSpec = SimpleSpec {
    options: &[
        SimpleOption {
            labels: &[
                Localized {
                    zh: "编码",
                    en: "Encode",
                },
                Localized {
                    zh: "解码",
                    en: "Decode",
                },
            ],
            default: 0,
        },
        SimpleOption {
            labels: &[
                Localized {
                    zh: "最小转义",
                    en: "Minimal",
                },
                Localized {
                    zh: "非 ASCII",
                    en: "Non-ASCII",
                },
                Localized {
                    zh: "全部",
                    en: "All",
                },
            ],
            default: 0,
        },
    ],
    fields: &[],
};

const JWT: SimpleSpec = SimpleSpec {
    options: &[
        SimpleOption {
            labels: &[
                Localized {
                    zh: "解码",
                    en: "Decode",
                },
                Localized {
                    zh: "编码",
                    en: "Encode",
                },
            ],
            default: 0,
        },
        SimpleOption {
            labels: &[
                Localized {
                    zh: "HS256",
                    en: "HS256",
                },
                Localized {
                    zh: "HS384",
                    en: "HS384",
                },
                Localized {
                    zh: "HS512",
                    en: "HS512",
                },
            ],
            default: 0,
        },
    ],
    fields: &[SimpleField {
        label: Localized {
            zh: "密钥",
            en: "Secret",
        },
        default: "",
    }],
};

const BASIC_AUTH: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "编码",
                en: "Encode",
            },
            Localized {
                zh: "解码",
                en: "Decode",
            },
        ],
        default: 0,
    }],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "用户名",
                en: "Username",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "密码",
                en: "Password",
            },
            default: "",
        },
    ],
};

const HASH: SimpleSpec = SimpleSpec {
    options: &[
        SimpleOption {
            labels: &[
                Localized {
                    zh: "MD5",
                    en: "MD5",
                },
                Localized {
                    zh: "SHA-1",
                    en: "SHA-1",
                },
                Localized {
                    zh: "SHA-256",
                    en: "SHA-256",
                },
                Localized {
                    zh: "SHA-512",
                    en: "SHA-512",
                },
                Localized {
                    zh: "BLAKE3",
                    en: "BLAKE3",
                },
            ],
            default: 2,
        },
        SimpleOption {
            labels: &[
                Localized {
                    zh: "文本",
                    en: "Text",
                },
                Localized {
                    zh: "文件",
                    en: "File",
                },
            ],
            default: 0,
        },
    ],
    fields: &[SimpleField {
        label: Localized {
            zh: "文件路径",
            en: "File path",
        },
        default: "",
    }],
};

const HMAC: SimpleSpec = SimpleSpec {
    options: &[
        SimpleOption {
            labels: &[
                Localized {
                    zh: "SHA-1",
                    en: "SHA-1",
                },
                Localized {
                    zh: "SHA-224",
                    en: "SHA-224",
                },
                Localized {
                    zh: "SHA-256",
                    en: "SHA-256",
                },
                Localized {
                    zh: "SHA-384",
                    en: "SHA-384",
                },
                Localized {
                    zh: "SHA-512",
                    en: "SHA-512",
                },
            ],
            default: 2,
        },
        SimpleOption {
            labels: &[
                Localized {
                    zh: "hex",
                    en: "hex",
                },
                Localized {
                    zh: "base64",
                    en: "base64",
                },
                Localized {
                    zh: "base64url",
                    en: "base64url",
                },
            ],
            default: 0,
        },
    ],
    fields: &[SimpleField {
        label: Localized {
            zh: "Secret Key",
            en: "Secret Key",
        },
        default: "",
    }],
};

const AES: SimpleSpec = SimpleSpec {
    options: &[
        SimpleOption {
            labels: &[
                Localized {
                    zh: "加密",
                    en: "Encrypt",
                },
                Localized {
                    zh: "解密",
                    en: "Decrypt",
                },
            ],
            default: 0,
        },
        SimpleOption {
            labels: &[
                Localized {
                    zh: "口令",
                    en: "Passphrase",
                },
                Localized {
                    zh: "原始密钥",
                    en: "Raw Key",
                },
            ],
            default: 0,
        },
    ],
    fields: &[SimpleField {
        label: Localized {
            zh: "口令 / 密钥",
            en: "Passphrase / Key",
        },
        default: "",
    }],
};

const OTP: SimpleSpec = SimpleSpec {
    options: &[
        SimpleOption {
            labels: &[
                Localized {
                    zh: "TOTP",
                    en: "TOTP",
                },
                Localized {
                    zh: "HOTP",
                    en: "HOTP",
                },
            ],
            default: 0,
        },
        SimpleOption {
            labels: &[
                Localized {
                    zh: "6 位",
                    en: "6 digits",
                },
                Localized {
                    zh: "7 位",
                    en: "7 digits",
                },
                Localized {
                    zh: "8 位",
                    en: "8 digits",
                },
            ],
            default: 0,
        },
    ],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "Base32 密钥",
                en: "Base32 secret",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "HOTP 计数器",
                en: "HOTP counter",
            },
            default: "0",
        },
        SimpleField {
            label: Localized {
                zh: "校验口令",
                en: "Verify code",
            },
            default: "",
        },
    ],
};

const TEXT_ACTIONS: &[SimpleAction] = &[
    SimpleAction {
        label: Localized {
            zh: "转义",
            en: "Escape",
        },
        op: 0,
    },
    SimpleAction {
        label: Localized {
            zh: "去转义",
            en: "Unescape",
        },
        op: 1,
    },
    SimpleAction {
        label: Localized {
            zh: "去空白",
            en: "Strip whitespace",
        },
        op: 2,
    },
    SimpleAction {
        label: Localized {
            zh: "URL 编码",
            en: "URL encode",
        },
        op: 3,
    },
    SimpleAction {
        label: Localized {
            zh: "整链编码",
            en: "URL encode URI",
        },
        op: 4,
    },
    SimpleAction {
        label: Localized {
            zh: "URL 解码",
            en: "URL decode",
        },
        op: 5,
    },
    SimpleAction {
        label: Localized {
            zh: "Unicode→中文",
            en: "Unicode → Chinese",
        },
        op: 6,
    },
    SimpleAction {
        label: Localized {
            zh: "中文→Unicode",
            en: "Chinese → Unicode",
        },
        op: 7,
    },
    SimpleAction {
        label: Localized {
            zh: "标点→英文",
            en: "CN symbols → ASCII",
        },
        op: 8,
    },
    SimpleAction {
        label: Localized {
            zh: "大写",
            en: "UPPER",
        },
        op: 9,
    },
    SimpleAction {
        label: Localized {
            zh: "小写",
            en: "lower",
        },
        op: 10,
    },
    SimpleAction {
        label: Localized {
            zh: "句首大写",
            en: "Capitalize sentences",
        },
        op: 11,
    },
    SimpleAction {
        label: Localized {
            zh: "词首大写",
            en: "Capitalize words",
        },
        op: 12,
    },
    SimpleAction {
        label: Localized {
            zh: "反转文本",
            en: "Reverse text",
        },
        op: 13,
    },
    SimpleAction {
        label: Localized {
            zh: "行去重",
            en: "Unique lines",
        },
        op: 14,
    },
    SimpleAction {
        label: Localized {
            zh: "行排序",
            en: "Sort lines",
        },
        op: 15,
    },
    SimpleAction {
        label: Localized {
            zh: "camelCase",
            en: "camelCase",
        },
        op: 16,
    },
    SimpleAction {
        label: Localized {
            zh: "PascalCase",
            en: "PascalCase",
        },
        op: 17,
    },
    SimpleAction {
        label: Localized {
            zh: "snake_case",
            en: "snake_case",
        },
        op: 18,
    },
    SimpleAction {
        label: Localized {
            zh: "kebab-case",
            en: "kebab-case",
        },
        op: 19,
    },
    SimpleAction {
        label: Localized {
            zh: "CONSTANT_CASE",
            en: "CONSTANT_CASE",
        },
        op: 20,
    },
    SimpleAction {
        label: Localized {
            zh: "去行空白",
            en: "Trim lines",
        },
        op: 21,
    },
    SimpleAction {
        label: Localized {
            zh: "删空行",
            en: "Remove empty lines",
        },
        op: 22,
    },
    SimpleAction {
        label: Localized {
            zh: "删换行",
            en: "Remove line breaks",
        },
        op: 23,
    },
    SimpleAction {
        label: Localized {
            zh: "LF→CRLF",
            en: "LF → CRLF",
        },
        op: 24,
    },
    SimpleAction {
        label: Localized {
            zh: "CRLF→LF",
            en: "CRLF → LF",
        },
        op: 25,
    },
    SimpleAction {
        label: Localized {
            zh: "行降序",
            en: "Sort lines desc",
        },
        op: 26,
    },
    SimpleAction {
        label: Localized {
            zh: "自然排序",
            en: "Natural sort",
        },
        op: 27,
    },
    SimpleAction {
        label: Localized {
            zh: "反转行序",
            en: "Reverse lines",
        },
        op: 28,
    },
    SimpleAction {
        label: Localized {
            zh: "行洗牌",
            en: "Shuffle lines",
        },
        op: 29,
    },
    SimpleAction {
        label: Localized {
            zh: "大小写互换",
            en: "Swap case",
        },
        op: 30,
    },
    SimpleAction {
        label: Localized {
            zh: "全角→半角",
            en: "Fullwidth → ASCII",
        },
        op: 31,
    },
    SimpleAction {
        label: Localized {
            zh: "相邻去重",
            en: "Remove adjacent duplicates",
        },
        op: 32,
    },
    SimpleAction {
        label: Localized {
            zh: "查找替换",
            en: "Find & replace",
        },
        op: 100,
    },
    SimpleAction {
        label: Localized {
            zh: "提取 URL",
            en: "Extract URLs",
        },
        op: 101,
    },
    SimpleAction {
        label: Localized {
            zh: "提取邮箱",
            en: "Extract emails",
        },
        op: 102,
    },
    SimpleAction {
        label: Localized {
            zh: "提取 IP",
            en: "Extract IPs",
        },
        op: 103,
    },
    SimpleAction {
        label: Localized {
            zh: "提取日期",
            en: "Extract dates",
        },
        op: 104,
    },
    SimpleAction {
        label: Localized {
            zh: "提取引号内容",
            en: "Extract quoted",
        },
        op: 105,
    },
    SimpleAction {
        label: Localized {
            zh: "词频统计",
            en: "Word frequency",
        },
        op: 106,
    },
    SimpleAction {
        label: Localized {
            zh: "删除包含行",
            en: "Remove lines containing",
        },
        op: 107,
    },
    SimpleAction {
        label: Localized {
            zh: "添加前缀",
            en: "Add prefix",
        },
        op: 108,
    },
    SimpleAction {
        label: Localized {
            zh: "添加行号",
            en: "Number lines",
        },
        op: 109,
    },
    SimpleAction {
        label: Localized {
            zh: "输出→输入",
            en: "Use output as input",
        },
        op: 110,
    },
];

const TEXT: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "查找 / 模式",
                en: "Find / pattern",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "替换为",
                en: "Replacement",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "关键字",
                en: "Keyword",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "行前缀",
                en: "Prefix",
            },
            default: "",
        },
    ],
};

const SQL: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "关键字大写",
                en: "UPPER",
            },
            Localized {
                zh: "关键字小写",
                en: "lower",
            },
            Localized {
                zh: "保留大小写",
                en: "Preserve",
            },
        ],
        default: 0,
    }],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "方言 (sql/mysql/postgresql/...)",
                en: "Dialect (sql/mysql/postgresql/...)",
            },
            default: "sql",
        },
        SimpleField {
            label: Localized {
                zh: "缩进 (2/4/tab)",
                en: "Indent (2/4/tab)",
            },
            default: "2",
        },
    ],
};

const XML: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "2 空格",
                en: "2 spaces",
            },
            Localized {
                zh: "4 空格",
                en: "4 spaces",
            },
            Localized {
                zh: "Tab",
                en: "Tab",
            },
            Localized {
                zh: "精简",
                en: "Minify",
            },
        ],
        default: 0,
    }],
    fields: &[],
};

const YAML: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "2 空格",
                en: "2 spaces",
            },
            Localized {
                zh: "4 空格",
                en: "4 spaces",
            },
            Localized {
                zh: "精简",
                en: "Minify",
            },
        ],
        default: 0,
    }],
    fields: &[],
};

const TOML: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "2 空格",
                en: "2 spaces",
            },
            Localized {
                zh: "4 空格",
                en: "4 spaces",
            },
        ],
        default: 0,
    }],
    fields: &[],
};

const XML_TOGGLES: &[SimpleToggle] = &[SimpleToggle {
    label: Localized {
        zh: "属性换行",
        en: "Attributes on new lines",
    },
    default: false,
}];
const YAML_TOGGLES: &[SimpleToggle] = &[SimpleToggle {
    label: Localized {
        zh: "键排序",
        en: "Sort keys",
    },
    default: false,
}];
const TOML_TOGGLES: &[SimpleToggle] = &[
    SimpleToggle {
        label: Localized {
            zh: "表项对齐",
            en: "Align entries",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "键重排",
            en: "Reorder keys",
        },
        default: false,
    },
];
const SQL_TOGGLES: &[SimpleToggle] = &[SimpleToggle {
    label: Localized {
        zh: "压缩为单行",
        en: "Minify",
    },
    default: false,
}];

/// SQL 方言下拉选项的本地化名称，顺序与 `SQL_DIALECTS` 一致。
pub(crate) const SQL_DIALECT_LABELS: [Localized; 12] = [
    Localized {
        zh: "标准 SQL",
        en: "Standard SQL",
    },
    Localized {
        zh: "MySQL",
        en: "MySQL",
    },
    Localized {
        zh: "PostgreSQL",
        en: "PostgreSQL",
    },
    Localized {
        zh: "SQLite",
        en: "SQLite",
    },
    Localized {
        zh: "MariaDB",
        en: "MariaDB",
    },
    Localized {
        zh: "SQL Server (T-SQL)",
        en: "SQL Server (T-SQL)",
    },
    Localized {
        zh: "Oracle PL/SQL",
        en: "Oracle PL/SQL",
    },
    Localized {
        zh: "BigQuery",
        en: "BigQuery",
    },
    Localized {
        zh: "IBM DB2",
        en: "IBM DB2",
    },
    Localized {
        zh: "Apache Hive",
        en: "Apache Hive",
    },
    Localized {
        zh: "SingleStoreDB",
        en: "SingleStoreDB",
    },
    Localized {
        zh: "Trino / Presto",
        en: "Trino / Presto",
    },
];

/// SQL 缩进下拉选项的取值（写入配置字段）。
pub(crate) const SQL_INDENT_VALUES: [&str; 3] = ["2", "4", "tab"];

/// SQL 缩进下拉选项的本地化名称。
pub(crate) const SQL_INDENT_LABELS: [Localized; 3] = [
    Localized {
        zh: "2 空格",
        en: "2 spaces",
    },
    Localized {
        zh: "4 空格",
        en: "4 spaces",
    },
    Localized {
        zh: "Tab",
        en: "Tab",
    },
];
const TEXT_TOGGLES: &[SimpleToggle] = &[
    SimpleToggle {
        label: Localized {
            zh: "正则模式",
            en: "Regex",
        },
        default: true,
    },
    SimpleToggle {
        label: Localized {
            zh: "区分大小写",
            en: "Case sensitive",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "附加统计",
            en: "Append stats",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "进阶",
            en: "More",
        },
        default: false,
    },
];

const MARKDOWN: SimpleSpec = SimpleSpec {
    options: &[
        SimpleOption {
            labels: &[
                Localized {
                    zh: "HTML 片段",
                    en: "HTML fragment",
                },
                Localized {
                    zh: "独立 HTML",
                    en: "Standalone HTML",
                },
            ],
            default: 0,
        },
        SimpleOption {
            labels: &[
                Localized {
                    zh: "浅色",
                    en: "Light",
                },
                Localized {
                    zh: "深色",
                    en: "Dark",
                },
                Localized {
                    zh: "GitHub",
                    en: "GitHub",
                },
                Localized {
                    zh: "羊皮纸",
                    en: "Sepia",
                },
                Localized {
                    zh: "Nord",
                    en: "Nord",
                },
                Localized {
                    zh: "高对比",
                    en: "Contrast",
                },
            ],
            default: 0,
        },
    ],
    fields: &[],
};

const REGEX_TOGGLES: &[SimpleToggle] = &[
    SimpleToggle {
        label: Localized {
            zh: "忽略大小写 (i)",
            en: "Ignore case (i)",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "多行 (m)",
            en: "Multiline (m)",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "点匹配换行 (s)",
            en: "Dot matches newline (s)",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "忽略空白 (x)",
            en: "Ignore whitespace (x)",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "交换贪婪 (U)",
            en: "Swap greed (U)",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "CRLF 模式 (R)",
            en: "CRLF mode (R)",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "Unicode (u)",
            en: "Unicode (u)",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "粘滞匹配 (y)",
            en: "Sticky (y)",
        },
        default: false,
    },
];

/// 把标志开关拼成 qraft 风格的 flags 字符串（全局搜索恒开）。
pub(crate) fn regex_flags(toggles: &[bool; MAX_TOGGLES]) -> String {
    let mut flags = String::from("g");
    for (index, flag) in ['i', 'm', 's', 'x', 'U', 'R', 'u', 'y'].iter().enumerate() {
        if toggles[index] {
            flags.push(*flag);
        }
    }
    flags
}

impl App {
    /// 返回正则工具当前模式对应的 qraft 会话模式名。
    fn regex_mode_name(&self) -> &'static str {
        let choices = self.toolkit.simple.choices;
        if choices[1] == 4 {
            "tests"
        } else if choices[1] != 0 {
            "tools"
        } else if choices[0] == 1 {
            "substitution"
        } else {
            "match"
        }
    }

    /// 把正则工具当前状态写入会话槽，有变化时安排偏好写回。
    pub(crate) fn regex_sync_session(&mut self) {
        let test_text = self
            .toolkit
            .generic
            .input
            .and_then(|id| self.doc_text(id))
            .unwrap_or_default();
        let pattern = self.toolkit.simple.fields[0].text().to_owned();
        let substitution = self.toolkit.simple.fields[1].text().to_owned();
        let cases_text = self.toolkit.simple.fields[2].text().trim();
        let cases = serde_json::from_str::<serde_json::Value>(cases_text)
            .ok()
            .filter(serde_json::Value::is_array)
            .unwrap_or_else(|| serde_json::Value::Array(Vec::new()));
        let session = winc_toolkit::prefs::RegexSession {
            pattern,
            flags: regex_flags(&self.toolkit.simple.toggles),
            test_text,
            substitution,
            mode: self.regex_mode_name().to_owned(),
            cases,
        };
        if self.toolkit.regex_session != session {
            self.toolkit.regex_session = session;
            prefs::schedule_save(self);
        }
    }

    /// 把保存的正则会话写回通用工具状态与输入文档初始文本。
    fn regex_apply_saved_session(&mut self) {
        let session = self.toolkit.regex_session.clone();
        self.toolkit.simple.fields[0].set_text(&session.pattern);
        self.toolkit.simple.fields[1].set_text(&session.substitution);
        let cases_text = if session
            .cases
            .as_array()
            .is_some_and(|items| !items.is_empty())
        {
            serde_json::to_string(&session.cases).unwrap_or_default()
        } else {
            String::new()
        };
        self.toolkit.simple.fields[2].set_text(&cases_text);
        self.toolkit.simple.toggles = [false; MAX_TOGGLES];
        for (index, flag) in ['i', 'm', 's', 'x', 'U', 'R', 'u', 'y'].iter().enumerate() {
            self.toolkit.simple.toggles[index] = session.flags.contains(*flag);
        }
        match session.mode.as_str() {
            "substitution" => {
                self.toolkit.simple.choices[0] = 1;
                self.toolkit.simple.choices[1] = 0;
            }
            "tests" => {
                self.toolkit.simple.choices[0] = 0;
                self.toolkit.simple.choices[1] = 4;
            }
            "tools" => {
                self.toolkit.simple.choices[0] = 0;
                self.toolkit.simple.choices[1] = 1;
            }
            _ => {
                self.toolkit.simple.choices[0] = 0;
                self.toolkit.simple.choices[1] = 0;
            }
        }
        self.toolkit.simple.tool = Some("regex_tester");
        self.toolkit.generic.saved_input = session.test_text;
    }

    /// 返回当前正则工具输入文档的匹配区间；表达式、标志或文本变化时重算。
    pub(crate) fn toolkit_regex_highlights(&mut self, doc_id: DocumentId) -> Vec<Selection> {
        let active = self.toolkit_page() == Some(ToolId::Generic("regex_tester"))
            && self.toolkit.generic.input == Some(doc_id);
        if !active {
            self.toolkit.regex_highlight_key = None;
            self.toolkit.regex_highlight_marks.clear();
            return Vec::new();
        }
        let Some(index) = self.editor.index_of(doc_id) else {
            return Vec::new();
        };
        let revision = self.editor.documents[index].revision;
        let pattern = self.toolkit.simple.fields[0].text().to_owned();
        let flags = regex_flags(&self.toolkit.simple.toggles);
        let key = (doc_id, revision, pattern.clone(), flags.clone());
        if self.toolkit.regex_highlight_key.as_ref() == Some(&key) {
            return self.toolkit.regex_highlight_marks.clone();
        }
        self.toolkit.regex_highlight_key = Some(key);
        self.toolkit.regex_highlight_marks.clear();
        if pattern.is_empty() {
            return Vec::new();
        }
        let Some(text) = self.doc_text(doc_id) else {
            return Vec::new();
        };
        let live =
            winc_toolkit::regex_lab::regex_live_inner(&winc_toolkit::regex_lab::RegexLiveInput {
                pattern,
                flags,
                test_text: text,
                substitution: String::new(),
            });
        if live.ok {
            self.toolkit.regex_highlight_marks = live
                .matches
                .iter()
                .filter(|found| found.range.1 > found.range.0)
                .map(|found| Selection::new(found.range.0, found.range.1))
                .collect();
        }
        self.toolkit.regex_highlight_marks.clone()
    }
}

const REGEX: SimpleSpec = SimpleSpec {
    options: &[
        SimpleOption {
            labels: &[
                Localized {
                    zh: "匹配信息",
                    en: "Match info",
                },
                Localized {
                    zh: "替换结果",
                    en: "Substitution",
                },
            ],
            default: 0,
        },
        SimpleOption {
            labels: &[
                Localized {
                    zh: "结果",
                    en: "Result",
                },
                Localized {
                    zh: "解释",
                    en: "Explanation",
                },
                Localized {
                    zh: "调试",
                    en: "Debugger",
                },
                Localized {
                    zh: "代码生成",
                    en: "Code generator",
                },
                Localized {
                    zh: "单元测试",
                    en: "Unit tests",
                },
            ],
            default: 0,
        },
        SimpleOption {
            labels: &[
                Localized {
                    zh: "Rust",
                    en: "Rust",
                },
                Localized {
                    zh: "JavaScript",
                    en: "JavaScript",
                },
                Localized {
                    zh: "Python",
                    en: "Python",
                },
                Localized {
                    zh: "Java",
                    en: "Java",
                },
                Localized { zh: "C#", en: "C#" },
                Localized { zh: "Go", en: "Go" },
            ],
            default: 0,
        },
    ],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "正则表达式",
                en: "Pattern",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "替换模板",
                en: "Replacement",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "测试用例 JSON",
                en: "Test cases JSON",
            },
            default: "",
        },
    ],
};

const LOREM_TOGGLES: &[SimpleToggle] = &[SimpleToggle {
    label: Localized {
        zh: "以 Lorem ipsum 开头",
        en: "Start with Lorem ipsum",
    },
    default: true,
}];

const PASSWORD_TOGGLES: &[SimpleToggle] = &[
    SimpleToggle {
        label: Localized {
            zh: "小写字母",
            en: "Lowercase",
        },
        default: true,
    },
    SimpleToggle {
        label: Localized {
            zh: "大写字母",
            en: "Uppercase",
        },
        default: true,
    },
    SimpleToggle {
        label: Localized {
            zh: "数字",
            en: "Digits",
        },
        default: true,
    },
    SimpleToggle {
        label: Localized {
            zh: "特殊字符",
            en: "Symbols",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "排除易混淆字符",
            en: "Exclude ambiguous",
        },
        default: false,
    },
];

const UUID_TOGGLES: &[SimpleToggle] = &[
    SimpleToggle {
        label: Localized {
            zh: "大写",
            en: "Uppercase",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "连字符",
            en: "Hyphens",
        },
        default: true,
    },
];

const OTP_TOGGLES: &[SimpleToggle] = &[SimpleToggle {
    label: Localized {
        zh: "校验口令",
        en: "Verify code",
    },
    default: false,
}];

const NUMBER_BASE_TOGGLES: &[SimpleToggle] = &[SimpleToggle {
    label: Localized {
        zh: "分组显示",
        en: "Group digits",
    },
    default: true,
}];

const LOREM: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "单词",
                en: "Words",
            },
            Localized {
                zh: "句子",
                en: "Sentences",
            },
            Localized {
                zh: "段落",
                en: "Paragraphs",
            },
        ],
        default: 2,
    }],
    fields: &[SimpleField {
        label: Localized {
            zh: "数量",
            en: "Count",
        },
        default: "3",
    }],
};

const PASSWORD: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "长度",
                en: "Length",
            },
            default: "16",
        },
        SimpleField {
            label: Localized {
                zh: "生成数量",
                en: "Count",
            },
            default: "5",
        },
    ],
};

const UUID: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized { zh: "v4", en: "v4" },
            Localized { zh: "v7", en: "v7" },
        ],
        default: 0,
    }],
    fields: &[SimpleField {
        label: Localized {
            zh: "数量",
            en: "Count",
        },
        default: "1",
    }],
};

const ULID: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[SimpleField {
        label: Localized {
            zh: "数量",
            en: "Count",
        },
        default: "5",
    }],
};

const NANOID: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "生成数量",
                en: "Count",
            },
            default: "5",
        },
        SimpleField {
            label: Localized {
                zh: "长度",
                en: "Size",
            },
            default: "21",
        },
        SimpleField {
            label: Localized {
                zh: "字母表",
                en: "Alphabet",
            },
            default: winc_toolkit::generator_tools::NANO_DEFAULT_ALPHABET,
        },
    ],
};

const NUMBER_BASE: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "输入进制 (2-36)",
                en: "Input base (2-36)",
            },
            default: "10",
        },
        SimpleField {
            label: Localized {
                zh: "位宽 (0/8/16/32/64)",
                en: "Bit width (0/8/16/32/64)",
            },
            default: "0",
        },
    ],
};

const TIMESTAMP: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[SimpleField {
        label: Localized {
            zh: "时区 (local/UTC/IANA)",
            en: "Timezone (local/UTC/IANA)",
        },
        default: "local",
    }],
};

const JSON_CSV_TOGGLES: &[SimpleToggle] = &[
    SimpleToggle {
        label: Localized {
            zh: "CSV 含表头",
            en: "CSV has header",
        },
        default: true,
    },
    SimpleToggle {
        label: Localized {
            zh: "类型推断",
            en: "Infer types",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "深层展平",
            en: "Deep flatten",
        },
        default: false,
    },
];

const JSON_CSV: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "JSON→CSV",
                en: "JSON → CSV",
            },
            Localized {
                zh: "CSV→JSON",
                en: "CSV → JSON",
            },
        ],
        default: 0,
    }],
    fields: &[SimpleField {
        label: Localized {
            zh: "分隔符 ( , ; Tab | )",
            en: "Delimiter ( , ; Tab | )",
        },
        default: ",",
    }],
};

const DUPLICATE_ACTIONS: &[SimpleAction] = &[
    SimpleAction {
        label: Localized {
            zh: "统计表格",
            en: "Count table",
        },
        op: 0,
    },
    SimpleAction {
        label: Localized {
            zh: "去重",
            en: "Deduplicate",
        },
        op: 1,
    },
];

const DUPLICATE_TOGGLES: &[SimpleToggle] = &[SimpleToggle {
    label: Localized {
        zh: "包含唯一行",
        en: "Include unique rows",
    },
    default: true,
}];

const DUPLICATE: SimpleSpec = SimpleSpec {
    options: &[
        SimpleOption {
            labels: &[
                Localized {
                    zh: "按行",
                    en: "Line",
                },
                Localized {
                    zh: "子串",
                    en: "Substring",
                },
            ],
            default: 0,
        },
        SimpleOption {
            labels: &[
                Localized {
                    zh: "保留首个",
                    en: "Keep first",
                },
                Localized {
                    zh: "保留末尾",
                    en: "Keep last",
                },
                Localized {
                    zh: "全部删除",
                    en: "Remove all",
                },
            ],
            default: 0,
        },
    ],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "子串偏移",
                en: "Substring offset",
            },
            default: "0",
        },
        SimpleField {
            label: Localized {
                zh: "子串长度",
                en: "Substring length",
            },
            default: "1",
        },
    ],
};

const JSON_TABLE_TOGGLES: &[SimpleToggle] = &[
    SimpleToggle {
        label: Localized {
            zh: "深层展平",
            en: "Deep flatten",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "首行作表头",
            en: "First row as header",
        },
        default: false,
    },
];

const JSON_TABLE: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "Markdown",
                en: "Markdown",
            },
            Localized {
                zh: "TSV",
                en: "TSV",
            },
            Localized {
                zh: "CSV",
                en: "CSV",
            },
        ],
        default: 0,
    }],
    fields: &[],
};

const COLOR: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "自动",
                en: "Auto",
            },
            Localized {
                zh: "HEX",
                en: "HEX",
            },
            Localized {
                zh: "RGB",
                en: "RGB",
            },
            Localized {
                zh: "HSL",
                en: "HSL",
            },
            Localized {
                zh: "HSV",
                en: "HSV",
            },
            Localized {
                zh: "CMYK",
                en: "CMYK",
            },
            Localized {
                zh: "CSS 名称",
                en: "CSS name",
            },
        ],
        default: 0,
    }],
    fields: &[],
};

const QRCODE: SimpleSpec = SimpleSpec {
    options: &[
        SimpleOption {
            labels: &[
                Localized {
                    zh: "生成",
                    en: "Generate",
                },
                Localized {
                    zh: "扫描",
                    en: "Scan",
                },
            ],
            default: 1,
        },
        SimpleOption {
            labels: &[
                Localized {
                    zh: "L 级 (7%)",
                    en: "Level L (7%)",
                },
                Localized {
                    zh: "M 级 (15%)",
                    en: "Level M (15%)",
                },
                Localized {
                    zh: "Q 级 (25%)",
                    en: "Level Q (25%)",
                },
                Localized {
                    zh: "H 级 (30%)",
                    en: "Level H (30%)",
                },
            ],
            default: 1,
        },
        SimpleOption {
            labels: &[
                Localized {
                    zh: "4 像素",
                    en: "4 px",
                },
                Localized {
                    zh: "6 像素",
                    en: "6 px",
                },
                Localized {
                    zh: "8 像素",
                    en: "8 px",
                },
                Localized {
                    zh: "10 像素",
                    en: "10 px",
                },
                Localized {
                    zh: "12 像素",
                    en: "12 px",
                },
                Localized {
                    zh: "16 像素",
                    en: "16 px",
                },
            ],
            default: 2,
        },
    ],
    fields: &[SimpleField {
        label: Localized {
            zh: "二维码图片路径",
            en: "QR image path",
        },
        default: "",
    }],
};

const IPV4_SUBNET: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[SimpleField {
        label: Localized {
            zh: "子网拆分前缀 (可选)",
            en: "Split prefix (optional)",
        },
        default: "",
    }],
};

const CRON: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "数量 (1-100)",
                en: "Count (1-100)",
            },
            default: "5",
        },
        SimpleField {
            label: Localized {
                zh: "时区 (local/UTC/IANA)",
                en: "Timezone (local/UTC/IANA)",
            },
            default: "local",
        },
    ],
};

const CRON_TOGGLES: &[SimpleToggle] = &[SimpleToggle {
    label: Localized {
        zh: "含秒字段 (6 段)",
        en: "Include seconds (6 fields)",
    },
    default: false,
}];

const LIST_COMPARE: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "交集",
                en: "Intersection",
            },
            Localized {
                zh: "并集",
                en: "Union",
            },
            Localized {
                zh: "仅 A",
                en: "Only A",
            },
            Localized {
                zh: "仅 B",
                en: "Only B",
            },
        ],
        default: 0,
    }],
    fields: &[],
};

const LIST_COMPARE_TOGGLES: &[SimpleToggle] = &[
    SimpleToggle {
        label: Localized {
            zh: "区分大小写",
            en: "Case sensitive",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "去空白",
            en: "Trim items",
        },
        default: true,
    },
    SimpleToggle {
        label: Localized {
            zh: "显示计数",
            en: "With counts",
        },
        default: false,
    },
];

const IMAGE: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "PNG",
                en: "PNG",
            },
            Localized {
                zh: "JPEG",
                en: "JPEG",
            },
            Localized {
                zh: "WebP",
                en: "WebP",
            },
            Localized {
                zh: "BMP",
                en: "BMP",
            },
        ],
        default: 0,
    }],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "图片路径",
                en: "Image path",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "宽度 (可选)",
                en: "Width (optional)",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "缩放 % (可选)",
                en: "Scale % (optional)",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "JPEG 质量 (1-100)",
                en: "JPEG quality (1-100)",
            },
            default: "92",
        },
        SimpleField {
            label: Localized {
                zh: "背景色 (#rrggbb, 可选)",
                en: "Background (#rrggbb, optional)",
            },
            default: "",
        },
    ],
};

const PNG: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "无损",
                en: "Lossless",
            },
            Localized {
                zh: "有损 (颜色量化)",
                en: "Lossy (quantize)",
            },
        ],
        default: 0,
    }],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "PNG 路径",
                en: "PNG path",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "压缩等级 1-6",
                en: "Level 1-6",
            },
            default: "2",
        },
        SimpleField {
            label: Localized {
                zh: "颜色数 (64/128/192/255)",
                en: "Colors (64/128/192/255)",
            },
            default: "192",
        },
    ],
};

const IMAGE_TOGGLES: &[SimpleToggle] = &[SimpleToggle {
    label: Localized {
        zh: "合成背景 (JPEG/WebP)",
        en: "Composite background (JPEG/WebP)",
    },
    default: true,
}];

const PNG_TOGGLES: &[SimpleToggle] = &[SimpleToggle {
    label: Localized {
        zh: "Floyd-Steinberg 抖动",
        en: "Floyd-Steinberg dither",
    },
    default: false,
}];

const COLOR_BLIND: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "红色盲",
                en: "Protanopia",
            },
            Localized {
                zh: "绿色盲",
                en: "Deuteranopia",
            },
            Localized {
                zh: "蓝色盲",
                en: "Tritanopia",
            },
            Localized {
                zh: "全色盲",
                en: "Achromatopsia",
            },
        ],
        default: 0,
    }],
    fields: &[SimpleField {
        label: Localized {
            zh: "图片路径",
            en: "Image path",
        },
        default: "",
    }],
};

/// 执行通用工具；错误信息直接作为界面提示返回。
/// PDF 输出路径：指定输出字段优先，否则源文件旁的 `{stem}{suffix}`。
fn pdf_output_path(source: &str, output: &str, suffix: &str) -> std::path::PathBuf {
    if !output.trim().is_empty() {
        return std::path::PathBuf::from(output.trim());
    }
    let source_path = std::path::Path::new(source);
    let stem = source_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("output");
    source_path.with_file_name(format!("{stem}{suffix}"))
}

/// 批量路径列表：以 `;` 分隔，忽略空白项。
fn batch_paths(field: &str) -> Vec<&str> {
    field
        .split(';')
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .collect()
}

/// 读取图片文件并缩放到预览尺寸上限以内；失败时返回 `None`。
fn preview_load(path: &std::path::Path, max_dim: u32) -> Option<winc_preview::image::Pixels> {
    let pixels = winc_preview::image::load_full(path).ok()?;
    let longest = pixels.width.max(pixels.height);
    if longest <= max_dim || longest == 0 {
        return Some(pixels);
    }
    let scale = max_dim as f64 / longest as f64;
    let width = ((pixels.width as f64 * scale).round() as u32).max(1);
    let height = ((pixels.height as f64 * scale).round() as u32).max(1);
    Some(winc_preview::image::resize(&pixels, width, height))
}

/// 解析 `#rgb` / `#rgba` / `#rrggbb` / `#rrggbbaa` 的 RGB 分量。
fn preview_hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let raw = hex.trim().trim_start_matches('#');
    let expanded: String = match raw.len() {
        3 | 4 => raw.chars().take(3).flat_map(|c| [c, c]).collect(),
        6 | 8 => raw.chars().take(6).collect(),
        _ => return None,
    };
    let channel = |start: usize| u8::from_str_radix(&expanded[start..start + 2], 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// 与目标色（黑/白）按 `ratio` 混合，返回 `#rrggbb`。
fn preview_mix(rgb: [u8; 3], target: u8, ratio: f64) -> String {
    let mix = |channel: u8| {
        (f64::from(channel) + (f64::from(target) - f64::from(channel)) * ratio).round() as u8
    };
    format!("#{:02x}{:02x}{:02x}", mix(rgb[0]), mix(rgb[1]), mix(rgb[2]))
}

/// 生成 11 阶明暗梯度（5 阶变暗 + 原色 + 5 阶变亮），与 qraft 的 `shadeScale` 一致。
fn preview_shades(hex: &str) -> Option<Vec<String>> {
    let rgb = preview_hex_rgb(hex)?;
    let mut shades: Vec<String> = (1..=5)
        .rev()
        .map(|step| preview_mix(rgb, 0, f64::from(step) / 6.0))
        .collect();
    shades.push(format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]));
    shades.extend((1..=5).map(|step| preview_mix(rgb, 255, f64::from(step) / 6.0)));
    Some(shades)
}

/// 人类可读的字节数：`123 B`、`1.2 KB`、`3.4 MB`。
fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// 输入字节数：优先文本输入，否则取本机文件路径的大小（文件模式工具）。
#[allow(
    clippy::disallowed_methods,
    reason = "只访问本机：输出元信息统计本机输入文件大小"
)]
fn meta_input_bytes(input: &str, field: &str) -> u64 {
    if !input.is_empty() {
        return input.len() as u64;
    }
    let path = field.trim();
    if path.is_empty() || path.contains(';') {
        return 0;
    }
    std::fs::metadata(path).map_or(0, |meta| meta.len())
}

/// 输出元信息文字：`输入字节 → 输出字节 · 耗时`。
fn output_meta_text(
    input: &str,
    field: &str,
    output: &str,
    elapsed: std::time::Duration,
) -> String {
    t!(
        "tools-output-meta",
        input = meta_input_bytes(input, field),
        output = output.len() as u64,
        ms = elapsed.as_millis() as u64
    )
}

/// `GZip` 文本压缩率：输入字节 → gzip 字节（Base64 解码后的真实压缩长度）。
fn gzip_ratio_text(input: &str, output: &str) -> Option<String> {
    if input.is_empty() {
        return None;
    }
    let trimmed = output.trim().trim_end_matches('=');
    let compressed = trimmed.len() / 4 * 3
        + match trimmed.len() % 4 {
            2 => 1,
            3 => 2,
            _ => 0,
        };
    let before = input.len();
    let percent = (1.0 - compressed as f64 / before as f64) * 100.0;
    Some(t!(
        "tools-gzip-ratio",
        before = format_bytes(before as u64),
        after = format_bytes(compressed as u64),
        pct = format!("{percent:.1}")
    ))
}

/// 密码生成器强度文字：`很强 · 128 位`（分级与 qraft 一致）。
/// 解析 `#rgb` / `#rgba` / `#rrggbb` / `#rrggbbaa` 为 RGBA；非 HEX 返回 `None`。
fn parse_hex_rgba(text: &str) -> Option<[u8; 4]> {
    let hex = text.trim().strip_prefix('#').unwrap_or(text.trim());
    let digits: Vec<u8> = hex
        .chars()
        .map(|ch| ch.to_digit(16).map(|value| value as u8))
        .collect::<Option<Vec<u8>>>()?;
    let pair = |high: u8, low: u8| (high << 4) | low;
    match digits.as_slice() {
        [r, g, b] => Some([pair(*r, *r), pair(*g, *g), pair(*b, *b), 255]),
        [r, g, b, a] => Some([pair(*r, *r), pair(*g, *g), pair(*b, *b), pair(*a, *a)]),
        [r1, r2, g1, g2, b1, b2] => Some([pair(*r1, *r2), pair(*g1, *g2), pair(*b1, *b2), 255]),
        [r1, r2, g1, g2, b1, b2, a1, a2] => Some([
            pair(*r1, *r2),
            pair(*g1, *g2),
            pair(*b1, *b2),
            pair(*a1, *a2),
        ]),
        _ => None,
    }
}

fn password_strength_text(
    fields: &[String; MAX_FIELDS],
    toggles: &[bool; MAX_TOGGLES],
) -> Option<String> {
    let options = winc_toolkit::generator_tools::PasswordOptions {
        length: fields[0]
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|length| *length > 0)
            .unwrap_or(4),
        lower: toggles[0],
        upper: toggles[1],
        digits: toggles[2],
        symbols: toggles[3],
        exclude_ambiguous: toggles[4],
    };
    let bits = winc_toolkit::generator_tools::password_entropy(options);
    let (label, percent) = if bits >= 128 {
        (t!("tools-password-very-strong"), 100_u64)
    } else if bits >= 80 {
        (t!("tools-password-strong"), 80)
    } else if bits >= 60 {
        (t!("tools-password-medium"), 60)
    } else if bits >= 40 {
        (t!("tools-password-below-average"), 40)
    } else {
        (t!("tools-password-weak"), 20)
    };
    Some(t!(
        "tools-password-strength",
        label = label,
        bits = u64::from(bits),
        percent = percent
    ))
}

/// 把 `label: value` 形式的报告解析为字段卡片行，跳过无键值的标题或列表行。
fn preview_field_rows(output: &str) -> Vec<(String, String)> {
    output
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('-') {
                return None;
            }
            let (label, value) = trimmed.split_once(": ")?;
            let label = label.trim();
            let value = value.trim();
            (!label.is_empty() && !value.is_empty()).then(|| (label.to_owned(), value.to_owned()))
        })
        .collect()
}

/// 表格按分隔符序列化（与 qraft 一致：含分隔符/引号/换行的单元格加引号，行间 CRLF）。
pub(crate) fn simple_table_delimited(table: &SimpleTable, delimiter: char) -> String {
    let escape = |cell: &str| -> String {
        if cell.contains(delimiter) || cell.contains('"') || cell.contains('\n') {
            format!("\"{}\"", cell.replace('"', "\"\""))
        } else {
            cell.to_owned()
        }
    };
    let mut lines = Vec::with_capacity(table.rows.len() + 1);
    let header: Vec<String> = table.headers.iter().map(|cell| escape(cell)).collect();
    lines.push(header.join(&delimiter.to_string()));
    for row in &table.rows {
        let cells: Vec<String> = row.iter().map(|cell| escape(cell)).collect();
        lines.push(cells.join(&delimiter.to_string()));
    }
    lines.join("\r\n")
}

/// 表格按 Markdown 序列化（单元格内 `|` 转义，换行折叠为空格）。
pub(crate) fn simple_table_markdown(table: &SimpleTable) -> String {
    let escape = |cell: &str| cell.replace('|', r"\|").replace(['\r', '\n'], " ");
    let mut lines = Vec::with_capacity(table.rows.len() + 2);
    let header: Vec<String> = table.headers.iter().map(|cell| escape(cell)).collect();
    lines.push(format!("| {} |", header.join(" | ")));
    lines.push(format!(
        "| {} |",
        vec!["---"; table.headers.len()].join(" | ")
    ));
    for row in &table.rows {
        let cells: Vec<String> = row.iter().map(|cell| escape(cell)).collect();
        lines.push(format!("| {} |", cells.join(" | ")));
    }
    lines.join("\n")
}

/// 把批量图像处理的 `Batch: ...` 文本报告解析成表格预览。
fn preview_batch_table(output: &str) -> Option<SimplePreview> {
    let mut lines = output.lines();
    let summary = lines.next()?.trim().to_owned();
    if !summary.starts_with("Batch:") {
        return None;
    }
    let mut rows = Vec::new();
    for line in lines {
        if line.starts_with("Cancelled:") {
            continue;
        }
        let parsed = if let Some(rest) = line.strip_prefix("OK ") {
            Some(("OK", rest))
        } else {
            line.strip_prefix("FAIL ").map(|rest| ("FAIL", rest))
        };
        let Some((status, rest)) = parsed else {
            continue;
        };
        let (path, detail) = rest.split_once(": ").unwrap_or((rest, ""));
        rows.push(vec![status.to_owned(), path.to_owned(), detail.to_owned()]);
    }
    if rows.is_empty() {
        return None;
    }
    Some(SimplePreview::Table(SimpleTable {
        headers: vec![
            t!("tools-table-status").to_owned(),
            t!("tools-table-file").to_owned(),
            t!("tools-table-detail").to_owned(),
        ],
        rows,
        summary,
        sortable: false,
    }))
}

/// 表格单元格比较：空串排最后，两侧均为有限数字时按数值，否则按忽略大小写的字符串序。
fn table_cell_cmp(left: &str, right: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    if left.is_empty() || right.is_empty() {
        return match (left.is_empty(), right.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            _ => Ordering::Equal,
        };
    }
    if let (Ok(left_num), Ok(right_num)) = (left.parse::<f64>(), right.parse::<f64>())
        && left_num.is_finite()
        && right_num.is_finite()
    {
        return left_num.partial_cmp(&right_num).unwrap_or(Ordering::Equal);
    }
    left.to_lowercase()
        .cmp(&right.to_lowercase())
        .then_with(|| left.cmp(right))
}

pub(crate) fn run(
    tool_id: &str,
    input: &str,
    choices: &[usize; MAX_CHOICES],
    fields: &[String; MAX_FIELDS],
    toggles: &[bool; MAX_TOGGLES],
    action: Option<usize>,
) -> Result<String, String> {
    run_with_hooks(tool_id, input, choices, fields, toggles, action, None, None)
}

/// 在 panic 隔离中执行工具逻辑，对齐 qraft 执行器的 `catch_unwind` 语义。
fn run_isolated(f: impl FnOnce() -> Result<String, String>) -> Result<String, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|payload| {
        Err(format!(
            "internal error: {}",
            super::panic_text(payload.as_ref())
        ))
    })
}

/// 带进度回调与取消标记的通用工具执行（长任务在后台线程调用）。
#[allow(clippy::too_many_arguments)]
fn run_with_hooks(
    tool_id: &str,
    input: &str,
    choices: &[usize; MAX_CHOICES],
    fields: &[String; MAX_FIELDS],
    toggles: &[bool; MAX_TOGGLES],
    action: Option<usize>,
    cancel: Option<&std::sync::atomic::AtomicBool>,
    progress: Option<&(dyn Fn(usize, usize) + Sync)>,
) -> Result<String, String> {
    let _ = toggles;
    match tool_id {
        "json_minifier" => {
            let result = match action.unwrap_or(0) {
                0..=32 => {
                    winc_toolkit::formatter_tools::text_transform(action.unwrap_or(0), input)?
                }
                100 => winc_toolkit::formatter_tools::apply_find_replace(
                    input, &fields[0], &fields[1], toggles[0], toggles[1],
                )?,
                101..=105 => winc_toolkit::formatter_tools::extract_pattern(
                    input,
                    action.unwrap_or(101) - 101,
                ),
                106 => winc_toolkit::formatter_tools::word_frequency(input, None),
                107 => winc_toolkit::formatter_tools::remove_lines_containing(input, &fields[2]),
                108 => winc_toolkit::formatter_tools::add_prefix_suffix(input, &fields[3], ""),
                109 => winc_toolkit::formatter_tools::number_lines(input),
                other => return Err(format!("unknown text action: {other}")),
            };
            if toggles[2] {
                Ok(format!(
                    "{result}\n\n{}",
                    winc_toolkit::formatter_tools::text_stats_summary(input)
                ))
            } else {
                Ok(result)
            }
        }
        "gzip_codec" => match choices[0] {
            0 => winc_toolkit::codec_tools::gzip_encode_text(input),
            _ => winc_toolkit::codec_tools::gzip_decode_text(input),
        },
        "html_codec" => Ok(match choices[0] {
            0 => winc_toolkit::codec_tools::html_encode_mode(
                match choices[1] {
                    0 => winc_toolkit::codec_tools::HtmlEncodeMode::Minimal,
                    1 => winc_toolkit::codec_tools::HtmlEncodeMode::NonAscii,
                    _ => winc_toolkit::codec_tools::HtmlEncodeMode::All,
                },
                input,
            ),
            _ => winc_toolkit::codec_tools::html_decode(input),
        }),
        "jwt_parser" => match choices[0] {
            0 => winc_toolkit::security_tools::jwt_decode(input, &fields[0]),
            _ => winc_toolkit::security_tools::jwt_encode(choices[1], &fields[0], input),
        },
        "basic_auth_generator" => {
            if choices[0] == 0 {
                Ok(winc_toolkit::security_tools::basic_auth(
                    &fields[0], &fields[1],
                ))
            } else if input.trim().is_empty() {
                Ok(String::new())
            } else {
                let (user, password) = winc_toolkit::security_tools::basic_auth_decode(input)?;
                Ok(format!("Username: {user}\nPassword: {password}"))
            }
        }
        "hash_calculator" => {
            const HASH_ALGORITHMS: [usize; 5] = [0, 1, 3, 5, 6];
            let algorithm = HASH_ALGORITHMS[choices[0].min(HASH_ALGORITHMS.len() - 1)];
            if choices[1] == 1 {
                let path = fields[0].trim();
                if path.is_empty() {
                    return Err("choose a file first".into());
                }
                match (cancel, progress) {
                    (Some(cancel), Some(progress)) => {
                        let callback = |done: u64, total: u64| {
                            progress(done as usize, total as usize);
                        };
                        winc_toolkit::security_tools::hash_file_cancellable(
                            algorithm,
                            std::path::Path::new(path),
                            cancel,
                            &callback,
                        )
                    }
                    _ => winc_toolkit::security_tools::hash_file(
                        algorithm,
                        std::path::Path::new(path),
                    ),
                }
            } else {
                winc_toolkit::security_tools::hash_text(algorithm, input)
            }
        }
        "hmac_generator" => {
            if fields[0].is_empty() || input.is_empty() {
                Ok(String::new())
            } else {
                winc_toolkit::security_tools::hmac_text_encoded(
                    choices[0], choices[1], &fields[0], input,
                )
            }
        }
        "certificate_decoder" => winc_toolkit::crypto_tools::decode_certificate(input),
        "public_key_decoder" => winc_toolkit::crypto_tools::decode_public_key(input),
        "aes_crypto" => {
            if fields[0].is_empty() || input.trim().is_empty() {
                Ok(String::new())
            } else if choices[0] == 0 {
                winc_toolkit::crypto_tools::aes_encrypt_with(input, &fields[0], choices[1] == 0)
            } else {
                winc_toolkit::crypto_tools::aes_decrypt_with(input, &fields[0], choices[1] == 0)
            }
        }
        "sql_formatter" => {
            let dialect_field = fields[0].trim();
            let dialect = winc_toolkit::formatter_tools::SQL_DIALECTS
                .iter()
                .position(|name| name.eq_ignore_ascii_case(dialect_field))
                .ok_or_else(|| format!("unsupported SQL dialect: {dialect_field}"))?;
            let indent = match fields[1].trim().to_ascii_lowercase().as_str() {
                "" | "2" => 0,
                "4" => 1,
                "tab" | "\t" => 2,
                other => return Err(format!("unsupported indent: {other}")),
            };
            winc_toolkit::formatter_tools::sql_format_with(
                dialect, indent, choices[0], toggles[0], input,
            )
        }
        "xml_formatter" => {
            winc_toolkit::formatter_tools::xml_format_with(choices[0], toggles[0], input)
        }
        "yaml_formatter" => {
            winc_toolkit::formatter_tools::yaml_format_with(choices[0], toggles[0], input)
        }
        "toml_formatter" => winc_toolkit::formatter_tools::toml_format_with(
            choices[0], toggles[0], toggles[1], input,
        ),
        "regex_tester" => {
            if fields[0].is_empty() {
                return Ok(String::new());
            }
            let flags = regex_flags(toggles);
            match choices[1] {
                1 => winc_toolkit::regex_lab::explain_text(&fields[0], &flags),
                2 => winc_toolkit::regex_lab::debug_text(&fields[0], &flags, input),
                3 => {
                    use winc_toolkit::regex_lab::CodegenLanguage;
                    let language = match choices[2] {
                        1 => CodegenLanguage::Javascript,
                        2 => CodegenLanguage::Python,
                        3 => CodegenLanguage::Java,
                        4 => CodegenLanguage::Csharp,
                        5 => CodegenLanguage::Go,
                        _ => CodegenLanguage::Rust,
                    };
                    let substitution = (!fields[1].is_empty()).then_some(fields[1].as_str());
                    Ok(winc_toolkit::regex_lab::codegen_text(
                        language,
                        &fields[0],
                        &flags,
                        substitution,
                    ))
                }
                4 => {
                    let cases = winc_toolkit::regex_lab::parse_test_cases(&fields[2])?;
                    Ok(winc_toolkit::regex_lab::tests_text(
                        &fields[0], &flags, &cases,
                    ))
                }
                _ => {
                    let replacement = (choices[0] == 1).then_some(fields[1].as_str());
                    winc_toolkit::formatter_tools::regex_lab(&fields[0], &flags, input, replacement)
                }
            }
        }
        "lorem_ipsum" => {
            let count = fields[0].trim().parse::<usize>().unwrap_or(1);
            Ok(winc_toolkit::generator_tools::lorem_generate(
                choices[0], count, toggles[0],
            ))
        }
        "password_generator" => {
            let options = winc_toolkit::generator_tools::PasswordOptions {
                length: fields[0]
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .filter(|length| *length > 0)
                    .unwrap_or(4),
                lower: toggles[0],
                upper: toggles[1],
                digits: toggles[2],
                symbols: toggles[3],
                exclude_ambiguous: toggles[4],
            };
            let count = fields[1]
                .trim()
                .parse::<usize>()
                .ok()
                .filter(|count| *count > 0)
                .unwrap_or(1);
            winc_toolkit::generator_tools::passwords_generate(options, count)
        }
        "uuid_generator" => {
            let count = fields[0].trim().parse::<usize>().unwrap_or(1);
            Ok(winc_toolkit::generator_tools::uuid_generate_batch(
                choices[0], count, toggles[0], toggles[1],
            ))
        }
        "ulid_generator" => {
            let count = fields[0].trim().parse::<usize>().unwrap_or(1);
            Ok(winc_toolkit::generator_tools::ulid_batch(count))
        }
        "nanoid_generator" => {
            let count = fields[0].trim().parse::<usize>().unwrap_or(1);
            let size = fields[1].trim().parse::<usize>().unwrap_or(21);
            // 与 qraft 一致：字母表按原样使用（不裁剪首尾空格），仅校验长度与唯一性。
            let alphabet = fields[2].as_str();
            let chars: Vec<char> = alphabet.chars().collect();
            let valid = (2..=255).contains(&chars.len())
                && chars
                    .iter()
                    .enumerate()
                    .all(|(index, ch)| !chars[..index].contains(ch));
            if !valid {
                return Err("alphabet must contain 2-255 unique characters".into());
            }
            Ok(winc_toolkit::generator_tools::nanoid_batch(
                count, size, alphabet,
            ))
        }
        "number_base_converter" => {
            let base = fields[0]
                .trim()
                .parse::<u32>()
                .map_err(|_| "input base must be an integer between 2 and 36".to_owned())?;
            let width = if fields[1].trim().is_empty() {
                0
            } else {
                fields[1]
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| "bit width must be 0, 8, 16, 32 or 64".to_owned())?
            };
            winc_toolkit::generator_tools::number_base_results(input, base, toggles[0], width)
        }
        "timestamp_converter" => {
            let timezone = fields[0].trim();
            let timezone = if timezone.is_empty() {
                "local"
            } else {
                timezone
            };
            winc_toolkit::generator_tools::timestamp_convert_full(input, timezone)
        }
        "color_converter" => {
            let formats = ["auto", "hex", "rgb", "hsl", "hsv", "cmyk", "name"];
            let format = formats.get(choices[0]).copied().unwrap_or("auto");
            winc_toolkit::color::color_convert_with(input, format)
        }
        "ip_parser" => winc_toolkit::converter_tools::ip_parse_full(input),
        "ipv4_subnet_calculator" => {
            let split_prefix = if fields[0].trim().is_empty() {
                None
            } else {
                Some(
                    fields[0]
                        .trim()
                        .parse::<u8>()
                        .map_err(|_| "split prefix must be an integer".to_owned())?,
                )
            };
            winc_toolkit::converter_tools::ipv4_subnet_full(input, split_prefix)
        }
        "json_csv_converter" => winc_toolkit::converter_tools::json_csv_with(
            input,
            choices[0] == 0,
            &fields[0],
            toggles[0],
            toggles[1],
            toggles[2],
        ),
        "json_array_table" => {
            let column_label = |index: usize| t!("tools-table-column", n = (index + 1) as u64);
            winc_toolkit::converter_tools::json_array_table_with_label(
                input,
                choices[0],
                toggles[0],
                toggles[1],
                &column_label,
            )
        }
        "duplicate_detector" => {
            let substring =
                if choices[0] == 1 {
                    let offset = if fields[0].trim().is_empty() {
                        0
                    } else {
                        fields[0].trim().parse::<usize>().map_err(|_| {
                            "substring offset must be a non-negative integer".to_owned()
                        })?
                    };
                    let length = if fields[1].trim().is_empty() {
                        0
                    } else {
                        fields[1].trim().parse::<usize>().map_err(|_| {
                            "substring length must be a non-negative integer".to_owned()
                        })?
                    };
                    Some((offset, length))
                } else {
                    None
                };
            if action.unwrap_or(0) == 1 {
                Ok(winc_toolkit::converter_tools::duplicate_dedupe(
                    input, substring, choices[1],
                ))
            } else {
                Ok(winc_toolkit::converter_tools::duplicate_table(
                    input, substring, toggles[0],
                ))
            }
        }
        "qrcode_tool" => {
            if choices[0] == 1 {
                winc_toolkit::utility_tools::qrcode_scan(&fields[0])
            } else {
                const SCALES: [u32; 6] = [4, 6, 8, 10, 12, 16];
                let ec = winc_toolkit::utility_tools::QrEcLevel::from_index(choices[1]);
                let scale = SCALES[choices[2].min(SCALES.len() - 1)];
                winc_toolkit::utility_tools::qrcode_svg_with(input, ec, scale)
            }
        }
        "cron_parser" => {
            let raw = input.trim();
            if raw.is_empty() {
                return Ok(String::new());
            }
            let expression = raw;
            let fields_count = expression.split_whitespace().count();
            if toggles[0] && fields_count != 6 {
                return Err("cron expression with seconds must have 6 fields".into());
            }
            if !toggles[0] && fields_count != 5 {
                return Err(
                    "cron expression must have 5 fields (enable seconds for 6 fields)".into(),
                );
            }
            let count = fields[0].trim().parse::<usize>().unwrap_or(1);
            let timezone = fields[1].trim();
            let timezone = if timezone.is_empty() {
                "local"
            } else {
                timezone
            };
            winc_toolkit::utility_tools::cron_schedule(expression, count, timezone)
        }
        "folder_analyzer" => {
            let limit = fields[3].trim().parse::<usize>().unwrap_or(0);
            match choices[0] {
                1 => match (cancel, progress) {
                    (Some(cancel), Some(progress)) => {
                        let callback = |scanned: u64, matched: u64| {
                            progress(scanned as usize, matched as usize);
                        };
                        winc_toolkit::file_tools::folder_search_cancellable(
                            &fields[0], &fields[1], toggles[1], toggles[2], &fields[2], toggles[0],
                            limit, cancel, &callback,
                        )
                    }
                    _ => winc_toolkit::file_tools::folder_search(
                        &fields[0], &fields[1], toggles[1], toggles[2], &fields[2], toggles[0],
                        limit,
                    ),
                },
                2 => winc_toolkit::file_tools::file_inspect(&fields[0]),
                _ => match (cancel, progress) {
                    (Some(cancel), Some(progress)) => {
                        let callback = |files: u64, dirs: u64| {
                            progress(files as usize, dirs as usize);
                        };
                        winc_toolkit::file_tools::folder_analyze_cancellable(
                            &fields[0], toggles[0], 0, cancel, &callback,
                        )
                    }
                    _ => winc_toolkit::file_tools::folder_analyze_with(&fields[0], toggles[0], 0),
                },
            }
        }
        "image_metadata" => winc_toolkit::file_tools::image_metadata(&fields[0]),
        "markdown_editor" => {
            if choices[0] == 1 {
                Ok(
                    winc_toolkit::extra_tools::markdown_document_with_theme_index(
                        input, "Document", choices[1],
                    ),
                )
            } else {
                Ok(winc_toolkit::extra_tools::markdown_html(input))
            }
        }
        "list_comparer" => {
            let (left, right) = input.split_once("\n---\n").unwrap_or((input, ""));
            Ok(winc_toolkit::extra_tools::list_compare_with(
                left, right, choices[0], toggles[0], toggles[1], toggles[2],
            ))
        }
        "image_converter" => {
            let width = fields[1].trim().parse::<u32>().ok();
            let scale = fields[2].trim().parse::<u32>().ok();
            let quality = fields[3].trim().parse::<u8>().unwrap_or(92);
            let background = (!fields[4].trim().is_empty()).then_some(fields[4].trim());
            let composite_webp = toggles[0];
            let paths = batch_paths(&fields[0]);
            if paths.len() > 1 {
                let mut lines = Vec::new();
                let (mut done, mut failed) = (0_usize, 0_usize);
                let mut cancelled = false;
                for (index, path) in paths.iter().enumerate() {
                    if cancel.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
                        cancelled = true;
                        break;
                    }
                    match winc_toolkit::extra_tools::image_convert_with_options(
                        path,
                        choices[0],
                        width,
                        scale,
                        quality,
                        background,
                        composite_webp,
                    ) {
                        Ok(report) => {
                            done += 1;
                            let saved = report.lines().next().unwrap_or("").to_owned();
                            lines.push(format!("OK {path}: {saved}"));
                        }
                        Err(error) => {
                            failed += 1;
                            lines.push(format!("FAIL {path}: {error}"));
                        }
                    }
                    if let Some(progress) = progress {
                        progress(index + 1, paths.len());
                    }
                }
                let suffix = if cancelled {
                    "\nCancelled: true (partial results)"
                } else {
                    ""
                };
                Ok(format!(
                    "Batch: {done} done, {failed} failed{suffix}\n{}",
                    lines.join("\n")
                ))
            } else {
                winc_toolkit::extra_tools::image_convert_with_options(
                    &fields[0],
                    choices[0],
                    width,
                    scale,
                    quality,
                    background,
                    composite_webp,
                )
            }
        }
        "png_compressor" => {
            let level = fields[1].trim().parse::<usize>().unwrap_or(2);
            let colors = fields[2].trim().parse::<usize>().unwrap_or(192);
            let paths = batch_paths(&fields[0]);
            if paths.len() > 1 {
                let mut lines = Vec::new();
                let (mut done, mut failed) = (0_usize, 0_usize);
                let mut cancelled = false;
                for (index, path) in paths.iter().enumerate() {
                    if cancel.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
                        cancelled = true;
                        break;
                    }
                    match winc_toolkit::extra_tools::png_compress_with(
                        path,
                        choices[0] == 1,
                        level,
                        colors,
                        toggles[0],
                    ) {
                        Ok(report) => {
                            done += 1;
                            let saved = report.lines().next().unwrap_or("").to_owned();
                            lines.push(format!("OK {path}: {saved}"));
                        }
                        Err(error) => {
                            failed += 1;
                            lines.push(format!("FAIL {path}: {error}"));
                        }
                    }
                    if let Some(progress) = progress {
                        progress(index + 1, paths.len());
                    }
                }
                let suffix = if cancelled {
                    "\nCancelled: true (partial results)"
                } else {
                    ""
                };
                Ok(format!(
                    "Batch: {done} done, {failed} failed{suffix}\n{}",
                    lines.join("\n")
                ))
            } else {
                if cancel.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
                    return Err("Cancelled".into());
                }
                if let Some(progress) = progress {
                    progress(0, 1);
                }
                let result = winc_toolkit::extra_tools::png_compress_with(
                    &fields[0],
                    choices[0] == 1,
                    level,
                    colors,
                    toggles[0],
                );
                if let Some(progress) = progress {
                    progress(1, 1);
                }
                result
            }
        }
        "color_blindness_simulator" => {
            winc_toolkit::extra_tools::color_blindness(&fields[0], choices[0])
        }
        "pdf_editor" => pdf_view(&fields[0]),
        "office_editor" => office_view(&fields[0]),
        "video_to_gif" => {
            let width = fields[1].trim().parse::<u32>().ok();
            let fps = fields[2].trim().parse::<u32>().ok();
            let parse_seconds = |value: &str, name: &str| -> Result<Option<f64>, String> {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    return Ok(None);
                }
                trimmed
                    .parse::<f64>()
                    .ok()
                    .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
                    .map(Some)
                    .ok_or_else(|| format!("{name} must be a non-negative number of seconds"))
            };
            let start = parse_seconds(&fields[3], "start time")?;
            let end = parse_seconds(&fields[4], "end time")?;
            winc_toolkit::extra_tools::video_to_gif_range(&fields[0], width, fps, start, end)
        }
        "xml_xsd_tester" => {
            // 内联 XSD：输入文档以单独一行 `---` 分隔 XML 与 XSD；否则从路径字段读取 XSD。
            if let Some((xml, schema)) = input.split_once("\n---\n") {
                return winc_toolkit::extra_tools::xml_xsd_validate(xml, schema);
            }
            if fields[0].trim().is_empty() {
                return winc_toolkit::extra_tools::xml_xsd_validate(input, "");
            }
            #[allow(
                clippy::disallowed_methods,
                reason = "只访问本机：XSD 来自用户输入的本机路径"
            )]
            let schema =
                std::fs::read_to_string(fields[0].trim()).map_err(|e| format!("read XSD: {e}"))?;
            winc_toolkit::extra_tools::xml_xsd_validate(input, &schema)
        }
        "otp_generator" => {
            if fields[0].trim().is_empty() {
                return Ok(String::new());
            }
            let digits = 6 + u32::try_from(choices[1]).unwrap_or(0);
            let secret = fields[0].trim();
            let code = if choices[0] == 0 {
                winc_toolkit::crypto_tools::totp_now_with(secret, 0, digits)?
            } else {
                let raw_counter = fields[1].trim();
                let counter = if raw_counter.is_empty() {
                    0
                } else {
                    raw_counter
                        .parse::<u64>()
                        .map_err(|_| "HOTP counter must be a non-negative integer".to_owned())?
                };
                winc_toolkit::crypto_tools::hotp_with(secret, 0, counter, digits)?
            };
            let mut out = code.clone();
            if choices[0] == 0 {
                use std::fmt::Write as _;
                let _ = write!(
                    out,
                    "\n{}",
                    t!(
                        "tools-otp-remaining",
                        seconds = winc_toolkit::crypto_tools::totp_remaining()
                    )
                );
            }
            if toggles[0] && !fields[2].trim().is_empty() {
                let matched =
                    winc_toolkit::crypto_tools::constant_time_equal(fields[2].trim(), &code);
                use std::fmt::Write as _;
                let _ = write!(
                    out,
                    "\n\n{}",
                    if matched {
                        t!("tools-otp-verify-pass")
                    } else {
                        t!("tools-otp-verify-fail")
                    }
                );
            }
            Ok(out)
        }
        _ => Err(format!("tool {tool_id} is not implemented")),
    }
}

fn pdf_view(path: &str) -> Result<String, String> {
    let document = winc_preview::pdf::Document::open(std::path::Path::new(path.trim()))?;
    let mut out = format!(
        "Pages: {}
",
        document.pages().len()
    );
    for (index, page) in document.pages().iter().enumerate() {
        use std::fmt::Write as _;
        let _ = writeln!(
            out,
            "Page {}: {:.0} x {:.0} pt",
            index + 1,
            page.width,
            page.height
        );
    }
    Ok(out)
}

/// 把 Office 输出文本还原为工作簿：每个 `## 工作表名` 起一张表，其余行按 Tab 分列。
///
/// 这是 [`office_view`] 写出 xlsx 时的逆操作，供编辑输出后导出或回写原文件。
fn office_table_from_text(text: &str) -> Result<winc_preview::table::Table, String> {
    use winc_preview::table::{Sheet, Table};

    let mut sheets = Vec::new();
    let mut name: Option<String> = None;
    let mut rows: Vec<Vec<String>> = Vec::new();
    let flush =
        |name: &mut Option<String>, rows: &mut Vec<Vec<String>>, sheets: &mut Vec<Sheet>| {
            let Some(sheet_name) = name.take() else {
                rows.clear();
                return;
            };
            sheets.push(Sheet::from_rows(sheet_name, rows));
            rows.clear();
        };
    for line in text.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            flush(&mut name, &mut rows, &mut sheets);
            name = Some(title.trim().to_owned());
        } else {
            if name.is_none() {
                name = Some("Sheet1".to_owned());
            }
            rows.push(line.split('\t').map(str::to_owned).collect());
        }
    }
    flush(&mut name, &mut rows, &mut sheets);
    if sheets.is_empty() {
        if text.trim().is_empty() {
            return Err("no workbook data in output".into());
        }
        sheets.push(Sheet::from_rows("Sheet1", &[vec![text.to_owned()]]));
    }
    Ok(Table { sheets })
}

/// 把工作表模型写回 Office 工具的 TSV 输出文本（每个 `## 工作表名` 起一张表）。
fn office_text_from_workbook(sheets: &[WorkbookSheet]) -> String {
    let mut out = String::new();
    for sheet in sheets {
        use std::fmt::Write as _;
        let _ = writeln!(out, "## {}", sheet.name);
        for row in &sheet.rows {
            let _ = writeln!(out, "{}", row.join("\t"));
        }
    }
    out
}

/// 工作簿网格底部状态摘要。
fn workbook_summary(rows: usize, cols: usize, read_only: bool, edited: bool) -> String {
    let mut summary = t!(
        "tools-workbook-sheet-stats",
        rows = rows as u64,
        cols = cols as u64
    );
    if edited {
        summary.push_str(" · ");
        summary.push_str(t!("tools-workbook-edited"));
    }
    if read_only {
        summary.push_str(" · ");
        summary.push_str(t!("tools-workbook-readonly-large"));
    }
    summary
}

fn office_view(path: &str) -> Result<String, String> {
    let path = std::path::Path::new(path.trim());
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "docx" | "docm" | "dotx" | "dotm" => {
            let converted = winc_preview::docx::load(path)?;
            Ok(converted.markdown)
        }
        "xlsx" | "xlsm" => {
            let table = winc_preview::table::load_workbook(path)?;
            let mut out = String::new();
            for sheet in &table.sheets {
                use std::fmt::Write as _;
                let _ = writeln!(out, "## {}", sheet.name);
                for row in 0..sheet.row_count() {
                    let cells: Vec<&str> = sheet.row(row).collect();
                    let _ = writeln!(out, "{}", cells.join("	"));
                }
            }
            Ok(out)
        }
        "pptx" | "pptm" => {
            let slides = winc_preview::pptx::read_text(path)?;
            let mut out = String::new();
            for (index, lines) in slides.iter().enumerate() {
                use std::fmt::Write as _;
                let _ = writeln!(out, "## Slide {}", index + 1);
                if lines.is_empty() {
                    let _ = writeln!(out, "(no text)");
                } else {
                    for line in lines {
                        let _ = writeln!(out, "{line}");
                    }
                }
            }
            Ok(out)
        }
        "doc" | "xls" | "ppt" => Ok([
            t!("tools-office-legacy-title"),
            t!("tools-office-legacy-desc"),
            t!("tools-office-legacy-step1"),
            t!("tools-office-legacy-step2"),
            t!("tools-office-legacy-step3"),
        ]
        .join("\n")),
        _ => Err(format!("unsupported Office extension: {ext}")),
    }
}

/// 返回工具当前应弹出文件夹选择器还是文件选择器。
/// 非 GIF 视频（mp4/mov/webm 等）：用系统媒体解码抽帧后编码为 GIF。
///
/// 返回 `None` 表示交给纯逻辑层处理（空路径或动画 GIF）；非 Windows 平台经 ffmpeg 抽帧。
fn video_to_gif_media(
    fields: &[String; MAX_FIELDS],
    cancel: Option<&std::sync::atomic::AtomicBool>,
    progress: Option<&(dyn Fn(usize, usize) + Sync)>,
) -> Option<Result<String, String>> {
    let source = fields[0].trim();
    if source.is_empty() || source.to_ascii_lowercase().ends_with(".gif") {
        return None;
    }
    let width = fields[1].trim().parse::<u32>().ok();
    let fps = fields[2].trim().parse::<u32>().ok();
    let parse_seconds = |value: &str, name: &str| -> Result<Option<f64>, String> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        trimmed
            .parse::<f64>()
            .ok()
            .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
            .map(Some)
            .ok_or_else(|| format!("{name} must be a non-negative number of seconds"))
    };
    let result = (|| {
        let start = parse_seconds(&fields[3], "start time")?;
        let end = parse_seconds(&fields[4], "end time")?;
        if let (Some(start), Some(end)) = (start, end)
            && end <= start
        {
            return Err("end time must be greater than start time".into());
        }
        let fps = fps.unwrap_or(10).clamp(1, 24);
        let max_frames = match (start, end) {
            (Some(start), Some(end)) => {
                let expected = ((end - start) * f64::from(fps)).floor().max(1.0) as usize;
                if expected > winc_toolkit::extra_tools::MAX_GIF_FRAMES {
                    return Err(format!(
                        "too many frames: {expected} (max {})",
                        winc_toolkit::extra_tools::MAX_GIF_FRAMES
                    ));
                }
                expected
            }
            _ => winc_toolkit::extra_tools::MAX_GIF_FRAMES,
        };
        let max_width = width.unwrap_or(480).clamp(1, 1920);
        let (pixels, _delay) = super::media::decode_video_segment(
            std::path::Path::new(source),
            fps,
            max_frames,
            max_width,
            start,
            end,
            cancel,
            progress,
        )?;
        let frame_count = pixels.len();
        let frames: Vec<winc_toolkit::extra_tools::GifFrame> = pixels
            .into_iter()
            .map(|pixel| winc_toolkit::extra_tools::GifFrame {
                width: pixel.width,
                height: pixel.height,
                rgba: pixel.rgba,
            })
            .collect();
        let mut report =
            winc_toolkit::extra_tools::encode_gif_frames(source, width, Some(fps), &frames)?;
        if end.is_none() && frame_count >= max_frames {
            report.push_str("\nTruncated: true (frame limit reached)");
        }
        if cancel.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
            report.push_str("\nCancelled: true (partial results)");
        }
        Ok(report)
    })();
    Some(result)
}

pub(crate) fn picks_folder(tool_id: &str, choices: &[usize; MAX_CHOICES]) -> bool {
    if tool_id == "folder_analyzer" {
        // 「文件检查」模式选择单个文件；扫描与搜索选择文件夹。
        return choices[0] != 2;
    }
    extras(tool_id).pick.is_some_and(|pick| pick.folder)
}

impl App {
    /// 计算当前通用工具的图片 / 表格预览，并更新输出区预览状态。
    pub(super) fn simple_refresh_preview(&mut self) {
        self.pdf_sync_workspace();
        self.pptx_sync_workspace();
        self.docx_sync_preview();
        let preview = self.compute_simple_preview();
        if !matches!(
            preview,
            Some(SimplePreview::Table(_) | SimplePreview::Rows { .. } | SimplePreview::Workbook(_))
        ) {
            self.toolkit.simple_table_scroll = 0.0;
            self.toolkit.simple_table_max_scroll = 0.0;
            self.toolkit.simple_table_scroll_x = 0.0;
            self.toolkit.simple_table_max_scroll_x = 0.0;
            self.toolkit.simple_table_rect = None;
        }
        if !matches!(preview, Some(SimplePreview::Workbook(_))) {
            self.toolkit.workbook_sheet = 0;
            self.toolkit.workbook_selected = None;
            self.toolkit.workbook_edit = None;
            if self.focus == crate::app::Focus::ToolkitCell {
                self.set_focus(crate::app::Focus::Editor);
            }
        }
        self.toolkit.simple_preview = preview;
        self.request_redraw();
    }

    /// 重置工作簿网格的选中与编辑状态（切换文件或关闭工具时）。
    pub(in crate::app) fn reset_workbook_state(&mut self) {
        self.toolkit.workbook_sheet = 0;
        self.toolkit.workbook_selected = None;
        self.toolkit.workbook_edit = None;
        self.toolkit.simple_table_scroll = 0.0;
        self.toolkit.simple_table_scroll_x = 0.0;
        if self.focus == crate::app::Focus::ToolkitCell {
            self.set_focus(crate::app::Focus::Editor);
        }
    }

    /// 把工作簿某个单元格的值写入预览模型，并同步到可编辑的 TSV 输出文档。
    fn workbook_set_cell(&mut self, row: usize, col: usize, value: &str) {
        let text = {
            let Some(SimplePreview::Workbook(workbook)) = self.toolkit.simple_preview.as_mut()
            else {
                return;
            };
            let Some(sheet) = workbook.sheets.get_mut(workbook.active) else {
                return;
            };
            while sheet.rows.len() <= row {
                sheet.rows.push(Vec::new());
            }
            if sheet.rows[row].len() <= col {
                sheet.rows[row].resize(col + 1, String::new());
            }
            if sheet.rows[row][col] == value {
                return;
            }
            sheet.rows[row][col] = value.to_owned();
            let rows = sheet.rows.len();
            let cols = sheet.rows.iter().map(Vec::len).max().unwrap_or(0);
            workbook.read_only = rows > WORKBOOK_MAX_ROWS || cols > WORKBOOK_MAX_COLS;
            workbook.edited = true;
            workbook.summary = workbook_summary(rows, cols, workbook.read_only, workbook.edited);
            office_text_from_workbook(&workbook.sheets)
        };
        if let Some(id) = self.toolkit.generic.output {
            self.doc_replace(id, &text);
        }
    }

    /// 单元格输入框文字变化：即时写回模型与输出文档（与 qraft 输入框即时生效一致）。
    pub(in crate::app) fn workbook_cell_edited(&mut self) {
        let Some((row, col, value)) = self
            .toolkit
            .workbook_edit
            .as_ref()
            .map(|edit| (edit.row, edit.col, edit.field.text().to_owned()))
        else {
            return;
        };
        self.workbook_set_cell(row, col, &value);
    }

    /// 切换工作簿网格当前激活的工作表。
    pub(in crate::app) fn workbook_select_sheet(&mut self, index: usize) {
        self.workbook_commit_edit(None);
        let changed = {
            let Some(SimplePreview::Workbook(workbook)) = self.toolkit.simple_preview.as_mut()
            else {
                return;
            };
            if index >= workbook.sheets.len() {
                return;
            }
            workbook.active = index;
            workbook.selected = None;
            let sheet = &workbook.sheets[index];
            let rows = sheet.rows.len();
            let cols = sheet.rows.iter().map(Vec::len).max().unwrap_or(0);
            workbook.read_only = rows > WORKBOOK_MAX_ROWS || cols > WORKBOOK_MAX_COLS;
            workbook.summary = workbook_summary(rows, cols, workbook.read_only, workbook.edited);
            true
        };
        if changed {
            self.toolkit.workbook_sheet = index;
            self.toolkit.workbook_selected = None;
            self.toolkit.simple_table_scroll = 0.0;
            self.toolkit.simple_table_scroll_x = 0.0;
            self.request_redraw();
        }
    }

    /// 选中工作簿网格中的单元格；可编辑时立即开始编辑（全选原值便于直接替换）。
    pub(in crate::app) fn workbook_select_cell(&mut self, row: usize, col: usize) {
        let state = match self.toolkit.simple_preview.as_ref() {
            Some(SimplePreview::Workbook(workbook)) => {
                let Some(sheet) = workbook.sheets.get(workbook.active) else {
                    return;
                };
                if row >= sheet.rows.len() {
                    return;
                }
                let cols = sheet.rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
                if col >= cols {
                    return;
                }
                let value = sheet
                    .rows
                    .get(row)
                    .and_then(|cells| cells.get(col))
                    .cloned()
                    .unwrap_or_default();
                Some((workbook.read_only, value))
            }
            _ => None,
        };
        let Some((read_only, value)) = state else {
            return;
        };
        if read_only {
            self.toolkit.workbook_selected = Some((row, col));
            self.request_redraw();
            return;
        }
        if self
            .toolkit
            .workbook_edit
            .as_ref()
            .is_some_and(|edit| edit.row == row && edit.col == col)
        {
            self.set_focus(crate::app::Focus::ToolkitCell);
            return;
        }
        self.workbook_commit_edit(None);
        let mut field = TextField::default();
        field.set_text(&value);
        field.select_all();
        self.toolkit.workbook_selected = Some((row, col));
        self.toolkit.workbook_edit = Some(WorkbookCellEdit {
            row,
            col,
            original: value,
            field,
        });
        self.set_focus(crate::app::Focus::ToolkitCell);
        self.request_redraw();
    }

    /// 提交当前单元格编辑；`next` 给出提交后相对移动的行列（Tab 切换到相邻单元格）。
    pub(in crate::app) fn workbook_commit_edit(&mut self, next: Option<(isize, isize)>) {
        let Some(edit) = self.toolkit.workbook_edit.take() else {
            return;
        };
        let value = edit.field.text().to_owned();
        self.workbook_set_cell(edit.row, edit.col, &value);
        if self.focus == crate::app::Focus::ToolkitCell {
            self.set_focus(crate::app::Focus::Editor);
        }
        if let Some((dr, dc)) = next {
            let row = (edit.row as isize + dr).max(0) as usize;
            let col = (edit.col as isize + dc).max(0) as usize;
            self.workbook_select_cell(row, col);
        }
        self.request_redraw();
    }

    /// 取消当前单元格编辑并恢复编辑前的文本。
    pub(in crate::app) fn workbook_cancel_edit(&mut self) {
        let Some(edit) = self.toolkit.workbook_edit.take() else {
            return;
        };
        self.workbook_set_cell(edit.row, edit.col, &edit.original);
        if self.focus == crate::app::Focus::ToolkitCell {
            self.set_focus(crate::app::Focus::Editor);
        }
        self.request_redraw();
    }

    /// 根据当前工具状态生成原生图片预览：二维码、色盲四宫格、PNG 压缩前后对比。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：预览用户通过工具页选择的图片文件"
    )]
    fn compute_simple_preview(&self) -> Option<SimplePreview> {
        let tool = self.toolkit.active?;
        let id = tool.id();
        if self
            .toolkit
            .message
            .as_ref()
            .is_some_and(|message| message.error)
        {
            return None;
        }
        let output = self
            .toolkit
            .generic
            .output
            .and_then(|id| self.doc_text(id))
            .unwrap_or_default();
        match id {
            "qrcode_tool" => {
                if self.toolkit.simple.choices[0] == 1 {
                    if output.trim().is_empty() {
                        return None;
                    }
                    let path = self.toolkit.simple.fields[0].text().trim().to_owned();
                    if path.is_empty() {
                        return None;
                    }
                    return Some(SimplePreview::SourceImage(preview_load(
                        std::path::Path::new(&path),
                        1200,
                    )?));
                }
                if !output.contains("<svg") {
                    return None;
                }
                let input = self.toolkit_docs_text(tool)?;
                if input.is_empty() {
                    return None;
                }
                let ec = winc_toolkit::utility_tools::QrEcLevel::from_index(
                    self.toolkit.simple.choices[1],
                );
                let bytes = winc_toolkit::utility_tools::qrcode_png_with(&input, ec, 256).ok()?;
                winc_preview::image::decode_bytes(&bytes)
                    .ok()
                    .map(SimplePreview::QrCode)
            }
            "color_blindness_simulator" => {
                if !output.contains("Saved:") {
                    return None;
                }
                let path = self.toolkit.simple.fields[0].text().trim().to_owned();
                if path.is_empty() {
                    return None;
                }
                let original = preview_load(std::path::Path::new(&path), 480)?;
                let mut protanopia = original.clone();
                let mut deuteranopia = original.clone();
                let mut tritanopia = original.clone();
                winc_toolkit::extra_tools::color_blindness_rgba(&mut protanopia.rgba, 0).ok()?;
                winc_toolkit::extra_tools::color_blindness_rgba(&mut deuteranopia.rgba, 1).ok()?;
                winc_toolkit::extra_tools::color_blindness_rgba(&mut tritanopia.rgba, 2).ok()?;
                let achromatopsia = if self.toolkit.simple.choices[0] == 3 {
                    let mut achromatopsia = original.clone();
                    winc_toolkit::extra_tools::color_blindness_rgba(&mut achromatopsia.rgba, 3)
                        .ok()?;
                    Some(achromatopsia)
                } else {
                    None
                };
                Some(SimplePreview::ColorBlindness {
                    original,
                    protanopia,
                    deuteranopia,
                    tritanopia,
                    achromatopsia,
                })
            }
            "video_to_gif" => {
                if !output.contains("Saved:") {
                    return None;
                }
                let path = self.toolkit.simple.fields[0].text().trim().to_owned();
                if path.is_empty() {
                    return None;
                }
                let dest = winc_toolkit::extra_tools::video_gif_output_path(&path);
                if !dest.exists() {
                    return None;
                }
                let pixels = preview_load(&dest, 480)?;
                let info = output
                    .lines()
                    .filter(|line| {
                        line.starts_with("Frames:")
                            || line.starts_with("FPS:")
                            || line.starts_with("Range:")
                    })
                    .collect::<Vec<_>>()
                    .join(" · ");
                Some(SimplePreview::SingleImage { pixels, info })
            }
            "png_compressor" => {
                if let Some(table) = preview_batch_table(&output) {
                    return Some(table);
                }
                if !output.contains("Saved:") {
                    return None;
                }
                let path = self.toolkit.simple.fields[0].text().trim().to_owned();
                if path.is_empty() {
                    return None;
                }
                let source = std::path::Path::new(&path);
                let dest = winc_toolkit::extra_tools::png_compressor_output_path(
                    &path,
                    self.toolkit.simple.choices[0] == 1,
                );
                if !source.exists() || !dest.exists() {
                    return None;
                }
                let before = preview_load(source, 360)?;
                let after = preview_load(&dest, 360)?;
                let before_bytes = std::fs::metadata(source).map_or(0, |meta| meta.len());
                let after_bytes = std::fs::metadata(&dest).map_or(0, |meta| meta.len());
                let saving = if before_bytes == 0 {
                    0.0
                } else {
                    (1.0 - after_bytes as f64 / before_bytes as f64) * 100.0
                };
                let colors_used = output.lines().find_map(|line| {
                    line.strip_prefix("Colors used: ")
                        .and_then(|value| value.trim().parse::<usize>().ok())
                });
                Some(SimplePreview::PngCompare {
                    before,
                    before_bytes,
                    after,
                    after_bytes,
                    saving,
                    colors_used,
                })
            }
            "color_converter" => {
                let rows: Vec<(String, String)> = output
                    .lines()
                    .filter_map(|line| line.split_once(": "))
                    .map(|(label, value)| (label.trim().to_owned(), value.trim().to_owned()))
                    .collect();
                let hex = rows
                    .iter()
                    .find(|(label, _)| label.eq_ignore_ascii_case("HEX"))
                    .map(|(_, value)| value.clone())?;
                let shades = preview_shades(&hex)?;
                Some(SimplePreview::Color { hex, shades, rows })
            }
            "pdf_editor" => {
                let workspace = self.toolkit.pdf_workspace.as_ref()?;
                if workspace.pages.is_empty() {
                    return None;
                }
                Some(SimplePreview::Pdf)
            }
            "office_editor" => {
                let source = self.toolkit.simple.fields[0].text().trim().to_owned();
                let ext = std::path::Path::new(&source)
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if matches!(ext.as_str(), "pptx" | "pptm") {
                    let workspace = self.toolkit.pptx_workspace.as_ref()?;
                    if workspace.pages.is_empty() {
                        return None;
                    }
                    return Some(SimplePreview::Pptx);
                }
                if matches!(ext.as_str(), "docx" | "docm" | "dotx" | "dotm") {
                    let pages = self.toolkit.docx_pages.as_ref()?;
                    if pages.pages.is_empty() {
                        return None;
                    }
                    return Some(SimplePreview::Docx);
                }
                if !matches!(ext.as_str(), "xlsx" | "xlsm") {
                    return None;
                }
                if !output.lines().any(|line| line.starts_with("## ")) {
                    return None;
                }
                let table = office_table_from_text(&output).ok()?;
                let original_sheets: std::collections::HashMap<
                    String,
                    Vec<winc_preview::table::Area>,
                > = winc_preview::table::load_workbook(std::path::Path::new(&source))
                    .map(|original| {
                        original
                            .sheets
                            .into_iter()
                            .map(|sheet| (sheet.name.clone(), sheet.merges().to_vec()))
                            .collect()
                    })
                    .unwrap_or_default();
                let sheets: Vec<WorkbookSheet> = table
                    .sheets
                    .into_iter()
                    .map(|sheet| {
                        let rows: Vec<Vec<String>> = (0..sheet.row_count())
                            .map(|row| sheet.row(row).map(str::to_owned).collect())
                            .collect();
                        let merges = original_sheets
                            .get(&sheet.name)
                            .cloned()
                            .unwrap_or_default();
                        WorkbookSheet {
                            name: sheet.name,
                            rows,
                            merges,
                        }
                    })
                    .collect();
                if sheets.is_empty() {
                    return None;
                }
                let active = self.toolkit.workbook_sheet.min(sheets.len() - 1);
                let (rows, cols) = {
                    let sheet = &sheets[active];
                    (
                        sheet.rows.len(),
                        sheet.rows.iter().map(Vec::len).max().unwrap_or(0),
                    )
                };
                let read_only = rows > WORKBOOK_MAX_ROWS || cols > WORKBOOK_MAX_COLS;
                Some(SimplePreview::Workbook(WorkbookPreview {
                    sheets,
                    active,
                    selected: self.toolkit.workbook_selected,
                    summary: workbook_summary(rows, cols, read_only, false),
                    read_only,
                    edited: false,
                }))
            }
            "json_array_table" => {
                let input = self.toolkit_docs_text(tool)?;
                if input.trim().is_empty() {
                    return None;
                }
                let column_label = |index: usize| t!("tools-table-column", n = (index + 1) as u64);
                let (headers, mut rows) =
                    winc_toolkit::converter_tools::json_array_table_data_with_label(
                        &input,
                        self.toolkit.simple.toggles[0],
                        self.toolkit.simple.toggles[1],
                        &column_label,
                    )
                    .ok()?;
                if headers.is_empty() && rows.is_empty() {
                    return None;
                }
                if let Some((column, descending)) = self.toolkit.simple_table_sort
                    && column < headers.len()
                {
                    rows.sort_by(|left, right| {
                        let ordering = table_cell_cmp(
                            left.get(column).map_or("", String::as_str),
                            right.get(column).map_or("", String::as_str),
                        );
                        if descending {
                            ordering.reverse()
                        } else {
                            ordering
                        }
                    });
                }
                let mut summary = t!(
                    "tools-table-summary",
                    rows = rows.len() as u64,
                    cols = headers.len() as u64
                );
                if rows.len() > 2000 {
                    summary.push_str(" · ");
                    summary.push_str(&t!(
                        "tools-table-truncated",
                        shown = 2000_u64,
                        rows = rows.len() as u64
                    ));
                }
                Some(SimplePreview::Table(SimpleTable {
                    headers,
                    rows,
                    summary,
                    sortable: true,
                }))
            }
            "duplicate_detector" => {
                let input = self.toolkit_docs_text(tool)?;
                if input.is_empty() {
                    return None;
                }
                let substring = if self.toolkit.simple.choices[0] == 1 {
                    let parse = |value: &str| -> Option<usize> {
                        let trimmed = value.trim();
                        if trimmed.is_empty() {
                            Some(0)
                        } else {
                            trimmed.parse::<usize>().ok()
                        }
                    };
                    let offset = parse(self.toolkit.simple.fields[0].text())?;
                    let length = parse(self.toolkit.simple.fields[1].text())?;
                    Some((offset, length))
                } else {
                    None
                };
                let rows: Vec<Vec<String>> = winc_toolkit::converter_tools::duplicate_rows(
                    &input,
                    substring,
                    self.toolkit.simple.toggles[0],
                )
                .into_iter()
                .map(|(value, count)| vec![value, count.to_string()])
                .collect();
                let (total, unique, duplicates) =
                    winc_toolkit::converter_tools::duplicate_stats(&input, substring);
                let summary = t!(
                    "tools-table-duplicate-summary",
                    total = total as u64,
                    unique = unique as u64,
                    duplicates = duplicates as u64
                );
                Some(SimplePreview::Table(SimpleTable {
                    headers: vec![
                        t!("tools-table-value").to_owned(),
                        t!("tools-table-count").to_owned(),
                    ],
                    rows,
                    summary,
                    sortable: false,
                }))
            }
            "image_metadata" => {
                let path = self.toolkit.simple.fields[0].text().trim().to_owned();
                if path.is_empty() || output.trim().is_empty() {
                    return None;
                }
                Some(SimplePreview::SourceImage(preview_load(
                    std::path::Path::new(&path),
                    1200,
                )?))
            }
            "number_base_converter"
            | "ip_parser"
            | "ipv4_subnet_calculator"
            | "timestamp_converter"
            | "cron_parser"
            | "certificate_decoder"
            | "public_key_decoder" => {
                let rows = preview_field_rows(&output);
                (!rows.is_empty()).then_some(SimplePreview::Rows { rows })
            }
            "basic_auth_generator" if self.toolkit.simple.choices[0] == 1 => {
                let rows = preview_field_rows(&output);
                (!rows.is_empty()).then_some(SimplePreview::Rows { rows })
            }
            "image_converter" => {
                if let Some(table) = preview_batch_table(&output) {
                    return Some(table);
                }
                if !output.contains("Saved:") || output.contains("Batch:") {
                    return None;
                }
                let path = self.toolkit.simple.fields[0].text().trim().to_owned();
                if path.is_empty() || path.contains(';') {
                    return None;
                }
                let dest = winc_toolkit::extra_tools::image_converter_output_path(
                    &path,
                    self.toolkit.simple.choices[0],
                )?;
                if !dest.exists() {
                    return None;
                }
                let before = preview_load(std::path::Path::new(&path), 360)?;
                let after = preview_load(&dest, 360)?;
                let after_bytes = std::fs::metadata(&dest).map_or(0, |meta| meta.len());
                let format = match self.toolkit.simple.choices[0] {
                    0 => "PNG",
                    1 => "JPEG",
                    2 => "WebP",
                    _ => "BMP",
                };
                let info = format!(
                    "{format} · {}×{} · ~{}",
                    after.width,
                    after.height,
                    format_bytes(after_bytes)
                );
                Some(SimplePreview::ImageCompare {
                    before,
                    after,
                    info,
                })
            }
            _ => None,
        }
    }

    /// 表格预览：点击表头切换排序（升序 → 降序 → 取消），并重置纵向滚动。
    pub(super) fn simple_preview_sort(&mut self, column: usize) {
        let Some(SimplePreview::Table(table)) = self.toolkit.simple_preview.as_ref() else {
            return;
        };
        if !table.sortable || column >= table.headers.len() {
            return;
        }
        self.toolkit.simple_table_sort = match self.toolkit.simple_table_sort {
            Some((existing, false)) if existing == column => Some((column, true)),
            Some((existing, true)) if existing == column => None,
            _ => Some((column, false)),
        };
        self.toolkit.simple_table_scroll = 0.0;
        self.simple_refresh_preview();
    }

    /// 颜色转换预览：点击取值行复制对应文本。
    pub(super) fn simple_preview_copy(&mut self, index: usize) {
        let value = match self.toolkit.simple_preview.as_ref() {
            Some(SimplePreview::Color { rows, .. }) => {
                rows.get(index).map(|(_, value)| value.clone())
            }
            Some(SimplePreview::Rows { rows }) => rows.get(index).map(|(_, value)| value.clone()),
            _ => None,
        };
        let Some(value) = value else {
            return;
        };
        self.set_clipboard(value, false);
        self.flash(t!("tools-copied"));
        self.request_redraw();
    }

    /// 色盲模拟器：导出 protanopia / deuteranopia / tritanopia / achromatopsia 四个文件。
    pub(super) fn color_blindness_export_all(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let source = self.toolkit.simple.fields[0].text().trim().to_owned();
        let result = winc_toolkit::extra_tools::color_blindness_export_all(&source);
        match result {
            Ok(output) => {
                self.toolkit.message = None;
                self.toolkit_write_output(tool, t!("tools-output"), &output, None);
            }
            Err(error) => {
                self.toolkit.message = Some(toolkit_error(error.clone()));
                self.toolkit_write_output(tool, t!("tools-output"), &error, None);
            }
        }
        self.request_redraw();
    }

    /// 时间戳转换器当前时间横幅：复制当前毫秒时间戳。
    pub(super) fn timestamp_copy_now(&mut self) {
        self.set_clipboard(now_millis().to_string(), false);
        self.flash(t!("tools-copied"));
        self.request_redraw();
    }

    /// 表格预览：复制当前排序后的表格为 TSV 或 Markdown。
    pub(super) fn simple_table_copy(&mut self, markdown: bool) {
        let Some(SimplePreview::Table(table)) = self.toolkit.simple_preview.as_ref() else {
            return;
        };
        let text = if markdown {
            simple_table_markdown(table)
        } else {
            simple_table_delimited(table, '\t')
        };
        if text.is_empty() {
            return;
        }
        self.set_clipboard(text, false);
        self.flash(t!("tools-copied"));
        self.request_redraw();
    }

    /// 表格预览：按当前排序导出 CSV（弹出另存为对话框）。
    pub(super) fn simple_table_export_csv(&mut self) {
        if !matches!(self.toolkit.simple_preview, Some(SimplePreview::Table(_))) {
            return;
        }
        self.toolkit.simple_table_export = true;
        self.pick(crate::app::Pick::ToolkitSave {
            name: "table.csv".into(),
        });
    }

    /// 打开一个通用纯文本工具。
    pub(super) fn simple_open(&mut self, tool: ToolId) {
        let id = tool.id();
        let restored = self.toolkit.generic_states.contains_key(id);
        if let Some(snapshot) = self.toolkit.generic_states.get(id).cloned() {
            self.toolkit.simple = snapshot.simple;
            self.toolkit.simple.tool = Some(id);
            self.toolkit.generic = ToolDocs {
                saved_input: snapshot.saved_input,
                saved_aux: snapshot.saved_aux,
                saved_output: snapshot.saved_output,
                ..ToolDocs::default()
            };
        } else {
            self.toolkit.simple.reset(id);
            self.toolkit.generic = ToolDocs::default();
        }
        self.toolkit.simple_auto_due = None;
        self.toolkit.simple_seen_revision = None;
        self.toolkit.simple_meta = None;
        self.toolkit.simple_table_max_scroll = 0.0;
        self.toolkit.simple_table_rect = None;
        self.toolkit.simple_matrix = false;
        self.toolkit.simple_table_export = false;
        self.toolkit.pdf_workspace = None;
        if id == "markdown_editor" {
            self.markdown_ensure_docs();
            if let Some(doc) = self.markdown_active_doc() {
                self.toolkit.generic.saved_input = doc.content.clone();
            }
        }
        if id == "regex_tester" && !restored {
            self.regex_apply_saved_session();
        }
        if matches!(id, "list_comparer" | "xml_xsd_tester") {
            self.toolkit_open_three_pane(tool);
        } else {
            self.toolkit_open_pair(tool, t!("tools-input"), t!("tools-output"), None);
        }
        if auto_run(id) && config_only(id) {
            self.simple_run_impl(false);
        }
        self.simple_refresh_preview();
    }

    /// 执行当前通用工具并写入输出文档。
    pub(super) fn simple_run(&mut self) {
        self.simple_run_impl(true);
    }

    /// 执行通用工具；`record` 为 `false` 时不写入执行历史（用于实时自动执行）。
    pub(super) fn simple_run_impl(&mut self, record: bool) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let id = tool.id();
        if id == "gzip_codec" {
            // 文本模式运行后，之前的文件模式产物不再对应输出，禁止误保存旧字节。
            self.toolkit.gzip_result = None;
        }
        let Some(input) = self.toolkit_docs_text(tool) else {
            if record {
                self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            }
            self.toolkit.simple_preview = None;
            self.toolkit.simple_meta = None;
            return;
        };
        let aux_text = if matches!(id, "list_comparer" | "xml_xsd_tester") {
            self.toolkit
                .generic
                .aux
                .and_then(|id| self.doc_text(id))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let started = Instant::now();
        let choices = self.toolkit.simple.choices;
        let fields =
            std::array::from_fn(|index| self.toolkit.simple.fields[index].text().to_owned());
        let toggles = self.toolkit.simple.toggles;
        let action = self.toolkit.simple.action;
        // 长任务（文件夹扫描 / 批量图像处理 / 真实视频抽帧）放到后台线程执行，并提供进度与取消。
        let long_task = (id == "folder_analyzer" && choices[0] != 2)
            || (id == "hash_calculator" && choices[1] == 1 && !fields[0].trim().is_empty())
            || (id == "png_compressor" && !fields[0].trim().is_empty())
            || (id == "image_converter" && batch_paths(&fields[0]).len() > 1)
            || (id == "video_to_gif"
                && !fields[0].trim().is_empty()
                && !fields[0].trim().to_ascii_lowercase().ends_with(".gif"));
        if long_task {
            if self.toolkit.simple_cancel.is_some() {
                self.toolkit.message = Some(ToolMessage {
                    text: t!("tools-task-running").to_owned(),
                    error: false,
                });
                return;
            }
            let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let progress =
                std::sync::Arc::new(std::sync::Mutex::new(t!("tools-task-running").to_owned()));
            self.toolkit.simple_cancel = Some(std::sync::Arc::clone(&cancel));
            self.toolkit.simple_progress = Some(std::sync::Arc::clone(&progress));
            self.toolkit.message = Some(ToolMessage {
                text: t!("tools-task-running").to_owned(),
                error: false,
            });
            let slot: std::sync::Arc<std::sync::Mutex<Option<Result<String, String>>>> =
                std::sync::Arc::new(std::sync::Mutex::new(None));
            let event = UserEvent::ToolkitSimpleDone {
                tool,
                result: std::sync::Arc::clone(&slot),
                input: input.clone(),
                started,
                record,
            };
            let cancel_worker = std::sync::Arc::clone(&cancel);
            let progress_worker = std::sync::Arc::clone(&progress);
            self.spawn_then(event, move || {
                let progress_cb = |done: usize, total: usize| {
                    if let Ok(mut guard) = progress_worker.lock() {
                        *guard = t!(
                            "tools-task-progress",
                            done = done as u64,
                            total = total as u64
                        );
                    }
                };
                let result = run_isolated(|| {
                    if id == "video_to_gif" {
                        match video_to_gif_media(&fields, Some(&cancel_worker), Some(&progress_cb))
                        {
                            Some(result) => result,
                            None => run_with_hooks(
                                id,
                                &input,
                                &choices,
                                &fields,
                                &toggles,
                                action,
                                Some(&cancel_worker),
                                Some(&progress_cb),
                            ),
                        }
                    } else {
                        run_with_hooks(
                            id,
                            &input,
                            &choices,
                            &fields,
                            &toggles,
                            action,
                            Some(&cancel_worker),
                            Some(&progress_cb),
                        )
                    }
                });
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(result);
                }
            });
            return;
        }
        let result = run_isolated(|| {
            if id == "list_comparer" {
                Ok(winc_toolkit::extra_tools::list_compare_with(
                    &input, &aux_text, choices[0], toggles[0], toggles[1], toggles[2],
                ))
            } else if id == "xml_xsd_tester" && !aux_text.trim().is_empty() {
                winc_toolkit::extra_tools::xml_xsd_validate(&input, &aux_text)
            } else if id == "video_to_gif" {
                match video_to_gif_media(&fields, None, None) {
                    Some(result) => result,
                    None => run(id, &input, &choices, &fields, &toggles, action),
                }
            } else {
                run(id, &input, &choices, &fields, &toggles, action)
            }
        });
        match result {
            Ok(output) => {
                // 重复检测的去重动作写回输入文档，随后用去重后的输入刷新统计表格。
                if id == "duplicate_detector" && action.unwrap_or(0) == 1 {
                    if let Some(input_doc) = self.toolkit.generic.input {
                        self.doc_replace(input_doc, &output);
                    }
                    self.toolkit.simple.action = Some(0);
                    self.toolkit.simple_seen_revision = None;
                    if record {
                        self.toolkit_record_execution_history(
                            tool,
                            &input,
                            &output,
                            started.elapsed(),
                        );
                    }
                    self.simple_run_impl(false);
                    prefs::schedule_save(self);
                    return;
                }
                self.toolkit.message = None;
                if id == "office_editor" {
                    self.office_set_paragraph_mode(false);
                }
                self.toolkit_write_output(tool, t!("tools-output"), &output, None);
                let elapsed = started.elapsed();
                self.toolkit.simple_meta = if id == "password_generator" {
                    password_strength_text(&fields, &toggles)
                } else if id == "gzip_codec" && choices[0] == 0 {
                    gzip_ratio_text(&input, &output)
                } else if id == "yaml_formatter" {
                    if input.trim().is_empty() {
                        None
                    } else {
                        let (docs, keys, depth) = winc_toolkit::formatter_tools::yaml_stats(&input);
                        Some(t!(
                            "tools-yaml-stats",
                            docs = docs as u64,
                            keys = keys as u64,
                            depth = depth as u64
                        ))
                    }
                } else {
                    Some(output_meta_text(&input, fields[0].trim(), &output, elapsed))
                };
                if record {
                    self.toolkit_record_execution_history(tool, &input, &output, elapsed);
                }
                prefs::schedule_save(self);
                self.simple_refresh_preview();
            }
            Err(_error) if !record && input.trim().is_empty() => {
                self.toolkit.message = None;
                self.toolkit.simple_preview = None;
                self.toolkit.simple_meta = None;
            }
            Err(error) => {
                self.toolkit.message = Some(toolkit_error(error.clone()));
                self.toolkit_write_output(tool, t!("tools-output"), &error, None);
                self.toolkit.simple_preview = None;
                self.toolkit.simple_meta = None;
            }
        }
    }

    /// 自动执行当前通用工具；输入为空时清空输出与提示（与 qraft 空态一致）。
    pub(super) fn simple_auto_run(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let id = tool.id();
        if !auto_run(id) {
            return;
        }
        // 二维码扫描模式以图片路径字段为输入，不随空白文本编辑器自动扫描。
        if id == "qrcode_tool" && self.toolkit.simple.choices[0] == 1 {
            if self.toolkit.simple.fields[0].text().trim().is_empty() {
                self.toolkit.message = None;
                self.toolkit.simple_preview = None;
                self.toolkit.simple_meta = None;
                self.toolkit_write_output(tool, t!("tools-output"), "", None);
                return;
            }
            self.simple_run_impl(true);
            return;
        }
        if !config_only(id) {
            // 正则的解释 / 调试 / 代码生成 / 单元测试视图不依赖输入文档文本。
            let input_optional = id == "regex_tester" && self.toolkit.simple.choices[1] != 0;
            let input = self.toolkit_docs_text(tool).unwrap_or_default();
            if !input_optional && input.trim().is_empty() {
                self.toolkit.message = None;
                self.toolkit.simple_preview = None;
                self.toolkit.simple_meta = None;
                self.toolkit_write_output(tool, t!("tools-output"), "", None);
                return;
            }
        }
        self.simple_run_impl(true);
    }

    /// 输入框内容变化后触发自动执行（由字段编辑逻辑调用）。
    pub(crate) fn simple_field_edited(&mut self) {
        if self.toolkit.active == Some(ToolId::Generic("pdf_editor"))
            && matches!(self.focus, Focus::ToolkitOption(4 | 5))
        {
            self.mark_pdf_tab_dirty();
        }
        if self.toolkit.active == Some(ToolId::Generic("regex_tester")) {
            self.regex_sync_session();
        }
        self.simple_auto_run();
    }

    /// Markdown 粘贴图片资源：把剪贴板图片保存到应用数据目录 `markdown_assets/`，
    /// 以 `img-<hex>.<ext>` 命名并插入 `mdasset:` 引用（与 qraft 同命名空间）。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：剪贴板图片文件来自本机路径"
    )]
    pub(super) fn markdown_paste_asset(&mut self) {
        if let Some(png) = self.clipboard.png() {
            self.markdown_insert_asset("png", png);
            return;
        }
        for file in self.clipboard_files() {
            let Some(ext) = file
                .extension()
                .and_then(|ext| ext.to_str())
                .map(str::to_ascii_lowercase)
            else {
                continue;
            };
            if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") {
                continue;
            }
            let Ok(bytes) = std::fs::read(&file) else {
                continue;
            };
            self.markdown_insert_asset(&ext, bytes);
            return;
        }
        self.toolkit.message = Some(toolkit_error(
            "clipboard has no image (copy a screenshot first)".to_owned(),
        ));
        self.request_redraw();
    }

    /// PDF 原位写回：把当前表单值 JSON 与标注 JSON 应用到源文件并覆盖保存。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：PDF 来自用户输入的本机路径"
    )]
    pub(super) fn pdf_save_in_place(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let source = self.toolkit.simple.fields[0].text().trim().to_owned();
        let values_json = self.toolkit.simple.fields[4].text().trim().to_owned();
        let overlay_json = self.toolkit.simple.fields[5].text().trim().to_owned();
        let result: Result<String, String> = (|| {
            if source.is_empty() {
                return Err("choose a PDF file first".into());
            }
            let mut bytes = std::fs::read(&source).map_err(|error| format!("read PDF: {error}"))?;
            let mut notes = Vec::new();
            if !values_json.is_empty() {
                let values: std::collections::BTreeMap<String, String> =
                    serde_json::from_str(&values_json)
                        .map_err(|error| format!("invalid form values JSON: {error}"))?;
                let outcome = winc_toolkit::pdf_form::apply_values(&bytes, &values)?;
                bytes = outcome.bytes;
                if !outcome.errors.is_empty() {
                    notes.push(format!("form errors: {}", outcome.errors.len()));
                }
            }
            if !overlay_json.is_empty() {
                let items = winc_toolkit::pdf_overlay::parse_overlay_json(&overlay_json)?;
                let outcome = winc_toolkit::pdf_overlay::apply_overlays(&bytes, &items)?;
                bytes = outcome.bytes;
                if !outcome.errors.is_empty() {
                    notes.push(format!("overlay skipped: {}", outcome.errors.len()));
                }
            }
            winc_config::files::write_private(std::path::Path::new(&source), &bytes)
                .map_err(|error| format!("write PDF: {error}"))?;
            let suffix = if notes.is_empty() {
                String::new()
            } else {
                format!("\n{}", notes.join("\n"))
            };
            Ok(format!("Saved in place: {source}{suffix}"))
        })();
        let saved = result.is_ok();
        self.pdf_finish_action(tool, result);
        if saved {
            self.clear_pdf_tab_dirty();
        }
    }

    /// 导出 PDF 文本层为文本文件（默认源文件旁 `-text.txt` 或输出字段指定）。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：PDF 来自用户输入的本机路径"
    )]
    pub(super) fn pdf_export_text(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let source = self.toolkit.simple.fields[0].text().trim().to_owned();
        let range = self.toolkit.simple.fields[1].text().trim().to_owned();
        let output = self.toolkit.simple.fields[3].text().trim().to_owned();
        let result: Result<String, String> = (|| {
            if source.is_empty() {
                return Err("choose a PDF file first".into());
            }
            let bytes = std::fs::read(&source).map_err(|error| format!("read PDF: {error}"))?;
            let text = winc_toolkit::pdf_edit::extract_text_by_range(&bytes, &range)?;
            let dest = pdf_output_path(&source, &output, "-text.txt");
            winc_config::files::write_private(&dest, text.as_bytes())
                .map_err(|error| format!("write text: {error}"))?;
            Ok(format!("Saved: {}\nBytes: {}", dest.display(), text.len()))
        })();
        self.pdf_finish_action(tool, result);
    }

    /// 当前 Office 文档是否处于段落编辑模式。
    fn office_paragraph_mode(&self) -> bool {
        self.toolkit
            .simple_file_tabs
            .get("office_editor")
            .and_then(|tabs| tabs.tabs.get(tabs.active))
            .is_some_and(|tab| tab.paragraph_mode)
    }

    /// 设置当前 Office 文档的段落编辑模式。
    fn office_set_paragraph_mode(&mut self, mode: bool) {
        if let Some(tab) = self
            .toolkit
            .simple_file_tabs
            .get_mut("office_editor")
            .and_then(|tabs| tabs.tabs.get_mut(tabs.active))
        {
            tab.paragraph_mode = mode;
        }
    }

    /// 在 Word 的 Markdown 输出与段落列表（每行一个真实段落）之间切换。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：Office 文件来自用户输入的本机路径"
    )]
    pub(super) fn office_toggle_paragraph_edit(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        if tool != ToolId::Generic("office_editor") {
            return;
        }
        let source = self.toolkit.simple.fields[0].text().trim().to_owned();
        let enter = !self.office_paragraph_mode();
        let result: Result<String, String> = (|| {
            if source.is_empty() {
                return Err("choose an Office file first".into());
            }
            let path = std::path::Path::new(&source);
            let ext = path
                .extension()
                .and_then(|extension| extension.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !matches!(ext.as_str(), "docx" | "docm" | "dotx" | "dotm") {
                return Err(t!("tools-office-paragraph-unsupported").to_owned());
            }
            let bytes = std::fs::read(path).map_err(|error| format!("read docx: {error}"))?;
            if enter {
                Ok(winc_preview::docx::extract_paragraphs(&bytes)?.join("\n"))
            } else {
                Ok(winc_preview::docx::convert(&bytes)?.markdown)
            }
        })();
        match result {
            Ok(output) => {
                self.office_set_paragraph_mode(enter);
                self.toolkit.message = enter.then(|| ToolMessage {
                    text: t!("tools-office-paragraph-mode").to_owned(),
                    error: false,
                });
                self.toolkit_write_output(tool, t!("tools-output"), &output, None);
                self.toolkit.simple_meta = None;
                self.simple_refresh_preview();
            }
            Err(error) => {
                self.toolkit.message = Some(toolkit_error(error));
            }
        }
        self.request_redraw();
    }

    /// Office 原位写回：xlsx 由可编辑输出重建工作簿，docx 由可编辑文本输出重建文档。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：Office 文件来自用户输入的本机路径"
    )]
    pub(super) fn office_save_in_place(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let source = self.toolkit.simple.fields[0].text().trim().to_owned();
        let text = self
            .toolkit
            .generic
            .output
            .and_then(|id| self.doc_text(id))
            .unwrap_or_default();
        let result: Result<String, String> = (|| {
            if source.is_empty() {
                return Err("choose an Office file first".into());
            }
            let path = std::path::Path::new(&source);
            let ext = path
                .extension()
                .and_then(|extension| extension.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let bytes = match ext.as_str() {
                "xlsx" | "xlsm" => {
                    // 由当前可编辑输出重建工作簿，保留用户对单元格/工作表名的修改。
                    let table = office_table_from_text(&text)?;
                    winc_preview::table::write_xlsx(&table)
                        .ok_or_else(|| "failed to encode xlsx".to_owned())?
                }
                "docx" | "docm" | "dotx" | "dotm" => {
                    if text.trim().is_empty() {
                        return Err("no text output to save back".into());
                    }
                    let original =
                        std::fs::read(path).map_err(|error| format!("read docx: {error}"))?;
                    if self.office_paragraph_mode() {
                        let paragraphs: Vec<String> = text.split('\n').map(str::to_owned).collect();
                        winc_preview::docx::rewrite_paragraphs(&original, &paragraphs)?
                    } else {
                        let converted = winc_preview::docx::convert(&original)?;
                        if text.trim_end_matches('\n') == converted.markdown.trim_end_matches('\n')
                        {
                            original
                        } else {
                            winc_preview::docx::patch_docx(&original, &text)?
                        }
                    }
                }
                _ => return Err(format!("in-place save is not supported for .{ext}")),
            };
            winc_config::files::write_private(path, &bytes)
                .map_err(|error| format!("write Office file: {error}"))?;
            Ok(format!("Saved in place: {source}"))
        })();
        self.pdf_finish_action(tool, result);
    }
    /// PDF 页面导出为图片：按页面范围与倍率渲染并写到 PDF 同目录的 `-page-N.png/.jpg`。
    pub(super) fn pdf_export_pages(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let source = self.toolkit.simple.fields[0].text().trim().to_owned();
        let range = self.toolkit.simple.fields[1].text().trim().to_owned();
        let scale_text = self.toolkit.simple.fields[2].text().trim().to_owned();
        let format = self.toolkit.simple.choices[0];
        let result: Result<String, String> = (|| {
            if source.is_empty() {
                return Err("choose a PDF file first".into());
            }
            let source_path = std::path::Path::new(&source);
            let document = winc_preview::pdf::Document::open(source_path)?;
            let pages =
                winc_toolkit::extra_tools::parse_page_range(&range, document.pages().len())?;
            let scale = if scale_text.is_empty() {
                1.0_f64
            } else {
                scale_text
                    .parse::<f64>()
                    .map_err(|_| "output scale must be a number".to_owned())?
            };
            if !scale.is_finite() || !(0.25..=4.0).contains(&scale) {
                return Err("output scale must be between 0.25 and 4".into());
            }
            let stem = source_path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("output");
            let mut saved = Vec::new();
            for index in pages {
                let page = &document.pages()[index];
                let width = (page.width * scale).round().max(1.0) as u32;
                let height = (page.height * scale).round().max(1.0) as u32;
                let pixels = document.render(index, width, height)?;
                let (extension, bytes) = if format == 1 {
                    (
                        "jpg",
                        winc_toolkit::extra_tools::encode_rgba_jpeg(
                            pixels.width,
                            pixels.height,
                            &pixels.rgba,
                        )?,
                    )
                } else {
                    (
                        "png",
                        winc_toolkit::extra_tools::encode_rgba_png(
                            pixels.width,
                            pixels.height,
                            &pixels.rgba,
                        )?,
                    )
                };
                let dest =
                    source_path.with_file_name(format!("{stem}-page-{}.{extension}", index + 1));
                winc_config::files::write_private(&dest, &bytes)
                    .map_err(|error| format!("write image: {error}"))?;
                saved.push(dest.display().to_string());
            }
            let mut report = format!("Exported: {} image(s)", saved.len());
            for path in saved {
                use std::fmt::Write as _;
                let _ = write!(report, "\n- {path}");
            }
            Ok(report)
        })();
        match result {
            Ok(output) => {
                self.toolkit.message = None;
                self.toolkit_write_output(tool, t!("tools-output"), &output, None);
            }
            Err(error) => {
                self.toolkit.message = Some(toolkit_error(error.clone()));
                self.toolkit_write_output(tool, t!("tools-output"), &error, None);
            }
        }
        self.request_redraw();
    }

    /// 提取 PDF 指定页面为新文件（输出字段为空时写到源文件旁的 `-extracted.pdf`）。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：PDF 来自用户输入的本机路径"
    )]
    pub(super) fn pdf_extract_pages(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let source = self.toolkit.simple.fields[0].text().trim().to_owned();
        let range = self.toolkit.simple.fields[1].text().trim().to_owned();
        let output = self.toolkit.simple.fields[3].text().trim().to_owned();
        let result: Result<String, String> = (|| {
            if source.is_empty() {
                return Err("choose a PDF file first".into());
            }
            let bytes = std::fs::read(&source).map_err(|error| format!("read PDF: {error}"))?;
            let (extracted, count) =
                winc_toolkit::pdf_edit::extract_pages_by_range(&bytes, &range)?;
            let source_path = std::path::Path::new(&source);
            let dest = if output.is_empty() {
                let stem = source_path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or("output");
                source_path.with_file_name(format!("{stem}-extracted.pdf"))
            } else {
                std::path::PathBuf::from(output)
            };
            winc_config::files::write_private(&dest, &extracted)
                .map_err(|error| format!("write PDF: {error}"))?;
            Ok(format!(
                "Extracted: {count} page(s)\nSaved: {}",
                dest.display()
            ))
        })();
        self.pdf_finish_action(tool, result);
    }

    /// 合并多个 PDF 文件（字段 0 用 `;` 分隔）；输出字段为空时写到首个文件旁的 `merged.pdf`。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：PDF 来自用户输入的本机路径"
    )]
    pub(super) fn pdf_merge_files(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let field = self.toolkit.simple.fields[0].text().to_owned();
        let output = self.toolkit.simple.fields[3].text().trim().to_owned();
        let result: Result<String, String> = (|| {
            let paths = batch_paths(&field);
            if paths.len() < 2 {
                return Err("merge needs at least two PDF files separated by ';'".into());
            }
            let mut documents = Vec::with_capacity(paths.len());
            for path in &paths {
                let bytes = std::fs::read(path).map_err(|error| format!("read {path}: {error}"))?;
                documents.push(bytes);
            }
            let merged = winc_toolkit::pdf_edit::merge_documents(&documents)?;
            let dest = if output.is_empty() {
                std::path::Path::new(paths[0])
                    .parent()
                    .map(|dir| dir.join("merged.pdf"))
                    .unwrap_or_else(|| std::path::PathBuf::from("merged.pdf"))
            } else {
                std::path::PathBuf::from(output)
            };
            winc_config::files::write_private(&dest, &merged)
                .map_err(|error| format!("write PDF: {error}"))?;
            Ok(format!(
                "Merged: {} file(s)\nSaved: {}",
                paths.len(),
                dest.display()
            ))
        })();
        self.pdf_finish_action(tool, result);
    }

    fn pdf_finish_action(&mut self, tool: ToolId, result: Result<String, String>) {
        match result {
            Ok(output) => {
                self.toolkit.message = None;
                self.toolkit_write_output(tool, t!("tools-output"), &output, None);
            }
            Err(error) => {
                self.toolkit.message = Some(toolkit_error(error.clone()));
                self.toolkit_write_output(tool, t!("tools-output"), &error, None);
            }
        }
        self.request_redraw();
    }

    /// 读取 PDF `AcroForm` 表单域并输出清单。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：PDF 来自用户输入的本机路径"
    )]
    pub(super) fn pdf_read_form(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let source = self.toolkit.simple.fields[0].text().trim().to_owned();
        let result: Result<String, String> = (|| {
            if source.is_empty() {
                return Err("choose a PDF file first".into());
            }
            let bytes = std::fs::read(&source).map_err(|error| format!("read PDF: {error}"))?;
            let fields = winc_toolkit::pdf_form::extract_fields(&bytes)?;
            Ok(winc_toolkit::pdf_form::fields_text(&fields))
        })();
        self.pdf_finish_action(tool, result);
    }

    /// 按 JSON 对象写回 PDF 表单域，另存为 `-filled.pdf`（或输出字段指定的文件）。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：PDF 来自用户输入的本机路径"
    )]
    pub(super) fn pdf_fill_form(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let source = self.toolkit.simple.fields[0].text().trim().to_owned();
        let values_json = self.toolkit.simple.fields[4].text().trim().to_owned();
        let output = self.toolkit.simple.fields[3].text().trim().to_owned();
        let result: Result<String, String> = (|| {
            if source.is_empty() {
                return Err("choose a PDF file first".into());
            }
            let values: std::collections::BTreeMap<String, String> =
                serde_json::from_str(&values_json)
                    .map_err(|error| format!("invalid form values JSON: {error}"))?;
            let bytes = std::fs::read(&source).map_err(|error| format!("read PDF: {error}"))?;
            let outcome = winc_toolkit::pdf_form::apply_values(&bytes, &values)?;
            let dest = pdf_output_path(&source, &output, "-filled.pdf");
            winc_config::files::write_private(&dest, &outcome.bytes)
                .map_err(|error| format!("write PDF: {error}"))?;
            let mut report = format!(
                "Saved: {}\nFields written: {}",
                dest.display(),
                values.len()
            );
            if !outcome.errors.is_empty() {
                use std::fmt::Write as _;
                let _ = write!(report, "\nErrors: {}", outcome.errors.len());
                for error in outcome.errors {
                    let _ = write!(report, "\n- {error}");
                }
            }
            Ok(report)
        })();
        self.pdf_finish_action(tool, result);
    }

    /// 按 JSON 数组在 PDF 上叠加文本/便签/高亮/删除线标注，另存为 `-annotated.pdf`。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：PDF 来自用户输入的本机路径"
    )]
    pub(super) fn pdf_annotate(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let source = self.toolkit.simple.fields[0].text().trim().to_owned();
        let overlay_json = self.toolkit.simple.fields[5].text().trim().to_owned();
        let output = self.toolkit.simple.fields[3].text().trim().to_owned();
        let result: Result<String, String> = (|| {
            if source.is_empty() {
                return Err("choose a PDF file first".into());
            }
            let items = winc_toolkit::pdf_overlay::parse_overlay_json(&overlay_json)?;
            let bytes = std::fs::read(&source).map_err(|error| format!("read PDF: {error}"))?;
            let outcome = winc_toolkit::pdf_overlay::apply_overlays(&bytes, &items)?;
            let dest = pdf_output_path(&source, &output, "-annotated.pdf");
            winc_config::files::write_private(&dest, &outcome.bytes)
                .map_err(|error| format!("write PDF: {error}"))?;
            let mut report = format!("Saved: {}\nAnnotations: {}", dest.display(), items.len());
            if !outcome.errors.is_empty() {
                use std::fmt::Write as _;
                let _ = write!(report, "\nSkipped: {}", outcome.errors.len());
                for error in outcome.errors {
                    let _ = write!(report, "\n- {error}");
                }
            }
            Ok(report)
        })();
        self.pdf_finish_action(tool, result);
    }

    /// 把当前 Office 工作簿导出为最小可用 xlsx（默认写源文件旁 `-export.xlsx`）。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：Office 文件来自用户输入的本机路径"
    )]
    pub(super) fn office_export_xlsx(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let source = self.toolkit.simple.fields[0].text().trim().to_owned();
        let output = self.toolkit.simple.fields[1].text().trim().to_owned();
        let text = self
            .toolkit
            .generic
            .output
            .and_then(|id| self.doc_text(id))
            .unwrap_or_default();
        let result: Result<String, String> = (|| {
            if source.is_empty() {
                return Err("choose an Office file first".into());
            }
            let table = office_table_from_text(&text)?;
            let bytes = winc_preview::table::write_xlsx(&table)
                .ok_or_else(|| "failed to encode xlsx".to_owned())?;
            let dest = pdf_output_path(&source, &output, "-export.xlsx");
            winc_config::files::write_private(&dest, &bytes)
                .map_err(|error| format!("write xlsx: {error}"))?;
            Ok(format!(
                "Saved: {}\nSheets: {}",
                dest.display(),
                table.sheets.len()
            ))
        })();
        self.pdf_finish_action(tool, result);
    }

    /// 把当前文本输出（Markdown/纯文本）导出为最小可用 docx（默认写源文件旁 `-export.docx`）。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：Office 文件来自用户输入的本机路径"
    )]
    pub(super) fn office_export_docx(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let source = self.toolkit.simple.fields[0].text().trim().to_owned();
        let output = self.toolkit.simple.fields[1].text().trim().to_owned();
        let text = self
            .toolkit
            .generic
            .output
            .and_then(|id| self.doc_text(id))
            .unwrap_or_default();
        let result: Result<String, String> = (|| {
            if source.is_empty() {
                return Err("choose an Office file first".into());
            }
            if text.trim().is_empty() {
                return Err("no text output to export; open a docx file first".into());
            }
            let source_path = std::path::Path::new(&source);
            let ext = source_path
                .extension()
                .and_then(|extension| extension.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let bytes = if matches!(ext.as_str(), "docx" | "docm" | "dotx" | "dotm")
                && source_path.is_file()
            {
                let original =
                    std::fs::read(source_path).map_err(|error| format!("read docx: {error}"))?;
                if self.office_paragraph_mode() {
                    let paragraphs: Vec<String> = text.split('\n').map(str::to_owned).collect();
                    winc_preview::docx::rewrite_paragraphs(&original, &paragraphs)?
                } else {
                    let converted = winc_preview::docx::convert(&original)?;
                    if text.trim_end_matches('\n') == converted.markdown.trim_end_matches('\n') {
                        original
                    } else {
                        winc_preview::docx::patch_docx(&original, &text)?
                    }
                }
            } else {
                winc_preview::docx::write_docx_from_markdown(&text)
                    .ok_or_else(|| "failed to encode docx".to_owned())?
            };
            let dest = pdf_output_path(&source, &output, "-export.docx");
            winc_config::files::write_private(&dest, &bytes)
                .map_err(|error| format!("write docx: {error}"))?;
            Ok(format!("Saved: {}", dest.display()))
        })();
        self.pdf_finish_action(tool, result);
    }

    /// 请求取消正在运行的后台长任务。
    pub(super) fn simple_cancel_task(&mut self) {
        if let Some(flag) = self.toolkit.simple_cancel.as_ref() {
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
            self.toolkit.message = Some(ToolMessage {
                text: t!("tools-task-cancelling").to_owned(),
                error: false,
            });
            self.request_redraw();
        }
    }

    /// 后台长任务完成：清理运行状态、写入输出并记录历史。
    pub(in crate::app) fn toolkit_simple_finished(
        &mut self,
        tool: ToolId,
        slot: std::sync::Arc<std::sync::Mutex<Option<Result<String, String>>>>,
        input: String,
        started: Instant,
        record: bool,
    ) {
        self.toolkit.simple_cancel = None;
        self.toolkit.simple_progress = None;
        let result = slot
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
            .unwrap_or_else(|| Err("background task did not produce a result".into()));
        if self.toolkit.active != Some(tool) {
            self.request_redraw();
            return;
        }
        match result {
            Ok(output) => {
                self.toolkit.message = None;
                self.toolkit_write_output(tool, t!("tools-output"), &output, None);
                let elapsed = started.elapsed();
                let field = self.toolkit.simple.fields[0].text().trim();
                self.toolkit.simple_meta = Some(output_meta_text(&input, field, &output, elapsed));
                if record {
                    self.toolkit_record_execution_history(tool, &input, &output, elapsed);
                }
                prefs::schedule_save(self);
            }
            Err(error) => {
                self.toolkit.message = Some(toolkit_error(error.clone()));
                self.toolkit_write_output(tool, t!("tools-output"), &error, None);
                self.toolkit.simple_preview = None;
                self.toolkit.simple_meta = None;
            }
        }
        self.simple_refresh_preview();
        self.request_redraw();
    }

    /// 打开文件类工具（PDF / Office）的文档标签：同路径复用并激活，否则新建标签。
    pub(super) fn simple_file_tab_open(&mut self, tool: &'static str, path: &std::path::Path) {
        self.reset_workbook_state();
        self.toolkit.pdf_workspace = None;
        self.toolkit.pptx_workspace = None;
        self.toolkit.docx_pages = None;
        self.simple_file_tab_sync(tool);
        let path_text = path.to_string_lossy().into_owned();
        let mut state = SimpleToolState::default();
        state.reset(tool);
        state.fields[0].set_text(&path_text);
        let entry = self.toolkit.simple_file_tabs.entry(tool).or_default();
        let index = if let Some(index) = entry
            .tabs
            .iter()
            .position(|tab| same_file_path(&tab.path, &path_text))
        {
            entry.tabs[index].path = path_text;
            index
        } else {
            entry.tabs.push(SimpleFileTab {
                path: path_text,
                fields: state.fields,
                output: String::new(),
                paragraph_mode: false,
                dirty: false,
            });
            entry.tabs.len() - 1
        };
        entry.active = index;
        self.simple_file_tab_apply(tool);
        // 重新打开同一文件时刷新内容，与 qraft 的同路径复用即刷新一致。
        self.simple_run_impl(false);
        self.request_redraw();
    }

    /// 把当前字段与输出写回当前活动标签，供切换或关闭前保存。
    pub(super) fn simple_file_tab_sync(&mut self, tool: &'static str) {
        let fields = self.toolkit.simple.fields.clone();
        let output = self
            .toolkit
            .generic
            .output
            .and_then(|id| self.doc_text(id))
            .unwrap_or_default();
        if let Some(tabs) = self.toolkit.simple_file_tabs.get_mut(tool)
            && let Some(tab) = tabs.tabs.get_mut(tabs.active)
        {
            tab.fields = fields;
            tab.output = output;
        }
    }

    /// 把活动标签的字段与输出加载回工具状态。
    pub(super) fn simple_file_tab_apply(&mut self, tool: &'static str) {
        let Some(tab) = self
            .toolkit
            .simple_file_tabs
            .get(tool)
            .and_then(|tabs| tabs.tabs.get(tabs.active))
            .cloned()
        else {
            return;
        };
        self.toolkit.simple.fields = tab.fields;
        self.toolkit.simple_seen_revision = None;
        self.toolkit.simple_auto_due = None;
        self.toolkit.message = None;
        if tab.output.is_empty() {
            self.simple_run_impl(false);
        } else {
            self.toolkit_write_output(ToolId::Generic(tool), t!("tools-output"), &tab.output, None);
        }
    }

    /// 切换文件类工具的文档标签。
    pub(super) fn simple_file_tab_switch(&mut self, index: usize) {
        let Some(ToolId::Generic(id)) = self.toolkit.active else {
            return;
        };
        if !uses_file_tabs(id) {
            return;
        }
        let Some(tabs) = self.toolkit.simple_file_tabs.get(id) else {
            return;
        };
        if index >= tabs.tabs.len() || index == tabs.active {
            return;
        }
        self.reset_workbook_state();
        self.toolkit.pdf_workspace = None;
        self.toolkit.pptx_workspace = None;
        self.toolkit.docx_pages = None;
        self.simple_file_tab_sync(id);
        if let Some(tabs) = self.toolkit.simple_file_tabs.get_mut(id) {
            tabs.active = index;
        }
        self.simple_file_tab_apply(id);
        self.simple_refresh_preview();
        self.request_redraw();
    }

    /// 关闭文件类工具的一个文档标签；全部关闭后回到空状态。
    pub(super) fn simple_file_tab_close(&mut self, index: usize) {
        let Some(ToolId::Generic(id)) = self.toolkit.active else {
            return;
        };
        if !uses_file_tabs(id) {
            return;
        }
        if id == "pdf_editor" {
            self.simple_file_tab_sync(id);
            let dirty = self
                .toolkit
                .simple_file_tabs
                .get(id)
                .and_then(|tabs| tabs.tabs.get(index))
                .is_some_and(|tab| tab.dirty);
            if dirty {
                let path = self
                    .toolkit
                    .simple_file_tabs
                    .get(id)
                    .and_then(|tabs| tabs.tabs.get(index))
                    .map_or(String::new(), |tab| tab.path.clone());
                let title = std::path::Path::new(&path)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or(path);
                let message = t!("tools-pdf-close-title", title = title.as_str());
                let detail = t!("tools-pdf-close-dirty-desc");
                let buttons = vec![
                    crate::app::lifecycle::alert::AlertButton::new(t!("tools-pdf-save")),
                    crate::app::lifecycle::alert::AlertButton::destructive(t!("tools-pdf-discard")),
                    crate::app::lifecycle::alert::AlertButton::cancel(t!("common-cancel")),
                ];
                self.show_alert(
                    &message,
                    detail,
                    buttons,
                    None,
                    move |choice, _| match choice {
                        0 => Some(crate::app::UserEvent::ToolkitPdfSaveClose(index)),
                        1 => Some(crate::app::UserEvent::ToolkitPdfClose(index)),
                        _ => None,
                    },
                );
                self.request_redraw();
                return;
            }
        }
        self.simple_file_tab_close_now(index);
    }

    /// 直接关闭文件类工具的标签（不弹未保存确认）。
    pub(super) fn simple_file_tab_close_now(&mut self, index: usize) {
        let Some(ToolId::Generic(id)) = self.toolkit.active else {
            return;
        };
        if !uses_file_tabs(id) {
            return;
        }
        self.reset_workbook_state();
        self.toolkit.pdf_workspace = None;
        self.toolkit.pptx_workspace = None;
        self.toolkit.docx_pages = None;
        self.simple_file_tab_sync(id);
        let remaining = {
            let Some(tabs) = self.toolkit.simple_file_tabs.get_mut(id) else {
                return;
            };
            if index >= tabs.tabs.len() {
                return;
            }
            let old_active = tabs.active;
            tabs.tabs.remove(index);
            let len = tabs.tabs.len();
            if len == 0 {
                tabs.active = 0;
            } else if index < old_active {
                tabs.active = old_active - 1;
            } else if index == old_active {
                tabs.active = index.min(len - 1);
            } else {
                tabs.active = old_active;
            }
            len
        };
        if remaining == 0 {
            self.toolkit.simple = SimpleToolState::default();
            self.toolkit.simple.reset(id);
            self.toolkit.simple_seen_revision = None;
            self.toolkit.simple_auto_due = None;
            self.toolkit.simple_preview = None;
            self.toolkit.simple_meta = None;
            self.toolkit.message = None;
            self.toolkit_write_output(ToolId::Generic(id), t!("tools-output"), "", None);
        } else {
            self.simple_file_tab_apply(id);
        }
        self.simple_refresh_preview();
        self.request_redraw();
    }

    /// 打开颜色转换器的取色器浮窗；当前颜色若为 HEX 则作为初始色，否则从黑色开始。
    pub(super) fn simple_open_color_picker(&mut self) {
        let Some(input) = self.toolkit.generic.input else {
            return;
        };
        let Some(text) = self.doc_text(input) else {
            return;
        };
        if let Some(index) = self
            .editor
            .index_of(input)
            .filter(|index| *index < self.editor.tab_count())
        {
            self.editor.active = Some(index);
        }
        let rgba = parse_hex_rgba(text.trim()).unwrap_or([0, 0, 0, 255]);
        let len = text.chars().count();
        let anchor = self
            .toolkit
            .simple_color_picker_anchor
            .unwrap_or_else(|| Rect::new(0.0, 0.0, 1.0, 1.0));
        self.open_toolkit_color_picker(input, 0..len, rgba, anchor);
        self.request_redraw();
    }

    /// 清空通用工具的输入、输出与与输入相关的配置字段（与 qraft 清空动作一致）。
    pub(super) fn simple_clear_input(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        if let Some(input) = self.toolkit.generic.input {
            self.doc_replace(input, "");
        }
        if tool.id() == "list_comparer"
            && let Some(aux) = self.toolkit.generic.aux
        {
            self.doc_replace(aux, "");
        }
        if tool.id() == "xml_xsd_tester"
            && let Some(aux) = self.toolkit.generic.aux
        {
            self.doc_replace(aux, "");
        }
        // 密钥、文件路径类字段随 Ctrl/Cmd+L 一并清空，避免残留敏感信息。
        match tool.id() {
            "aes_crypto" | "hmac_generator" | "hash_calculator" => {
                self.toolkit.simple.fields[0].set_text("");
            }
            "basic_auth_generator" => {
                self.toolkit.simple.fields[0].set_text("");
                self.toolkit.simple.fields[1].set_text("");
            }
            "otp_generator" => {
                self.toolkit.simple.fields[0].set_text("");
                self.toolkit.simple.fields[2].set_text("");
            }
            "gzip_codec" => {
                self.toolkit.simple.fields[0].set_text("");
                self.toolkit.gzip_result = None;
            }
            _ => {}
        }
        self.toolkit.message = None;
        self.toolkit.simple_preview = None;
        self.toolkit.simple_meta = None;
        self.toolkit_write_output(tool, t!("tools-output"), "", None);
    }

    /// 选择通用工具的分段选项。
    pub(super) fn simple_choose_option(&mut self, option: usize, value: usize) {
        if option < MAX_CHOICES {
            let changed = self.toolkit.simple.choices[option] != value;
            self.toolkit.simple.choices[option] = value;
            self.relayout();
            if self.toolkit.active == Some(ToolId::Generic("regex_tester")) {
                self.regex_sync_session();
            }
            // 哈希工具文件模式下换算法立即按新口径重算，与 qraft 一致。
            if changed
                && option == 0
                && self.toolkit.active == Some(ToolId::Generic("hash_calculator"))
                && self.toolkit.simple.choices[1] == 1
                && !self.toolkit.simple.fields[0].text().trim().is_empty()
            {
                self.simple_run();
                return;
            }
            self.simple_auto_run();
        }
    }

    /// 点击通用工具的按钮动作并立即执行。
    pub(super) fn simple_action(&mut self, index: usize) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let Some(action) = actions(tool.id()).get(index) else {
            return;
        };
        if tool.id() == "regex_tester" && action.op <= 1 {
            let panel = if action.op == 0 {
                RegexPanel::Reference
            } else {
                RegexPanel::Templates
            };
            self.toolkit.regex_panel = if self.toolkit.regex_panel == Some(panel) {
                None
            } else {
                Some(panel)
            };
            self.toolkit.regex_panel_scroll = 0.0;
            self.toolkit.regex_panel_rect = None;
            self.toolkit.simple.action = None;
            self.request_redraw();
            return;
        }
        if tool.id() == "cron_parser"
            && let Some(preset) = CRON_PRESETS.get(action.op)
        {
            let expression = if self.toolkit.simple.toggles[0] {
                format!("0 {preset}")
            } else {
                (*preset).to_owned()
            };
            if let Some(input) = self.toolkit.generic.input {
                self.doc_replace(input, &expression);
            }
            self.toolkit.simple.action = None;
            self.simple_run();
            return;
        }
        if tool.id() == "timestamp_converter" && matches!(action.op, 0 | 1) {
            if let Some(input) = self.toolkit.generic.input {
                let value = if action.op == 0 {
                    now_millis()
                } else {
                    now_millis() / 1000
                };
                self.doc_replace(input, &value.to_string());
            }
            self.toolkit.simple.action = None;
            self.simple_run();
            return;
        }
        if tool.id() == "ip_parser" && action.op == 0 {
            if self.toolkit.simple_cancel.is_some() {
                self.toolkit.message = Some(ToolMessage {
                    text: t!("tools-task-running").to_owned(),
                    error: false,
                });
                self.request_redraw();
                return;
            }
            let input = self.toolkit_docs_text(tool).unwrap_or_default();
            let started = Instant::now();
            let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let progress =
                std::sync::Arc::new(std::sync::Mutex::new(t!("tools-task-running").to_owned()));
            self.toolkit.simple_cancel = Some(std::sync::Arc::clone(&cancel));
            self.toolkit.simple_progress = Some(std::sync::Arc::clone(&progress));
            self.toolkit.message = Some(ToolMessage {
                text: t!("tools-task-running").to_owned(),
                error: false,
            });
            let slot: std::sync::Arc<std::sync::Mutex<Option<Result<String, String>>>> =
                std::sync::Arc::new(std::sync::Mutex::new(None));
            let event = UserEvent::ToolkitSimpleDone {
                tool,
                result: std::sync::Arc::clone(&slot),
                input: input.clone(),
                started,
                record: true,
            };
            self.spawn_then(event, move || {
                let result = run_isolated(|| {
                    use std::sync::atomic::Ordering;
                    if cancel.load(Ordering::Relaxed) {
                        return Ok("Cancelled: true".into());
                    }
                    let base = if input.trim().is_empty() {
                        String::new()
                    } else {
                        winc_toolkit::converter_tools::ip_parse_full(&input)?
                    };
                    if cancel.load(Ordering::Relaxed) {
                        return Ok(if base.is_empty() {
                            "Cancelled: true".into()
                        } else {
                            format!("{base}\n\nCancelled: true")
                        });
                    }
                    let geo = winc_toolkit::ip_lookup::lookup(&input)?;
                    if cancel.load(Ordering::Relaxed) {
                        return Ok(if base.is_empty() {
                            format!("Geo Lookup:\n{geo}\nCancelled: true")
                        } else {
                            format!("{base}\n\nGeo Lookup:\n{geo}\nCancelled: true")
                        });
                    }
                    Ok(if base.is_empty() {
                        format!("Geo Lookup:\n{geo}")
                    } else {
                        format!("{base}\n\nGeo Lookup:\n{geo}")
                    })
                });
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(result);
                }
            });
            self.request_redraw();
            return;
        }
        if tool.id() == "markdown_editor" {
            match action.op {
                2 => {
                    self.markdown_paste_asset();
                    return;
                }
                3 => {
                    self.markdown_new_doc();
                    return;
                }
                4 => {
                    let extensions: Vec<String> =
                        ["md", "markdown", "txt"].map(str::to_owned).to_vec();
                    self.pick(crate::app::Pick::ToolkitOpen {
                        extensions: extensions.into_boxed_slice(),
                    });
                    return;
                }
                5 => {
                    self.markdown_save_active();
                    return;
                }
                6 => {
                    self.markdown_save_as_active();
                    return;
                }
                7 => {
                    if let Some(index) = self.markdown_active_index() {
                        self.markdown_request_close_doc(index);
                    }
                    return;
                }
                8 => {
                    self.markdown_copy_rich();
                    return;
                }
                9 => {
                    self.markdown_copy_html();
                    return;
                }
                10 => {
                    self.markdown_export_html();
                    return;
                }
                11 => {
                    self.markdown_export_markdown();
                    return;
                }
                12 => {
                    self.markdown_print();
                    return;
                }
                _ => {}
            }
        }
        if tool.id() == "office_editor" && action.op == 4 {
            self.office_toggle_paragraph_edit();
            return;
        }
        if tool.id() == "office_editor" && action.op == 3 {
            self.office_save_in_place();
            return;
        }
        if tool.id() == "pdf_editor" && action.op == 7 {
            self.pdf_save_in_place();
            return;
        }
        if tool.id() == "pdf_editor" && action.op == 8 {
            self.pdf_export_text();
            return;
        }
        if tool.id() == "office_editor" && action.op == 1 {
            self.office_export_xlsx();
            return;
        }
        if tool.id() == "office_editor" && action.op == 2 {
            self.office_export_docx();
            return;
        }
        if tool.id() == "markdown_editor" && action.op == 1 {
            self.markdown_open_in_editor(true);
            return;
        }
        if tool.id() == "pdf_editor" && action.op == 1 {
            self.pdf_export_pages();
            return;
        }
        if tool.id() == "pdf_editor" && action.op == 2 {
            self.pdf_extract_pages();
            return;
        }
        if tool.id() == "pdf_editor" && action.op == 3 {
            self.pdf_merge_files();
            return;
        }
        if tool.id() == "pdf_editor" && action.op == 4 {
            self.pdf_read_form();
            return;
        }
        if tool.id() == "pdf_editor" && action.op == 5 {
            self.pdf_fill_form();
            return;
        }
        if tool.id() == "pdf_editor" && action.op == 6 {
            self.pdf_annotate();
            return;
        }
        if tool.id() == "color_blindness_simulator" && action.op == 1 {
            self.color_blindness_export_all();
            return;
        }
        if action.op == 0
            && matches!(
                tool.id(),
                "pdf_editor"
                    | "office_editor"
                    | "markdown_editor"
                    | "image_converter"
                    | "png_compressor"
                    | "color_blindness_simulator"
                    | "video_to_gif"
            )
        {
            if tool.id() == "markdown_editor" {
                self.markdown_open_in_editor(false);
                return;
            }
            let source = self.toolkit.simple.fields[0].text().trim().to_owned();
            let path = match tool.id() {
                "image_converter" => winc_toolkit::extra_tools::image_converter_output_path(
                    &source,
                    self.toolkit.simple.choices[0],
                ),
                "png_compressor" => Some(winc_toolkit::extra_tools::png_compressor_output_path(
                    &source,
                    self.toolkit.simple.choices[0] == 1,
                )),
                "color_blindness_simulator" => Some(
                    winc_toolkit::extra_tools::color_blindness_output_path(&source),
                ),
                "video_to_gif" => Some(winc_toolkit::extra_tools::video_gif_output_path(&source)),
                _ => (!source.is_empty()).then(|| std::path::PathBuf::from(source)),
            };
            if let Some(path) = path {
                self.toolkit_dismiss(None);
                self.preview_path(&path);
                self.relayout();
                self.request_redraw();
            }
            return;
        }
        if action.op == 110 {
            let text = self
                .toolkit
                .generic
                .output
                .and_then(|id| self.doc_text(id))
                .unwrap_or_default();
            if text.is_empty() {
                return;
            }
            if let Some(input) = self.toolkit.generic.input {
                self.doc_replace(input, &text);
            }
            self.toolkit_write_output(tool, t!("tools-output"), "", None);
            return;
        }
        self.toolkit.simple.action = Some(action.op);
        self.simple_run();
    }

    /// Regex Lab 面板：切换快速参考 / 常用模板页签。
    pub(super) fn regex_panel_tab(&mut self, panel: RegexPanel) {
        if self.toolkit.regex_panel == Some(panel) {
            return;
        }
        self.toolkit.regex_panel = Some(panel);
        self.toolkit.regex_panel_scroll = 0.0;
        self.toolkit.regex_panel_rect = None;
        self.toolkit.regex_panel_collapsed = [false; 9];
        self.request_redraw();
    }

    /// Regex Lab 面板：展开或折叠一个分类。
    pub(super) fn regex_panel_toggle_category(&mut self, index: usize) {
        if let Some(collapsed) = self.toolkit.regex_panel_collapsed.get_mut(index) {
            *collapsed = !*collapsed;
            self.toolkit.regex_panel_scroll = 0.0;
            self.toolkit.regex_panel_rect = None;
            self.request_redraw();
        }
    }

    /// Regex Lab 面板：选择快速参考 token 或应用模板。
    pub(super) fn regex_panel_pick(&mut self, category: usize, item: usize) {
        let Some(panel) = self.toolkit.regex_panel else {
            return;
        };
        match panel {
            RegexPanel::Reference => {
                let Some(token) = winc_toolkit::regex_reference::QUICK_REFERENCE
                    .get(category)
                    .and_then(|category| category.tokens.get(item))
                else {
                    return;
                };
                let offset = token
                    .cursor_offset
                    .unwrap_or_else(|| token.syntax.chars().count());
                let field = &mut self.toolkit.simple.fields[0];
                let current = field.text().to_owned();
                let selection = field.selection();
                let (next, caret) = winc_toolkit::regex_reference::insert_token(
                    &current,
                    selection,
                    token.syntax,
                    offset,
                );
                field.set_text(&next);
                field.set_caret(caret, false);
                self.simple_auto_run();
            }
            RegexPanel::Templates => {
                let Some(template) = winc_toolkit::regex_reference::TEMPLATES
                    .get(category)
                    .and_then(|category| category.templates.get(item))
                else {
                    return;
                };
                self.toolkit.simple.fields[0].set_text(template.pattern);
                let toggles = winc_toolkit::regex_reference::template_toggles(template.flags);
                self.toolkit.simple.toggles = [false; MAX_TOGGLES];
                self.toolkit.simple.toggles[..toggles.len()].copy_from_slice(&toggles);
                if !template.sample.is_empty()
                    && let Some(input) = self.toolkit.generic.input
                {
                    self.doc_replace(input, template.sample);
                }
                self.toolkit.simple.action = None;
                self.toolkit.simple_seen_revision = None;
                self.simple_run();
            }
        }
        self.request_redraw();
    }

    /// 打开或收起 SQL 格式化器的方言 / 缩进下拉菜单。
    pub(super) fn simple_sql_select(&mut self, kind: usize) {
        if self.toolkit.sql_menu.is_some_and(|(open, ..)| open == kind) {
            self.toolkit.sql_menu = None;
        } else if let Some(&(rect, _)) = self
            .hits
            .toolkit
            .iter()
            .find(|(_, hit)| *hit == crate::app::toolkit::ToolkitHit::SqlSelect(kind))
        {
            self.toolkit.sql_menu = Some((kind, rect.x, rect.bottom()));
        }
        self.request_redraw();
    }

    /// 选择 SQL 方言或缩进：写回对应配置字段并立即重新格式化。
    pub(super) fn simple_sql_pick(&mut self, kind: usize, value: usize) {
        self.toolkit.sql_menu = None;
        if self.toolkit.active != Some(ToolId::Generic("sql_formatter")) {
            return;
        }
        let text = if kind == 0 {
            winc_toolkit::formatter_tools::SQL_DIALECTS
                .get(value)
                .copied()
        } else {
            SQL_INDENT_VALUES.get(value).copied()
        };
        if let Some(text) = text {
            self.toolkit.simple.fields[kind].set_text(text);
            self.simple_field_edited();
        }
        self.request_redraw();
    }

    /// 切换通用工具的开关。
    pub(super) fn simple_toggle(&mut self, index: usize) {
        if index < MAX_TOGGLES {
            self.toolkit.simple.toggles[index] = !self.toolkit.simple.toggles[index];
            self.relayout();
            if self.toolkit.active == Some(ToolId::Generic("regex_tester")) {
                self.regex_sync_session();
            }
            self.simple_auto_run();
        }
    }

    /// 弹出原生文件 / 文件夹对话框，把选中的路径写入配置字段。
    pub(super) fn simple_pick_file(&mut self) {
        let Some(ToolId::Generic(id)) = self.toolkit.active else {
            return;
        };
        let Some(pick) = extras(id).pick else {
            return;
        };
        if picks_folder(id, &self.toolkit.simple.choices) {
            self.pick(crate::app::Pick::ToolkitOpenFolder);
        } else {
            let extensions: Vec<String> = pick
                .extensions
                .iter()
                .map(|extension| (*extension).to_owned())
                .collect();
            self.pick(crate::app::Pick::ToolkitOpen {
                extensions: extensions.into_boxed_slice(),
            });
        }
    }

    /// 弹出另存为对话框，导出通用工具当前输出文档的文本。
    pub(super) fn simple_save_file(&mut self) {
        let Some(ToolId::Generic(id)) = self.toolkit.active else {
            return;
        };
        let Some(default_name) = extras(id).save else {
            return;
        };
        self.toolkit.markdown_save_doc = false;
        self.toolkit.markdown_export_text = None;
        // 方向/输出格式改变时默认文件名跟随扩展名，避免 CSV→JSON 仍保存为 .csv。
        let name: String = match id {
            "image_converter" => match self.toolkit.simple.choices[0] {
                1 => "converted.jpg",
                2 => "converted.webp",
                3 => "converted.bmp",
                _ => "converted.png",
            }
            .to_owned(),
            "gzip_codec" => self
                .toolkit
                .gzip_result
                .as_ref()
                .map_or_else(|| default_name.to_owned(), |(name, _)| name.clone()),
            "json_csv_converter" if self.toolkit.simple.choices[0] == 1 => "output.json".to_owned(),
            "json_array_table" => match self.toolkit.simple.choices[0] {
                0 => "table.md",
                1 => "table.tsv",
                _ => "table.csv",
            }
            .to_owned(),
            _ => default_name.to_owned(),
        };
        self.pick(crate::app::Pick::ToolkitSave { name: name.into() });
    }
}

#[cfg(test)]
mod isolation_tests {
    use super::*;

    #[test]
    fn run_isolated_catches_panics_and_preserves_results() {
        let failed = run_isolated(|| panic!("boom")).expect_err("panic should become error");
        assert_eq!(failed, "internal error: boom");
        let ok = run_isolated(|| Ok("ok".to_owned())).expect("success should pass through");
        assert_eq!(ok, "ok");
    }
}
