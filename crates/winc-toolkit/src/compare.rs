//! 文本比较的纯逻辑：行级 diff 引擎、对齐行、差异块导航 / 块拷贝、统一补丁，
//! 以及行内视图的行生成与折叠。
//!
//! 从 qraft 的 `diff.rs` 与 `text_compare.rs` 移植，不依赖界面。

use std::ops::Range;

pub use similar::ChangeTag;
use similar::{Algorithm, DiffOp, TextDiff};

/// 比较选项（对应三个 ignore 开关）。
///
/// 默认只忽略每行行尾空白（与 qraft 的 `DEFAULT_COMPARE_OPTIONS` 一致）；忽略大小写 /
/// 换行符需要显式开启。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiffOptions {
    /// 忽略每行行尾空白。
    pub ignore_whitespace: bool,
    /// 忽略大小写（整行小写化后比较）。
    pub ignore_case: bool,
    /// 忽略换行符差异（`CRLF` 归一为 `LF`）。
    pub ignore_eol: bool,
}

impl Default for DiffOptions {
    fn default() -> Self {
        Self {
            ignore_whitespace: true,
            ignore_case: false,
            ignore_eol: false,
        }
    }
}

/// 差异统计：新增 / 删除 / 修改 / 未变更行数（与 qraft 的 `DiffStats` 同口径：
/// 替换块内左右配对的行计入 `modified`，余量才计入新增 / 删除）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiffStats {
    /// 纯新增行数。
    pub added: usize,
    /// 纯删除行数。
    pub removed: usize,
    /// 替换块内左右配对的修改行数。
    pub modified: usize,
    /// 未变更行数。
    pub unchanged: usize,
}

/// 差异行类型：决定两侧背景色与行内视图前缀。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    /// 未变更行，两侧配对。
    Equal,
    /// 仅原始侧存在的删除行。
    Delete,
    /// 仅修改侧存在的新增行。
    Insert,
    /// 替换块内左右配对的修改行。
    Replace,
}

/// 单侧单元格：行号（1-based）、展示文本与差异标签。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffCell {
    /// 1-based 行号。
    pub line_no: usize,
    /// 展示文本（不含行终止符）。
    pub text: String,
    /// 差异标签。
    pub tag: ChangeTag,
    /// 配对修改行内的词级变更区间（UTF-8 字节）；空表示整行变更。
    pub word_spans: Vec<Range<usize>>,
}

/// 对齐后的差异行：`Equal` 两侧都有，`Delete` 仅左，`Insert` 仅右，
/// `Replace` 为替换块内左右配对行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffRow {
    /// 左侧（原始侧）单元格。
    pub left: Option<DiffCell>,
    /// 右侧（修改侧）单元格。
    pub right: Option<DiffCell>,
    /// 行类型。
    pub kind: RowKind,
}

/// 一个差异块（两侧行号区间，1-based 且含端点）。
///
/// 纯新增块的原始侧为 `None`，纯删除块的修改侧为 `None`；块内左侧 / 右侧
/// 行数可以不等，块拷贝按「整段替换 / 锚点插入」语义处理。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiffBlock {
    /// 原始侧起始行号（1-based，含端点）；纯新增块为 `None`。
    pub orig_start: Option<usize>,
    /// 原始侧结束行号（1-based，含端点）；纯新增块为 `None`。
    pub orig_end: Option<usize>,
    /// 修改侧起始行号（1-based，含端点）；纯删除块为 `None`。
    pub mod_start: Option<usize>,
    /// 修改侧结束行号（1-based，含端点）；纯删除块为 `None`。
    pub mod_end: Option<usize>,
}

/// 块拷贝动作的发起侧。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockSide {
    /// 原始侧（左侧）。
    Original,
    /// 修改侧（右侧）。
    Modified,
}

/// 一次比较的完整结果。
#[derive(Clone, Debug)]
pub struct DiffResult {
    /// 对齐后的差异行。
    pub rows: Vec<DiffRow>,
    /// 新增 / 删除 / 未变更统计。
    pub stats: DiffStats,
    /// 统一格式补丁。
    pub patch: String,
    /// 按差异 op 顺序排列的块（导航 / 块拷贝的操作粒度）。
    pub blocks: Vec<DiffBlock>,
    /// 相似度（0~1）：公共字符数占较长一侧的比例；双侧均空视为 1。
    pub similarity: f32,
}

/// 按 `similar` 的行切分口径（`\r\n`、`\n`、孤立 `\r` 均为行终止符）切出展示行。
///
/// 行尾终止符不进入展示文本，行数与 `TextDiff::diff_lines` 的 token 数一致。
fn split_lines(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut lines = Vec::new();
    let mut start = 0;
    let mut index = 0;

    while index < bytes.len() {
        match bytes[index] {
            b'\r' => {
                lines.push(text[start..index].to_string());
                index += 1;
                if index < bytes.len() && bytes[index] == b'\n' {
                    index += 1;
                }
                start = index;
            }
            b'\n' => {
                lines.push(text[start..index].to_string());
                index += 1;
                start = index;
            }
            _ => index += 1,
        }
    }

    if start < bytes.len() {
        lines.push(text[start..].to_string());
    }
    lines
}

/// 规范化待比较文本：逐行裁剪 / 小写化，并按选项决定 `CRLF` 是否保留。
///
/// 保留行终止符结构，使 `similar` 切出的 token 数与 [`split_lines`] 一致。
fn normalize_for_compare(text: &str, options: DiffOptions) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut start = 0;
    let mut index = 0;

    while index < bytes.len() {
        let (end, terminator_len, crlf) = match bytes[index] {
            b'\r' if index + 1 < bytes.len() && bytes[index + 1] == b'\n' => (index, 2, true),
            b'\r' | b'\n' => (index, 1, false),
            _ => {
                index += 1;
                continue;
            }
        };
        push_compare_line(&mut out, &text[start..end], Some(crlf), options);
        index += terminator_len;
        start = index;
    }

    if start < bytes.len() {
        push_compare_line(&mut out, &text[start..], None, options);
    }
    out
}

