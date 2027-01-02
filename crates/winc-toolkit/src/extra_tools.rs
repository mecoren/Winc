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
    markdown_document_with_theme(input, title, false)
}

/// 把 Markdown 导出为独立 HTML 文档，支持浅色 / 深色主题（`dark = true` 时嵌入深色配色）。
#[must_use]
pub fn markdown_document_with_theme(input: &str, title: &str, dark: bool) -> String {
    markdown_document_with_theme_index(input, title, usize::from(dark))
}

/// 导出主题数量（与 qraft 的多套排版主题对应）。
pub const MARKDOWN_EXPORT_THEMES: usize = 6;

/// 把 Markdown 导出为独立 HTML 文档，按主题下标嵌入对应排版配色。
#[must_use]
pub fn markdown_document_with_theme_index(input: &str, title: &str, theme: usize) -> String {
    let body = markdown_html(input);
    let escaped_title = title
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let (body_class, css) = match theme {
        1 => (
            " class=\"dark\"",
            "body{max-width:860px;margin:2rem auto;padding:0 1rem;font-family:system-ui,-apple-system,'Segoe UI',sans-serif;line-height:1.7;color:#e6edf3;background:#0d1117}pre{background:#161b22;padding:1rem;overflow:auto;border-radius:6px}code{font-family:ui-monospace,Consolas,monospace}table{border-collapse:collapse}th,td{border:1px solid #30363d;padding:.4rem .7rem}blockquote{border-left:4px solid #30363d;margin:0;padding-left:1rem;color:#8b949e}a{color:#58a6ff}",
        ),
        2 => (
            " class=\"markdown-body github\"",
            "body{max-width:980px;margin:2rem auto;padding:0 1.25rem;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Helvetica,Arial,sans-serif;line-height:1.6;color:#1f2328}pre{background:#f6f8fa;padding:1rem;overflow:auto;border-radius:6px}code{font-family:ui-monospace,SFMono-Regular,Consolas,monospace}table{border-collapse:collapse}th,td{border:1px solid #d0d7de;padding:.4rem .7rem}blockquote{border-left:4px solid #d0d7de;margin:0;padding-left:1rem;color:#59636e}a{color:#0969da}",
        ),
        3 => (
            " class=\"markdown-body sepia\"",
            "body{max-width:860px;margin:2rem auto;padding:1.5rem 2rem;font-family:Georgia,'Times New Roman',serif;line-height:1.8;color:#433422;background:#f6f0e4}pre{background:#efe5d1;padding:1rem;overflow:auto;border-radius:6px}code{font-family:ui-monospace,Consolas,monospace}table{border-collapse:collapse}th,td{border:1px solid #cbb994;padding:.4rem .7rem}blockquote{border-left:4px solid #cbb994;margin:0;padding-left:1rem;color:#7a6a52}a{color:#8b5e34}",
        ),
        4 => (
            " class=\"dark nord\"",
            "body{max-width:900px;margin:2rem auto;padding:0 1.25rem;font-family:'Segoe UI',system-ui,sans-serif;line-height:1.7;color:#d8dee9;background:#2e3440}pre{background:#3b4252;padding:1rem;overflow:auto;border-radius:6px}code{font-family:ui-monospace,Consolas,monospace}table{border-collapse:collapse}th,td{border:1px solid #4c566a;padding:.4rem .7rem}blockquote{border-left:4px solid #81a1c1;margin:0;padding-left:1rem;color:#81a1c1}a{color:#88c0d0}",
        ),
        5 => (
            " class=\"markdown-body contrast\"",
            "body{max-width:860px;margin:2rem auto;padding:0 1rem;font-family:system-ui,sans-serif;line-height:1.8;color:#000;background:#fff}pre{background:#000;color:#fff;padding:1rem;overflow:auto;border-radius:0}code{font-family:ui-monospace,Consolas,monospace}table{border-collapse:collapse}th,td{border:2px solid #000;padding:.4rem .7rem}blockquote{border-left:6px solid #000;margin:0;padding-left:1rem;color:#000}a{color:#0000ee;text-decoration:underline}",
        ),
        _ => (
            "",
            "body{max-width:860px;margin:2rem auto;padding:0 1rem;font-family:system-ui,-apple-system,'Segoe UI',sans-serif;line-height:1.7;color:#1f2328}pre{background:#f6f8fa;padding:1rem;overflow:auto;border-radius:6px}code{font-family:ui-monospace,Consolas,monospace}table{border-collapse:collapse}th,td{border:1px solid #d0d7de;padding:.4rem .7rem}blockquote{border-left:4px solid #d0d7de;margin:0;padding-left:1rem;color:#59636e}",
        ),
    };
    format!(
        "<!DOCTYPE html>
<html lang=\"zh-CN\">
<head>
<meta charset=\"utf-8\">
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">
<title>{escaped_title}</title>
<style>{css}</style>
</head>
<body{body_class}>
{body}</body>
</html>
"
    )
}

