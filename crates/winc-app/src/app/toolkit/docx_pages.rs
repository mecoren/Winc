//! Office 工具页的 DOCX 分页预览：把转换后的 Markdown 排成固定纸张页面（纸面分页、标题/段落/代码/
//! 引用/表格/列表行），作为 qraft 纸张式预览在 Winc 原生界面中的适配实现。

use winc_preview::markdown::{Block, Inline};

use super::*;

/// 纸张宽度（逻辑像素）。
pub(crate) const DOCX_PAGE_W: f32 = 520.0;
/// 纸张高度（逻辑像素，A4 比例）。
pub(crate) const DOCX_PAGE_H: f32 = 735.0;
/// 纸张内边距（逻辑像素）。
pub(crate) const DOCX_PAD: f32 = 36.0;
/// 正文行高与标题行高（逻辑像素）。
pub(crate) const DOCX_LINE_H: f32 = 18.0;
pub(crate) const DOCX_HEADING_H: f32 = 26.0;

/// 预览行类型（决定颜色与行高）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DocxLineKind {
    /// 正文。
    Body,
    /// 标题。
    Heading,
    /// 代码 / 公式。
    Code,
    /// 引用 / 脚注。
    Quote,
    /// 表格行。
    Table,
    /// 分隔线。
    Rule,
}

/// 预览中的一行。
#[derive(Debug, Clone)]
pub(crate) struct DocxLine {
    /// 行文字。
    pub text: String,
    /// 行类型。
    pub kind: DocxLineKind,
}

/// DOCX 分页预览状态。
#[derive(Debug, Default)]
pub(crate) struct DocxPages {
    /// 各页的行（页内无空行表示空页）。
    pub pages: Vec<Vec<DocxLine>>,
    /// 纵向滚动位置（逻辑像素）。
    pub scroll: f32,
    /// 最大纵向滚动量（绘制时更新）。
    pub max_scroll: f32,
    /// 预览区矩形（绘制时更新，滚轮命中用）。
    pub rect: Option<Rect>,
}