/// 追加一行规范化内容与终止符；忽略 EOL 时统一写 `\n`。
fn push_compare_line(out: &mut String, line: &str, crlf: Option<bool>, options: DiffOptions) {
    let line = if options.ignore_whitespace {
        line.trim_end()
    } else {
        line
    };
    if options.ignore_case {
        out.push_str(&line.to_lowercase());
    } else {
        out.push_str(line);
    }
    match crlf {
        Some(true) if !options.ignore_eol => out.push_str("\r\n"),
        Some(_) => out.push('\n'),
        None => {}
    }
}

/// 构造单侧单元格（越界兜底为空文本，正常输入不会触发）。
fn make_cell(lines: &[String], index: usize, tag: ChangeTag) -> DiffCell {
    DiffCell {
        line_no: index + 1,
        text: lines.get(index).cloned().unwrap_or_default(),
        tag,
        word_spans: Vec::new(),
    }
}

/// 配对修改行的词级变更区间：左右各自的 UTF-8 字节范围。
///
/// 用 `similar` 的词切分（与 Tauri `diffWordsWithSpace` 同为词 / 空白粒度），
/// 只标记 delete / insert / replace 段；相等段不计入。
fn word_spans(old: &str, new: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    let diff = TextDiff::from_words(old, new);
    let old_offsets = token_offsets(diff.old_slices());
    let new_offsets = token_offsets(diff.new_slices());
    let mut old_spans = Vec::new();
    let mut new_spans = Vec::new();

    for op in diff.ops() {
        match *op {
            DiffOp::Equal { .. } => {}
            DiffOp::Delete {
                old_index, old_len, ..
            } => push_span(&mut old_spans, &old_offsets, old_index, old_len),
            DiffOp::Insert {
                new_index, new_len, ..
            } => push_span(&mut new_spans, &new_offsets, new_index, new_len),
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                push_span(&mut old_spans, &old_offsets, old_index, old_len);
                push_span(&mut new_spans, &new_offsets, new_index, new_len);
            }
        }
    }

    (old_spans, new_spans)
}

/// 词 token 的累计字节偏移（长度比 token 数多 1）。
fn token_offsets(tokens: &[&str]) -> Vec<usize> {
    let mut offsets = Vec::with_capacity(tokens.len() + 1);
    let mut offset = 0usize;
    offsets.push(0);
    for token in tokens {
        offset += token.len();
        offsets.push(offset);
    }
    offsets
}

fn push_span(spans: &mut Vec<Range<usize>>, offsets: &[usize], index: usize, len: usize) {
    if len == 0 {
        return;
    }
    let Some(start) = offsets.get(index).copied() else {
        return;
    };
    let Some(end) = offsets.get(index + len).copied() else {
        return;
    };
    if start < end {
        spans.push(start..end);
    }
}

/// 计算对齐差异行、统计与统一格式补丁（补丁头使用缺省 `original` / `modified`）。
pub fn compute_diff(old: &str, new: &str, options: DiffOptions) -> DiffResult {
    compute_diff_with_names(old, new, options, "original", "modified")
}

/// 相似度 = 公共段长度 / 较长侧长度；只用于展示百分比。
#[allow(clippy::cast_precision_loss)] // f32 尾数精度对百分比展示足够
fn similarity_ratio(common: usize, base: usize) -> f32 {
    common as f32 / base as f32
}

