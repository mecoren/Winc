//! 读 docx 文字文档（Office Open XML 的 WordprocessingML），转换成 Markdown 文本。
//!
//! 转换结果交给 Markdown 预览排版，得到便于阅读的视图，不还原分页和版式：标题、段落、行内
//! 样式、编号与项目符号、表格、图片、脚注、尾注和批注对应到 Markdown 的块与行内元素；饼图
//! 转换为 mermaid 饼图，分类较少的图表转换为表格，其余图表只列出标题和数据组。页眉、页脚、
//! 文本框的位置和修订记录中删除的文字不显示。
//!
//! 元素与属性按本地名称识别，不区分命名空间前缀，ECMA-376 的过渡与严格两种命名空间都适用。

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use roxmltree::{Document, Node};
use winc_i18n::t;

use crate::convert::{Format, aligned_block, escape, flush_runs, format_table, link_target};
use crate::ooxml::{
    attr, child, image_markdown, package_target, parse, parse_hex_rgb, part, rel_attr, relations,
};
use crate::zip::{self, Archive};

/// 包关系中没有主文档时的默认位置。
const DEFAULT_DOCUMENT: &str = "word/document.xml";

/// 显式分页符在转换后的 Markdown 中的标记行：预览按它强制换页，不显示为正文。
pub const PAGE_BREAK_MARKER: &str = "<!-- winc:pagebreak -->";

/// 能读的 docx 文件的大小上限（字节）：与 xlsx 预览使用同一上限，两种 Office 文档包的读取
/// 方式相同。
const MAX_FILE: u64 = crate::table::MAX_FILE;

/// 沿样式继承链查找的最大层数：样式表中出现循环继承时在此处停止。
///
/// ECMA-376 不限制继承的层数；该上限只用于终止循环，取 16 层。
const MAX_STYLE_DEPTH: usize = 16;

/// 编号的最大层数：WordprocessingML 的编号定义有 9 层（`ilvl` 为 0 到 8）。
const LEVELS: usize = 9;

/// 转换结果：Markdown 文本，以及其中引用的、包内的图片。
#[derive(Debug, Default)]
pub struct Converted {
    /// 转换得到的 Markdown 文本。
    pub markdown: String,
    /// 图片：Markdown 中引用的地址（包中的路径）和图片文件的内容。
    pub media: Vec<(String, Arc<[u8]>)>,
}

/// `path` 是否是 docx 文字文档（按扩展名判断，含启用宏的 docm 和模板 dotx、dotm）。
pub fn is_docx(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        ["docx", "docm", "dotx", "dotm"]
            .iter()
            .any(|known| e.eq_ignore_ascii_case(known))
    })
}

/// 读取 docx 文件 `path` 并转换成 Markdown。
///
/// # Errors
///
/// 文件无法读取、超过大小上限（与 xlsx 预览相同，256 MiB），或内容不是有效的 docx 时返回
/// 给用户看的原因。
pub fn load(path: &Path) -> Result<Converted, String> {
    let metadata = winc_backend::fs::metadata(path).map_err(|e| e.to_string())?;
    if metadata.len > MAX_FILE {
        return Err(t!("preview-docx-too-large").to_owned());
    }
    let bytes = winc_backend::fs::read(path).map_err(|e| e.to_string())?;
    convert(&bytes)
}

/// 把内存中的 docx 文件 `bytes` 转换成 Markdown。
///
/// # Errors
///
/// 不是 zip 压缩包、找不到主文档，或其中的 XML 损坏时返回给用户看的原因。
pub fn convert(bytes: &[u8]) -> Result<Converted, String> {
    let archive = Archive::open(bytes).map_err(|e| match e {
        zip::Error::Invalid => t!("preview-docx-invalid").to_owned(),
        zip::Error::Unsupported => t!("preview-docx-unsupported").to_owned(),
        zip::Error::TooLarge => t!("preview-docx-too-large").to_owned(),
    })?;
    let converted = convert_archive(&archive);
    // 解压量超过上限时读不出的部件被当作没有：不显示缺了内容的文档，直接说明过大。
    if archive.exceeded() {
        return Err(t!("preview-docx-too-large").to_owned());
    }
    converted
}

/// 把打开的 docx 包 `archive` 转换成 Markdown，见 [`convert`]。
fn convert_archive(archive: &Archive<'_>) -> Result<Converted, String> {
    let main = package_target(archive).unwrap_or_else(|| DEFAULT_DOCUMENT.to_owned());
    let bytes = part(archive, &main)?.ok_or(t!("preview-docx-invalid"))?;
    let document = parse(&bytes, &main)?;
    let rels = relations(archive, &main)?;
    let related = |kind: &str| {
        rels.values()
            .find(|(k, _)| k.ends_with(kind))
            .map(|(_, target)| target.clone())
    };
    // 样式、编号、脚注等部件缺失或损坏时按没有处理：正文仍然可以显示。
    let load_part = |kind: &str| -> Option<(String, Vec<u8>)> {
        let path = related(kind)?;
        let bytes = part(archive, &path).ok()??;
        Some((path, bytes))
    };
    let styles_part = load_part("/styles");
    let numbering_part = load_part("/numbering");
    let footnotes_part = load_part("/footnotes");
    let endnotes_part = load_part("/endnotes");
    let comments_part = load_part("/comments");
    let styles = xml(&styles_part)
        .map(|d| Styles::read(&d))
        .unwrap_or_default();
    let numbering = xml(&numbering_part)
        .map(|d| Numbering::read(&d))
        .unwrap_or_default();
    let footnotes = xml(&footnotes_part);
    let endnotes = xml(&endnotes_part);
    let comments = xml(&comments_part);

    let mut cx = Converter {
        archive,
        rels: &rels,
        styles: &styles,
        numbering: &numbering,
        footnotes: by_id(footnotes.as_ref(), "footnote"),
        endnotes: by_id(endnotes.as_ref(), "endnote"),
        comments: by_id(comments.as_ref(), "comment"),
        counters: HashMap::new(),
        blocks: Vec::new(),
        notes: Vec::new(),
        note_depth: 0,
        media: Vec::new(),
        pending: Vec::new(),
        list_depth: None,
    };
    let body = document
        .root_element()
        .children()
        .find(|n| n.tag_name().name() == "body")
        .ok_or(t!("preview-docx-invalid"))?;
    cx.blocks(body);
    Ok(cx.finish())
}

/// 解析可选的部件 `part`（包中的路径和内容）；没有该部件或 XML 损坏时返回 `None`。
fn xml(part: &Option<(String, Vec<u8>)>) -> Option<Document<'_>> {
    part.as_ref()
        .and_then(|(path, bytes)| parse(bytes, path).ok())
}

/// 脚注、尾注或批注部件 `doc` 中本地名称为 `tag` 的各条，按编号（`w:id`）查找。
fn by_id<'a, 'i>(doc: Option<&'a Document<'i>>, tag: &str) -> HashMap<String, Node<'a, 'i>> {
    doc.map(|d| {
        d.root_element()
            .children()
            .filter(|n| n.tag_name().name() == tag)
            .filter_map(|n| Some((attr(n, "id")?.to_owned(), n)))
            .collect()
    })
    .unwrap_or_default()
}

/// 返回 `parent` 中本地名称为 `name` 的子元素，包括外面套着内容控件或自定义标记的。
fn wrapped<'a, 'i>(parent: Node<'a, 'i>, name: &str) -> Vec<Node<'a, 'i>> {
    let mut found = Vec::new();
    for node in parent.children() {
        match node.tag_name().name() {
            tag if tag == name => found.push(node),
            "sdt" | "sdtContent" | "customXml" => found.extend(wrapped(node, name)),
            _ => {}
        }
    }
    found
}

/// 开关属性（`<w:b/>`、`<w:i w:val="0"/>`）是否打开：没有 `val` 或值不为假时打开。
fn on(node: Node<'_, '_>) -> bool {
    !matches!(attr(node, "val"), Some("0" | "false" | "off" | "none"))
}

/// 读取格式属性 `rpr`（`<w:rPr>`），在 `format` 的基础上覆盖其中写明的项。
fn apply_format(mut format: Format, rpr: Node<'_, '_>) -> Format {
    for n in rpr.children().filter(Node::is_element) {
        match n.tag_name().name() {
            "b" => format.bold = on(n),
            "i" => format.italic = on(n),
            "u" => format.underline = on(n),
            "strike" | "dstrike" => format.strike = on(n),
            "highlight" => format.highlight = on(n),
            "rFonts" => {
                let font = attr(n, "ascii")
                    .or_else(|| attr(n, "hAnsi"))
                    .or_else(|| attr(n, "cs"));
                if font.is_some_and(is_monospace_font) {
                    format.code = true;
                }
            }
            "color" => {
                format.color = attr(n, "val").and_then(parse_accent_color);
            }
            "vertAlign" => {
                let value = attr(n, "val");
                format.sup = value == Some("superscript");
                format.sub = value == Some("subscript");
            }
            _ => {}
        }
    }
    format
}