/// 把渲染后的 HTML 转成复制到剪贴板的纯文本回退（与 qraft 的富文本复制同口径）。
#[must_use]
pub fn markdown_plain_text(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    let mut in_style = false;
    while let Some(start) = rest.find('<') {
        let before = &rest[..start];
        if !in_style {
            out.push_str(before);
        }
        let Some(end) = rest[start..].find('>') else {
            break;
        };
        let tag = rest[start + 1..start + end].trim();
        let lower = tag.to_ascii_lowercase();
        if lower.starts_with("style") {
            in_style = true;
        } else if lower.starts_with("/style") {
            in_style = false;
            out.push(' ');
        } else if !in_style {
            out.push(' ');
        }
        rest = &rest[start + end + 1..];
    }
    if !in_style {
        out.push_str(rest);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 返回 Markdown 中第一个标题的文本（跳过围栏代码块）。
#[must_use]
pub fn markdown_first_heading(input: &str) -> Option<String> {
    let mut fence: Option<&str> = None;
    for line in input.lines() {
        let trimmed = line.trim_start();
        if let Some(marker) = fence {
            if trimmed.starts_with(marker) {
                fence = None;
            }
            continue;
        }
        if trimmed.starts_with("```") {
            fence = Some("```");
            continue;
        }
        if trimmed.starts_with("~~~") {
            fence = Some("~~~");
            continue;
        }
        let hashes = trimmed.chars().take_while(|ch| *ch == '#').count();
        if (1..=6).contains(&hashes) {
            let rest = &trimmed[hashes..];
            if !rest.starts_with([' ', '\t']) {
                continue;
            }
            let text = rest.trim().trim_end_matches('#').trim();
            if !text.is_empty() {
                return Some(text.to_owned());
            }
        }
    }
    None
}

/// 把 Markdown 生成为自动弹出打印对话框的独立 HTML（qraft 的 `window.print()` 等价物）。
#[must_use]
pub fn markdown_print_document_with_theme_index(input: &str, title: &str, theme: usize) -> String {
    let document = markdown_document_with_theme_index(input, title, theme);
    document.replacen("</body>", "<script>window.print();</script>\n</body>", 1)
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

/// 图片格式转换的输出路径（与 `image_convert_with` 写入路径一致）。
#[must_use]
pub fn image_converter_output_path(path: &str, format: usize) -> Option<std::path::PathBuf> {
    let ext = match format {
        0 => "png",
        1 => "jpg",
        2 => "webp",
        3 => "bmp",
        _ => return None,
    };
    Some(output_for(Path::new(path.trim()), "-converted", ext))
}

/// PNG 压缩的输出路径（有损 `.q.png`、无损 `.min.png`）。
#[must_use]
pub fn png_compressor_output_path(path: &str, lossy: bool) -> std::path::PathBuf {
    output_for(
        Path::new(path.trim()),
        if lossy { ".q" } else { ".min" },
        "png",
    )
}

/// 色盲模拟的输出路径（`-simulated.png`）。
#[must_use]
pub fn color_blindness_output_path(path: &str) -> std::path::PathBuf {
    output_for(Path::new(path.trim()), "-simulated", "png")
}

/// 视频 / GIF 转 GIF 的输出路径（`-output.gif`）。
#[must_use]
pub fn video_gif_output_path(path: &str) -> std::path::PathBuf {
    output_for(Path::new(path.trim()), "-output", "gif")
}

/// 把 RGBA 像素编码为 PNG（供 PDF 页面导出等原生渲染结果落盘）。
///
/// # Errors
///
/// 尺寸与缓冲区长度不匹配或 PNG 编码失败时返回错误。
pub fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let expected = width as usize * height as usize * 4;
    if width == 0 || height == 0 || rgba.len() != expected {
        return Err("invalid RGBA buffer for PNG encoding".into());
    }
    let image = image::RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or_else(|| "invalid RGBA buffer".to_owned())?;
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .map_err(|e| format!("png encode: {e}"))?;
    Ok(bytes.into_inner())
}

/// 把 RGBA 像素编码为 JPEG（透明通道按白色背景合成）。
///
/// # Errors
///
/// 尺寸与缓冲区长度不匹配或 JPEG 编码失败时返回错误。
pub fn encode_rgba_jpeg(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let expected = width as usize * height as usize * 4;
    if width == 0 || height == 0 || rgba.len() != expected {
        return Err("invalid RGBA buffer for JPEG encoding".into());
    }
    let rgba_image = image::RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or_else(|| "invalid RGBA buffer".to_owned())?;
    let rgb = flatten_on_background(&image::DynamicImage::ImageRgba8(rgba_image), None);
    let mut bytes = std::io::Cursor::new(Vec::new());
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 92);
    encoder
        .encode_image(&rgb)
        .map_err(|e| format!("jpeg encode: {e}"))?;
    Ok(bytes.into_inner())
}

/// 解析页面范围（1 基，支持 `1-3,5,8-`、`-3` 与空=全部），返回升序去重的 0 基页下标。
///
/// 与 [`crate::pdf_edit::parse_page_range`] 同一口径：越界段截断到有效范围，
/// 空段忽略，倒序或非法段报错。
///
/// # Errors
///
/// 范围格式非法、区间反向或文档没有页面时返回错误。
pub fn parse_page_range(spec: &str, total: usize) -> Result<Vec<usize>, String> {
    Ok(crate::pdf_edit::parse_page_range(spec, total)?
        .into_iter()
        .map(|page| usize::try_from(page.saturating_sub(1)).unwrap_or(0))
        .collect())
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

/// 读取待转换图片；除位图外支持 SVG（用 Winc 的矢量渲染器光栅化，文字由默认字体跳过）。
#[allow(
    clippy::disallowed_methods,
    reason = "只访问本机：图片路径来自本机文件对话框/拖放"
)]
fn decode_image_for_conversion(source: &Path) -> Result<image::DynamicImage, String> {
    if source
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
    {
        let text = std::fs::read_to_string(source).map_err(|e| format!("open svg: {e}"))?;
        let picture = winc_preview::svg::load(&text, source.parent(), None)?;
        let max_edge = 4096_u32;
        let (mut width, mut height) = (picture.width.max(1), picture.height.max(1));
        if width > max_edge || height > max_edge {
            let scale = f64::from(max_edge) / f64::from(width.max(height));
            width = ((f64::from(width) * scale).round() as u32).max(1);
            height = ((f64::from(height) * scale).round() as u32).max(1);
        }
        let pixels = picture.render(width, height);
        let rgba = image::RgbaImage::from_raw(pixels.width, pixels.height, pixels.rgba)
            .ok_or_else(|| "invalid SVG raster output".to_owned())?;
        return Ok(image::DynamicImage::ImageRgba8(rgba));
    }
    image::open(source).map_err(|e| format!("open image: {e}"))
}