/// 与 [`compute_diff`] 相同，但统一补丁的文件头使用调用方给定的来源文件名。
///
/// 对齐规则：Equal 逐行两侧配对；Delete 仅左；Insert 仅右；Replace 块内
/// 前 `min(old_len, new_len)` 行左右配对，余量为纯删 / 纯增。
#[allow(clippy::too_many_lines)] // 单个对齐算法按 op 分支展开，拆函数反而割裂语义
pub fn compute_diff_with_names(
    old: &str,
    new: &str,
    options: DiffOptions,
    original_name: &str,
    modified_name: &str,
) -> DiffResult {
    let old_cmp = normalize_for_compare(old, options);
    let new_cmp = normalize_for_compare(new, options);
    let old_lines = split_lines(old);
    let new_lines = split_lines(new);
    let diff = TextDiff::configure()
        .algorithm(Algorithm::Myers)
        .diff_lines(&old_cmp, &new_cmp);

    let mut rows = Vec::new();
    let mut blocks = Vec::new();
    let mut stats = DiffStats::default();

    for op in diff.ops() {
        match *op {
            DiffOp::Equal {
                old_index,
                new_index,
                len,
            } => {
                stats.unchanged += len;
                for offset in 0..len {
                    rows.push(DiffRow {
                        left: Some(make_cell(&old_lines, old_index + offset, ChangeTag::Equal)),
                        right: Some(make_cell(&new_lines, new_index + offset, ChangeTag::Equal)),
                        kind: RowKind::Equal,
                    });
                }
            }
            DiffOp::Delete {
                old_index, old_len, ..
            } => {
                stats.removed += old_len;
                blocks.push(DiffBlock {
                    orig_start: Some(old_index + 1),
                    orig_end: Some(old_index + old_len),
                    mod_start: None,
                    mod_end: None,
                });
                for offset in 0..old_len {
                    rows.push(DiffRow {
                        left: Some(make_cell(&old_lines, old_index + offset, ChangeTag::Delete)),
                        right: None,
                        kind: RowKind::Delete,
                    });
                }
            }
            DiffOp::Insert {
                new_index, new_len, ..
            } => {
                stats.added += new_len;
                blocks.push(DiffBlock {
                    orig_start: None,
                    orig_end: None,
                    mod_start: Some(new_index + 1),
                    mod_end: Some(new_index + new_len),
                });
                for offset in 0..new_len {
                    rows.push(DiffRow {
                        left: None,
                        right: Some(make_cell(&new_lines, new_index + offset, ChangeTag::Insert)),
                        kind: RowKind::Insert,
                    });
                }
            }
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                let paired = old_len.min(new_len);
                stats.modified += paired;
                stats.removed += old_len - paired;
                stats.added += new_len - paired;
                blocks.push(DiffBlock {
                    orig_start: Some(old_index + 1),
                    orig_end: Some(old_index + old_len),
                    mod_start: Some(new_index + 1),
                    mod_end: Some(new_index + new_len),
                });
                for offset in 0..paired {
                    let mut left = make_cell(&old_lines, old_index + offset, ChangeTag::Delete);
                    let mut right = make_cell(&new_lines, new_index + offset, ChangeTag::Insert);
                    (left.word_spans, right.word_spans) = word_spans(&left.text, &right.text);
                    rows.push(DiffRow {
                        left: Some(left),
                        right: Some(right),
                        kind: RowKind::Replace,
                    });
                }
                for offset in paired..old_len {
                    rows.push(DiffRow {
                        left: Some(make_cell(&old_lines, old_index + offset, ChangeTag::Delete)),
                        right: None,
                        kind: RowKind::Delete,
                    });
                }
                for offset in paired..new_len {
                    rows.push(DiffRow {
                        left: None,
                        right: Some(make_cell(&new_lines, new_index + offset, ChangeTag::Insert)),
                        kind: RowKind::Insert,
                    });
                }
            }
        }
    }

    let patch = diff
        .unified_diff()
        .header(original_name, modified_name)
        .to_string();

    let base = old_cmp.len().max(new_cmp.len());
    let common: usize = diff
        .iter_all_changes()
        .filter(|change| change.tag() == ChangeTag::Equal)
        .map(|change| change.value().len())
        .sum();
    let similarity = if base == 0 {
        1.0
    } else {
        similarity_ratio(common, base)
    };

    DiffResult {
        rows,
        stats,
        patch,
        blocks,
        similarity,
    }
}

/// 按行号列表把连续行切成区间（1-based 含端点）。
fn to_ranges(lines: &[usize]) -> Vec<(usize, usize)> {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for &line in lines {
        if let Some(last) = ranges.last_mut()
            && line == last.1 + 1
        {
            last.1 = line;
            continue;
        }
        ranges.push((line, line));
    }
    ranges
}

/// 把两侧差异行号分组成差异块（移植 Tauri `groupDiffBlocks` 语义）。
///
/// 仅按单侧连续行号推导，块数按两侧区间数量交替配对：双侧都有区间时
/// 成对产出，余下单侧区间按纯删除 / 纯新增块产出。块配对精度低于
/// [`compute_diff_with_names`] 直接产出的块列表，保留给概览统计等粗粒度场景。
pub fn group_diff_blocks(original_lines: &[usize], modified_lines: &[usize]) -> Vec<DiffBlock> {
    let orig_ranges = to_ranges(original_lines);
    let mod_ranges = to_ranges(modified_lines);
    let mut blocks = Vec::new();
    let mut oi = 0;
    let mut mi = 0;

    while oi < orig_ranges.len() || mi < mod_ranges.len() {
        match (orig_ranges.get(oi), mod_ranges.get(mi)) {
            (Some(&(orig_start, orig_end)), Some(&(mod_start, mod_end))) => {
                blocks.push(DiffBlock {
                    orig_start: Some(orig_start),
                    orig_end: Some(orig_end),
                    mod_start: Some(mod_start),
                    mod_end: Some(mod_end),
                });
                oi += 1;
                mi += 1;
            }
            (Some(&(orig_start, orig_end)), None) => {
                blocks.push(DiffBlock {
                    orig_start: Some(orig_start),
                    orig_end: Some(orig_end),
                    mod_start: None,
                    mod_end: None,
                });
                oi += 1;
            }
            (None, Some(&(mod_start, mod_end))) => {
                blocks.push(DiffBlock {
                    orig_start: None,
                    orig_end: None,
                    mod_start: Some(mod_start),
                    mod_end: Some(mod_end),
                });
                mi += 1;
            }
            (None, None) => break,
        }
    }

    blocks
}

/// 按任意 EOL（`\r\n` / `\n` / 孤立 `\r`）切行，保留末尾空段。
///
/// 与 JS `text.split(/\r\n|\r|\n/)` 同口径：空串得到空列表，以换行结尾的
/// 文本尾部多一个空串，便于块拷贝原样维持「末尾换行」结构。
fn split_eol_lines(text: &str) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    let bytes = text.as_bytes();
    let mut lines = Vec::new();
    let mut start = 0;
    let mut index = 0;

    while index < bytes.len() {
        match bytes[index] {
            b'\r' => {
                lines.push(text[start..index].to_string());
                index += 1;
                if index < bytes.len() && bytes[index] == b'\n' {
                    index += 1;
                }
                start = index;
            }
            b'\n' => {
                lines.push(text[start..index].to_string());
                index += 1;
                start = index;
            }
            _ => index += 1,
        }
    }

    lines.push(text[start..].to_string());
    lines
}

/// 读取 1-based 闭区间行内容，按原文 EOL 重新拼接（移植 `readLineRange`）。
fn read_line_range(text: &str, start: usize, end: usize) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let lines = split_eol_lines(text);
    let from = start.max(1);
    let to = end.min(lines.len());
    if from > to {
        return String::new();
    }
    lines[from - 1..to].join(eol)
}