/// 常见等宽代码字体名（小写子串匹配）。
fn is_monospace_font(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "consolas",
        "courier",
        "menlo",
        "monaco",
        "mono",
        "fira code",
        "source code",
        "cascadia",
        "hack",
        "inconsolata",
        "lucida console",
    ]
    .iter()
    .any(|k| lower.contains(k))
}

/// 解析 `<w:color w:val="RRGGBB"/>`；过滤 `"auto"`、纯黑/近黑与纯白/近白，仅保留有语义的彩色强调，
/// 避免写死黑字导致深色主题不可读。
fn parse_accent_color(val: &str) -> Option<[u8; 3]> {
    let [r, g, b] = parse_hex_rgb(val)?;
    // 跳过极深灰/黑与极浅灰/白（近似无彩色的默认正文字色）。
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let sat = max - min;
    if sat < 28 && (max < 64 || min > 210) {
        return None;
    }
    Some([r, g, b])
}

/// 解析 `<w:jc w:val="center|right|left"/>`。
fn parse_jc(ppr: Node<'_, '_>) -> Option<&'static str> {
    match child(ppr, "jc").and_then(|n| attr(n, "val")) {
        Some("center") => Some("center"),
        Some("right" | "end") => Some("right"),
        Some("left" | "start" | "both") => Some("left"),
        _ => None,
    }
}

/// 样式表中的一个样式。
#[derive(Debug, Default)]
struct Style {
    /// 样式名，小写（`heading 1`、`title`、`quote`）。
    name: String,
    /// 继承的样式编号。
    based: Option<String>,
    /// 大纲级别（0 起）；正文级别（9）记为 `None`。
    outline: Option<u8>,
    /// 段落对齐（`center` / `right` / `left`）。
    align: Option<&'static str>,
    /// 段落样式带的编号：编号实例和层级（未写层级时为 `None`）。
    num: Option<(String, Option<usize>)>,
    /// 字符格式。
    format: Option<FormatNode>,
}

/// 样式中写明的字符格式：只记录写明的项，继承时逐项覆盖。
#[derive(Debug, Default, Clone, Copy)]
struct FormatNode {
    /// 写明的加粗。
    bold: Option<bool>,
    /// 写明的倾斜。
    italic: Option<bool>,
}

/// 样式表：样式编号到样式的映射。
#[derive(Debug, Default)]
struct Styles {
    /// 各样式，按样式编号查找。
    styles: HashMap<String, Style>,
}

impl Styles {
    /// 读取样式表 `doc`（`styles.xml`）。
    fn read(doc: &Document<'_>) -> Styles {
        let mut styles = HashMap::new();
        for s in doc
            .root_element()
            .children()
            .filter(|n| n.tag_name().name() == "style")
        {
            let Some(id) = attr(s, "styleId") else {
                continue;
            };
            let val = |name: &str| child(s, name).and_then(|n| attr(n, "val"));
            let ppr = child(s, "pPr");
            let outline = ppr
                .and_then(|p| child(p, "outlineLvl"))
                .and_then(|n| attr(n, "val")?.parse::<u8>().ok())
                .filter(|&l| l < 9);
            let align = ppr.and_then(parse_jc);
            let num = ppr.and_then(|p| child(p, "numPr")).and_then(|n| {
                let id = child(n, "numId").and_then(|i| attr(i, "val"))?.to_owned();
                let level = child(n, "ilvl").and_then(|i| attr(i, "val")?.parse::<usize>().ok());
                Some((id, level))
            });
            let format = child(s, "rPr").map(|r| FormatNode {
                bold: child(r, "b").map(on),
                italic: child(r, "i").map(on),
            });
            styles.insert(
                id.to_owned(),
                Style {
                    name: val("name").unwrap_or_default().to_lowercase(),
                    based: val("basedOn").map(str::to_owned),
                    outline,
                    align,
                    num,
                    format,
                },
            );
        }
        Styles { styles }
    }

    /// 从样式 `id` 沿继承链向上，返回第一个满足 `pick` 的结果。
    fn find<T>(&self, id: &str, mut pick: impl FnMut(&str, &Style) -> Option<T>) -> Option<T> {
        let mut at = Some(id);
        for _ in 0..MAX_STYLE_DEPTH {
            let key = at?;
            let style = self.styles.get(key)?;
            if let Some(found) = pick(key, style) {
                return Some(found);
            }
            at = style.based.as_deref();
        }
        None
    }

    /// 段落样式 `id` 的标题级别（1 起）：取大纲级别，或按样式名识别标题、文档标题样式。
    fn heading(&self, id: &str) -> Option<usize> {
        self.find(id, |_, s| {
            if let Some(level) = s.outline {
                return Some(usize::from(level) + 1);
            }
            if s.name == "title" {
                return Some(1);
            }
            s.name
                .strip_prefix("heading ")
                .and_then(|n| n.parse::<usize>().ok())
        })
    }

    /// 段落样式 `id` 是否是引用样式（`Quote`、`Intense Quote`）。
    fn quote(&self, id: &str) -> bool {
        self.find(id, |_, s| s.name.ends_with("quote").then_some(()))
            .is_some()
    }

    /// 段落样式 `id` 继承的对齐方式。
    fn align(&self, id: &str) -> Option<&'static str> {
        self.find(id, |_, s| s.align)
    }

    /// 段落样式 `id` 带的编号：编号实例、层级（未写时为 `None`）和写明编号的样式编号。
    fn num(&self, id: &str) -> Option<(String, Option<usize>, String)> {
        self.find(id, |key, s| {
            s.num
                .as_ref()
                .map(|(num, level)| (num.clone(), *level, key.to_owned()))
        })
    }

    /// 字符样式 `id` 在 `format` 基础上的格式。
    fn format(&self, id: &str, mut format: Format) -> Format {
        // 继承链上较近的样式优先：先收集再从远到近覆盖。
        let mut chain = Vec::new();
        self.find(id, |_, s| {
            chain.push(s.format);
            None::<()>
        });
        for node in chain.into_iter().rev().flatten() {
            if let Some(b) = node.bold {
                format.bold = b;
            }
            if let Some(i) = node.italic {
                format.italic = i;
            }
        }
        format
    }
}

/// 编号定义中的一层。
#[derive(Debug, Clone, Default)]
struct Level {
    /// 编号格式（`decimal`、`bullet`、`lowerLetter`……）。
    format: String,
    /// 编号文字的模板，`%1` 到 `%9` 代表各层的序号。
    text: String,
    /// 起始序号。
    start: u32,
    /// 关联的段落样式：标题样式通过它确定所在的层级。
    style: Option<String>,
}

/// 编号定义（`numbering.xml`）：编号实例到抽象编号定义各层的映射。
#[derive(Debug, Default)]
struct Numbering {
    /// 抽象编号定义：编号定义编号到各层。
    abstracts: HashMap<String, Vec<Level>>,
    /// 编号实例：实例编号到抽象编号定义编号。
    nums: HashMap<String, String>,
}

impl Numbering {
    /// 读取编号定义 `doc`。
    fn read(doc: &Document<'_>) -> Numbering {
        let root = doc.root_element();
        let mut abstracts = HashMap::new();
        for a in root
            .children()
            .filter(|n| n.tag_name().name() == "abstractNum")
        {
            let Some(id) = attr(a, "abstractNumId") else {
                continue;
            };
            let mut levels = vec![Level::default(); LEVELS];
            for l in a.children().filter(|n| n.tag_name().name() == "lvl") {
                let Some(slot) = attr(l, "ilvl")
                    .and_then(|v| v.parse::<usize>().ok())
                    .and_then(|i| levels.get_mut(i))
                else {
                    continue;
                };
                let val = |name: &str| child(l, name).and_then(|n| attr(n, "val"));
                *slot = Level {
                    format: val("numFmt").unwrap_or("decimal").to_owned(),
                    text: val("lvlText").unwrap_or_default().to_owned(),
                    start: val("start").and_then(|v| v.parse().ok()).unwrap_or(1),
                    style: val("pStyle").map(str::to_owned),
                };
            }
            abstracts.insert(id.to_owned(), levels);
        }
        let nums = root
            .children()
            .filter(|n| n.tag_name().name() == "num")
            .filter_map(|n| {
                let id = attr(n, "numId")?.to_owned();
                let abs = child(n, "abstractNumId").and_then(|a| attr(a, "val"))?;
                Some((id, abs.to_owned()))
            })
            .collect();
        Numbering { abstracts, nums }
    }

    /// 编号实例 `num` 的各层；没有该实例时返回 `None`。
    fn levels(&self, num: &str) -> Option<&[Level]> {
        self.abstracts.get(self.nums.get(num)?).map(Vec::as_slice)
    }
}