/// 图片格式转换（对齐 qraft：PNG/JPEG/WebP/BMP、精确宽度或缩放百分比、JPEG 质量、
/// JPEG/WebP 透明背景合成）。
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
    image_convert_with_options(
        path,
        format,
        width,
        scale_percent,
        quality,
        background,
        true,
    )
}

/// 与 [`image_convert_with`] 相同，`composite_webp` 控制 WebP 输出是否把透明像素合成到背景色。
///
/// # Errors
///
/// 读取、解码或编码目标格式失败时返回错误。
pub fn image_convert_with_options(
    path: &str,
    format: usize,
    width: Option<u32>,
    scale_percent: Option<u32>,
    quality: u8,
    background: Option<&str>,
    composite_webp: bool,
) -> Result<String, String> {
    let source = Path::new(path.trim());
    let mut image = decode_image_for_conversion(source)?;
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
    if format == 2 {
        let mut out = Vec::new();
        let mut encoder = image_webp::WebPEncoder::new(&mut out);
        let mut params = image_webp::EncoderParams::default();
        params.use_lossy = true;
        params.lossy_quality = quality.clamp(1, 100);
        encoder.set_params(params);
        if composite_webp {
            let rgb = flatten_on_background(&image, Some(background.unwrap_or("#ffffff")));
            encoder
                .encode(
                    rgb.as_raw(),
                    rgb.width(),
                    rgb.height(),
                    image_webp::ColorType::Rgb8,
                )
                .map_err(|e| format!("encode webp: {e}"))?;
        } else {
            let rgba = image.to_rgba8();
            encoder
                .encode(
                    rgba.as_raw(),
                    rgba.width(),
                    rgba.height(),
                    image_webp::ColorType::Rgba8,
                )
                .map_err(|e| format!("encode webp: {e}"))?;
        }
        std::fs::write(&dest, out).map_err(|e| format!("save image: {e}"))?;
    } else if format == 1 || (background.is_some() && format != 0) {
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

pub use crate::png_tools::{png_compress, png_compress_with};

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

/// 色盲模拟矩阵：红色盲、绿色盲、蓝色盲、全色盲（线性 RGB 域，Viénot 1999 近似）。
const COLOR_BLINDNESS_MATRICES: [[[f32; 3]; 3]; 4] = [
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

/// 对 RGBA8 像素就地应用指定色盲模拟矩阵（0=红色盲、1=绿色盲、2=蓝色盲、3=全色盲）。
///
/// # Errors
///
/// 预设下标越界时返回错误。
pub fn color_blindness_rgba(rgba: &mut [u8], preset: usize) -> Result<(), String> {
    let matrix = COLOR_BLINDNESS_MATRICES
        .get(preset)
        .ok_or_else(|| format!("unknown color blindness preset: {preset}"))?;
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let rl = srgb_to_linear(pixel[0]);
        let gl = srgb_to_linear(pixel[1]);
        let bl = srgb_to_linear(pixel[2]);
        let convert = |row: [f32; 3]| linear_to_srgb(row[0] * rl + row[1] * gl + row[2] * bl);
        pixel[0] = convert(matrix[0]);
        pixel[1] = convert(matrix[1]);
        pixel[2] = convert(matrix[2]);
    }
    Ok(())
}

/// 导出色盲模拟的四种变体文件（`-protanopia/-deuteranopia/-tritanopia/-achromatopsia.png`）。
///
/// # Errors
///
/// 读取源图、编码或写出任一变体失败时返回错误。
pub fn color_blindness_export_all(path: &str) -> Result<String, String> {
    let source = Path::new(path.trim());
    let mut dynamic = image::open(source).map_err(|e| format!("open image: {e}"))?;
    if dynamic.width() > 1200 || dynamic.height() > 1200 {
        dynamic = dynamic.thumbnail(1200, 1200);
    }
    let original = dynamic.to_rgba8();
    let names = ["protanopia", "deuteranopia", "tritanopia", "achromatopsia"];
    let mut saved = Vec::new();
    for (preset, name) in names.into_iter().enumerate() {
        let mut image = original.clone();
        color_blindness_rgba(image.as_mut(), preset)?;
        let dest = output_for(source, &format!("-{name}"), "png");
        image.save(&dest).map_err(|e| format!("save image: {e}"))?;
        saved.push(dest.display().to_string());
    }
    let mut report = format!("Saved {} variants:", saved.len());
    for path in &saved {
        use std::fmt::Write as _;
        let _ = write!(report, "\n- {path}");
    }
    Ok(report)
}

/// 色盲模拟（对齐 qraft：线性 RGB 矩阵、1200px 最大边长、四种预设）。
///
/// # Errors
///
/// 读取/保存失败或预设未知时返回错误。
pub fn color_blindness(path: &str, preset: usize) -> Result<String, String> {
    let source = Path::new(path.trim());
    let mut dynamic = image::open(source).map_err(|e| format!("open image: {e}"))?;
    if dynamic.width() > 1200 || dynamic.height() > 1200 {
        dynamic = dynamic.thumbnail(1200, 1200);
    }
    let mut image = dynamic.to_rgba8();
    color_blindness_rgba(image.as_mut(), preset)?;
    let dest = output_for(source, "-simulated", "png");
    image.save(&dest).map_err(|e| format!("save image: {e}"))?;
    Ok(format!(
        "Saved: {}\nPreset: {preset}\nSize: {}x{}",
        dest.display(),
        image.width(),
        image.height()
    ))
}

/// 单侧 XML/XSD 输入的大小上限（字节），与 qraft 一致。
const XML_XSD_MAX_BYTES: usize = 2 * 1024 * 1024;

fn xml_well_formed_error(text: &str, side: &str) -> Result<(), String> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..roxmltree::ParsingOptions::default()
    };
    roxmltree::Document::parse_with_options(text, options)
        .map(|_| ())
        .map_err(|error| {
            let pos = error.pos();
            format!("{side} format error at L{}:C{}: {error}", pos.row, pos.col)
        })
}

