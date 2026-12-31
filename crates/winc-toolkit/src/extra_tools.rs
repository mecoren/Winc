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

/// 把 Markdown 导出为带基础样式的独立 HTML 文档（qraft 独立导出语义）。
#[must_use]
pub fn markdown_document(input: &str, title: &str) -> String {
    let body = markdown_html(input);
    let escaped_title = title
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        "<!DOCTYPE html>
<html lang=\"zh-CN\">
<head>
<meta charset=\"utf-8\">
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">
<title>{escaped_title}</title>
<style>body{{max-width:860px;margin:2rem auto;padding:0 1rem;font-family:system-ui,-apple-system,'Segoe UI',sans-serif;line-height:1.7;color:#1f2328}}pre{{background:#f6f8fa;padding:1rem;overflow:auto;border-radius:6px}}code{{font-family:ui-monospace,Consolas,monospace}}table{{border-collapse:collapse}}th,td{{border:1px solid #d0d7de;padding:.4rem .7rem}}blockquote{{border-left:4px solid #d0d7de;margin:0;padding-left:1rem;color:#59636e}}</style>
</head>
<body>
{body}</body>
</html>
"
    )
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

fn parse_hex_color(text: &str) -> Option<[u8; 3]> {
    let hex = text.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

fn flatten_on_background(image: &image::DynamicImage, background: Option<&str>) -> image::RgbImage {
    let bg = background
        .and_then(parse_hex_color)
        .unwrap_or([255, 255, 255]);
    let rgba = image.to_rgba8();
    let mut out = image::RgbImage::new(rgba.width(), rgba.height());
    for (x, y, pixel) in rgba.enumerate_pixels() {
        let [r, g, b, a] = pixel.0;
        let alpha = f32::from(a) / 255.0;
        let blend = |src: u8, dst: u8| -> u8 {
            (f32::from(src) * alpha + f32::from(dst) * (1.0 - alpha)).round() as u8
        };
        out.put_pixel(
            x,
            y,
            image::Rgb([blend(r, bg[0]), blend(g, bg[1]), blend(b, bg[2])]),
        );
    }
    out
}

/// 图片格式转换（对齐 qraft：PNG/JPEG/WebP/BMP、精确宽度或缩放百分比、JPEG 质量、
/// JPEG 透明背景合成）。
///
/// # Errors
///
/// 读取、解码或编码目标格式失败时返回错误。
pub fn image_convert_with(
    path: &str,
    format: usize,
    width: Option<u32>,
    scale_percent: Option<u32>,
    quality: u8,
    background: Option<&str>,
) -> Result<String, String> {
    let source = Path::new(path.trim());
    let mut image = image::open(source).map_err(|e| format!("open image: {e}"))?;
    if let Some(width) = width.filter(|width| *width > 0) {
        let height = (u64::from(image.height()) * u64::from(width)
            / u64::from(image.width().max(1)))
        .max(1) as u32;
        image = image.resize_exact(width, height, image::imageops::FilterType::Lanczos3);
    } else if let Some(percent) = scale_percent.filter(|percent| *percent > 0 && *percent != 100) {
        let width = (u64::from(image.width()) * u64::from(percent) / 100).max(1) as u32;
        let height = (u64::from(image.height()) * u64::from(percent) / 100).max(1) as u32;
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
    if format == 1 || (background.is_some() && format != 0) {
        let rgb = flatten_on_background(&image, background);
        if format == 1 {
            let file = std::fs::File::create(&dest).map_err(|e| format!("create image: {e}"))?;
            let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(
                std::io::BufWriter::new(file),
                quality.clamp(1, 100),
            );
            encoder
                .encode_image(&rgb)
                .map_err(|e| format!("encode image: {e}"))?;
        } else {
            rgb.save(&dest).map_err(|e| format!("save image: {e}"))?;
        }
    } else {
        image.save(&dest).map_err(|e| format!("save image: {e}"))?;
    }
    let (out_width, out_height) = (image.width(), image.height());
    Ok(format!(
        "Saved: {}\nSize: {}x{}\nBytes: {}",
        dest.display(),
        match width {
            Some(width) if width > 0 => width,
            _ => out_width,
        },
        out_height,
        std::fs::metadata(&dest).map_or(0, |m| m.len())
    ))
}

/// 图片格式转换（兼容旧入口）。
///
/// # Errors
///
/// 读取、解码或编码目标格式失败时返回错误。
pub fn image_convert(path: &str, format: usize, width: Option<u32>) -> Result<String, String> {
    image_convert_with(path, format, width, None, 92, None)
}

fn quantize_rgba(image: &mut image::RgbaImage, levels: u32, dither: bool) {
    let levels = levels.clamp(2, 16);
    let step = 255.0_f32 / (levels - 1) as f32;
    let quantize = |value: f32| -> f32 { ((value / step).round() * step).clamp(0.0, 255.0) };
    let (width, height) = image.dimensions();
    if !dither {
        for pixel in image.pixels_mut() {
            for channel in 0..3 {
                pixel.0[channel] = quantize(f32::from(pixel.0[channel])).round() as u8;
            }
        }
        return;
    }
    let mut errors = vec![[0.0_f32; 3]; (width * height) as usize];
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) as usize;
            let error = errors[index];
            let pixel = image.get_pixel_mut(x, y);
            let mut diff = [0.0_f32; 3];
            for channel in 0..3 {
                let old = f32::from(pixel.0[channel]) + error[channel];
                let new = quantize(old);
                diff[channel] = old - new;
                pixel.0[channel] = new.round() as u8;
            }
            let mut spread = |dx: i32, dy: i32, factor: f32| {
                let nx = x as i32 + dx;
                let ny = y as i32 + dy;
                if nx >= 0 && ny >= 0 && nx < width as i32 && ny < height as i32 {
                    let neighbor = &mut errors[(ny as u32 * width + nx as u32) as usize];
                    for channel in 0..3 {
                        neighbor[channel] += diff[channel] * factor;
                    }
                }
            };
            spread(1, 0, 7.0 / 16.0);
            spread(-1, 1, 3.0 / 16.0);
            spread(0, 1, 5.0 / 16.0);
            spread(1, 1, 1.0 / 16.0);
        }
    }
}

/// PNG 压缩（对齐 qraft：无损等级、调色板量化近似、Floyd-Steinberg 抖动、大小/耗时报告）。
///
/// # Errors
///
/// 读取、解码或 PNG 编码失败时返回错误。
pub fn png_compress_with(
    path: &str,
    lossy: bool,
    level: usize,
    colors: usize,
    dither: bool,
) -> Result<String, String> {
    use image::ImageEncoder as _;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let started = std::time::Instant::now();
    let source = Path::new(path.trim());
    let before = std::fs::metadata(source).map_or(0, |m| m.len());
    let mut image = image::open(source)
        .map_err(|e| format!("open png: {e}"))?
        .to_rgba8();
    let (width, height) = image.dimensions();
    if lossy {
        let colors = colors.clamp(2, 255);
        let levels = (colors as f64).cbrt().round().clamp(2.0, 16.0) as u32;
        quantize_rgba(&mut image, levels, dither);
    }
    let dest = output_for(source, if lossy { ".q" } else { ".min" }, "png");
    let colors_used = if lossy {
        let mut seen = std::collections::HashSet::new();
        for pixel in image.pixels() {
            seen.insert([pixel[0], pixel[1], pixel[2]]);
        }
        Some(seen.len())
    } else {
        None
    };
    let compression = match level {
        0 | 1 => CompressionType::Fast,
        2..=3 => CompressionType::Default,
        _ => CompressionType::Best,
    };
    let file = std::fs::File::create(&dest).map_err(|e| format!("create png: {e}"))?;
    let writer = std::io::BufWriter::new(file);
    let encoder = PngEncoder::new_with_quality(writer, compression, FilterType::Adaptive);
    encoder
        .write_image(
            image.as_raw(),
            width,
            height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| format!("save png: {e}"))?;
    let after = std::fs::metadata(&dest).map_or(0, |m| m.len());
    let saving = if before == 0 {
        0.0
    } else {
        (1.0 - after as f64 / before as f64) * 100.0
    };
    use std::fmt::Write as _;
    let mut report = format!(
        "Saved: {}\nMode: {}\nBefore: {before} bytes\nAfter: {after} bytes\nSaving: {saving:.1}%\n",
        dest.display(),
        if lossy { "lossy" } else { "lossless" }
    );
    if let Some(colors_used) = colors_used {
        let _ = writeln!(report, "Colors used: {colors_used}");
    }
    let _ = write!(report, "Duration: {} ms", started.elapsed().as_millis());
    Ok(report)
}

/// PNG 压缩（兼容旧入口）。
///
/// # Errors
///
/// 读取/解码/保存失败时返回错误。
pub fn png_compress(path: &str) -> Result<String, String> {
    png_compress_with(path, false, 6, 255, false)
}

fn srgb_to_linear(value: u8) -> f32 {
    let c = f32::from(value) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(value: f32) -> u8 {
    let c = value.clamp(0.0, 1.0);
    let out = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (out * 255.0).round().clamp(0.0, 255.0) as u8
}

/// 色盲模拟（对齐 qraft：线性 RGB 矩阵、1200px 最大边长、四种预设）。
///
/// # Errors
///
/// 读取/保存失败或预设未知时返回错误。
pub fn color_blindness(path: &str, preset: usize) -> Result<String, String> {
    const MATRICES: [[[f32; 3]; 3]; 4] = [
        [
            [0.112_38, 0.887_62, 0.0],
            [0.112_38, 0.887_62, 0.0],
            [0.004_01, -0.004_01, 1.0],
        ],
        [
            [0.292_75, 0.707_25, 0.0],
            [0.292_75, 0.707_25, 0.0],
            [-0.022_34, 0.022_34, 1.0],
        ],
        [
            [1.0, 0.144_61, -0.144_61],
            [0.0, 0.859_24, 0.140_76],
            [0.0, 0.859_24, 0.140_76],
        ],
        [
            [0.2126, 0.7152, 0.0722],
            [0.2126, 0.7152, 0.0722],
            [0.2126, 0.7152, 0.0722],
        ],
    ];
    let matrix = MATRICES
        .get(preset)
        .ok_or_else(|| format!("unknown color blindness preset: {preset}"))?;
    let source = Path::new(path.trim());
    let mut dynamic = image::open(source).map_err(|e| format!("open image: {e}"))?;
    if dynamic.width() > 1200 || dynamic.height() > 1200 {
        dynamic = dynamic.thumbnail(1200, 1200);
    }
    let mut image = dynamic.to_rgba8();
    for pixel in image.pixels_mut() {
        let [r, g, b, a] = pixel.0;
        let rl = srgb_to_linear(r);
        let gl = srgb_to_linear(g);
        let bl = srgb_to_linear(b);
        let convert = |row: [f32; 3]| linear_to_srgb(row[0] * rl + row[1] * gl + row[2] * bl);
        pixel.0 = [
            convert(matrix[0]),
            convert(matrix[1]),
            convert(matrix[2]),
            a,
        ];
    }
    let dest = output_for(source, "-simulated", "png");
    image.save(&dest).map_err(|e| format!("save image: {e}"))?;
    Ok(format!(
        "Saved: {}\nPreset: {preset}\nSize: {}x{}",
        dest.display(),
        image.width(),
        image.height()
    ))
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

/// 动画 GIF 重采样（对齐 qraft 选项：宽度、FPS 抽帧；真实视频容器仍给出本地提示）。
///
/// # Errors
///
/// 文件无法读取、不是 GIF 或编码失败时返回错误。
pub fn video_to_gif_with(
    path: &str,
    width: Option<u32>,
    fps: Option<u32>,
) -> Result<String, String> {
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
    let width = width.filter(|width| *width > 0).map(|w| w.min(1920));
    let dest = output_for(source, "-output", "gif");
    let out = std::fs::File::create(&dest).map_err(|e| format!("create: {e}"))?;
    let mut encoder = GifEncoder::new_with_speed(std::io::BufWriter::new(out), 10);
    let mut count = 0_usize;
    let mut elapsed_ms = 0_u64;
    let mut next_sample = 0_u64;
    let min_interval = fps
        .filter(|fps| *fps > 0)
        .map(|fps| 1000 / u64::from(fps.min(60)))
        .unwrap_or(0);
    for frame in frames {
        let (num, den) = frame.delay().numer_denom_ms();
        let delay_ms = u64::from(num.max(10)) / u64::from(den.max(1));
        if min_interval > 0 && elapsed_ms + delay_ms < next_sample {
            elapsed_ms += delay_ms;
            continue;
        }
        if min_interval > 0 {
            next_sample = elapsed_ms + min_interval;
        }
        elapsed_ms += delay_ms;
        let mut image = image::DynamicImage::ImageRgba8(frame.into_buffer());
        if let Some(width) = width {
            let height = (u64::from(image.height()) * u64::from(width)
                / u64::from(image.width().max(1)))
            .max(1) as u32;
            image = image.resize_exact(width, height, image::imageops::FilterType::Lanczos3);
        }
        let rgba = image.to_rgba8();
        let delay = image::Delay::from_numer_denom_ms(min_interval.max(10) as u32, 1);
        encoder
            .encode_frame(image::Frame::from_parts(rgba, 0, 0, delay))
            .map_err(|e| format!("encode: {e}"))?;
        count += 1;
    }
    Ok(format!(
        "Saved: {}\nFrames: {count}\nFPS: {}",
        dest.display(),
        fps.unwrap_or(0)
    ))
}

/// 将动画 GIF 重新采样为 GIF（兼容旧入口）。
///
/// # Errors
///
/// 文件无法读取、不是 GIF 或编码失败时返回错误。
pub fn video_to_gif(path: &str, width: Option<u32>) -> Result<String, String> {
    video_to_gif_with(path, width, None)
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

    #[test]
    fn enhanced_image_and_video_options_work() {
        let dir = std::env::temp_dir().join(format!("winc-media-opts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let source = dir.join("in.png");
        let image = image::RgbaImage::from_pixel(8, 4, image::Rgba([255, 0, 0, 128]));
        image.save(&source).expect("save");
        let path = source.to_str().expect("path");

        let converted =
            image_convert_with(path, 1, None, Some(50), 80, Some("#00ff00")).expect("convert");
        assert!(converted.contains("Size: 4x2"));
        let jpg = dir.join("in-converted.jpg");
        assert!(jpg.exists());

        let compressed = png_compress_with(path, true, 6, 64, true).expect("compress");
        assert!(compressed.contains("Mode: lossy"));
        assert!(compressed.contains("Colors used:"));
        assert!(compressed.contains("Saving:"));
        assert!(dir.join("in.q.png").exists());
        let lossless = png_compress_with(path, false, 1, 255, false).expect("lossless");
        assert!(lossless.contains("Mode: lossless"));
        assert!(dir.join("in.min.png").exists());

        let simulated = color_blindness(path, 0).expect("simulate");
        assert!(simulated.contains("Preset: 0"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