/// 把序号 `n` 按编号格式 `format` 写成文字；不认识的格式按阿拉伯数字。
fn number_text(n: u32, format: &str) -> String {
    match format {
        "upperRoman" => roman(n).to_uppercase(),
        "lowerRoman" => roman(n),
        "upperLetter" => letters(n).to_uppercase(),
        "lowerLetter" => letters(n),
        "chineseCounting"
        | "chineseCountingThousand"
        | "ideographTraditional"
        | "taiwaneseCounting"
        | "japaneseCounting" => chinese(n),
        "decimalEnclosedCircle" | "decimalEnclosedCircleChinese" if (1..=20).contains(&n) => {
            char::from_u32(0x2460 + n - 1).map_or(n.to_string(), String::from)
        }
        "decimalZero" if n < 10 => format!("0{n}"),
        _ => n.to_string(),
    }
}

/// 小写罗马数字；0 和超过 3999 的数写成阿拉伯数字。
fn roman(mut n: u32) -> String {
    if n == 0 || n > 3999 {
        return n.to_string();
    }
    const TABLE: [(u32, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut out = String::new();
    for (value, text) in TABLE {
        while n >= value {
            out.push_str(text);
            n -= value;
        }
    }
    out
}

/// 字母序号中同一字母最多重复的次数（次）。
///
/// 序号取自文件中的起始值，字母的重复次数与它成正比。取自调参：重复 26 次时序号为 676，
/// 超过实际文档中列表的长度。
const MAX_LETTER_REPEAT: u32 = 26;

/// 小写字母序号：1 为 a，26 为 z，27 为 aa（同一字母重复，WordprocessingML 的规则）；重复超过
/// [`MAX_LETTER_REPEAT`] 次的数写成阿拉伯数字。
fn letters(n: u32) -> String {
    if n == 0 {
        return String::new();
    }
    if n > 26 * MAX_LETTER_REPEAT {
        return n.to_string();
    }
    let letter = char::from(b'a' + ((n - 1) % 26) as u8);
    std::iter::repeat_n(letter, ((n - 1) / 26 + 1) as usize).collect()
}

/// 中文小写数字序号（一、十一、二十三），支持到 99；更大的数写成阿拉伯数字。
fn chinese(n: u32) -> String {
    const DIGITS: [&str; 10] = ["零", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
    let digit = |d: u32| DIGITS[(d % 10) as usize];
    match n {
        0..=9 => digit(n).to_owned(),
        10..=19 => format!("十{}", if n == 10 { "" } else { digit(n - 10) }),
        20..=99 => format!(
            "{}十{}",
            digit(n / 10),
            if n.is_multiple_of(10) {
                ""
            } else {
                digit(n % 10)
            }
        ),
        _ => n.to_string(),
    }
}

/// 转换后的一块。
struct Block {
    /// Markdown 文本，不含块之间的空行。
    text: String,
    /// 列表项所属的编号实例；同一编号实例的相邻列表项之间不空行，连成一个列表。
    list: Option<String>,
}

/// 脚注、尾注和批注互相引用的层数上限（层），更深的引用不转换。
///
/// 两层是脚注上的批注。损坏的文件里脚注可以引用自己，不限制时转换不会结束。
const MAX_NOTE_DEPTH: usize = 2;

/// 转换过程中的状态。
struct Converter<'a, 'i> {
    /// docx 压缩包。
    archive: &'a Archive<'a>,
    /// 主文档的关系：关系编号到（关系类型，目标在包中的路径）。
    rels: &'a HashMap<String, (String, String)>,
    /// 样式表。
    styles: &'a Styles,
    /// 编号定义。
    numbering: &'a Numbering,
    /// 脚注，按编号查找。
    footnotes: HashMap<String, Node<'a, 'i>>,
    /// 尾注，按编号查找。
    endnotes: HashMap<String, Node<'a, 'i>>,
    /// 批注，按编号查找。
    comments: HashMap<String, Node<'a, 'i>>,
    /// 各编号实例当前的序号，每层一个。
    counters: HashMap<String, [u32; LEVELS]>,
    /// 已转换的块。
    blocks: Vec<Block>,
    /// 脚注定义：引用标签和内容（Markdown），按首次引用的顺序。
    notes: Vec<(String, String)>,
    /// 正在转换的脚注、尾注和批注的层数，见 [`MAX_NOTE_DEPTH`]。
    note_depth: usize,
    /// 引用到的图片：地址和内容。
    media: Vec<(String, Arc<[u8]>)>,
    /// 段落中的文本框转换成的块：段落写完后接在它后面。
    pending: Vec<Block>,
    /// 上一块是列表项时的层级；嵌套层级不超过它加 1，避免缩进被当作代码块。
    list_depth: Option<usize>,
}

impl<'a, 'i> Converter<'a, 'i> {
    /// 转换 `parent` 中的块级元素：段落、表格，以及包着它们的内容控件。
    fn blocks(&mut self, parent: Node<'a, 'i>) {
        for node in parent.children().filter(Node::is_element) {
            match node.tag_name().name() {
                "p" => self.paragraph(node),
                "tbl" => {
                    let table = self.table(node);
                    self.push(table, None);
                }
                "sdt" => {
                    if let Some(content) = child(node, "sdtContent") {
                        self.blocks(content);
                    }
                }
                "customXml" | "ins" => self.blocks(node),
                _ => {}
            }
        }
    }

    /// 追加一块；`list` 为列表项所属的编号实例，不是列表项时为 `None` 并结束当前列表。
    fn push(&mut self, text: String, list: Option<String>) {
        if list.is_none() {
            self.list_depth = None;
        }
        self.blocks.push(Block { text, list });
    }

    /// 转换一个段落：标题、列表项、引用、分隔线或普通段落；没有文字的段落不输出。
    fn paragraph(&mut self, p: Node<'a, 'i>) {
        let ppr = child(p, "pPr");
        let style = ppr
            .and_then(|n| child(n, "pStyle"))
            .and_then(|n| attr(n, "val"))
            .unwrap_or_default();
        let align = ppr
            .and_then(parse_jc)
            .or_else(|| self.styles.align(style))
            .filter(|&a| a != "left");
        let has_bottom_rule = ppr
            .and_then(|n| child(n, "pBdr"))
            .and_then(|bdr| child(bdr, "bottom"))
            .is_some_and(|b| !matches!(attr(b, "val"), Some("none" | "nil")));
        let has_page_break = p
            .descendants()
            .any(|n| n.tag_name().name() == "br" && attr(n, "type") == Some("page"));
        let page_break_before = ppr
            .and_then(|n| child(n, "pageBreakBefore"))
            .is_some_and(|n| !matches!(attr(n, "val"), Some("0" | "false" | "off")));
        let section_break = ppr.and_then(|n| child(n, "sectPr")).is_some_and(|sect| {
            !matches!(
                child(sect, "type").and_then(|n| attr(n, "val")),
                Some("continuous" | "nextColumn")
            )
        });
        let content = self.inline(p, Format::default());
        let pending = std::mem::take(&mut self.pending);
        if page_break_before
            && self
                .blocks
                .last()
                .is_some_and(|b| b.text != PAGE_BREAK_MARKER)
        {
            self.push(PAGE_BREAK_MARKER.to_owned(), None);
        }
        let label = self.number_label(ppr, style);
        let outline = ppr
            .and_then(|n| child(n, "outlineLvl"))
            .and_then(|n| attr(n, "val")?.parse::<usize>().ok())
            .filter(|&l| l < 9)
            .map(|l| l + 1);
        let heading = outline.or_else(|| self.styles.heading(style));
        let text = content.trim();
        if text.is_empty() && label.is_none() {
            if has_bottom_rule && self.blocks.last().is_some_and(|b| b.text != "---") {
                self.push("---".to_owned(), None);
            }
            if (has_page_break || section_break)
                && self
                    .blocks
                    .last()
                    .is_some_and(|b| b.text != PAGE_BREAK_MARKER)
            {
                self.push(PAGE_BREAK_MARKER.to_owned(), None);
            }
            self.blocks.extend(pending);
            return;
        }
        if let Some(level) = heading {
            let lvl = level.min(6);
            let mut inner = String::new();
            if let Some((label, ..)) = &label {
                escape(label, &mut inner);
                inner.push(' ');
            }
            inner.push_str(&text.replace("<br>", " "));
            let md = format!("{} {inner}", "#".repeat(lvl));
            self.push(aligned_block(align, md), None);
        } else if let Some((label, level, bullet, num)) = label {
            let depth = match self.list_depth {
                Some(prev) => level.min(prev + 1),
                None => 0,
            };
            let ordered = label.strip_suffix('.').filter(|n| n.parse::<u32>().is_ok());
            if !bullet && ordered.is_none() && depth == 0 {
                // 编号的文字不是「数字加句点」（「（一）」「1.1」），Markdown 的有序列表无法
                // 表示：顶层的写成段落，编号文字写在开头。
                let mut out = String::new();
                escape(&label, &mut out);
                out.push(' ');
                out.push_str(text);
                self.push(out, None);
            } else {
                let mut out = "    ".repeat(depth);
                match ordered {
                    _ if bullet => out.push_str("- "),
                    Some(n) => out.push_str(&format!("{n}. ")),
                    // 嵌套层级中的特殊编号：写成无序列表项以保留层级，编号文字写在开头。
                    None => {
                        out.push_str("- ");
                        escape(&label, &mut out);
                        out.push(' ');
                    }
                }
                out.push_str(text);
                self.push(out, Some(num));
                self.list_depth = Some(depth);
            }
        } else if self.styles.quote(style) {
            self.push(format!("> {text}"), None);
        } else {
            self.push(aligned_block(align, text.to_owned()), None);
        }
        if (has_page_break || section_break)
            && self
                .blocks
                .last()
                .is_some_and(|b| b.text != PAGE_BREAK_MARKER)
        {
            self.push(PAGE_BREAK_MARKER.to_owned(), None);
        }
        if has_bottom_rule
            && heading.is_none()
            && self.blocks.last().is_some_and(|b| b.text != "---")
        {
            self.push("---".to_owned(), None);
        }
        for block in pending {
            self.push(block.text, None);
        }
    }

    /// 段落的编号：编号文字、层级（0 起）、是否是项目符号和编号实例；没有编号时返回 `None`。
    ///
    /// 段落直接写明的编号优先，其次是段落样式带的编号；编号实例为 `0` 表示取消编号。
    fn number_label(
        &mut self,
        ppr: Option<Node<'_, '_>>,
        style: &str,
    ) -> Option<(String, usize, bool, String)> {
        let direct = ppr.and_then(|p| child(p, "numPr")).map(|n| {
            let num = child(n, "numId").and_then(|i| attr(i, "val"));
            let level = child(n, "ilvl").and_then(|i| attr(i, "val")?.parse::<usize>().ok());
            (num.map(str::to_owned), level)
        });
        let (num, level) = match direct {
            Some((Some(num), level)) => (num, level),
            // 只写了层级、没写编号实例：编号实例取自样式。
            Some((None, level)) => {
                let (num, _, _) = self.styles.num(style)?;
                (num, level)
            }
            None => {
                let (num, level, owner) = self.styles.num(style)?;
                // 样式没写层级时，取编号定义中关联该样式的那一层（标题编号常用这种写法）。
                // 先找关联段落样式本身的层，其次是写明编号的上级样式。
                let level = level.or_else(|| {
                    let levels = self.numbering.levels(&num)?;
                    let find =
                        |id: &str| levels.iter().position(|l| l.style.as_deref() == Some(id));
                    find(style).or_else(|| find(&owner))
                });
                (num, level)
            }
        };
        if num == "0" {
            return None;
        }
        let levels = self.numbering.levels(&num)?;
        let level = level.unwrap_or(0).min(LEVELS - 1);
        let def = levels.get(level)?;
        if def.format == "none" {
            return None;
        }
        let counters = self.counters.entry(num.clone()).or_insert([0; LEVELS]);
        // 首次出现的层从起始序号开始；更深的各层重新计数。
        counters[level] = if counters[level] == 0 {
            def.start.max(1)
        } else {
            counters[level] + 1
        };
        for deeper in counters.iter_mut().skip(level + 1) {
            *deeper = 0;
        }
        if def.format == "bullet" {
            return Some((String::new(), level, true, num));
        }
        let snapshot = *counters;
        let mut label = def.text.clone();
        for (k, item) in levels.iter().enumerate().take(level + 1).rev() {
            let n = snapshot[k].max(item.start.max(1));
            label = label.replace(&format!("%{}", k + 1), &number_text(n, &item.format));
        }
        Some((label, level, false, num))
    }

    /// 转换 `parent` 的行内内容（文字、链接、图片、脚注引用），样式在 `format` 基础上叠加；
    /// 返回 Markdown。
    fn inline(&mut self, parent: Node<'a, 'i>, format: Format) -> String {
        let mut runs: Vec<(String, Format)> = Vec::new();
        let mut out = String::new();
        for node in parent.children().filter(Node::is_element) {
            match node.tag_name().name() {
                "r" => {
                    let mut style = format;
                    if let Some(rpr) = child(node, "rPr") {
                        if let Some(id) = child(rpr, "rStyle").and_then(|n| attr(n, "val")) {
                            style = self.styles.format(id, style);
                        }
                        style = apply_format(style, rpr);
                    }
                    for item in node.children().filter(Node::is_element) {
                        match item.tag_name().name() {
                            "t" => {
                                let mut text = String::new();
                                escape(item.text().unwrap_or_default(), &mut text);
                                runs.push((text, style));
                            }
                            "tab" | "ptab" => runs.push((" ".to_owned(), style)),
                            "br" | "cr" => {
                                if attr(item, "type") != Some("page") {
                                    runs.push(("<br>".to_owned(), Format::default()));
                                }
                            }
                            "noBreakHyphen" => runs.push(("\\-".to_owned(), style)),
                            other => {
                                flush_runs(&mut runs, &mut out);
                                self.run_object(other, item, &mut out);
                            }
                        }
                    }
                }
                "hyperlink" => {
                    flush_runs(&mut runs, &mut out);
                    let inner = self.inline(node, format);
                    let target = rel_attr(node, "id")
                        .and_then(|id| self.target(id))
                        .filter(|t| !t.is_empty());
                    match target {
                        Some(url) if !inner.trim().is_empty() => {
                            out.push_str(&format!("[{inner}](<{}>)", link_target(&url)));
                        }
                        _ => out.push_str(&inner),
                    }
                }
                "ins" | "smartTag" | "customXml" | "fldSimple" | "bdo" | "dir" | "moveTo" => {
                    flush_runs(&mut runs, &mut out);
                    out.push_str(&self.inline(node, format));
                }
                "sdt" => {
                    flush_runs(&mut runs, &mut out);
                    if let Some(content) = child(node, "sdtContent") {
                        out.push_str(&self.inline(content, format));
                    }
                }
                "oMath" => {
                    flush_runs(&mut runs, &mut out);
                    let latex = omml_to_latex(node, 0);
                    let trimmed = latex.trim();
                    if !trimmed.is_empty() {
                        out.push_str(&format!("${trimmed}$"));
                    }
                }
                "oMathPara" => {
                    flush_runs(&mut runs, &mut out);
                    let latex = omml_to_latex(node, 0);
                    let trimmed = latex.trim();
                    if !trimmed.is_empty() {
                        self.pending.push(Block {
                            text: format!("$$\n{trimmed}\n$$"),
                            list: None,
                        });
                    }
                }
                _ => {}
            }
        }
        flush_runs(&mut runs, &mut out);
        out
    }

    /// 转换行内的非文字对象：图片、图表、脚注和批注的引用、文本框。
    fn run_object(&mut self, name: &str, node: Node<'a, 'i>, out: &mut String) {
        match name {
            "drawing" | "pict" | "object" => self.drawing(node, out),
            "AlternateContent" => {
                // 优先用兼容内容（`Fallback`），其中是所有版本都能显示的图片。
                let pick = child(node, "Fallback").or_else(|| child(node, "Choice"));
                if let Some(pick) = pick {
                    for n in pick.children().filter(Node::is_element) {
                        self.run_object(n.tag_name().name(), n, out);
                    }
                }
            }
            "footnoteReference" => {
                let note = attr(node, "id").and_then(|id| self.footnotes.get(id).copied());
                self.note_reference(note, None, out);
            }
            "endnoteReference" => {
                let note = attr(node, "id").and_then(|id| self.endnotes.get(id).copied());
                self.note_reference(note, None, out);
            }
            "commentReference" => {
                let note = attr(node, "id").and_then(|id| self.comments.get(id).copied());
                let author = note.and_then(|n| attr(n, "author")).unwrap_or_default();
                let prefix = t!("preview-docx-comment", author = author.to_owned());
                self.note_reference(note, Some(prefix), out);
            }
            _ => {}
        }
    }

    /// 写出脚注引用 `[^n]`，并把 `note` 的内容记为脚注定义；`prefix` 写在内容前面。
    fn note_reference(
        &mut self,
        note: Option<Node<'a, 'i>>,
        prefix: Option<String>,
        out: &mut String,
    ) {
        let Some(note) = note.filter(|_| self.note_depth < MAX_NOTE_DEPTH) else {
            return;
        };
        // 先占住编号：内容里的引用（脚注上的批注）接着往后编。
        let index = self.notes.len();
        let label = (index + 1).to_string();
        self.notes.push((label.clone(), String::new()));
        let mut text = String::new();
        if let Some(prefix) = prefix {
            escape(&prefix, &mut text);
        }
        self.note_depth += 1;
        let paragraphs: Vec<String> = note
            .children()
            .filter(|n| n.tag_name().name() == "p")
            .map(|p| self.inline(p, Format::default()).trim().to_owned())
            .filter(|t| !t.is_empty())
            .collect();
        self.note_depth -= 1;
        text.push_str(&paragraphs.join("<br>"));
        out.push_str(&format!("[^{label}]"));
        self.notes[index].1 = text;
    }

    /// 转换 `<w:drawing>`、`<w:pict>` 中的图片、图表和文本框。
    fn drawing(&mut self, node: Node<'a, 'i>, out: &mut String) {
        // 文本框：内容是段落，放在所在段落之后。
        // 只取本层的文本框：嵌在其中的文本框在转换其内容时处理，在这里一并取出会使每嵌套
        // 一层工作量翻倍。
        let is_box = |n: &Node<'a, 'i>| n.tag_name().name() == "txbxContent";
        let nested = |n: &Node<'a, 'i>| {
            (n.ancestors().skip(1))
                .take_while(|a| *a != node)
                .any(|a| is_box(&a))
        };
        for content in node.descendants().filter(|n| is_box(n) && !nested(n)) {
            let start = self.blocks.len();
            self.blocks(content);
            let inner: Vec<Block> = self.blocks.drain(start..).collect();
            for block in inner {
                let quoted = block
                    .text
                    .lines()
                    .map(|l| format!("> {l}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                self.pending.push(Block {
                    text: quoted,
                    list: None,
                });
            }
        }
        if let Some(chart) = node.descendants().find(|n| n.tag_name().name() == "chart") {
            if let Some(path) = rel_attr(chart, "id").and_then(|id| self.target(id)) {
                let title = node
                    .descendants()
                    .find(|n| n.tag_name().name() == "docPr")
                    .and_then(|n| attr(n, "title").or_else(|| attr(n, "descr")));
                let block = Block {
                    text: crate::ooxml::chart(self.archive, &path, title),
                    list: None,
                };
                self.pending.insert(0, block);
            }
            return;
        }
        let image = node
            .descendants()
            .filter(|n| matches!(n.tag_name().name(), "blip" | "imagedata"))
            .find_map(|n| rel_attr(n, "embed").or_else(|| rel_attr(n, "id")));
        let Some(path) = image.and_then(|id| self.target(id)) else {
            return;
        };
        let doc_pr = node.descendants().find(|n| n.tag_name().name() == "docPr");
        let alt = doc_pr
            .and_then(|n| attr(n, "descr"))
            .filter(|d| !d.is_empty())
            .unwrap_or_default();
        // 显示宽度取自版式中的尺寸（`cx`，单位为 EMU，1 逻辑像素 = 9525 EMU）。
        let width = node
            .descendants()
            .find(|n| n.tag_name().name() == "extent")
            .and_then(|n| attr(n, "cx")?.parse::<u64>().ok())
            .map(|cx| cx / 9525)
            .filter(|&w| w > 0);
        out.push_str(&image_markdown(
            self.archive,
            &mut self.media,
            &path,
            alt,
            width,
        ));
    }

    /// 关系编号 `id` 的目标：包中的路径，外部链接为原样的网址。
    fn target(&self, id: &str) -> Option<String> {
        self.rels.get(id).map(|(_, target)| target.clone())
    }

    /// 转换表格：合并的单元格留空，段落之间以换行分隔；只有一格的表格常用作框住一段内容，
    /// 转换为引用块。
    fn table(&mut self, tbl: Node<'a, 'i>) -> String {
        let mut rows: Vec<Vec<String>> = Vec::new();
        for tr in wrapped(tbl, "tr") {
            let mut row = Vec::new();
            for tc in wrapped(tr, "tc") {
                let tcpr = child(tc, "tcPr");
                let span = tcpr.and_then(|p| child(p, "gridSpan"));
                let span = crate::convert::span(span.and_then(|n| attr(n, "val")));
                // 纵向合并的后续单元格：内容在第一格中，这里留空。
                let continued = tcpr
                    .and_then(|p| child(p, "vMerge"))
                    .is_some_and(|n| attr(n, "val") != Some("restart"));
                let text = if continued {
                    String::new()
                } else {
                    self.cell(tc)
                };
                row.push(text);
                row.extend(std::iter::repeat_n(String::new(), span - 1));
            }
            rows.push(row);
        }
        format_table(&rows)
    }

    /// 转换单元格：各段落（含嵌套表格中的文字）以 `<br>` 连接成一行。
    fn cell(&mut self, tc: Node<'a, 'i>) -> String {
        let mut lines = Vec::new();
        self.cell_lines(tc, &mut lines);
        lines.join("<br>")
    }

    /// 把 `parent` 中的段落逐段转换成一行文字，追加到 `lines`；嵌套表格的单元格逐格展开。
    fn cell_lines(&mut self, parent: Node<'a, 'i>, lines: &mut Vec<String>) {
        for node in parent.children().filter(Node::is_element) {
            match node.tag_name().name() {
                "p" => {
                    let mut text = String::new();
                    if let Some((label, _, bullet, _)) = self.number_label(child(node, "pPr"), "") {
                        if bullet {
                            text.push_str("• ");
                        } else {
                            escape(&label, &mut text);
                            text.push(' ');
                        }
                    }
                    text.push_str(self.inline(node, Format::default()).trim());
                    let text = text.trim().to_owned();
                    if !text.is_empty() {
                        lines.push(text);
                    }
                    // 单元格中的文本框、图表无法放进表格，放在表格之后。
                    let pending = std::mem::take(&mut self.pending);
                    self.blocks.extend(pending);
                }
                "tbl" | "tr" | "tc" | "sdt" | "sdtContent" | "customXml" => {
                    self.cell_lines(node, lines);
                }
                _ => {}
            }
        }
    }

    /// 结束转换：块之间空一行（相邻的列表项之间不空行），最后写脚注定义。
    fn finish(mut self) -> Converted {
        let pending = std::mem::take(&mut self.pending);
        self.blocks.extend(pending);
        let mut markdown = String::new();
        let mut prev_list: Option<&str> = None;
        for block in self.blocks.iter().filter(|b| !b.text.is_empty()) {
            let list = block.list.as_deref();
            if !markdown.is_empty() {
                let same = list.is_some() && list == prev_list;
                markdown.push_str(if same { "\n" } else { "\n\n" });
            }
            markdown.push_str(&block.text);
            prev_list = list;
        }
        for (label, text) in &self.notes {
            markdown.push_str(&format!("\n\n[^{label}]: {text}"));
        }
        markdown.push('\n');
        Converted {
            markdown,
            media: self.media,
        }
    }
}

/// Office Math（OMML）转换的最大递归层数，防止恶意嵌套公式耗尽栈空间。
const MAX_OMML_DEPTH: usize = 32;

/// 将常见 OMML 数学节点（分式、上下标、根号、求和/积分、括号组、矩阵）转换为 LaTeX 源码。
fn omml_to_latex(node: Node<'_, '_>, depth: usize) -> String {
    if depth > MAX_OMML_DEPTH {
        return String::new();
    }
    let mut out = String::new();
    for n in node.children().filter(Node::is_element) {
        match n.tag_name().name() {
            "r" => {
                for t in n
                    .children()
                    .filter(|c| c.tag_name().name() == "t")
                    .filter_map(|c| c.text())
                {
                    out.push_str(&t.replace('$', r"\$").replace('%', r"\%"));
                }
            }
            "f" => {
                let num = child(n, "num").map_or_else(String::new, |c| omml_to_latex(c, depth + 1));
                let den = child(n, "den").map_or_else(String::new, |c| omml_to_latex(c, depth + 1));
                out.push_str(&format!(r"\frac{{{num}}}{{{den}}}"));
            }
            "sSup" => {
                let base = child(n, "e").map_or_else(String::new, |c| omml_to_latex(c, depth + 1));
                let sup = child(n, "sup").map_or_else(String::new, |c| omml_to_latex(c, depth + 1));
                out.push_str(&format!("{{{base}}}^{{{sup}}}"));
            }
            "sSub" => {
                let base = child(n, "e").map_or_else(String::new, |c| omml_to_latex(c, depth + 1));
                let sub = child(n, "sub").map_or_else(String::new, |c| omml_to_latex(c, depth + 1));
                out.push_str(&format!("{{{base}}}_{{{sub}}}"));
            }
            "sSubSup" => {
                let base = child(n, "e").map_or_else(String::new, |c| omml_to_latex(c, depth + 1));
                let sub = child(n, "sub").map_or_else(String::new, |c| omml_to_latex(c, depth + 1));
                let sup = child(n, "sup").map_or_else(String::new, |c| omml_to_latex(c, depth + 1));
                out.push_str(&format!("{{{base}}}_{{{sub}}}^{{{sup}}}"));
            }
            "rad" => {
                let deg = child(n, "deg")
                    .map(|c| omml_to_latex(c, depth + 1))
                    .filter(|s| !s.trim().is_empty());
                let expr = child(n, "e").map_or_else(String::new, |c| omml_to_latex(c, depth + 1));
                match deg {
                    Some(d) => out.push_str(&format!(r"\sqrt[{d}]{{{expr}}}")),
                    None => out.push_str(&format!(r"\sqrt{{{expr}}}")),
                }
            }
            "nary" => {
                let op = match child(n, "naryPr")
                    .and_then(|pr| child(pr, "chr"))
                    .and_then(|c| attr(c, "val"))
                {
                    Some("∑") => r"\sum",
                    Some("∏") => r"\prod",
                    Some("∮") => r"\oint",
                    Some("∬") => r"\iint",
                    _ => r"\int",
                };
                out.push_str(op);
                if let Some(sub) = child(n, "sub")
                    .map(|c| omml_to_latex(c, depth + 1))
                    .filter(|s| !s.trim().is_empty())
                {
                    out.push_str(&format!("_{{{sub}}}"));
                }
                if let Some(sup) = child(n, "sup")
                    .map(|c| omml_to_latex(c, depth + 1))
                    .filter(|s| !s.trim().is_empty())
                {
                    out.push_str(&format!("^{{{sup}}}"));
                }
                if let Some(expr) = child(n, "e") {
                    out.push(' ');
                    out.push_str(&omml_to_latex(expr, depth + 1));
                }
            }
            "d" => {
                let dpr = child(n, "dPr");
                let beg = dpr
                    .and_then(|pr| child(pr, "begChr"))
                    .and_then(|c| attr(c, "val"))
                    .unwrap_or("(");
                let end = dpr
                    .and_then(|pr| child(pr, "endChr"))
                    .and_then(|c| attr(c, "val"))
                    .unwrap_or(")");
                let parts: Vec<String> = n
                    .children()
                    .filter(|c| c.tag_name().name() == "e")
                    .map(|c| omml_to_latex(c, depth + 1))
                    .collect();
                fn delim(s: &str) -> &str {
                    match s {
                        "" => ".",
                        "{" => r"\{",
                        "}" => r"\}",
                        other => other,
                    }
                }
                let open = delim(beg);
                let close = delim(end);
                out.push_str(&format!(r"\left{open}{}\right{close}", parts.join(", ")));
            }
            "m" => {
                let rows: Vec<String> = n
                    .children()
                    .filter(|c| c.tag_name().name() == "mr")
                    .map(|mr| {
                        mr.children()
                            .filter(|c| c.tag_name().name() == "e")
                            .map(|e| omml_to_latex(e, depth + 1))
                            .collect::<Vec<_>>()
                            .join(" & ")
                    })
                    .collect();
                out.push_str(&format!(
                    r"\begin{{matrix}}{}\end{{matrix}}",
                    rows.join(r" \\ ")
                ));
            }
            "oMath" | "e" | "num" | "den" | "sup" | "sub" | "deg" | "func" | "fName" | "acc"
            | "bar" | "box" | "borderBox" | "groupChr" | "limLow" | "limUpp" => {
                out.push_str(&omml_to_latex(n, depth + 1));
            }
            _ => {}
        }
    }
    out
}

fn docx_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() && !matches!(c, '\t' | '\n' | '\r') => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn find_wt(rest: &str) -> Option<usize> {
    let bytes = rest.as_bytes();
    let mut from = 0;
    while let Some(found) = rest[from..].find("<w:t") {
        let pos = from + found;
        let next = bytes.get(pos + 4).copied().unwrap_or(b' ');
        if matches!(next, b' ' | b'>' | b'/') {
            return Some(pos);
        }
        from = pos + 4;
    }
    None
}

struct ParagraphSpan {
    start: usize,
    end: usize,
    text: String,
}

fn decode_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let Some(semi) = rest.find(';') else {
            out.push_str(rest);
            return out;
        };
        let entity = &rest[1..semi];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => {
                entity[1..].parse::<u32>().ok().and_then(char::from_u32)
            }
            _ => None,
        };
        if let Some(ch) = decoded {
            out.push(ch);
            rest = &rest[semi + 1..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    if !rest.is_empty() {
        out.push_str(rest);
    }
    out
}

/// 段落内部文本：按顺序拼接 `<w:t>` 文本节点。
fn paragraph_text(inner: &str) -> String {
    let mut out = String::new();
    let bytes = inner.as_bytes();
    let mut from = 0;
    while let Some(rel) = inner[from..].find("<w:t") {
        let start = from + rel;
        let next = bytes.get(start + 4).copied().unwrap_or(b' ');
        if !matches!(next, b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/') {
            from = start + 4;
            continue;
        }
        let Some(open_end_rel) = inner[start..].find('>') else {
            break;
        };
        let open_end = start + open_end_rel + 1;
        if inner[start..open_end].trim_end().ends_with("/>") {
            from = open_end;
            continue;
        }
        let Some(close_rel) = inner[open_end..].find("</w:t>") else {
            break;
        };
        let content_end = open_end + close_rel;
        out.push_str(&decode_entities(&inner[open_end..content_end]));
        from = content_end + "</w:t>".len();
    }
    out
}

/// 扫描 `<w:p>` 块；跳过自闭合 `<w:p/>`，返回含起止标签的字节区间与段落纯文本。
fn paragraph_spans(xml: &str) -> Vec<ParagraphSpan> {
    let mut result = Vec::new();
    let bytes = xml.as_bytes();
    let mut cursor = 0;
    while let Some(offset) = xml[cursor..].find("<w:p") {
        let start = cursor + offset;
        let after = bytes.get(start + 4).copied();
        if !matches!(after, Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')) {
            cursor = start + 4;
            continue;
        }
        let Some(tag_end_rel) = xml[start..].find('>') else {
            break;
        };
        let tag_end = start + tag_end_rel + 1;
        if xml[start..tag_end].trim_end().ends_with("/>") {
            cursor = tag_end;
            continue;
        }
        let Some(close_rel) = xml[tag_end..].find("</w:p>") else {
            break;
        };
        let content_end = tag_end + close_rel;
        let end = content_end + "</w:p>".len();
        result.push(ParagraphSpan {
            start,
            end,
            text: paragraph_text(&xml[tag_end..content_end]),
        });
        cursor = end;
    }
    result
}

/// 取 `inner` 中第一个 `<name>` 元素的完整 XML；`exclude` 区间内的匹配跳过。
fn extract_element_outside(
    inner: &str,
    name: &str,
    exclude: Option<(usize, usize)>,
) -> Option<String> {
    let open = format!("<{name}");
    let close = format!("</{name}>");
    let bytes = inner.as_bytes();
    let mut from = 0;
    while let Some(rel) = inner[from..].find(&open) {
        let start = from + rel;
        let after = bytes.get(start + open.len()).copied();
        if !matches!(after, Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')) {
            from = start + open.len();
            continue;
        }
        let open_end_rel = inner[start..].find('>')?;
        let open_end = start + open_end_rel + 1;
        if inner[start..open_end].trim_end().ends_with("/>") {
            if exclude.is_none_or(|(x, y)| open_end <= x || start >= y) {
                return Some(inner[start..open_end].to_owned());
            }
            from = open_end;
            continue;
        }
        let close_rel = inner[open_end..].find(&close)?;
        let end = open_end + close_rel + close.len();
        if exclude.is_none_or(|(x, y)| end <= x || start >= y) {
            return Some(inner[start..end].to_owned());
        }
        from = end;
    }
    None
}

/// 保留 pPr 与首个 run 的 rPr，其余 run 收敛为单个文本 run。
fn render_paragraph_xml(original: &str, text: &str) -> String {
    let Some(open_end_rel) = original.find('>') else {
        return original.to_owned();
    };
    let open_end = open_end_rel + 1;
    let open_tag = &original[..open_end];
    let inner = original
        .strip_suffix("</w:p>")
        .map_or("", |body| &body[open_end..]);
    let p_pr_span = extract_element_outside(inner, "w:pPr", None)
        .and_then(|p_pr| inner.find(&p_pr).map(|start| (start, start + p_pr.len())));
    let p_pr = p_pr_span
        .map(|(start, end)| inner[start..end].to_owned())
        .unwrap_or_default();
    let r_pr = extract_element_outside(inner, "w:rPr", p_pr_span).unwrap_or_default();
    let escaped = docx_escape(text);
    format!("{open_tag}{p_pr}<w:r>{r_pr}<w:t xml:space=\"preserve\">{escaped}</w:t></w:r></w:p>")
}

fn read_document_xml(package: &[u8]) -> Result<String, String> {
    let archive =
        crate::zip::Archive::open(package).map_err(|error| format!("open docx: {error:?}"))?;
    let name = archive
        .names()
        .find(|name| name.eq_ignore_ascii_case("word/document.xml"))
        .ok_or_else(|| "docx has no word/document.xml".to_owned())?
        .to_owned();
    let bytes = archive
        .read_exact(&name)
        .ok_or_else(|| "missing zip entry".to_owned())?
        .map_err(|error| format!("read {name}: {error:?}"))?;
    String::from_utf8(bytes).map_err(|_| "word/document.xml is not UTF-8".to_owned())
}

fn rewrite_document_xml_package(
    original: &[u8],
    transform: impl FnOnce(&str) -> String,
) -> Result<Vec<u8>, String> {
    let archive =
        crate::zip::Archive::open(original).map_err(|error| format!("open docx: {error:?}"))?;
    let count = archive.names().count();
    let mut files: Vec<(String, Vec<u8>)> = Vec::with_capacity(count);
    for index in 0..count {
        let name = archive
            .names()
            .nth(index)
            .ok_or_else(|| "missing zip entry".to_owned())?
            .to_owned();
        let bytes = archive
            .read_at(index)
            .ok_or_else(|| "missing zip entry".to_owned())?
            .map_err(|error| format!("read {name}: {error:?}"))?;
        files.push((name, bytes));
    }
    let mut patched = false;
    let mut transform = Some(transform);
    for (name, bytes) in &mut files {
        if name.eq_ignore_ascii_case("word/document.xml") {
            let xml = std::str::from_utf8(bytes)
                .map_err(|_| "word/document.xml is not UTF-8".to_owned())?;
            if let Some(transform) = transform.take() {
                *bytes = transform(xml).into_bytes();
            }
            patched = true;
        }
    }
    if !patched {
        return Err("docx has no word/document.xml".to_owned());
    }
    let refs: Vec<(&str, &[u8], bool)> = files
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice(), false))
        .collect();
    crate::zip::write(&refs).ok_or_else(|| "failed to write docx zip".to_owned())
}

/// 提取按文档顺序排列的段落纯文本（表格内段落也计入，自闭合 `<w:p/>` 跳过）。
///
/// # Errors
///
/// docx 包损坏、缺少 `word/document.xml` 或不是 UTF-8 时返回错误。
pub fn extract_paragraphs(bytes: &[u8]) -> Result<Vec<String>, String> {
    let xml = read_document_xml(bytes)?;
    Ok(paragraph_spans(&xml)
        .into_iter()
        .map(|span| span.text)
        .collect())
}

/// 按段落顺序写回文本：与原文相同的段落原样保留（不压平多 run 样式），
/// `texts` 少于段落数时其余段落保持不变。
///
/// # Errors
///
/// docx 包损坏、缺少 `word/document.xml` 或无法重新打包时返回错误。
pub fn rewrite_paragraphs(original: &[u8], texts: &[String]) -> Result<Vec<u8>, String> {
    let xml = read_document_xml(original)?;
    let spans = paragraph_spans(&xml);
    if spans.is_empty() {
        return Err("docx has no paragraphs".to_owned());
    }
    let mut out = String::with_capacity(xml.len());
    let mut cursor = 0;
    for (index, span) in spans.iter().enumerate() {
        out.push_str(&xml[cursor..span.start]);
        match texts.get(index) {
            Some(text) if text != &span.text => {
                out.push_str(&render_paragraph_xml(&xml[span.start..span.end], text));
            }
            _ => out.push_str(&xml[span.start..span.end]),
        }
        cursor = span.end;
    }
    out.push_str(&xml[cursor..]);
    rewrite_document_xml_package(original, |_| out)
}

fn replace_paragraph_text(block: &str, text: &str) -> String {
    let escaped = docx_escape(text);
    let mut out = String::new();
    let mut rest = block;
    let mut first = true;
    loop {
        let Some(tag_start) = find_wt(rest) else {
            out.push_str(rest);
            break;
        };
        let Some(open_rel) = rest[tag_start..].find('>') else {
            out.push_str(rest);
            break;
        };
        let open_end = tag_start + open_rel;
        let self_closing = rest[..=open_end].ends_with("/>");
        if self_closing {
            out.push_str(&rest[..tag_start]);
            if first {
                out.push_str(&format!("<w:t xml:space=\"preserve\">{escaped}</w:t>"));
                first = false;
            }
            rest = &rest[open_end + 1..];
            continue;
        }
        let content_start = open_end + 1;
        let Some(close_rel) = rest[content_start..].find("</w:t>") else {
            out.push_str(rest);
            break;
        };
        let close_end = content_start + close_rel + 6;
        out.push_str(&rest[..tag_start]);
        if first {
            out.push_str(&format!("<w:t xml:space=\"preserve\">{escaped}</w:t>"));
            first = false;
        } else {
            out.push_str("<w:t></w:t>");
        }
        rest = &rest[close_end..];
    }
    out
}

fn marked_text_line(line: &str) -> String {
    let trimmed = line.trim();
    let without_prefix = trimmed
        .trim_start_matches('#')
        .trim_start_matches('>')
        .trim_start();
    let without_list = without_prefix
        .strip_prefix("- ")
        .or_else(|| without_prefix.strip_prefix("* "))
        .unwrap_or(without_prefix);
    without_list.replace("**", "").replace('`', "")
}

fn patch_document_xml(original: &str, markdown: &str) -> String {
    let lines: Vec<String> = markdown
        .lines()
        .map(marked_text_line)
        .filter(|line| !line.trim().is_empty())
        .collect();
    let mut out = String::new();
    let mut rest = original;
    let mut line_index = 0_usize;
    while let Some(found) = rest.find("<w:p") {
        let after = rest.as_bytes().get(found + 4).copied().unwrap_or(b' ');
        if !matches!(after, b' ' | b'>' | b'/') {
            out.push_str(&rest[..found + 4]);
            rest = &rest[found + 4..];
            continue;
        }
        let Some(end_rel) = rest[found..].find("</w:p>") else {
            break;
        };
        let end = found + end_rel + 6;
        let block = &rest[found..end];
        out.push_str(&rest[..found]);
        if block.contains("<w:t")
            && line_index < lines.len()
            && lines[line_index]
                .trim_start()
                .starts_with(|c: char| c != '|')
        {
            out.push_str(&replace_paragraph_text(block, &lines[line_index]));
            line_index += 1;
        } else {
            out.push_str(block);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// 在原 docx 包上就地改写正文文字，保留原有样式、主题、页眉页脚与图片等部件。
///
/// # Errors
///
/// 原文件不是有效 zip / docx 或写入失败时返回错误。
pub fn patch_docx(original: &[u8], markdown: &str) -> Result<Vec<u8>, String> {
    rewrite_document_xml_package(original, |xml| patch_document_xml(xml, markdown))
}

/// 把 Markdown/纯文本写成最小可用的 docx（标题加粗、段落、简单表格行转段落），用于导出编辑结果。
///
/// 超出 zip 写作上限时返回 `None`。
#[must_use]
pub fn write_docx_from_markdown(markdown: &str) -> Option<Vec<u8>> {
    let mut body = String::new();
    for line in markdown.lines() {
        let trimmed = line.trim_end();
        if trimmed.trim() == PAGE_BREAK_MARKER {
            body.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
            continue;
        }
        let (bold, text) = if let Some(rest) = trimmed.strip_prefix("### ") {
            (true, rest)
        } else if let Some(rest) = trimmed.strip_prefix("## ") {
            (true, rest)
        } else if let Some(rest) = trimmed.strip_prefix("# ") {
            (true, rest)
        } else {
            (false, trimmed)
        };
        let runs = if bold {
            let escaped = docx_escape(text);
            format!("<w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">{escaped}</w:t></w:r>")
        } else {
            let escaped = docx_escape(text);
            format!("<w:r><w:t xml:space=\"preserve\">{escaped}</w:t></w:r>")
        };
        let _ = std::fmt::Write::write_fmt(&mut body, format_args!("<w:p>{runs}</w:p>"));
    }
    if body.is_empty() {
        body.push_str("<w:p/>");
    }
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}<w:sectPr/></w:body></w:document>"
    );
    let content_types = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>";
    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";
    let entries: [(&str, &[u8], bool); 3] = [
        ("[Content_Types].xml", content_types.as_bytes(), false),
        ("_rels/.rels", root_rels.as_bytes(), false),
        ("word/document.xml", document.as_bytes(), false),
    ];
    crate::zip::write(&entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_alignment_inline_styles_dividers_and_omml_math() {
        let rels_root = br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

        let styles = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/></w:style>
</w:styles>"#;

        let doc_rels = br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdS" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"#;

        let document = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math">
  <w:body>
    <w:p><w:pPr><w:pStyle w:val="Title"/><w:jc w:val="center"/></w:pPr><w:r><w:t>Jordan Smith</w:t></w:r></w:p>
    <w:p><w:pPr><w:jc w:val="center"/></w:pPr>
      <w:r><w:rPr><w:u w:val="single"/><w:color w:val="2563EB"/></w:rPr><w:t>Rust</w:t></w:r>
      <w:r><w:t> </w:t></w:r>
      <w:r><w:rPr><w:highlight w:val="yellow"/></w:rPr><w:t>Note</w:t></w:r>
      <w:r><w:t> </w:t></w:r>
      <w:r><w:rPr><w:rFonts w:ascii="Consolas"/></w:rPr><w:t>cargo test</w:t></w:r>
    </w:p>
    <w:p><w:pPr><w:pBdr><w:bottom w:val="single"/></w:pBdr></w:pPr></w:p>
    <w:p>
      <w:r><w:t>Formula: </w:t></w:r>
      <m:oMath>
        <m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:r><m:t>b</m:t></m:r></m:den></m:f>
        <m:r><m:t>+</m:t></m:r>
        <m:sSup><m:e><m:r><m:t>x</m:t></m:r></m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSup>
      </m:oMath>
    </w:p>
  </w:body>
</w:document>"#;

        let zip = crate::zip::build(
            &[
                ("_rels/.rels", rels_root),
                ("word/document.xml", document),
                ("word/_rels/document.xml.rels", doc_rels),
                ("word/styles.xml", styles),
            ],
            false,
        );
        let converted = convert(&zip).expect("valid docx");
        assert!(
            converted
                .markdown
                .contains("<div align=\"center\">\n\n# Jordan Smith\n\n</div>")
        );
        assert!(
            converted
                .markdown
                .contains("<span style=\"color: #2563eb\"><u>Rust</u></span>")
        );
        assert!(converted.markdown.contains("<mark>Note</mark>"));
        assert!(converted.markdown.contains("<code>cargo test</code>"));
        assert!(converted.markdown.contains("\n\n---\n\n"));
        assert!(converted.markdown.contains(r"$\frac{a}{b}+{x}^{2}$"));
        let doc = crate::markdown::parse(&converted.markdown);
        assert!(matches!(
            doc.blocks.first(),
            Some(crate::markdown::Block::Heading(1, inl))
                if inl.align == crate::markdown::Align::Center && inl.text == "Jordan Smith"
        ));
    }
    #[test]
    fn patch_docx_preserves_extra_parts_while_updating_text() {
        let content_types = br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/></Types>"#;
        let root_rels = br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
        let document = br#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Old title</w:t></w:r></w:p><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Old body</w:t></w:r><w:r><w:t> tail</w:t></w:r></w:p></w:body></w:document>"#;
        let styles = b"<styles>preserved</styles>";
        let original = crate::zip::build(
            &[
                ("[Content_Types].xml", content_types.as_slice()),
                ("_rels/.rels", root_rels.as_slice()),
                ("word/document.xml", document.as_slice()),
                ("word/styles.xml", styles.as_slice()),
            ],
            false,
        );
        let patched = patch_docx(&original, "# New title\n\nNew body\n").expect("patch");
        let archive = crate::zip::Archive::open(&patched).expect("open patched");
        let mut names: Vec<String> = archive.names().map(str::to_owned).collect();
        names.sort();
        assert!(names.iter().any(|name| name == "word/styles.xml"));
        let xml = archive
            .read_exact("word/document.xml")
            .expect("document")
            .expect("read");
        let xml = String::from_utf8(xml).expect("utf8");
        assert!(xml.contains("New title"), "{xml}");
        assert!(xml.contains("New body"), "{xml}");
        assert!(!xml.contains("Old title"), "{xml}");
        assert!(xml.contains("Heading1"), "原有样式属性保留: {xml}");
        assert!(xml.contains("<w:b/>"), "原有运行属性保留: {xml}");
        let styles_out = archive
            .read_exact("word/styles.xml")
            .expect("styles")
            .expect("read");
        assert_eq!(styles_out, styles);
    }

    #[test]
    fn extract_and_rewrite_paragraphs_preserves_unchanged_runs_and_parts() {
        let content_types = br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/></Types>"#;
        let root_rels = br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
        let document = br#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:pPr><w:rPr><w:sz w:val="28"/></w:rPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>Old &amp; title</w:t></w:r></w:p><w:p/><w:p><w:r><w:rPr><w:i/></w:rPr><w:t>Body</w:t></w:r><w:r><w:t> tail</w:t></w:r></w:p></w:body></w:document>"#;
        let styles = b"<styles>preserved</styles>";
        let original = crate::zip::build(
            &[
                ("[Content_Types].xml", content_types.as_slice()),
                ("_rels/.rels", root_rels.as_slice()),
                ("word/document.xml", document.as_slice()),
                ("word/styles.xml", styles.as_slice()),
            ],
            false,
        );
        let paragraphs = extract_paragraphs(&original).expect("extract");
        assert_eq!(paragraphs, vec!["Old & title", "Body tail"]);

        // 未改动第一段应逐字节保留（多 run 与 pPr 内的 rPr 不串位），只重写第二段。
        let rewritten = rewrite_paragraphs(
            &original,
            &["Old & title".to_owned(), "New body".to_owned()],
        )
        .expect("rewrite");
        let archive = crate::zip::Archive::open(&rewritten).expect("open rewritten");
        let xml = String::from_utf8(
            archive
                .read_exact("word/document.xml")
                .expect("document")
                .expect("read"),
        )
        .expect("utf8");
        assert!(xml.contains("<w:rPr><w:sz w:val=\"28\"/></w:rPr><w:pStyle w:val=\"Heading1\"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>Old &amp; title</w:t></w:r>"), "{xml}");
        assert!(xml.contains("<w:p><w:r><w:rPr><w:i/></w:rPr><w:t xml:space=\"preserve\">New body</w:t></w:r></w:p>"), "{xml}");
        assert!(!xml.contains("Body tail"), "{xml}");
        let styles_out = archive
            .read_exact("word/styles.xml")
            .expect("styles")
            .expect("read");
        assert_eq!(styles_out, styles);
    }
    #[test]
    fn explicit_page_breaks_and_section_breaks_emit_markers() {
        let rels_root = br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;
        let document = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:r><w:t>First</w:t></w:r><w:r><w:br w:type="page"/></w:r></w:p>
    <w:p><w:r><w:t>Second</w:t></w:r></w:p>
    <w:p><w:pPr><w:pageBreakBefore/></w:pPr><w:r><w:t>Third</w:t></w:r></w:p>
    <w:p><w:pPr><w:sectPr><w:type w:val="nextPage"/></w:sectPr></w:pPr></w:p>
    <w:p><w:r><w:t>Fourth</w:t></w:r></w:p>
    <w:p><w:r><w:t>Same section</w:t></w:r></w:p>
    <w:p><w:pPr><w:sectPr><w:type w:val="continuous"/></w:sectPr></w:pPr></w:p>
    <w:p><w:r><w:t>Fifth</w:t></w:r></w:p>
  </w:body>
</w:document>"#;
        let zip = crate::zip::build(
            &[("_rels/.rels", rels_root), ("word/document.xml", document)],
            false,
        );
        let converted = convert(&zip).expect("valid docx");
        let marks: Vec<usize> = converted
            .markdown
            .match_indices(PAGE_BREAK_MARKER)
            .map(|(index, _)| index)
            .collect();
        assert_eq!(marks.len(), 3, "{}", converted.markdown);
        let first = converted.markdown.find("First").unwrap();
        let second = converted.markdown.find("Second").unwrap();
        let third = converted.markdown.find("Third").unwrap();
        let fourth = converted.markdown.find("Fourth").unwrap();
        assert!(
            first < marks[0] && marks[0] < second,
            "{}",
            converted.markdown
        );
        assert!(
            second < marks[1] && marks[1] < third,
            "{}",
            converted.markdown
        );
        assert!(
            third < marks[2] && marks[2] < fourth,
            "{}",
            converted.markdown
        );
        assert!(
            !converted.markdown[marks[2] + PAGE_BREAK_MARKER.len()..].contains(PAGE_BREAK_MARKER)
        );

        // 导出回 docx 时标记还原为显式分页符，而不是正文文字。
        let exported = write_docx_from_markdown(&converted.markdown).expect("export");
        let archive = crate::zip::Archive::open(&exported).expect("open");
        let xml =
            String::from_utf8(archive.read_exact("word/document.xml").unwrap().unwrap()).unwrap();
        assert!(xml.contains("w:br w:type=\"page\""), "{xml}");
        assert!(!xml.contains("winc:pagebreak"), "{xml}");
    }
}
