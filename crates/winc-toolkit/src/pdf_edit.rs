//! PDF 页面重组（提取 / 合并）。
//!
//! 只复制页面对象图并重建 Pages/Catalog，不保留原文档的书签、表单与全局
//! 命名树；适合「导出选中页」与「合并多份文档」。加密文档与损坏输入返回
//! 可读错误，不 panic。渲染仍走 `logic::pdf_render`，两者互不依赖。

use std::collections::{BTreeMap, BTreeSet};

use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};

/// 提取指定 1-based 页为新 PDF；重复页号只保留首次出现。
///
/// # Errors
///
/// 页号为空、越界、文档加密或保存失败时返回错误。
pub fn extract_pages(bytes: &[u8], pages: &[u32]) -> Result<Vec<u8>, String> {
    let mut out = Document::with_version("1.5");
    let pages_root = out.add_object(Object::Null);
    let mut kids = Vec::new();
    let mut seen = BTreeSet::new();
    let selected: Vec<u32> = pages
        .iter()
        .copied()
        .filter(|page| seen.insert(*page))
        .collect();
    let mut selected = selected;
    selected.sort_unstable();
    if selected.is_empty() {
        return Err("no pages selected".to_string());
    }
    append_pages(bytes, &selected, &mut out, pages_root, &mut kids)?;
    finish_document(out, pages_root, &kids)
}

/// 按页码范围文本导出 PDF 文本层（每页以 `## Page N` 分隔）。
///
/// # Errors
///
/// 文档损坏、加密或范围非法时返回错误。
pub fn extract_text_by_range(bytes: &[u8], range: &str) -> Result<String, String> {
    let doc = Document::load_mem(bytes).map_err(|error| error.to_string())?;
    if doc.is_encrypted() {
        return Err("encrypted".into());
    }
    let page_count = doc.get_pages().len();
    let pages = parse_page_range(range, page_count)?;
    let mut out = String::new();
    for page in pages {
        let text = doc
            .extract_text(&[page])
            .map_err(|error| format!("extract page {page}: {error}"))?;
        use std::fmt::Write as _;
        let _ = writeln!(out, "## Page {page}");
        let trimmed = text.trim_end();
        if !trimmed.is_empty() {
            out.push_str(trimmed);
            out.push('\n');
        }
    }
    Ok(out.trim_end().to_owned())
}

/// 按页码范围文本（`1-3,5,8-`，空=全部）提取页面并返回新 PDF 字节与页数。
///
/// # Errors
///
/// 文档损坏、加密或范围非法时返回错误。
pub fn extract_pages_by_range(bytes: &[u8], range: &str) -> Result<(Vec<u8>, usize), String> {
    let src = Document::load_mem(bytes).map_err(|error| error.to_string())?;
    if src.is_encrypted() {
        return Err("encrypted".into());
    }
    let page_count = src.get_pages().len();
    let pages = parse_page_range(range, page_count)?;
    let output = extract_pages(bytes, &pages)?;
    Ok((output, pages.len()))
}

/// 按给定顺序合并多份 PDF；空列表报错。
///
/// # Errors
///
/// 文档列表为空、任一文档加密/损坏或保存失败时返回错误。
pub fn merge_documents(documents: &[Vec<u8>]) -> Result<Vec<u8>, String> {
    if documents.is_empty() {
        return Err("no documents to merge".to_string());
    }
    let mut out = Document::with_version("1.5");
    let pages_root = out.add_object(Object::Null);
    let mut kids = Vec::new();
    for bytes in documents {
        append_pages(bytes, &[], &mut out, pages_root, &mut kids)?;
    }
    finish_document(out, pages_root, &kids)
}

#[allow(clippy::cast_possible_wrap)] // 页面数远小于 i64::MAX
fn finish_document(
    mut out: Document,
    pages_root: ObjectId,
    kids: &[Object],
) -> Result<Vec<u8>, String> {
    out.set_object(
        pages_root,
        dictionary! {
            "Type" => "Pages",
            "Kids" => Object::Array(kids.to_vec()),
            "Count" => kids.len() as i64,
        },
    );
    let catalog = out.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_root,
    });
    out.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    out.save_to(&mut bytes).map_err(|error| error.to_string())?;
    Ok(bytes)
}