/// 用 XSD 校验 XML，返回带行号的完整问题列表（对齐 qraft：良构性预检、XSD 1.1、2MB 上限）。
///
/// # Errors
///
/// XML / XSD 不是良构文档、XSD 无法编译或校验器出错时返回错误。
pub fn xml_xsd_validate(xml: &str, schema: &str) -> Result<String, String> {
    use xsd_schema::SchemaSetBuilder;
    use xsd_schema::validation::{
        CollectingValidationSink, SchemaValidator, SchemaValidity, ValidationFlags, drive_quick_xml,
    };
    if xml.trim().is_empty() && schema.trim().is_empty() {
        return Ok(String::new());
    }
    if xml.len() > XML_XSD_MAX_BYTES {
        return Ok(format!(
            "XML input exceeds {} MB limit; validation skipped",
            XML_XSD_MAX_BYTES / (1024 * 1024)
        ));
    }
    if schema.len() > XML_XSD_MAX_BYTES {
        return Ok(format!(
            "XSD input exceeds {} MB limit; validation skipped",
            XML_XSD_MAX_BYTES / (1024 * 1024)
        ));
    }
    // 单侧为空时只检查另一侧的良构性，与 qraft 一致。
    if xml.trim().is_empty() {
        xml_well_formed_error(schema, "XSD")?;
        return Ok("XSD is well-formed".into());
    }
    xml_well_formed_error(xml, "XML")?;
    if schema.trim().is_empty() {
        return Ok("XML is well-formed (no XSD provided)".into());
    }
    xml_well_formed_error(schema, "XSD")?;

    // XSD 1.1 语义：xs:assert / type alternatives 参与校验（XSD 1.0 模式是其子集）。
    let schema_set = SchemaSetBuilder::xsd11()
        .add_source(schema, "schema.xsd")
        .and_then(SchemaSetBuilder::compile)
        .map_err(|e| format!("XSD format error: {e}"))?
        .into_schema_set();
    let validator = SchemaValidator::new(
        &schema_set,
        ValidationFlags::default() | ValidationFlags::PROCESS_ASSERTIONS,
    );
    let (mut errors, mut warnings) = (Vec::new(), Vec::new());
    let mut runtime = validator.start_run(CollectingValidationSink {
        errors: &mut errors,
        warnings: &mut warnings,
    });
    let outcome = drive_quick_xml(xml.as_bytes(), &mut runtime, &schema_set)
        .map_err(|e| format!("XML parse/validation failed: {e}"))?;
    drop(runtime);
    // 模式组件解析错误（未知类型 / 非法组合）属于 XSD 侧失败。
    if let Some(issue) = errors.iter().find(|issue| {
        issue.to_string().starts_with("[src-resolve]") || issue.to_string().starts_with("[s4s-")
    }) {
        return Err(format!("XSD format error: {issue}"));
    }
    if outcome.root_validity == Some(SchemaValidity::Valid) && errors.is_empty() {
        let mut out = String::from("XML is valid");
        if !warnings.is_empty() {
            out.push_str(&format!("\nWarnings: {}", warnings.len()));
        }
        return Ok(out);
    }
    if errors.is_empty() {
        return Ok("XML is invalid (document is not valid against the XSD)".into());
    }
    let mut out = format!("XML is invalid ({} error(s))", errors.len());
    for error in &errors {
        let line = xml_error_line(error, xml);
        match line {
            Some(line) => out.push_str(&format!("\n- L{line}: {error}")),
            None => out.push_str(&format!("\n- {error}")),
        }
    }
    Ok(out)
}