/// 「复制差异块到对侧」的纯函数核心（移植 Tauri `applyDiffBlockCopy`）。
///
/// `side` 是动作发起侧：块内容取自该侧，替换对侧配对区间；对侧区间为
/// `None`（纯增 / 纯删）时，在发起侧块起始行对应的对侧锚点前插入。
/// 返回对侧新全文；发起侧区间为空或替换区间越界时原样返回 `to_text`。
pub fn apply_diff_block_copy(
    from_text: &str,
    to_text: &str,
    block: &DiffBlock,
    side: BlockSide,
) -> String {
    let (src_start, src_end, dst_start, dst_end) = match side {
        BlockSide::Original => (
            block.orig_start,
            block.orig_end,
            block.mod_start,
            block.mod_end,
        ),
        BlockSide::Modified => (
            block.mod_start,
            block.mod_end,
            block.orig_start,
            block.orig_end,
        ),
    };
    let (Some(src_start), Some(src_end)) = (src_start, src_end) else {
        return to_text.to_string();
    };

    let source = read_line_range(from_text, src_start, src_end);
    let to_eol = if to_text.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut to_lines = split_eol_lines(to_text);
    let src_lines = split_eol_lines(&source);

    let (Some(dst_start), Some(dst_end)) = (dst_start, dst_end) else {
        let insert_at = src_start.saturating_sub(1).min(to_lines.len());
        let tail = to_lines.split_off(insert_at);
        to_lines.extend(src_lines);
        to_lines.extend(tail);
        return to_lines.join(to_eol);
    };

    let from = dst_start.max(1);
    let to = dst_end.min(to_lines.len());
    if from > to {
        return to_text.to_string();
    }

    let mut next = Vec::with_capacity(to_lines.len() + src_lines.len());
    next.extend(to_lines.drain(..(from - 1)));
    next.extend(src_lines);
    next.extend(to_lines.drain(to - (from - 1)..));
    next.join(to_eol)
}

/// 隐藏未变更行后在列表中展示的原始行号列表。
///
/// 差异行及前后各 `context` 行保留；首尾各 `context` 行也保留（与 Tauri
/// `computeHiddenRanges` 的折叠边界一致）。全部未变更时仍露出文件头尾。
pub fn visible_row_indices(rows: &[DiffRow], context: usize) -> Vec<usize> {
    let len = rows.len();
    if len == 0 {
        return Vec::new();
    }

    let mut keep = vec![false; len];
    let head = context.min(len);
    for flag in &mut keep[..head] {
        *flag = true;
    }
    for flag in &mut keep[len.saturating_sub(context)..] {
        *flag = true;
    }

    for (index, row) in rows.iter().enumerate() {
        if row.kind == RowKind::Equal {
            continue;
        }
        let start = index.saturating_sub(context);
        let end = (index + context).min(len - 1);
        for flag in &mut keep[start..=end] {
            *flag = true;
        }
    }

    keep.iter()
        .enumerate()
        .filter_map(|(index, keep)| keep.then_some(index))
        .collect()
}

/// 行是否落在差异块内（任一侧行号命中即可）。
pub fn row_in_block(row: &DiffRow, block: &DiffBlock) -> bool {
    let left_hit = match (block.orig_start, block.orig_end, row.left.as_ref()) {
        (Some(start), Some(end), Some(cell)) => (start..=end).contains(&cell.line_no),
        _ => false,
    };
    let right_hit = match (block.mod_start, block.mod_end, row.right.as_ref()) {
        (Some(start), Some(end), Some(cell)) => (start..=end).contains(&cell.line_no),
        _ => false,
    };
    left_hit || right_hit
}

/// 差异块在行列表中的首个行索引（导航滚动定位用）。
pub fn first_row_of_block(rows: &[DiffRow], block: &DiffBlock) -> Option<usize> {
    rows.iter().position(|row| {
        let left_hit = block
            .orig_start
            .zip(row.left.as_ref())
            .is_some_and(|(start, cell)| cell.line_no == start);
        let right_hit = block
            .mod_start
            .zip(row.right.as_ref())
            .is_some_and(|(start, cell)| cell.line_no == start);
        left_hit || right_hit
    })
}

/// 差异块导航：`None` 视为「尚未定位」，向前落到首块 / 向后落到末块，环形移动。
pub const fn step_block_index(
    current: Option<usize>,
    count: usize,
    forward: bool,
) -> Option<usize> {
    if count == 0 {
        return None;
    }
    match current {
        Some(index) if index < count => Some(if forward {
            (index + 1) % count
        } else {
            (index + count - 1) % count
        }),
        _ => Some(if forward { 0 } else { count - 1 }),
    }
}

/// 行内模式的一行：两侧行号 + 前缀 + 文本。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineLine {
    /// 原始侧行号（1-based）；新增行 / 折叠占位行为 `None`。
    pub left_no: Option<usize>,
    /// 修改侧行号（1-based）；删除行 / 折叠占位行为 `None`。
    pub right_no: Option<usize>,
    /// 行前缀：`' '`（未变更）、`'-'`（删除）、`'+'`（新增）。
    pub prefix: char,
    /// 展示文本；折叠占位行为空字符串。
    pub text: String,
    /// 行类型（替换行会拆成 Delete + Insert 两行）。
    pub kind: RowKind,
    /// 大于 0 时本行是折叠占位行，值为被折叠的未变更行数。
    pub folded: usize,
}

/// 行内折叠时每个未变更段保留的上下上下文行数。
pub const INLINE_FOLD_CONTEXT: usize = 2;

