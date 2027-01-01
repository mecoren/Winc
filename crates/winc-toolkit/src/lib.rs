//! 开发者工具箱的纯逻辑部分：工具标识、JSON 格式化与 Base64 编解码。
//!
//! 不依赖界面，也不持有状态：输入文本与参数直接得到结果，界面层负责文档与交互。

pub mod base64;
pub mod catalog;
pub mod clipboard_detect;
pub mod codec_tools;
pub mod color;
pub mod compare;
pub mod converter_tools;
pub mod crypto_tools;
pub mod extra_tools;
pub mod file_history;
pub mod file_tools;
pub mod formatter_tools;
pub mod fuzzy;
pub mod generator_tools;
pub mod history;
pub mod ip_lookup;
pub mod json;
pub mod json_csv;
pub mod json_entity;
pub mod json_formats;
pub mod json_ops;
pub mod json_query;
pub mod json_repair;
pub mod json_tree;
pub mod paths;
pub mod pdf_edit;
pub mod pdf_form;
pub mod pdf_overlay;
pub mod png_tools;
pub mod prefs;
pub mod regex_lab;
pub mod regex_reference;
pub mod security_tools;
pub mod utility_tools;

/// 工具的标识，与 qraft 的 toolId 一致。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolId {
    /// JSON 格式化器。
    JsonFormatter,
    /// Base64 转换器。
    Base64Codec,
    /// 文本比较工具。
    TextCompare,
    /// 由通用纯文本工具页承载的目录工具，保存其目录标识。
    Generic(&'static str),
}

impl ToolId {
    /// 全部工具，顺序与工具箱面板中的顺序一致。
    pub const ALL: [ToolId; 3] = [
        ToolId::JsonFormatter,
        ToolId::Base64Codec,
        ToolId::TextCompare,
    ];

    /// 返回工具的标识字符串，与 qraft 的 toolId 相同。
    pub const fn id(self) -> &'static str {
        match self {
            ToolId::JsonFormatter => "json_formatter",
            ToolId::Base64Codec => "base64_codec",
            ToolId::TextCompare => "text_compare",
            ToolId::Generic(id) => id,
        }
    }

    /// 按标识字符串查找工具；目录中已接入的工具返回其标识，未知或未接入时返回 `None`。
    pub fn from_id(id: &str) -> Option<ToolId> {
        // 文本编辑器由侧栏固定的编辑器入口承载，不再生成通用工具页。
        if id == "text_editor" {
            return None;
        }
        if let Some(tool) = ToolId::ALL.into_iter().find(|tool| tool.id() == id) {
            return Some(tool);
        }
        catalog::find(id)
            .filter(|entry| entry.implemented)
            .map(|entry| ToolId::Generic(entry.id))
    }
}