/// 优先取结构化行号；缺失时按 PSVI 实例路径在 XML 原文中定位首个同名元素行。
fn xml_error_line(error: &xsd_schema::validation::ValidationError, xml: &str) -> Option<usize> {
    if let Some(location) = error.location.as_ref() {
        return Some(location.line);
    }
    let path = error.instance_path()?.to_string();
    let segment = path.rsplit('/').next()?.split('[').next()?;
    let name = segment.rsplit('}').next().unwrap_or(segment);
    if name.is_empty() {
        return None;
    }
    let needle = format!("<{name}");
    let offset = xml.find(&needle)?;
    Some(xml[..offset].matches('\n').count() + 1)
}

/// 动画 GIF 重采样（对齐 qraft 选项：宽度、FPS 抽帧、片段起止范围；真实视频容器仍给出本地提示）。
///
/// # Errors
///
/// 文件无法读取、不是 GIF、范围非法或编码失败时返回错误。
pub fn video_to_gif_with(
    path: &str,
    width: Option<u32>,
    fps: Option<u32>,
) -> Result<String, String> {
    video_to_gif_range(path, width, fps, None, None)
}

/// 动画 GIF 重采样并裁剪片段范围（秒，含起点不含终点）；真实视频仍给出本地提示。
///
/// 资源上限对齐 qraft GIF 编码器：最多 600 帧、单边不超过 1920、总像素不超过
/// `1920 * 1080 * 3`。
///
/// # Errors
///
/// 文件无法读取、不是 GIF、范围非法、超出资源上限或编码失败时返回错误。
pub fn video_to_gif_range(
    path: &str,
    width: Option<u32>,
    fps: Option<u32>,
    start_sec: Option<f64>,
    end_sec: Option<f64>,
) -> Result<String, String> {
    use image::AnimationDecoder;
    use image::codecs::gif::{GifDecoder, GifEncoder};
    let start_ms = start_sec
        .filter(|value| value.is_finite())
        .map(|value| (value.max(0.0) * 1000.0).round() as u64)
        .unwrap_or(0);
    let end_ms = end_sec
        .filter(|value| value.is_finite())
        .map(|value| (value.max(0.0) * 1000.0).round() as u64);
    if let Some(end_ms) = end_ms
        && end_ms <= start_ms
    {
        return Err("end time must be greater than start time".into());
    }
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
    let width = width.filter(|width| *width > 0).map(|w| w.min(MAX_GIF_DIM));
    let (source_width, source_height) = frames[0].buffer().dimensions();
    let (target_width, target_height) = match width {
        Some(width) => (
            width,
            (u64::from(source_height) * u64::from(width) / u64::from(source_width.max(1))).max(1)
                as u32,
        ),
        None => (source_width, source_height),
    };
    validate_gif_budget(frames.len(), target_width, target_height)?;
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
        let frame_start = elapsed_ms;
        let frame_end = frame_start + delay_ms;
        elapsed_ms = frame_end;
        if let Some(end_ms) = end_ms
            && frame_start >= end_ms
        {
            break;
        }
        // 完全落在起点之前（不越过起点帧）的帧跳过。
        if frame_end <= start_ms {
            continue;
        }
        if min_interval > 0 && frame_start < next_sample {
            continue;
        }
        if min_interval > 0 {
            next_sample = frame_start + min_interval;
        }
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
    if count == 0 {
        return Err("no frames in selected range".into());
    }
    let mut report = format!(
        "Saved: {}\nFrames: {count}\nFPS: {}",
        dest.display(),
        fps.unwrap_or(0)
    );
    if start_sec.is_some() || end_sec.is_some() {
        use std::fmt::Write as _;
        let _ = write!(
            report,
            "\nRange: {:.1}s - {}",
            start_ms as f64 / 1000.0,
            end_ms.map_or_else(
                || "end".to_owned(),
                |ms| format!("{:.1}s", ms as f64 / 1000.0)
            )
        );
    }
    Ok(report)
}

/// 将动画 GIF 重新采样为 GIF（兼容旧入口）。
///
/// # Errors
///
/// 文件无法读取、不是 GIF 或编码失败时返回错误。
pub fn video_to_gif(path: &str, width: Option<u32>) -> Result<String, String> {
    video_to_gif_with(path, width, None)
}

/// 一帧已解码的 RGBA 画面，用于把外部解码的视频帧编码为 GIF。
#[derive(Debug, Clone)]
pub struct GifFrame {
    /// 帧宽（像素）。
    pub width: u32,
    /// 帧高（像素）。
    pub height: u32,
    /// 逐行 RGBA8 像素。
    pub rgba: Vec<u8>,
}

/// GIF 帧数、单边尺寸与总像素上限（对齐 qraft `media/gif.rs`）。
pub const MAX_GIF_FRAMES: usize = 600;
/// GIF 单边尺寸上限（像素）。
pub const MAX_GIF_DIM: u32 = 1920;
/// GIF 总像素上限（宽 × 高 × 帧数）。
pub const MAX_GIF_TOTAL_PIXELS: u64 = 1920 * 1080 * 3;