/// 按估算字宽折行：全角字符约 13px，ASCII 约 7px。
fn wrap_line(text: &str, width: f32) -> Vec<String> {
    if text.trim().is_empty() {
        return vec![String::new()];
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut used = 0.0_f32;
    for ch in text.chars() {
        let w = if ch as u32 > 0x2e80 { 13.0 } else { 7.0 };
        if used + w > width && !current.is_empty() {
            lines.push(std::mem::take(&mut current));
            used = 0.0;
        }
        current.push(ch);
        used += w;
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn inline_text(inline: &Inline) -> String {
    inline.text.replace('\n', " ")
}

fn push_wrapped(
    lines: &mut Vec<DocxLine>,
    text: &str,
    kind: DocxLineKind,
    prefix: &str,
    width: f32,
) {
    let parts: Vec<&str> = if text.is_empty() {
        vec![""]
    } else {
        text.lines().collect()
    };
    for (index, part) in parts.into_iter().enumerate() {
        let lead = if index == 0 { prefix } else { "" };
        let wrapped = wrap_line(&(lead.to_owned() + part), width);
        for line in wrapped {
            lines.push(DocxLine { text: line, kind });
        }
    }
}

fn collect_blocks(blocks: &[Block], width: f32, lines: &mut Vec<DocxLine>) {
    for block in blocks {
        match block {
            Block::Paragraph(inline) => {
                push_wrapped(lines, &inline_text(inline), DocxLineKind::Body, "", width);
            }
            Block::Heading(level, inline) => {
                let text = format!("H{level} · {}", inline_text(inline));
                push_wrapped(lines, &text, DocxLineKind::Heading, "", width);
            }
            Block::Code { text, .. } => {
                for line in text.lines() {
                    push_wrapped(lines, line, DocxLineKind::Code, "", width);
                }
            }
            Block::Quote(_, inner) => {
                let mut inner_lines = Vec::new();
                collect_blocks(inner, width - 14.0, &mut inner_lines);
                for mut line in inner_lines {
                    line.text = format!("│ {}", line.text);
                    line.kind = DocxLineKind::Quote;
                    lines.push(line);
                }
            }
            Block::List(ordered, items) => {
                for (index, item) in items.iter().enumerate() {
                    let marker = match ordered {
                        Some(start) => format!("{}. ", start + index as u64),
                        None => "• ".to_owned(),
                    };
                    let mut item_lines = Vec::new();
                    collect_blocks(&item.blocks, width - 16.0, &mut item_lines);
                    for (line_index, mut line) in item_lines.into_iter().enumerate() {
                        if line_index == 0 {
                            line.text = format!("{marker}{}", line.text);
                        } else {
                            line.text = format!("  {}", line.text);
                        }
                        lines.push(line);
                    }
                }
            }
            Block::Table(_, rows, _) => {
                for row in rows {
                    let text = row
                        .iter()
                        .map(inline_text)
                        .collect::<Vec<_>>()
                        .join("  |  ");
                    push_wrapped(lines, &text, DocxLineKind::Table, "", width);
                }
            }
            Block::Math(text, _) => {
                push_wrapped(lines, text, DocxLineKind::Code, "", width);
            }
            Block::Rule(_) => lines.push(DocxLine {
                text: "────────────────────────".to_owned(),
                kind: DocxLineKind::Rule,
            }),
            Block::Footnote(_, inner) => {
                let mut inner_lines = Vec::new();
                collect_blocks(inner, width - 14.0, &mut inner_lines);
                for mut line in inner_lines {
                    line.text = format!("│ {}", line.text);
                    line.kind = DocxLineKind::Quote;
                    lines.push(line);
                }
            }
            Block::Details {
                summary, blocks, ..
            } => {
                push_wrapped(
                    lines,
                    &inline_text(summary),
                    DocxLineKind::Heading,
                    "",
                    width,
                );
                collect_blocks(blocks, width, lines);
            }
        }
    }
}

/// 把转换后的 Markdown 排成分页的纸张预览；没有可显示内容时返回 `None`。
///
/// 转换结果中的显式分页标记（[`winc_preview::docx::PAGE_BREAK_MARKER`]）处强制另起一页。
pub(crate) fn build(markdown: &str) -> Option<DocxPages> {
    use winc_preview::docx::PAGE_BREAK_MARKER;
    let capacity = DOCX_PAGE_H - DOCX_PAD * 2.0;
    let mut pages: Vec<Vec<DocxLine>> = Vec::new();
    let mut page: Vec<DocxLine> = Vec::new();
    let mut used = 0.0_f32;
    for (index, chunk) in markdown.split(PAGE_BREAK_MARKER).enumerate() {
        let parsed = winc_preview::markdown::parse(chunk);
        let mut lines = Vec::new();
        collect_blocks(&parsed.blocks, DOCX_PAGE_W - DOCX_PAD * 2.0, &mut lines);
        if index > 0 && !lines.is_empty() && !page.is_empty() {
            pages.push(std::mem::take(&mut page));
            used = 0.0;
        }
        for line in lines {
            let height = if line.kind == DocxLineKind::Heading {
                DOCX_HEADING_H
            } else {
                DOCX_LINE_H
            };
            if used + height > capacity && !page.is_empty() {
                pages.push(std::mem::take(&mut page));
                used = 0.0;
            }
            page.push(line);
            used += height;
        }
    }
    if !page.is_empty() {
        pages.push(page);
    }
    if pages.is_empty() {
        return None;
    }
    Some(DocxPages {
        pages,
        ..DocxPages::default()
    })
}

impl App {
    /// 为当前 Office 工具页同步 DOCX 分页预览。
    pub(super) fn docx_sync_preview(&mut self) {
        if self.toolkit_page() != Some(ToolId::Generic("office_editor")) {
            self.toolkit.docx_pages = None;
            return;
        }
        let source = self.toolkit.simple.fields[0].text().trim().to_owned();
        let ext = std::path::Path::new(&source)
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "docx" | "docm" | "dotx" | "dotm") {
            self.toolkit.docx_pages = None;
            return;
        }
        if self
            .toolkit
            .message
            .as_ref()
            .is_some_and(|message| message.error)
        {
            self.toolkit.docx_pages = None;
            return;
        }
        let Some(output) = self.toolkit.generic.output.and_then(|id| self.doc_text(id)) else {
            self.toolkit.docx_pages = None;
            return;
        };
        if output.trim().is_empty() {
            self.toolkit.docx_pages = None;
            return;
        }
        let mut pages = build(&output);
        if let Some(existing) = self.toolkit.docx_pages.as_mut()
            && let Some(next) = pages.as_mut()
        {
            next.scroll = existing.scroll;
            next.max_scroll = existing.max_scroll;
        }
        self.toolkit.docx_pages = pages;
    }
}

#[cfg(test)]
mod tests {
    use winc_preview::docx::PAGE_BREAK_MARKER;

    use super::*;

    #[test]
    fn explicit_page_break_marker_starts_a_new_page() {
        let markdown = format!(
            "first paragraph

{PAGE_BREAK_MARKER}

second paragraph
"
        );
        let pages = build(&markdown).expect("pages");
        assert_eq!(pages.pages.len(), 2);
        assert!(pages.pages[0][0].text.contains("first paragraph"));
        assert!(pages.pages[1][0].text.contains("second paragraph"));
    }
}