/// 一侧文本的行首字节偏移（`\r\n` / `\n` / 孤立 `\r` 与 diff 切行口径一致）。
pub fn line_starts(text: &str) -> Vec<usize> {
    let bytes = text.as_bytes();
    let mut starts = vec![0usize];
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'\r' => {
                index += 1;
                if index < bytes.len() && bytes[index] == b'\n' {
                    index += 1;
                }
                starts.push(index);
            }
            b'\n' => {
                index += 1;
                starts.push(index);
            }
            _ => index += 1,
        }
    }
    // 末尾换行不会在 diff 中产生额外空行，去掉对应起点。
    if starts.len() > 1 && starts.last() == Some(&bytes.len()) {
        starts.pop();
    }
    starts
}

/// 把对齐差异行摊平成单栏行内视图：替换块先输出删除行再输出新增行，
/// 未变更行保持单行；`visible` 为空时表示无可见行。
pub fn build_inline_lines(rows: &[DiffRow], visible: &[usize]) -> Vec<InlineLine> {
    let mut lines = Vec::new();
    for row_index in visible {
        let Some(row) = rows.get(*row_index) else {
            continue;
        };
        match row.kind {
            RowKind::Equal => {
                if let Some(cell) = row.right.as_ref() {
                    lines.push(InlineLine {
                        left_no: row.left.as_ref().map(|left| left.line_no),
                        right_no: Some(cell.line_no),
                        prefix: ' ',
                        text: cell.text.clone(),
                        kind: RowKind::Equal,
                        folded: 0,
                    });
                }
            }
            RowKind::Delete => {
                if let Some(cell) = row.left.as_ref() {
                    lines.push(InlineLine {
                        left_no: Some(cell.line_no),
                        right_no: None,
                        prefix: '-',
                        text: cell.text.clone(),
                        kind: RowKind::Delete,
                        folded: 0,
                    });
                }
            }
            RowKind::Insert => {
                if let Some(cell) = row.right.as_ref() {
                    lines.push(InlineLine {
                        left_no: None,
                        right_no: Some(cell.line_no),
                        prefix: '+',
                        text: cell.text.clone(),
                        kind: RowKind::Insert,
                        folded: 0,
                    });
                }
            }
            RowKind::Replace => {
                if let Some(cell) = row.left.as_ref() {
                    lines.push(InlineLine {
                        left_no: Some(cell.line_no),
                        right_no: None,
                        prefix: '-',
                        text: cell.text.clone(),
                        kind: RowKind::Delete,
                        folded: 0,
                    });
                }
                if let Some(cell) = row.right.as_ref() {
                    lines.push(InlineLine {
                        left_no: None,
                        right_no: Some(cell.line_no),
                        prefix: '+',
                        text: cell.text.clone(),
                        kind: RowKind::Insert,
                        folded: 0,
                    });
                }
            }
        }
    }
    lines
}

/// 把行内视图中的长未变更段折叠成「上下文 + 占位行」；占位行 `folded` 为隐藏行数。
pub fn fold_inline_lines(lines: &[InlineLine], context: usize) -> Vec<InlineLine> {
    let mut out = Vec::with_capacity(lines.len());
    let mut index = 0;
    while index < lines.len() {
        if lines[index].kind != RowKind::Equal {
            out.push(lines[index].clone());
            index += 1;
            continue;
        }
        let start = index;
        while index < lines.len() && lines[index].kind == RowKind::Equal {
            index += 1;
        }
        let run = &lines[start..index];
        let min_fold = context.saturating_mul(2).saturating_add(2);
        if run.len() >= min_fold {
            out.extend_from_slice(&run[..context]);
            out.push(InlineLine {
                left_no: None,
                right_no: None,
                prefix: ' ',
                text: String::new(),
                kind: RowKind::Equal,
                folded: run.len() - context * 2,
            });
            out.extend_from_slice(&run[run.len() - context..]);
        } else {
            out.extend_from_slice(run);
        }
    }
    out
}

/// 未命名文档标题的最大显示长度（超出截断加省略号）。
const TITLE_MAX: usize = 32;
/// 内容派生标题的门槛：首个非空行需超过 3 个字符才采用。
const TITLE_MIN_CHARS: usize = 3;

/// 由原始侧内容推导标题：首个非空行去首尾空白；不超过 3 字符时返回 `None`。
pub fn derive_title_from_content(content: &str) -> Option<String> {
    for line in content.split('\n') {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let chars: Vec<char> = trimmed.chars().collect();
        if chars.len() <= TITLE_MIN_CHARS {
            return None;
        }
        if chars.len() > TITLE_MAX {
            let mut title: String = chars[..TITLE_MAX].iter().collect();
            title.push('…');
            return Some(title);
        }
        return Some(trimmed.to_string());
    }
    None
}

/// 解析 `compare-N` 中的序号。
fn compare_number(name: &str) -> Option<u64> {
    name.strip_prefix("compare-")?.parse().ok()
}