fn append_pages(
    bytes: &[u8],
    selected: &[u32],
    out: &mut Document,
    pages_root: ObjectId,
    kids: &mut Vec<Object>,
) -> Result<(), String> {
    let src = Document::load_mem(bytes).map_err(|error| error.to_string())?;
    if src.is_encrypted() {
        return Err("encrypted".to_string());
    }
    let pages = src.get_pages();
    let ids: Vec<ObjectId> = if selected.is_empty() {
        pages.values().copied().collect()
    } else {
        selected
            .iter()
            .map(|page| {
                pages
                    .get(page)
                    .copied()
                    .ok_or_else(|| format!("page {page} out of range"))
            })
            .collect::<Result<_, _>>()?
    };
    let mut map = BTreeMap::new();
    for id in ids {
        let new_id = copy_reference(&src, out, id, &mut map);
        if let Ok(dict) = out.get_dictionary_mut(new_id) {
            dict.set("Type", Object::Name(b"Page".to_vec()));
            dict.set("Parent", Object::Reference(pages_root));
        }
        kids.push(Object::Reference(new_id));
    }
    Ok(())
}

fn copy_reference(
    src: &Document,
    out: &mut Document,
    id: ObjectId,
    map: &mut BTreeMap<ObjectId, ObjectId>,
) -> ObjectId {
    if let Some(new_id) = map.get(&id) {
        return *new_id;
    }
    let new_id = out.add_object(Object::Null);
    map.insert(id, new_id);
    let copied = src
        .get_object(id)
        .map_or(Object::Null, |object| copy_object(src, out, object, map));
    out.set_object(new_id, copied);
    new_id
}

fn copy_object(
    src: &Document,
    out: &mut Document,
    object: &Object,
    map: &mut BTreeMap<ObjectId, ObjectId>,
) -> Object {
    match object {
        Object::Reference(id) => Object::Reference(copy_reference(src, out, *id, map)),
        Object::Dictionary(dict) => Object::Dictionary(copy_dictionary(src, out, dict, map)),
        Object::Array(items) => Object::Array(
            items
                .iter()
                .map(|item| copy_object(src, out, item, map))
                .collect(),
        ),
        Object::Stream(stream) => Object::Stream(Stream::new(
            copy_dictionary(src, out, &stream.dict, map),
            stream.content.clone(),
        )),
        other => other.clone(),
    }
}

fn copy_dictionary(
    src: &Document,
    out: &mut Document,
    dict: &Dictionary,
    map: &mut BTreeMap<ObjectId, ObjectId>,
) -> Dictionary {
    let mut copied = Dictionary::new();
    for (key, value) in dict {
        // 页面树由输出文档重建；跳过 Parent 避免把整棵原页面树复制进来。
        if key.as_slice() == b"Parent" {
            continue;
        }
        copied.set(key.clone(), copy_object(src, out, value, map));
    }
    copied
}

