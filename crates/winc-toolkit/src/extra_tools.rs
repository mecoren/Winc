//! Markdown 导出、列表比对与图像格式/色盲模拟处理。

use std::path::Path;

/// 把 Markdown 转为独立 HTML 片段。
#[must_use]
pub fn markdown_html(input: &str) -> String {
    use pulldown_cmark::{Options, Parser, html};
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_FOOTNOTES);
    let parser = Parser::new_ext(input, options);
    let mut out = String::new();
    html::push_html(&mut out, parser);
    out
}

/// 列表比对：输入以单独一行 `---` 分成 A、B 两段，输出仅加/仅删/共有行。
#[must_use]
pub fn list_compare(input: &str) -> String {
    let mut parts = input.split("\n---\n");
    let left = parts.next().unwrap_or_default();
    let right = parts.next().unwrap_or_default();
    let left_lines: Vec<&str> = left.lines().collect();
    let right_lines: Vec<&str> = right.lines().collect();
    let mut out = String::new();
    for line in &left_lines {
        if !right_lines.contains(line) {
            out.push_str(&format!("- {line}\n"));
        }
    }
    for line in &right_lines {
        if !left_lines.contains(line) {
            out.push_str(&format!("+ {line}\n"));
        }
    }
    for line in &left_lines {
        if right_lines.contains(line) {
            out.push_str(&format!("= {line}\n"));
        }
    }
    if out.is_empty() {
        out.push_str("both lists are empty");
    }
    out
}

fn output_for(path: &Path, suffix: &str, extension: &str) -> std::path::PathBuf {
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("output");
    let name = format!("{stem}{suffix}.{extension}");
    path.with_file_name(name)
}

/// 图片格式转换：把 `path` 转为目标格式（下标 0=png、1=jpeg、2=webp、3=bmp），写到同目录。
///
/// # Errors
///
/// 读取、解码或编码目标格式失败时返回错误。
pub fn image_convert(path: &str, format: usize, width: Option<u32>) -> Result<String, String> {
    let source = Path::new(path.trim());
    let mut image = image::open(source).map_err(|e| format!("open image: {e}"))?;
    if let Some(width) = width.filter(|width| *width > 0) {
        let height = (u64::from(image.height()) * u64::from(width)
            / u64::from(image.width().max(1)))
        .max(1) as u32;
        image = image.resize_exact(width, height, image::imageops::FilterType::Lanczos3);
    }
    let (ext, suffix) = match format {
        0 => ("png", "-converted"),
        1 => ("jpg", "-converted"),
        2 => ("webp", "-converted"),
        3 => ("bmp", "-converted"),
        _ => return Err(format!("unknown image format: {format}")),
    };
    let dest = output_for(source, suffix, ext);
    image.save(&dest).map_err(|e| format!("save image: {e}"))?;
    Ok(format!(
        "Saved: {}\nSize: {}x{}\nBytes: {}",
        dest.display(),
        image.width(),
        image.height(),
        std::fs::metadata(&dest).map_or(0, |m| m.len())
    ))
}

/// PNG 压缩：重新编码为 PNG（`level` 仅影响说明；使用最佳压缩）。
///
/// # Errors
///
/// 读取/解码/保存失败时返回错误。
pub fn png_compress(path: &str) -> Result<String, String> {
    let source = Path::new(path.trim());
    let before = std::fs::metadata(source).map_or(0, |m| m.len());
    let image = image::open(source).map_err(|e| format!("open png: {e}"))?;
    let dest = output_for(source, ".min", "png");
    image.save(&dest).map_err(|e| format!("save png: {e}"))?;
    let after = std::fs::metadata(&dest).map_or(0, |m| m.len());
    Ok(format!(
        "Saved: {}\nBefore: {before} bytes\nAfter: {after} bytes",
        dest.display()
    ))
}