/// 扫描现有文档名（标题 + 自动标题），返回下一个可用 `compare-N` 序号。
pub fn next_auto_number<'a>(names: impl IntoIterator<Item = &'a str>) -> u64 {
    names
        .into_iter()
        .filter_map(compare_number)
        .max()
        .map_or(1, |max| max + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_inputs_pair_every_line() {
        let result = compute_diff("a\nb", "a\nb", DiffOptions::default());
        assert_eq!(result.rows.len(), 2);
        assert!(result.rows.iter().all(|row| row.kind == RowKind::Equal));
        assert_eq!(result.stats.unchanged, 2);
        assert_eq!(result.stats.added, 0);
        assert_eq!(result.stats.removed, 0);
    }

    #[test]
    fn replace_rows_align_left_and_right() {
        let result = compute_diff("a\nb\nc", "a\nB\nc", DiffOptions::default());
        assert_eq!(result.rows.len(), 3);
        let row = &result.rows[1];
        assert_eq!(row.kind, RowKind::Replace);
        assert_eq!(row.left.as_ref().map(|cell| cell.text.as_str()), Some("b"));
        assert_eq!(row.right.as_ref().map(|cell| cell.text.as_str()), Some("B"));
        assert_eq!(row.left.as_ref().map(|cell| cell.line_no), Some(2));
        assert_eq!(row.right.as_ref().map(|cell| cell.line_no), Some(2));
        assert_eq!(result.stats.added, 0);
        assert_eq!(result.stats.removed, 0);
        assert_eq!(result.stats.modified, 1);
        assert_eq!(result.stats.unchanged, 2);
    }

    #[test]
    fn replace_rows_carry_word_spans() {
        let result = compute_diff("let x = 1;", "let y = 1;", DiffOptions::default());
        let row = &result.rows[0];
        assert_eq!(row.kind, RowKind::Replace);
        let left = row.left.as_ref().expect("left cell");
        let right = row.right.as_ref().expect("right cell");
        assert_eq!(left.word_spans, vec![4..5]);
        assert_eq!(right.word_spans, vec![4..5]);
        assert_eq!(&left.text[left.word_spans[0].clone()], "x");
        assert_eq!(&right.text[right.word_spans[0].clone()], "y");
    }

    #[test]
    fn insert_aligned_right_only() {
        let result = compute_diff("a\nc", "a\nb\nc", DiffOptions::default());
        assert_eq!(result.rows.len(), 3);
        let row = &result.rows[1];
        assert_eq!(row.kind, RowKind::Insert);
        assert!(row.left.is_none());
        assert_eq!(row.right.as_ref().map(|cell| cell.text.as_str()), Some("b"));
        assert_eq!(result.stats.added, 1);
        assert_eq!(result.stats.removed, 0);
    }

    #[test]
    fn delete_aligned_left_only() {
        let result = compute_diff("a\nb\nc", "a\nc", DiffOptions::default());
        assert_eq!(result.rows.len(), 3);
        let row = &result.rows[1];
        assert_eq!(row.kind, RowKind::Delete);
        assert!(row.right.is_none());
        assert_eq!(row.left.as_ref().map(|cell| cell.text.as_str()), Some("b"));
        assert_eq!(result.stats.removed, 1);
        assert_eq!(result.stats.added, 0);
    }

    #[test]
    fn ignore_case_makes_case_only_change_equal() {
        let options = DiffOptions {
            ignore_case: true,
            ..DiffOptions::default()
        };
        let result = compute_diff("Hello\nWorld", "hello\nworld", options);
        assert!(result.rows.iter().all(|row| row.kind == RowKind::Equal));
        assert_eq!(result.stats.added, 0);
        assert_eq!(result.stats.removed, 0);
    }

    #[test]
    fn ignore_whitespace_makes_trailing_space_change_equal() {
        let options = DiffOptions {
            ignore_whitespace: true,
            ..DiffOptions::default()
        };
        let result = compute_diff("a  \nb", "a\nb", options);
        assert!(result.rows.iter().all(|row| row.kind == RowKind::Equal));
        assert_eq!(result.stats.added, 0);
        assert_eq!(result.stats.removed, 0);
    }

    #[test]
    fn defaults_ignore_whitespace_but_not_eol_or_case() {
        assert_eq!(
            DiffOptions::default(),
            DiffOptions {
                ignore_whitespace: true,
                ignore_case: false,
                ignore_eol: false,
            }
        );
        let trailing = compute_diff("a  \nb", "a\nb", DiffOptions::default());
        assert!(trailing.rows.iter().all(|row| row.kind == RowKind::Equal));
        let strict = compute_diff(
            "a  \nb",
            "a\nb",
            DiffOptions {
                ignore_whitespace: false,
                ..DiffOptions::default()
            },
        );
        assert!(strict.rows.iter().any(|row| row.kind != RowKind::Equal));
    }

    #[test]
    fn ignore_eol_normalizes_crlf() {
        let strict = compute_diff(
            "a\r\nb",
            "a\nb",
            DiffOptions {
                ignore_whitespace: false,
                ..DiffOptions::default()
            },
        );
        assert!(strict.rows.iter().any(|row| row.kind != RowKind::Equal));
        assert_eq!(strict.stats.added, 0);
        assert_eq!(strict.stats.removed, 0);
        // 仅第一行（`a\r` 与 `a`）不同，第二行 `b` 相同。
        assert_eq!(strict.stats.modified, 1);
        assert_eq!(strict.stats.unchanged, 1);

        let relaxed = DiffOptions {
            ignore_eol: true,
            ..DiffOptions::default()
        };
        let result = compute_diff("a\r\nb", "a\nb", relaxed);
        assert!(result.rows.iter().all(|row| row.kind == RowKind::Equal));
        assert_eq!(result.stats.added, 0);
        assert_eq!(result.stats.removed, 0);
    }

    #[test]
    fn unified_patch_contains_markers() {
        let result = compute_diff("a\nb", "a\nc", DiffOptions::default());
        assert!(result.patch.contains("--- original"));
        assert!(result.patch.contains("+++ modified"));
        assert!(result.patch.contains("@@"));
        assert!(result.patch.contains("-b"));
        assert!(result.patch.contains("+c"));
    }

    #[test]
    fn named_patch_uses_source_file_names() {
        let result =
            compute_diff_with_names("a\nb", "a\nc", DiffOptions::default(), "old.txt", "new.txt");
        assert!(result.patch.contains("--- old.txt"));
        assert!(result.patch.contains("+++ new.txt"));
    }

    #[test]
    fn blocks_follow_diff_ops() {
        let replace = compute_diff("a\nb\nc", "a\nB\nc", DiffOptions::default());
        assert_eq!(replace.blocks.len(), 1);
        assert_eq!(replace.blocks[0].orig_start, Some(2));
        assert_eq!(replace.blocks[0].orig_end, Some(2));
        assert_eq!(replace.blocks[0].mod_start, Some(2));
        assert_eq!(replace.blocks[0].mod_end, Some(2));

        let insert = compute_diff("a\nc", "a\nb\nc", DiffOptions::default());
        assert_eq!(insert.blocks.len(), 1);
        assert_eq!(insert.blocks[0].orig_start, None);
        assert_eq!(insert.blocks[0].mod_start, Some(2));

        let delete = compute_diff("a\nb\nc", "a\nc", DiffOptions::default());
        assert_eq!(delete.blocks.len(), 1);
        assert_eq!(delete.blocks[0].orig_start, Some(2));
        assert_eq!(delete.blocks[0].mod_start, None);
    }

    #[test]
    fn similarity_is_one_for_equal_inputs_and_below_one_for_changes() {
        let equal = compute_diff("alpha\nbeta", "alpha\nbeta", DiffOptions::default());
        assert!((equal.similarity - 1.0).abs() < f32::EPSILON);

        let changed = compute_diff("alpha\nbeta", "alpha\nBETA", DiffOptions::default());
        assert!(changed.similarity < 1.0);
        assert!(changed.similarity > 0.0);
    }

    #[test]
    fn group_diff_blocks_pairs_contiguous_runs() {
        let blocks = group_diff_blocks(&[2, 3, 6], &[2, 5]);
        assert_eq!(
            blocks,
            vec![
                DiffBlock {
                    orig_start: Some(2),
                    orig_end: Some(3),
                    mod_start: Some(2),
                    mod_end: Some(2),
                },
                DiffBlock {
                    orig_start: Some(6),
                    orig_end: Some(6),
                    mod_start: Some(5),
                    mod_end: Some(5),
                },
            ]
        );
    }

    #[test]
    fn block_copy_replaces_paired_range_in_both_directions() {
        let block = DiffBlock {
            orig_start: Some(2),
            orig_end: Some(2),
            mod_start: Some(2),
            mod_end: Some(2),
        };
        assert_eq!(
            apply_diff_block_copy("a\nb\nc", "a\nB\nc", &block, BlockSide::Original),
            "a\nb\nc"
        );
        assert_eq!(
            apply_diff_block_copy("a\nB\nc", "a\nb\nc", &block, BlockSide::Modified),
            "a\nB\nc"
        );
    }

    #[test]
    fn block_copy_pure_insert_uses_anchor() {
        let block = DiffBlock {
            orig_start: None,
            orig_end: None,
            mod_start: Some(2),
            mod_end: Some(2),
        };
        assert_eq!(
            apply_diff_block_copy("a\nX\nc", "a\nc", &block, BlockSide::Modified),
            "a\nX\nc"
        );
    }

    #[test]
    fn block_copy_pure_delete_inserts_at_source_anchor() {
        let block = DiffBlock {
            orig_start: Some(2),
            orig_end: Some(2),
            mod_start: None,
            mod_end: None,
        };
        assert_eq!(
            apply_diff_block_copy("a\nX\nc", "a\nc", &block, BlockSide::Original),
            "a\nX\nc"
        );
    }

    #[test]
    fn block_copy_preserves_target_crlf() {
        let block = DiffBlock {
            orig_start: Some(2),
            orig_end: Some(2),
            mod_start: Some(2),
            mod_end: Some(2),
        };
        assert_eq!(
            apply_diff_block_copy("a\nb\nc", "a\r\nB\r\nc", &block, BlockSide::Original),
            "a\r\nb\r\nc"
        );

        // 纯删除块（对侧无配对行）走插入语义：上下文行全部保留，只插入块内容。
        let pure_delete = DiffBlock {
            orig_start: Some(2),
            orig_end: Some(2),
            mod_start: None,
            mod_end: None,
        };
        assert_eq!(
            apply_diff_block_copy("a\r\nX\r\nc", "a\r\nc", &pure_delete, BlockSide::Original),
            "a\r\nX\r\nc"
        );
    }

    #[test]
    fn block_copy_is_noop_when_source_side_is_empty() {
        let block = DiffBlock {
            orig_start: None,
            orig_end: None,
            mod_start: Some(1),
            mod_end: Some(1),
        };
        assert_eq!(
            apply_diff_block_copy("a", "b", &block, BlockSide::Original),
            "b"
        );
    }

    fn row(kind: RowKind, left: Option<usize>, right: Option<usize>) -> DiffRow {
        let cell = |line_no| DiffCell {
            line_no,
            text: String::new(),
            tag: ChangeTag::Equal,
            word_spans: Vec::new(),
        };
        DiffRow {
            left: left.map(cell),
            right: right.map(cell),
            kind,
        }
    }

    #[test]
    fn visible_rows_keep_change_context_and_file_edges() {
        let mut rows = vec![row(RowKind::Equal, Some(1), Some(1)); 10];
        rows[2] = row(RowKind::Delete, Some(3), None);
        rows[7] = row(RowKind::Insert, None, Some(8));

        assert_eq!(visible_row_indices(&rows, 1), vec![0, 1, 2, 3, 6, 7, 8, 9]);
    }

    #[test]
    fn visible_rows_on_fully_equal_input_show_edges_only() {
        let rows = vec![row(RowKind::Equal, Some(1), Some(1)); 10];
        assert_eq!(visible_row_indices(&rows, 2), vec![0, 1, 8, 9]);
        assert!(visible_row_indices(&[], 2).is_empty());
    }

    #[test]
    fn navigation_steps_cyclically_across_blocks() {
        assert_eq!(step_block_index(None, 3, true), Some(0));
        assert_eq!(step_block_index(None, 3, false), Some(2));
        assert_eq!(step_block_index(Some(2), 3, true), Some(0));
        assert_eq!(step_block_index(Some(0), 3, false), Some(2));
        assert_eq!(step_block_index(Some(9), 3, true), Some(0));
        assert_eq!(step_block_index(Some(0), 0, true), None);
    }

    #[test]
    fn block_lookup_maps_rows_to_blocks() {
        let rows = vec![
            row(RowKind::Equal, Some(1), Some(1)),
            row(RowKind::Replace, Some(2), Some(2)),
            row(RowKind::Delete, Some(3), None),
            row(RowKind::Insert, None, Some(4)),
        ];
        let replace = DiffBlock {
            orig_start: Some(2),
            orig_end: Some(2),
            mod_start: Some(2),
            mod_end: Some(2),
        };
        let delete = DiffBlock {
            orig_start: Some(3),
            orig_end: Some(3),
            mod_start: None,
            mod_end: None,
        };
        let insert = DiffBlock {
            orig_start: None,
            orig_end: None,
            mod_start: Some(4),
            mod_end: Some(4),
        };

        assert_eq!(first_row_of_block(&rows, &replace), Some(1));
        assert_eq!(first_row_of_block(&rows, &delete), Some(2));
        assert_eq!(first_row_of_block(&rows, &insert), Some(3));
        assert!(row_in_block(&rows[1], &replace));
        assert!(!row_in_block(&rows[0], &replace));
        assert!(row_in_block(&rows[2], &delete));
        assert!(row_in_block(&rows[3], &insert));
    }

    // —— 行内视图与标题（来自 qraft text_compare.rs 的纯逻辑测试）——

    #[test]
    fn line_starts_match_diff_line_terminators() {
        assert_eq!(line_starts("a\nb\nc\n"), vec![0, 2, 4]);
        assert_eq!(line_starts("a\r\nb\rc"), vec![0, 3, 5]);
        assert_eq!(line_starts(""), vec![0]);
    }

    #[test]
    fn inline_fold_collapses_long_equal_runs_and_keeps_context() {
        let equal = |line_no: usize| InlineLine {
            left_no: Some(line_no),
            right_no: Some(line_no),
            prefix: ' ',
            text: format!("line {line_no}"),
            kind: RowKind::Equal,
            folded: 0,
        };
        let diff = InlineLine {
            left_no: Some(99),
            right_no: None,
            prefix: '-',
            text: "gone".to_string(),
            kind: RowKind::Delete,
            folded: 0,
        };
        let mut lines: Vec<InlineLine> = (1..=10).map(equal).collect();
        lines.push(diff);
        let folded = fold_inline_lines(&lines, INLINE_FOLD_CONTEXT);
        assert_eq!(folded.len(), 2 + 1 + 2 + 1);
        assert_eq!(folded[0].left_no, Some(1));
        assert_eq!(folded[1].left_no, Some(2));
        assert_eq!(folded[2].folded, 6);
        assert_eq!(folded[3].left_no, Some(9));
        assert_eq!(folded[4].left_no, Some(10));
        assert_eq!(folded[5].prefix, '-');
        // 短段（<= 2*context+1）原样保留。
        let short: Vec<InlineLine> = (1..=4).map(equal).collect();
        assert_eq!(fold_inline_lines(&short, 2).len(), 4);
    }

    #[test]
    fn inline_lines_render_replace_as_delete_then_insert() {
        let cell = |line_no: usize, text: &str, tag| DiffCell {
            line_no,
            text: text.to_string(),
            tag,
            word_spans: Vec::new(),
        };
        let rows = vec![DiffRow {
            left: Some(cell(1, "old", ChangeTag::Delete)),
            right: Some(cell(1, "new", ChangeTag::Insert)),
            kind: RowKind::Replace,
        }];

        let lines = build_inline_lines(&rows, &[0]);

        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].prefix, '-');
        assert_eq!(lines[0].left_no, Some(1));
        assert_eq!(lines[0].right_no, None);
        assert_eq!(lines[0].text, "old");
        assert_eq!(lines[1].prefix, '+');
        assert_eq!(lines[1].left_no, None);
        assert_eq!(lines[1].right_no, Some(1));
        assert_eq!(lines[1].text, "new");
    }

    #[test]
    fn inline_lines_honour_the_visible_row_window() {
        let cell = |line_no: usize, text: &str, tag| DiffCell {
            line_no,
            text: text.to_string(),
            tag,
            word_spans: Vec::new(),
        };
        let rows = vec![
            DiffRow {
                left: Some(cell(1, "same", ChangeTag::Equal)),
                right: Some(cell(1, "same", ChangeTag::Equal)),
                kind: RowKind::Equal,
            },
            DiffRow {
                left: Some(cell(2, "gone", ChangeTag::Delete)),
                right: None,
                kind: RowKind::Delete,
            },
        ];

        let lines = build_inline_lines(&rows, &[1]);

        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].prefix, '-');
        assert_eq!(lines[0].text, "gone");
    }

    #[test]
    fn title_derivation_uses_first_non_empty_line() {
        assert_eq!(
            derive_title_from_content("  hello world  \nsecond"),
            Some("hello world".to_string())
        );
        assert_eq!(derive_title_from_content("\n\n   \n"), None);
        assert_eq!(derive_title_from_content("abc"), None);
        assert_eq!(derive_title_from_content("abcd"), Some("abcd".to_string()));
    }

    #[test]
    fn title_derivation_truncates_long_lines() {
        let long = "x".repeat(40);
        let derived = derive_title_from_content(&long);
        assert_eq!(derived, Some(format!("{}…", "x".repeat(32))));
    }

    #[test]
    fn auto_number_scans_title_and_auto_title() {
        assert_eq!(next_auto_number(["compare-1", "compare-9"]), 10);
        assert_eq!(next_auto_number(["compare-3", "manual-name"]), 4);
        assert_eq!(next_auto_number(Vec::<&str>::new()), 1);
    }
}