/// 解析页码范围文本（1-based），支持 `1-3,5,8-`、`-3` 与空段。
///
/// 对齐 qraft `parsePageRange`：空文本表示全部页；每段截断到 `[1, page_count]`
/// （如 `0-2` → 1..=2、`8-12` 在 10 页文档 → 8..=10）；空段忽略；倒序段与
/// 非法段令整体报错；结果去重并升序。
///
/// # Errors
///
/// 非空文本没有有效段、段格式非法或区间反向时返回错误。
pub fn parse_page_range(input: &str, page_count: usize) -> Result<Vec<u32>, String> {
    let text = input.trim();
    if page_count == 0 {
        return if text.is_empty() {
            Ok(Vec::new())
        } else {
            Err("document has no pages".to_string())
        };
    }
    if text.is_empty() {
        return Ok((1..=u32::try_from(page_count).unwrap_or(0)).collect());
    }
    let parse_number = |value: &str| -> Option<usize> {
        (!value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| value.parse::<usize>().ok())
            .flatten()
    };
    let mut pages = BTreeSet::new();
    let mut segments = 0_usize;
    for part in text
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        segments += 1;
        let (raw_start, raw_end) = if let Some((start, end)) = part.split_once('-') {
            if start.is_empty() && end.is_empty() {
                return Err(format!("invalid page range: {part}"));
            }
            let start = if start.is_empty() {
                None
            } else {
                Some(parse_number(start).ok_or_else(|| format!("invalid page range: {part}"))?)
            };
            let end = if end.is_empty() {
                None
            } else {
                Some(parse_number(end).ok_or_else(|| format!("invalid page range: {part}"))?)
            };
            (start, end)
        } else {
            let page = parse_number(part).ok_or_else(|| format!("invalid page range: {part}"))?;
            (Some(page), Some(page))
        };
        let start = raw_start.unwrap_or(1).clamp(1, page_count);
        let end = raw_end.unwrap_or(page_count).clamp(1, page_count);
        if start > end {
            return Err(format!("invalid page range: {part}"));
        }
        for page in start..=end {
            pages.insert(u32::try_from(page).unwrap_or(u32::MAX));
        }
    }
    if segments == 0 || pages.is_empty() {
        return Err("no pages selected".to_string());
    }
    Ok(pages.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 两页 PDF（第二页文本不同），用于页数与顺序断言。
    fn fixture(pages: usize) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let root_pages = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });
        let resources = doc.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font_id },
        });
        let mut kids = Vec::new();
        for index in 0..pages {
            let content = doc.add_object(Stream::new(
                dictionary! {},
                format!("BT /F1 18 Tf 72 720 Td (Page {}) Tj ET", index + 1).into_bytes(),
            ));
            let page = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => root_pages,
                "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
                "Contents" => content,
                "Resources" => Object::Reference(resources),
            });
            kids.push(Object::Reference(page));
        }
        doc.objects.insert(
            root_pages,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids,
                "Count" => i64::try_from(pages).unwrap_or(i64::MAX),
            }),
        );
        let catalog = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => root_pages,
        });
        doc.trailer.set("Root", catalog);
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).expect("save pdf");
        bytes
    }

    fn page_count(bytes: &[u8]) -> usize {
        Document::load_mem(bytes)
            .expect("parse pdf")
            .get_pages()
            .len()
    }

    #[test]
    fn merge_and_split_preserve_page_counts() {
        let merged =
            merge_documents(&[fixture(2), fixture(3)]).expect("merge preserves both documents");
        assert_eq!(page_count(&merged), 5);

        let extracted = extract_pages(&fixture(4), &[2, 4]).expect("extract");
        assert_eq!(page_count(&extracted), 2);

        let reordered = extract_pages(&fixture(3), &[3, 1, 3]).expect("dedupe + order");
        assert_eq!(page_count(&reordered), 2);
    }

    #[test]
    fn extract_rejects_empty_or_out_of_range() {
        let fixture = fixture(2);
        assert!(extract_pages(&fixture, &[]).is_err());
        assert!(extract_pages(&fixture, &[3]).is_err());
        assert!(merge_documents(&[]).is_err());
    }

    #[test]
    fn page_range_parses_lists_and_open_ranges() {
        assert_eq!(
            parse_page_range("1-3,5,8-", 10).expect("range"),
            vec![1, 2, 3, 5, 8, 9, 10]
        );
        assert_eq!(
            parse_page_range("  ", 3).expect("empty means all"),
            vec![1, 2, 3]
        );
        assert_eq!(parse_page_range("-2", 5).expect("open start"), vec![1, 2]);
        assert_eq!(
            parse_page_range(" 2 , 2 , 3 ", 5).expect("dedupe sort"),
            vec![2, 3]
        );
        assert_eq!(
            parse_page_range("8-12", 10).expect("clamped end"),
            vec![8, 9, 10]
        );
        assert_eq!(
            parse_page_range("0-2", 5).expect("clamped start"),
            vec![1, 2]
        );
        assert_eq!(parse_page_range("4", 3).expect("clamped single"), vec![3]);
    }

    #[test]
    fn page_range_rejects_reversed_and_malformed_segments() {
        assert!(parse_page_range("3-1", 3).is_err());
        assert!(parse_page_range("a", 3).is_err());
        assert!(parse_page_range(",", 3).is_err());
        assert!(parse_page_range("1-a", 3).is_err());
        assert!(parse_page_range("-", 3).is_err());
    }
    #[test]
    fn extracts_text_layer_by_range() {
        let bytes = fixture(2);
        let text = extract_text_by_range(&bytes, "2").expect("text");
        assert!(text.contains("## Page 2"), "{text}");
        assert!(text.contains("Page 2"), "{text}");
        assert!(!text.contains("Page 1"), "{text}");
        let all = extract_text_by_range(&bytes, "").expect("all text");
        assert!(all.contains("Page 1") && all.contains("Page 2"), "{all}");
    }
}