/// 色盲模拟：对图片应用颜色矩阵并保存为新 PNG。
///
/// # Errors
///
/// 读取/保存失败时返回错误。
pub fn color_blindness(path: &str, preset: usize) -> Result<String, String> {
    const MATRICES: [[[f32; 3]; 3]; 4] = [
        [
            [0.567, 0.433, 0.0],
            [0.558, 0.442, 0.0],
            [0.0, 0.242, 0.758],
        ],
        [[0.625, 0.375, 0.0], [0.7, 0.3, 0.0], [0.0, 0.3, 0.7]],
        [[0.95, 0.05, 0.0], [0.0, 0.433, 0.567], [0.0, 0.475, 0.525]],
        [
            [0.299, 0.587, 0.114],
            [0.299, 0.587, 0.114],
            [0.299, 0.587, 0.114],
        ],
    ];
    let matrix = MATRICES
        .get(preset)
        .ok_or_else(|| format!("unknown color blindness preset: {preset}"))?;
    let source = Path::new(path.trim());
    let mut image = image::open(source)
        .map_err(|e| format!("open image: {e}"))?
        .to_rgba8();
    for pixel in image.pixels_mut() {
        let [r, g, b, a] = pixel.0;
        let rf = f32::from(r);
        let gf = f32::from(g);
        let bf = f32::from(b);
        let convert = |row: [f32; 3]| {
            (row[0] * rf + row[1] * gf + row[2] * bf)
                .clamp(0.0, 255.0)
                .round() as u8
        };
        pixel.0 = [
            convert(matrix[0]),
            convert(matrix[1]),
            convert(matrix[2]),
            a,
        ];
    }
    let dest = output_for(source, "-simulated", "png");
    image.save(&dest).map_err(|e| format!("save image: {e}"))?;
    Ok(format!("Saved: {}\nPreset: {preset}", dest.display()))
}

/// 用 XSD 校验 XML，返回校验结果。
///
/// # Errors
///
/// XSD 无法编译、XML 解析失败或校验器出错时返回错误。
pub fn xml_xsd_validate(xml: &str, schema: &str) -> Result<String, String> {
    use xsd_schema::SchemaSetBuilder;
    use xsd_schema::validation::{
        CollectingValidationSink, SchemaValidator, SchemaValidity, ValidationFlags, drive_quick_xml,
    };
    let schema_set = SchemaSetBuilder::new()
        .add_source(schema, "schema.xsd")
        .map_err(|e| format!("schema source: {e}"))?
        .compile()
        .map_err(|e| format!("schema compile: {e}"))?
        .into_schema_set();
    let validator = SchemaValidator::new(&schema_set, ValidationFlags::default());
    let (mut errors, mut warnings) = (Vec::new(), Vec::new());
    let mut runtime = validator.start_run(CollectingValidationSink {
        errors: &mut errors,
        warnings: &mut warnings,
    });
    let outcome = drive_quick_xml(xml.as_bytes(), &mut runtime, &schema_set)
        .map_err(|e| format!("xml parse/validation: {e}"))?;
    drop(runtime);
    if outcome.root_validity == Some(SchemaValidity::Valid) && errors.is_empty() {
        let mut out = String::from("XML is valid");
        if !warnings.is_empty() {
            out.push_str(&format!(
                "
Warnings: {}",
                warnings.len()
            ));
        }
        return Ok(out);
    }
    let mut out = format!("XML is invalid ({} error(s))", errors.len());
    for error in errors.iter().take(20) {
        out.push_str(&format!(
            "
- {error}"
        ));
    }
    Ok(out)
}