fn validate_gif_budget(frame_count: usize, width: u32, height: u32) -> Result<(), String> {
    if frame_count == 0 {
        return Err("no frames".into());
    }
    if frame_count > MAX_GIF_FRAMES {
        return Err(format!(
            "too many frames: {frame_count} (max {MAX_GIF_FRAMES})"
        ));
    }
    if width == 0 || height == 0 || width > MAX_GIF_DIM || height > MAX_GIF_DIM {
        return Err(format!(
            "invalid dimensions: {width}x{height} (max {MAX_GIF_DIM})"
        ));
    }
    let total = u64::from(width) * u64::from(height) * frame_count as u64;
    if total > MAX_GIF_TOTAL_PIXELS {
        return Err(format!(
            "total pixels exceed limit: {width}x{height}x{frame_count} (max {MAX_GIF_TOTAL_PIXELS})"
        ));
    }
    Ok(())
}

/// 把外部解码的 RGBA 帧编码为动画 GIF（写入源文件旁的 `-output.gif`）。
///
/// `width` 指定时每帧等比缩放到该宽度；`fps` 指定帧间隔（1..=60，默认 10）。
///
/// # Errors
///
/// 帧为空、像素尺寸不符、超出资源上限、帧率非法或编码失败时返回错误。
pub fn encode_gif_frames(
    path: &str,
    width: Option<u32>,
    fps: Option<u32>,
    frames: &[GifFrame],
) -> Result<String, String> {
    use image::codecs::gif::GifEncoder;

    if frames.is_empty() {
        return Err("no frames".into());
    }
    let width = width.filter(|width| *width > 0).map(|w| w.min(MAX_GIF_DIM));
    let first = &frames[0];
    let (target_width, target_height) = match width {
        Some(width) => (
            width,
            (u64::from(first.height) * u64::from(width) / u64::from(first.width.max(1))).max(1)
                as u32,
        ),
        None => (first.width, first.height),
    };
    validate_gif_budget(frames.len(), target_width, target_height)?;
    let source = Path::new(path.trim());
    let dest = output_for(source, "-output", "gif");
    let out = std::fs::File::create(&dest).map_err(|e| format!("create: {e}"))?;
    let mut encoder = GifEncoder::new_with_speed(std::io::BufWriter::new(out), 10);
    let fps = fps
        .filter(|fps| *fps > 0)
        .map(|fps| fps.min(60))
        .unwrap_or(10);
    let delay_ms = (1000 / u64::from(fps)).max(10);
    let mut count = 0_usize;
    for frame in frames {
        let expected = (frame.width as usize)
            .checked_mul(frame.height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or_else(|| "frame too large".to_string())?;
        if frame.width == 0
            || frame.height == 0
            || frame.width > MAX_GIF_DIM
            || frame.height > MAX_GIF_DIM
            || frame.rgba.len() != expected
        {
            return Err("invalid frame size".into());
        }
        let buffer = image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())
            .ok_or_else(|| "invalid frame pixels".to_string())?;
        let mut image = image::DynamicImage::ImageRgba8(buffer);
        if let Some(width) = width {
            let height = (u64::from(image.height()) * u64::from(width)
                / u64::from(image.width().max(1)))
            .max(1) as u32;
            image = image.resize_exact(width, height, image::imageops::FilterType::Lanczos3);
        }
        let rgba = image.to_rgba8();
        let delay = image::Delay::from_numer_denom_ms(delay_ms.min(u64::from(u32::MAX)) as u32, 1);
        encoder
            .encode_frame(image::Frame::from_parts(rgba, 0, 0, delay))
            .map_err(|e| format!("encode: {e}"))?;
        count += 1;
    }
    Ok(format!(
        "Saved: {}\nFrames: {count}\nFPS: {fps}",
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
    fn xml_xsd_reports_positions_limits_and_all_errors() {
        let schema = r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"><xs:element name="qty" type="xs:positiveInteger"/></xs:schema>"#;
        // 良构性预检带行列。
        let xml_error = xml_xsd_validate("<qty>", schema).expect_err("malformed xml");
        assert!(
            xml_error.starts_with("XML format error at L1:C"),
            "{xml_error}"
        );
        let xsd_error = xml_xsd_validate("<qty>5</qty>", "<xs:schema").expect_err("malformed xsd");
        assert!(
            xsd_error.starts_with("XSD format error at L1:C"),
            "{xsd_error}"
        );

        // 校验错误带 1 基行号，且不截断到 20 条。
        let list_schema = r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"><xs:element name="root"><xs:complexType><xs:sequence><xs:element name="n" type="xs:positiveInteger" maxOccurs="40"/></xs:sequence></xs:complexType></xs:element></xs:schema>"#;
        let mut xml = String::from("<root>\n");
        for _ in 0..30 {
            xml.push_str("  <n>0</n>\n");
        }
        xml.push_str("</root>");
        let report = xml_xsd_validate(&xml, list_schema).expect("invalid list");
        assert!(report.contains("(30 error(s))"), "{report}");
        assert!(report.contains("L2:"), "{report}");
        assert_eq!(report.lines().count(), 31, "全部 30 条均应列出: {report}");

        // 2MB 上限：超过后跳过校验并给出提示。
        let huge = "x".repeat(2 * 1024 * 1024 + 1);
        let skipped = xml_xsd_validate(&huge, schema).expect("skipped");
        assert!(skipped.contains("exceeds 2 MB"), "{skipped}");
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
    fn encode_gif_frames_writes_animated_gif() {
        use image::AnimationDecoder;
        let dir = std::env::temp_dir().join(format!("winc-gif-frames-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let source = dir.join("clip.mp4");
        let frames = vec![
            GifFrame {
                width: 2,
                height: 2,
                rgba: [255, 0, 0, 255].repeat(4),
            },
            GifFrame {
                width: 2,
                height: 2,
                rgba: [0, 255, 0, 255].repeat(4),
            },
        ];
        let report = encode_gif_frames(source.to_str().expect("path"), Some(4), Some(10), &frames)
            .expect("encode");
        assert!(report.contains("Frames: 2"), "{report}");
        assert!(report.contains("FPS: 10"), "{report}");
        assert!(report.contains("-output.gif"), "{report}");
        let out = output_for(&source, "-output", "gif");
        let decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(
            std::fs::File::open(&out).expect("out"),
        ))
        .expect("decode");
        let decoded = decoder.into_frames().collect_frames().expect("frames");
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0].buffer().dimensions(), (4, 4));
        assert!(encode_gif_frames(source.to_str().expect("path"), None, Some(10), &[]).is_err());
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
    #[test]
    fn video_to_gif_trims_range_and_validates_seconds() {
        use image::codecs::gif::GifEncoder;
        let dir = std::env::temp_dir().join(format!("winc-gif-range-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let source = dir.join("in.gif");
        let mut encoder = GifEncoder::new(std::io::BufWriter::new(
            std::fs::File::create(&source).expect("create"),
        ));
        for color in [
            [255_u8, 0, 0, 255],
            [0, 255, 0, 255],
            [0, 0, 255, 255],
            [255, 255, 0, 255],
        ] {
            let image = image::RgbaImage::from_pixel(4, 2, image::Rgba(color));
            let frame =
                image::Frame::from_parts(image, 0, 0, image::Delay::from_numer_denom_ms(100, 1));
            encoder.encode_frame(frame).expect("frame");
        }
        drop(encoder);
        let path = source.to_str().expect("path");
        let report =
            video_to_gif_range(path, Some(2), None, Some(0.1), Some(0.25)).expect("trimmed gif");
        assert!(report.contains("Frames: 2"), "{report}");
        assert!(
            report.contains("Range: 0.1s - 0.2s") || report.contains("Range: 0.1s - 0.3s"),
            "{report}"
        );
        let err =
            video_to_gif_range(path, None, None, Some(1.0), Some(1.0)).expect_err("invalid range");
        assert!(err.contains("end time"), "{err}");
        let err = video_to_gif_range(path, None, None, Some(10.0), Some(11.0))
            .expect_err("no frames in range");
        assert!(err.contains("no frames in selected range"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn page_range_and_rgba_encoding_work() {
        assert_eq!(parse_page_range("", 3).expect("all"), vec![0, 1, 2]);
        assert_eq!(
            parse_page_range("1-2,4,2", 4).expect("ranges"),
            vec![0, 1, 3]
        );
        assert_eq!(parse_page_range("3-", 4).expect("open end"), vec![2, 3]);
        assert_eq!(parse_page_range("0", 4).expect("clamped start"), vec![0]);
        assert_eq!(parse_page_range("5", 4).expect("clamped end"), vec![3]);
        assert!(parse_page_range("2-1", 4).is_err());
        assert!(parse_page_range("a", 4).is_err());
        assert!(parse_page_range(",", 4).is_err());

        let rgba = [
            255_u8, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 9, 9, 9, 255,
        ];
        let png = encode_rgba_png(2, 2, &rgba).expect("png");
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        let jpeg = encode_rgba_jpeg(2, 2, &rgba).expect("jpeg");
        assert!(jpeg.starts_with(&[0xFF, 0xD8]));
        assert!(encode_rgba_png(2, 2, &rgba[..8]).is_err());
    }
    #[test]
    fn png_compressor_rejects_files_over_64mb() {
        let dir = std::env::temp_dir().join(format!("winc-png-big-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("huge.png");
        let file = std::fs::File::create(&path).expect("create");
        file.set_len(64 * 1024 * 1024 + 1).expect("sparse len");
        drop(file);
        let error = png_compress_with(path.to_str().expect("path"), false, 1, 255, false)
            .expect_err("over limit");
        assert!(error.contains("64 MB"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn image_converter_supports_svg_input_and_webp_quality() {
        let dir = std::env::temp_dir().join(format!("winc-svg-webp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let svg = dir.join("shape.svg");
        std::fs::write(
            &svg,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="6" height="4"><rect width="6" height="4" fill="#ff0000"/></svg>"##,
        )
        .expect("write svg");
        let report = image_convert_with(svg.to_str().expect("path"), 0, None, None, 90, None)
            .expect("svg to png");
        assert!(report.contains("Size: 6x4"), "{report}");
        assert!(dir.join("shape-converted.png").exists());

        let source = dir.join("in.png");
        let image = image::RgbaImage::from_pixel(16, 16, image::Rgba([10, 120, 240, 255]));
        image.save(&source).expect("save png");
        // WebP 有损：质量参数影响输出体积/字节（低质量明显更小或不同）。
        let _low = image_convert_with(source.to_str().expect("path"), 2, None, None, 20, None)
            .expect("webp low");
        let low_bytes = std::fs::metadata(dir.join("in-converted.webp"))
            .expect("low")
            .len();
        let _high = image_convert_with(source.to_str().expect("path"), 2, None, None, 95, None)
            .expect("webp high");
        let high_bytes = std::fs::metadata(dir.join("in-converted.webp"))
            .expect("high")
            .len();
        assert_ne!(low_bytes, high_bytes, "{low_bytes} vs {high_bytes}");
        assert!(
            std::fs::read(dir.join("in-converted.webp"))
                .expect("webp")
                .starts_with(b"RIFF")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn webp_background_compositing_respects_toggle() {
        let dir = std::env::temp_dir().join(format!("winc-webp-bg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let source = dir.join("alpha.png");
        image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 0]))
            .save(&source)
            .expect("save png");
        let path = source.to_str().expect("path");
        image_convert_with_options(path, 2, None, None, 90, Some("#0000ff"), true)
            .expect("webp with bg");
        let pixels = image::load_from_memory(
            &std::fs::read(dir.join("alpha-converted.webp")).expect("webp"),
        )
        .expect("decode webp")
        .to_rgba8();
        let pixel = pixels.get_pixel(0, 0).0;
        assert!(
            pixel[2] > 200 && pixel[0] < 40,
            "composited pixel: {pixel:?}"
        );

        image_convert_with_options(path, 2, None, None, 90, Some("#0000ff"), false)
            .expect("webp without bg");
        let pixels = image::load_from_memory(
            &std::fs::read(dir.join("alpha-converted.webp")).expect("webp"),
        )
        .expect("decode webp")
        .to_rgba8();
        assert_eq!(pixels.get_pixel(0, 0).0[3], 0, "alpha must be preserved");
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn gif_encoder_enforces_qraft_resource_limits() {
        let dir = std::env::temp_dir().join(format!("winc-gif-limits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("in.mp4");
        std::fs::write(&path, b"x").expect("touch");
        let path_text = path.to_str().expect("path");
        let frame = GifFrame {
            width: 4,
            height: 4,
            rgba: vec![0_u8; 4 * 4 * 4],
        };
        let too_many = vec![frame.clone(); MAX_GIF_FRAMES + 1];
        let error = encode_gif_frames(path_text, None, None, &too_many).expect_err("frames");
        assert!(error.contains("too many frames"), "{error}");
        let wide = GifFrame {
            width: MAX_GIF_DIM + 1,
            height: 1,
            rgba: vec![0_u8; (MAX_GIF_DIM as usize + 1) * 4],
        };
        let error = encode_gif_frames(path_text, None, None, &[wide]).expect_err("dimensions");
        assert!(error.contains("invalid dimensions"), "{error}");
        let large = GifFrame {
            width: 1920,
            height: 1080,
            rgba: vec![0_u8; 1920 * 1080 * 4],
        };
        let error = encode_gif_frames(
            path_text,
            None,
            None,
            &[large.clone(), large.clone(), large.clone(), large],
        )
        .expect_err("pixels");
        assert!(error.contains("total pixels exceed limit"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn markdown_document_theme_embeds_dark_palette() {
        let light = markdown_document("# Hi", "Doc");
        assert!(light.contains("color:#1f2328"), "{light}");
        assert!(!light.contains("class=\"dark\""));
        let dark = markdown_document_with_theme("# Hi", "Doc", true);
        assert!(dark.contains("class=\"dark\""), "{dark}");
        assert!(dark.contains("background:#0d1117"), "{dark}");
        assert!(dark.contains("<h1>Hi</h1>"), "{dark}");
        assert!(markdown_document_with_theme_index("# Hi", "Doc", 2).contains("#0969da"));
        assert!(
            markdown_document_with_theme_index("# Hi", "Doc", 3).contains("background:#f6f0e4")
        );
        assert!(
            markdown_document_with_theme_index("# Hi", "Doc", 4).contains("background:#2e3440")
        );
        assert!(markdown_document_with_theme_index("# Hi", "Doc", 5).contains("color:#0000ee"));
        assert_eq!(MARKDOWN_EXPORT_THEMES, 6);
    }
    #[test]
    fn markdown_export_helpers_extract_heading_plain_text_and_print() {
        assert_eq!(
            markdown_first_heading("# Hello\nbody"),
            Some("Hello".to_owned())
        );
        assert_eq!(
            markdown_first_heading("```\n# not heading\n```\n## Real ##\n"),
            Some("Real".to_owned())
        );
        assert_eq!(markdown_first_heading("no heading"), None);
        let html = markdown_html("# Title\n\n**bold** text");
        assert!(markdown_plain_text(&html).contains("Title"));
        assert!(markdown_plain_text(&html).contains("bold text"));
        assert!(!markdown_plain_text(&html).contains('<'));
        let print = markdown_print_document_with_theme_index("# Hi", "Hi", 0);
        assert!(print.contains("window.print()"), "{print}");
        assert!(print.contains("<h1>Hi</h1>"));
    }
}