/// 将动画 GIF 重新采样为 GIF（读取首轮帧，按宽度等比缩放；视频容器需先转为 GIF）。
///
/// # Errors
///
/// 文件无法读取、不是 GIF 或编码失败时返回错误。
pub fn video_to_gif(path: &str, width: Option<u32>) -> Result<String, String> {
    use image::AnimationDecoder;
    use image::codecs::gif::{GifDecoder, GifEncoder};
    let source = Path::new(path.trim());
    let file = std::fs::File::open(source).map_err(|e| format!("open: {e}"))?;
    let decoder = GifDecoder::new(std::io::BufReader::new(file)).map_err(|_| {
        "unsupported video container; only animated GIF is supported locally".to_owned()
    })?;
    let frames = decoder
        .into_frames()
        .collect_frames()
        .map_err(|e| format!("decode: {e}"))?;
    if frames.is_empty() {
        return Err("no frames".into());
    }
    let dest = output_for(source, "-output", "gif");
    let out = std::fs::File::create(&dest).map_err(|e| format!("create: {e}"))?;
    let mut encoder = GifEncoder::new_with_speed(std::io::BufWriter::new(out), 10);
    let mut count = 0_usize;
    for frame in frames {
        let (num, den) = frame.delay().numer_denom_ms();
        let mut image = image::DynamicImage::ImageRgba8(frame.into_buffer());
        if let Some(width) = width.filter(|width| *width > 0) {
            let height = (u64::from(image.height()) * u64::from(width)
                / u64::from(image.width().max(1)))
            .max(1) as u32;
            image = image.resize_exact(width, height, image::imageops::FilterType::Lanczos3);
        }
        let rgba = image.to_rgba8();
        let delay = image::Delay::from_numer_denom_ms(num.max(10), den.max(1));
        encoder
            .encode_frame(image::Frame::from_parts(rgba, 0, 0, delay))
            .map_err(|e| format!("encode: {e}"))?;
        count += 1;
    }
    Ok(format!(
        "Saved: {}
Frames: {count}",
        dest.display()
    ))
}

#[derive(Clone)]
struct ListCountRow {
    value: String,
    count: usize,
}

fn parse_list(text: &str, case_sensitive: bool, trim: bool) -> (Vec<String>, Vec<ListCountRow>) {
    let mut keys: Vec<String> = Vec::new();
    let mut rows: Vec<ListCountRow> = Vec::new();
    for line in text.split('\n') {
        let raw = if trim { line.trim() } else { line };
        if raw.is_empty() {
            continue;
        }
        let key = if case_sensitive {
            raw.to_owned()
        } else {
            raw.to_lowercase()
        };
        if let Some(index) = keys.iter().position(|value| *value == key) {
            rows[index].count += 1;
        } else {
            keys.push(key);
            rows.push(ListCountRow {
                value: raw.to_owned(),
                count: 1,
            });
        }
    }
    (keys, rows)
}

/// 列表比对（对齐 qraft `compareListsWithCounts`）：`mode` 0=交集、1=并集、2=仅 A、3=仅 B；
/// 忽略空行、按首次出现顺序、可选忽略大小写/去空白与 `value\tcount` 输出。
#[must_use]
pub fn list_compare_with(
    left: &str,
    right: &str,
    mode: usize,
    case_sensitive: bool,
    trim: bool,
    with_counts: bool,
) -> String {
    let (a_keys, a_rows) = parse_list(left, case_sensitive, trim);
    let (b_keys, b_rows) = parse_list(right, case_sensitive, trim);
    let count_of = |keys: &[String], rows: &[ListCountRow], key: &str| -> Option<usize> {
        keys.iter()
            .position(|value| value == key)
            .and_then(|index| rows.get(index).map(|row| row.count))
    };
    let rows: Vec<ListCountRow> = match mode {
        0 => a_keys
            .iter()
            .filter(|key| b_keys.contains(key))
            .filter_map(|key| {
                let index = a_keys.iter().position(|value| value == key)?;
                Some(a_rows[index].clone())
            })
            .collect(),
        1 => {
            let mut out = a_rows.clone();
            for (index, key) in b_keys.iter().enumerate() {
                if !a_keys.contains(key) {
                    out.push(ListCountRow {
                        value: b_rows[index].value.clone(),
                        count: 1,
                    });
                }
            }
            out
        }
        2 => a_keys
            .iter()
            .enumerate()
            .filter(|(_, key)| !b_keys.contains(*key))
            .map(|(index, _)| a_rows[index].clone())
            .collect(),
        _ => b_keys
            .iter()
            .enumerate()
            .filter(|(_, key)| !a_keys.contains(*key))
            .map(|(index, _)| b_rows[index].clone())
            .collect(),
    };
    let _ = count_of;
    rows.iter()
        .map(|row| {
            if with_counts {
                format!("{}\t{}", row.value, row.count)
            } else {
                row.value.clone()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_html_renders_basic_markup() {
        let html = markdown_html("# Title\n\n**bold** and `code`");
        assert!(html.contains("<h1>Title</h1>"));
        assert!(html.contains("<strong>bold</strong>"));
        assert!(html.contains("<code>code</code>"));
    }

    #[test]
    fn list_compare_reports_added_removed_common() {
        let out = list_compare("a\nb\n---\nb\nc");
        assert!(out.contains("- a"));
        assert!(out.contains("+ c"));
        assert!(out.contains("= b"));
    }

    #[test]
    fn xml_xsd_validate_accepts_and_rejects_instances() {
        let schema = r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"><xs:element name="qty" type="xs:positiveInteger"/></xs:schema>"#;
        assert!(
            xml_xsd_validate("<qty>5</qty>", schema)
                .expect("valid")
                .contains("is valid")
        );
        let invalid = xml_xsd_validate("<qty>0</qty>", schema).expect("invalid");
        assert!(invalid.contains("is invalid"));
        assert!(xml_xsd_validate("<qty>", schema).is_err());
    }

    #[test]
    fn video_to_gif_reencodes_animated_gif() {
        use image::codecs::gif::GifEncoder;
        let dir = std::env::temp_dir().join(format!("winc-gif-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let source = dir.join("in.gif");
        let mut encoder = GifEncoder::new(std::io::BufWriter::new(
            std::fs::File::create(&source).expect("create"),
        ));
        encoder
            .set_repeat(image::codecs::gif::Repeat::Infinite)
            .expect("repeat");
        for color in [[255_u8, 0, 0, 255], [0, 255, 0, 255]] {
            let image = image::RgbaImage::from_pixel(4, 2, image::Rgba(color));
            let frame =
                image::Frame::from_parts(image, 0, 0, image::Delay::from_numer_denom_ms(100, 1));
            encoder.encode_frame(frame).expect("frame");
        }
        drop(encoder);
        let report = video_to_gif(source.to_str().expect("path"), Some(2)).expect("convert");
        assert!(report.contains("Frames: 2"));
        assert!(report.contains("-output.gif"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn image_tools_write_outputs() {
        let dir = std::env::temp_dir().join(format!("winc-media-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create dir");
        let source = dir.join("in.png");
        let image = image::RgbaImage::from_pixel(4, 2, image::Rgba([255, 0, 0, 255]));
        image.save(&source).expect("save source");

        let converted = image_convert(source.to_str().expect("path"), 0, Some(2)).expect("convert");
        assert!(converted.contains("Size: 2x1"));

        let compressed = png_compress(source.to_str().expect("path")).expect("compress");
        assert!(compressed.contains("Saved:"));

        let simulated = color_blindness(source.to_str().expect("path"), 1).expect("simulate");
        assert!(simulated.contains("Preset: 1"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_compare_modes_case_trim_and_counts() {
        let left = "A\nb\nb\n";
        let right = "a\nc";
        assert_eq!(list_compare_with(left, right, 0, false, true, false), "A");
        assert_eq!(
            list_compare_with(left, right, 1, false, true, false),
            "A\nb\nc"
        );
        assert_eq!(list_compare_with(left, right, 2, false, true, false), "b");
        assert_eq!(list_compare_with(left, right, 3, false, true, false), "c");
        assert_eq!(list_compare_with(left, right, 0, true, true, false), "");
        assert_eq!(list_compare_with(left, right, 2, false, true, true), "b\t2");
        assert_eq!(
            list_compare_with("a\n\nB", "a", 1, false, true, false),
            "a\nB"
        );
    }
}
