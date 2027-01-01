//! 文件夹分析（只读）与图片容器元数据解析。

use std::path::Path;

fn le_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn be_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn le_u16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn le_i32(bytes: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn inflate_zlib(bytes: &[u8]) -> Option<Vec<u8>> {
    use std::io::Read as _;
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(bytes)
        .read_to_end(&mut out)
        .ok()?;
    Some(out)
}

/// 解析 PNG 文本 chunk：`tEXt` 原文、`zTXt` zlib 压缩、`iTXt` UTF-8（可选压缩）。
fn png_text_entry(kind: &str, data: &[u8]) -> Option<String> {
    let nul = data.iter().position(|byte| *byte == 0)?;
    let key = String::from_utf8_lossy(&data[..nul]);
    let rest = &data[nul + 1..];
    let value = match kind {
        "tEXt" => String::from_utf8_lossy(rest).into_owned(),
        "zTXt" => {
            let method = *rest.first()?;
            if method != 0 {
                return None;
            }
            let bytes = inflate_zlib(rest.get(1..)?)?;
            String::from_utf8_lossy(&bytes).into_owned()
        }
        "iTXt" => {
            let compressed = *rest.first()?;
            let method = *rest.get(1)?;
            let mut tail = rest.get(2..)?;
            let lang_end = tail.iter().position(|byte| *byte == 0)?;
            tail = tail.get(lang_end + 1..)?;
            let translated_end = tail.iter().position(|byte| *byte == 0)?;
            tail = tail.get(translated_end + 1..)?;
            let bytes = if compressed == 1 {
                if method != 0 {
                    return None;
                }
                inflate_zlib(tail)?
            } else {
                tail.to_vec()
            };
            String::from_utf8_lossy(&bytes).into_owned()
        }
        _ => return None,
    };
    let value: String = value
        .chars()
        .filter(|ch| !ch.is_control() || matches!(ch, '\n' | '\t'))
        .take(200)
        .collect();
    Some(format!("{key}={value}"))
}

fn png_info(bytes: &[u8]) -> Option<String> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let mut at = 8;
    let mut chunks = Vec::new();
    let mut width = 0;
    let mut height = 0;
    let mut bit_depth = 0_u8;
    let mut color_type = 0_u8;
    let mut interlace = 0_u8;
    let mut transparent = false;
    let mut dpi: Option<(u32, u32)> = None;
    let mut texts = Vec::new();
    while at + 8 <= bytes.len() {
        let len = be_u32(bytes, at)? as usize;
        let kind = std::str::from_utf8(bytes.get(at + 4..at + 8)?).ok()?;
        let data_start = at + 8;
        if kind == "IHDR" && at + 24 <= bytes.len() {
            width = be_u32(bytes, data_start)?;
            height = be_u32(bytes, data_start + 4)?;
            bit_depth = bytes[data_start + 8];
            color_type = bytes[data_start + 9];
            interlace = bytes[data_start + 12];
        } else if kind == "tRNS" {
            transparent = true;
        } else if kind == "pHYs" && len >= 9 && data_start + 9 <= bytes.len() {
            let x = be_u32(bytes, data_start)?;
            let y = be_u32(bytes, data_start + 4)?;
            if bytes[data_start + 8] == 1 {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let xdpi = (f64::from(x) * 0.0254).round() as u32;
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let ydpi = (f64::from(y) * 0.0254).round() as u32;
                dpi = Some((xdpi, ydpi));
            }
        } else if matches!(kind, "tEXt" | "iTXt" | "zTXt")
            && let Some(data) = bytes.get(data_start..data_start.saturating_add(len))
            && let Some(entry) = png_text_entry(kind, data)
        {
            texts.push(entry);
        }
        chunks.push(format!("{kind}({len})"));
        at = at.checked_add(12 + len)?;
        if kind == "IEND" {
            break;
        }
    }
    let color = match color_type {
        0 => "Grayscale",
        2 => "Truecolor",
        3 => "Indexed",
        4 => "Grayscale+Alpha",
        6 => "RGBA",
        _ => "Unknown",
    };
    let mut out = format!(
        "Format: PNG\nSize: {width}x{height}\nBit depth: {bit_depth}\nColor type: {color_type} ({color})\nInterlaced: {}\nTransparency: {}\nChunks: {}",
        interlace != 0,
        transparent || color_type == 4 || color_type == 6,
        chunks.join(", ")
    );
    if let Some((x, y)) = dpi {
        use std::fmt::Write as _;
        let _ = write!(out, "\nDPI: {x}x{y}");
    }
    if !texts.is_empty() {
        use std::fmt::Write as _;
        let _ = write!(out, "\nText: {}", texts.join("; "));
    }
    Some(out)
}

fn gif_info(bytes: &[u8]) -> Option<String> {
    if !bytes.starts_with(b"GIF87a") && !bytes.starts_with(b"GIF89a") {
        return None;
    }
    let width = le_u16(bytes, 6)?;
    let height = le_u16(bytes, 8)?;
    let packed = *bytes.get(10).unwrap_or(&0);
    let gct_size = if packed & 0x80 != 0 {
        1_usize << ((packed & 7) + 1)
    } else {
        0
    };
    let mut pos = 13 + gct_size * 3;
    let mut frames = 0_usize;
    let mut transparent = false;
    while pos < bytes.len() {
        match bytes[pos] {
            0x3B => break,
            0x21 => {
                let Some(&label) = bytes.get(pos + 1) else {
                    break;
                };
                pos += 2;
                if label == 0xF9 && bytes.get(pos).is_some_and(|flags| flags & 1 != 0) {
                    transparent = true;
                }
                while pos < bytes.len() {
                    let len = bytes[pos] as usize;
                    pos += 1;
                    if len == 0 {
                        break;
                    }
                    pos = pos.saturating_add(len);
                }
            }
            0x2C => {
                frames += 1;
                let Some(&image_packed) = bytes.get(pos + 9) else {
                    break;
                };
                pos += 10;
                let lct = if image_packed & 0x80 != 0 {
                    1_usize << ((image_packed & 7) + 1)
                } else {
                    0
                };
                pos = pos.saturating_add(lct * 3);
                pos += 1;
                while pos < bytes.len() {
                    let len = bytes[pos] as usize;
                    pos += 1;
                    if len == 0 {
                        break;
                    }
                    pos = pos.saturating_add(len);
                }
            }
            _ => break,
        }
    }
    let mut out = format!(
        "Format: GIF\nVersion: {}\nSize: {width}x{height}\nFrames: {frames}\nAnimated: {}\nTransparency: {transparent}\nGlobal colors: {}",
        std::str::from_utf8(&bytes[3..6]).ok()?,
        frames > 1,
        if gct_size > 0 {
            gct_size.to_string()
        } else {
            "-".into()
        }
    );
    let bg_index = usize::from(*bytes.get(11).unwrap_or(&0));
    if gct_size > bg_index {
        let base = 13 + bg_index * 3;
        if let Some(rgb) = bytes.get(base..base + 3) {
            use std::fmt::Write as _;
            let _ = write!(
                out,
                "\nBackground: #{:02x}{:02x}{:02x}",
                rgb[0], rgb[1], rgb[2]
            );
        }
    }
    Some(out)
}

fn bmp_info(bytes: &[u8]) -> Option<String> {
    if !bytes.starts_with(b"BM") {
        return None;
    }
    let width = le_i32(bytes, 18)?;
    let raw_height = le_i32(bytes, 22)?;
    let height = raw_height.abs();
    let bits = le_u16(bytes, 28)?;
    let compression = le_u32(bytes, 30).unwrap_or(0);
    let colors = le_u32(bytes, 46).unwrap_or(0);
    Some(format!(
        "Format: BMP\nSize: {width}x{height}\nBits per pixel: {bits}\nCompression: {compression}\nTop-down: {}\nColors used: {colors}",
        raw_height < 0
    ))
}

fn exif_read_u16(bytes: &[u8], at: usize, little: bool) -> Option<u16> {
    let pair: [u8; 2] = bytes.get(at..at + 2)?.try_into().ok()?;
    Some(if little {
        u16::from_le_bytes(pair)
    } else {
        u16::from_be_bytes(pair)
    })
}

fn exif_read_u32(bytes: &[u8], at: usize, little: bool) -> Option<u32> {
    let quad: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
    Some(if little {
        u32::from_le_bytes(quad)
    } else {
        u32::from_be_bytes(quad)
    })
}

fn exif_parse(tiff: &[u8]) -> Vec<String> {
    let Some(endian) = tiff.get(0..2) else {
        return Vec::new();
    };
    let little = match endian {
        b"II" => true,
        b"MM" => false,
        _ => return Vec::new(),
    };
    if exif_read_u16(tiff, 2, little) != Some(42) {
        return Vec::new();
    }
    let Some(ifd_offset) = exif_read_u32(tiff, 4, little) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    exif_read_ifd(tiff, ifd_offset as usize, little, 0, &mut out);
    out
}

fn exif_orientation_name(value: u16) -> &'static str {
    match value {
        1 => "Normal",
        2 => "Mirror horizontal",
        3 => "Rotate 180",
        4 => "Mirror vertical",
        5 => "Mirror horizontal + rotate 270",
        6 => "Rotate 90 CW",
        7 => "Mirror horizontal + rotate 90",
        8 => "Rotate 270 CW",
        _ => "Unknown",
    }
}

fn exif_label(tag: u16) -> Option<&'static str> {
    Some(match tag {
        0x010E => "ImageDescription",
        0x010F => "Make",
        0x0110 => "Model",
        0x0112 => "Orientation",
        0x011A => "XResolution",
        0x011B => "YResolution",
        0x0128 => "ResolutionUnit",
        0x0131 => "Software",
        0x0132 => "DateTime",
        0x013B => "Artist",
        0x8298 => "Copyright",
        0x829A => "ExposureTime",
        0x829D => "FNumber",
        0x8827 => "ISOSpeedRatings",
        0x9000 => "ExifVersion",
        0x9003 => "DateTimeOriginal",
        0x9004 => "DateTimeDigitized",
        0x9201 => "ShutterSpeedValue",
        0x9202 => "ApertureValue",
        0x9204 => "ExposureBiasValue",
        0x9207 => "MeteringMode",
        0x9209 => "Flash",
        0x920A => "FocalLength",
        0xA002 => "PixelXDimension",
        0xA003 => "PixelYDimension",
        0xA433 => "LensMake",
        0xA434 => "LensModel",
        _ => return None,
    })
}

fn exif_read_ifd(tiff: &[u8], ifd_offset: usize, little: bool, depth: u8, out: &mut Vec<String>) {
    if depth > 2 || ifd_offset + 2 > tiff.len() {
        return;
    }
    let count = exif_read_u16(tiff, ifd_offset, little).unwrap_or(0) as usize;
    for index in 0..count.min(200) {
        let entry = ifd_offset + 2 + index * 12;
        let Some(tag) = exif_read_u16(tiff, entry, little) else {
            break;
        };
        let Some(kind) = exif_read_u16(tiff, entry + 2, little) else {
            break;
        };
        let Some(num) = exif_read_u32(tiff, entry + 4, little) else {
            break;
        };
        let value_at = entry + 8;
        // ExifSubIFD(0x8769) / InteropIFD(0xA005) 指针：递归解析子目录。
        if matches!(tag, 0x8769 | 0xA005) && kind == 4 && num == 1 {
            if let Some(offset) = exif_read_u32(tiff, value_at, little) {
                exif_read_ifd(tiff, offset as usize, little, depth + 1, out);
            }
            continue;
        }
        let text = match kind {
            2 => {
                let start = if num <= 4 {
                    value_at
                } else {
                    exif_read_u32(tiff, value_at, little).unwrap_or(0) as usize
                };
                let len = num as usize;
                String::from_utf8_lossy(
                    tiff.get(start..start.saturating_add(len).min(tiff.len()))
                        .unwrap_or_default(),
                )
                .trim_matches('\0')
                .to_owned()
            }
            3 => exif_read_u16(tiff, value_at, little).map_or_else(String::new, |v| {
                if tag == 0x0112 {
                    format!("{v} ({})", exif_orientation_name(v))
                } else {
                    v.to_string()
                }
            }),
            4 => exif_read_u32(tiff, value_at, little).map_or_else(String::new, |v| v.to_string()),
            5 => {
                let offset = exif_read_u32(tiff, value_at, little).unwrap_or(0) as usize;
                let numerator = exif_read_u32(tiff, offset, little).unwrap_or(0);
                let denominator = exif_read_u32(tiff, offset + 4, little).unwrap_or(1);
                if denominator == 0 {
                    format!("{numerator}/0")
                } else {
                    format!("{:.4}", f64::from(numerator) / f64::from(denominator))
                }
            }
            10 => {
                let offset = exif_read_u32(tiff, value_at, little).unwrap_or(0) as usize;
                let numerator = exif_read_u32(tiff, offset, little).unwrap_or(0) as i32;
                let denominator = exif_read_u32(tiff, offset + 4, little).unwrap_or(1) as i32;
                if denominator == 0 {
                    format!("{numerator}/0")
                } else {
                    format!("{:.4}", f64::from(numerator) / f64::from(denominator))
                }
            }
            _ => continue,
        };
        let Some(label) = exif_label(tag) else {
            continue;
        };
        if !text.is_empty() {
            out.push(format!("{label}={text}"));
        }
    }
}

fn jpeg_info(bytes: &[u8]) -> Option<String> {
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut at = 2;
    let mut width = 0;
    let mut height = 0;
    let mut components = 0_u8;
    let mut segments = Vec::new();
    let mut dpi: Option<(u16, u16)> = None;
    let mut exif_fields = Vec::new();
    while at + 4 <= bytes.len() {
        if bytes[at] != 0xFF {
            break;
        }
        let marker = bytes[at + 1];
        if marker == 0xD9 || marker == 0xDA {
            segments.push(format!("{marker:02X}"));
            break;
        }
        let len = u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]) as usize;
        if len < 2 || at + 2 + len > bytes.len() {
            break;
        }
        segments.push(format!("{marker:02X}"));
        let data = &bytes[at + 4..at + 2 + len];
        if marker == 0xE0 && data.starts_with(b"JFIF\0") && data.len() >= 14 {
            let units = data[7];
            let x = u16::from_be_bytes([data[8], data[9]]);
            let y = u16::from_be_bytes([data[10], data[11]]);
            match units {
                1 => dpi = Some((x, y)),
                2 => {
                    dpi = Some((
                        (f64::from(x) * 2.54).round() as u16,
                        (f64::from(y) * 2.54).round() as u16,
                    ));
                }
                _ => {}
            }
        }
        if marker == 0xE1 && data.starts_with(b"Exif\0\0") {
            exif_fields = exif_parse(&data[6..]);
        }
        if matches!(
            marker,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
        ) && len >= 9
            && at + 10 <= bytes.len()
        {
            height = u32::from(u16::from_be_bytes([bytes[at + 5], bytes[at + 6]]));
            width = u32::from(u16::from_be_bytes([bytes[at + 7], bytes[at + 8]]));
            components = bytes[at + 9];
        }
        at += 2 + len;
    }
    let mut out = format!(
        "Format: JPEG\nSize: {width}x{height}\nComponents: {components}\nExif: {}\nSegments: {}",
        !exif_fields.is_empty(),
        segments.join(", ")
    );
    if let Some((x, y)) = dpi {
        use std::fmt::Write as _;
        let _ = write!(out, "\nDPI: {x}x{y}");
    }
    for field in exif_fields {
        use std::fmt::Write as _;
        let _ = write!(out, "\n{field}");
    }
    Some(out)
}

fn webp_info(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 12 || !bytes.starts_with(b"RIFF") || &bytes[8..12] != b"WEBP" {
        return None;
    }
    let kind = std::str::from_utf8(bytes.get(12..16).unwrap_or_default()).unwrap_or("?");
    let mut out = format!("Format: WebP\nChunk: {kind}");
    let mut pos = 12_usize;
    let mut width = 0_u32;
    let mut height = 0_u32;
    let mut alpha = false;
    let mut exif_fields = Vec::new();
    let mut frames = 0_usize;
    while pos + 8 <= bytes.len() {
        let fourcc = std::str::from_utf8(&bytes[pos..pos + 4]).unwrap_or("?");
        let size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let data = bytes.get(pos + 8..pos + 8 + size).unwrap_or_default();
        match fourcc {
            "VP8X" if data.len() >= 10 => {
                alpha = data[0] & 0x10 != 0;
                width = 1 + u32::from_le_bytes([data[4], data[5], data[6], 0]);
                height = 1 + u32::from_le_bytes([data[7], data[8], data[9], 0]);
            }
            "VP8 " if data.len() >= 10 => {
                if data[3..6] == [0x9d, 0x01, 0x2a] {
                    width = u32::from(u16::from_le_bytes([data[6], data[7]]) & 0x3fff);
                    height = u32::from(u16::from_le_bytes([data[8], data[9]]) & 0x3fff);
                }
            }
            "VP8L" if data.len() >= 5 && data[0] == 0x2f => {
                let bits = u32::from_le_bytes([data[1], data[2], data[3], data[4]]);
                width = (bits & 0x3fff) + 1;
                height = ((bits >> 14) & 0x3fff) + 1;
                alpha = (bits >> 28) & 1 != 0;
            }
            "EXIF" => exif_fields = exif_parse(data),
            "ANMF" => frames += 1,
            _ => {}
        }
        pos = pos.saturating_add(8 + size + (size & 1));
    }
    if width > 0 {
        use std::fmt::Write as _;
        let _ = write!(out, "\nSize: {width}x{height}");
    }
    if alpha {
        out.push_str("\nAlpha: true");
    }
    if !exif_fields.is_empty() {
        out.push_str("\nEXIF: true");
    }
    if frames > 0 {
        use std::fmt::Write as _;
        let _ = write!(out, "\nFrames: {frames}");
    }
    for field in &exif_fields {
        use std::fmt::Write as _;
        let _ = write!(out, "\n{field}");
    }
    Some(out)
}

/// 解析图片容器元数据（PNG / GIF / BMP / JPEG EXIF / WebP）。
///
/// # Errors
///
/// 文件无法读取或格式无法识别时返回错误。
#[allow(
    clippy::disallowed_methods,
    reason = "只访问本机：图片路径来自本机文件对话框/拖放"
)]
pub fn image_metadata(path: &str) -> Result<String, String> {
    let path = Path::new(path.trim());
    let bytes = std::fs::read(path).map_err(|e| format!("read image: {e}"))?;
    let body = png_info(&bytes)
        .or_else(|| gif_info(&bytes))
        .or_else(|| bmp_info(&bytes))
        .or_else(|| jpeg_info(&bytes))
        .or_else(|| webp_info(&bytes))
        .ok_or_else(|| "unsupported image format".to_owned())?;
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    Ok(format!(
        "File: {name}\nFile size: {} bytes\n{body}",
        bytes.len()
    ))
}

fn is_hidden_name(name: &str) -> bool {
    name.starts_with('.')
}

/// 文件大类（按扩展名归类，对齐 qraft 文件夹分析器）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderCategory {
    /// 代码 / 配置。
    Code,
    /// 文档。
    Document,
    /// 图像。
    Image,
    /// 视频。
    Video,
    /// 音频。
    Audio,
    /// 压缩包。
    Archive,
    /// 二进制。
    Binary,
    /// 其他。
    Other,
}

impl FolderCategory {
    /// 全部大类（统计输出顺序）。
    pub const ALL: [Self; 8] = [
        Self::Code,
        Self::Document,
        Self::Image,
        Self::Video,
        Self::Audio,
        Self::Archive,
        Self::Binary,
        Self::Other,
    ];

    /// 输出用英文标签。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Code => "Code",
            Self::Document => "Document",
            Self::Image => "Image",
            Self::Video => "Video",
            Self::Audio => "Audio",
            Self::Archive => "Archive",
            Self::Binary => "Binary",
            Self::Other => "Other",
        }
    }

    const fn index(self) -> usize {
        match self {
            Self::Code => 0,
            Self::Document => 1,
            Self::Image => 2,
            Self::Video => 3,
            Self::Audio => 4,
            Self::Archive => 5,
            Self::Binary => 6,
            Self::Other => 7,
        }
    }
}

const CODE_EXTS: &[&str] = &[
    "js",
    "mjs",
    "cjs",
    "ts",
    "tsx",
    "jsx",
    "rs",
    "py",
    "go",
    "java",
    "kt",
    "kts",
    "swift",
    "c",
    "h",
    "cpp",
    "hpp",
    "cc",
    "hh",
    "cs",
    "rb",
    "php",
    "sh",
    "bash",
    "zsh",
    "fish",
    "ps1",
    "bat",
    "cmd",
    "sql",
    "css",
    "scss",
    "less",
    "html",
    "htm",
    "vue",
    "svelte",
    "json",
    "json5",
    "yaml",
    "yml",
    "toml",
    "xml",
    "proto",
    "graphql",
    "ini",
    "cfg",
    "conf",
    "env",
    "gradle",
    "cmake",
    "makefile",
    "dockerfile",
    "lock",
];
const DOC_TEXT_EXTS: &[&str] = &[
    "txt",
    "md",
    "markdown",
    "rst",
    "adoc",
    "log",
    "csv",
    "tsv",
    "tex",
    "gitignore",
    "editorconfig",
];
const DOC_BINARY_EXTS: &[&str] = &[
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "epub",
];
const IMAGE_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "bmp", "webp", "svg", "ico", "tiff", "avif",
];
const VIDEO_EXTS: &[&str] = &["mp4", "mkv", "avi", "mov", "webm", "flv", "wmv", "m4v"];
const AUDIO_EXTS: &[&str] = &["mp3", "wav", "flac", "aac", "ogg", "m4a", "wma"];
const ARCHIVE_EXTS: &[&str] = &[
    "zip", "gz", "tgz", "bz2", "xz", "7z", "rar", "tar", "zst", "jar",
];
const BINARY_EXTS: &[&str] = &[
    "exe", "dll", "so", "dylib", "bin", "o", "a", "lib", "wasm", "class", "pyc", "pdb",
];

/// 扩展名（不含点、小写）→ 文件大类。
#[must_use]
pub fn folder_category(ext: &str) -> FolderCategory {
    let ext = ext.trim_start_matches('.').to_ascii_lowercase();
    if CODE_EXTS.contains(&ext.as_str()) {
        FolderCategory::Code
    } else if DOC_TEXT_EXTS.contains(&ext.as_str()) || DOC_BINARY_EXTS.contains(&ext.as_str()) {
        FolderCategory::Document
    } else if IMAGE_EXTS.contains(&ext.as_str()) {
        FolderCategory::Image
    } else if VIDEO_EXTS.contains(&ext.as_str()) {
        FolderCategory::Video
    } else if AUDIO_EXTS.contains(&ext.as_str()) {
        FolderCategory::Audio
    } else if ARCHIVE_EXTS.contains(&ext.as_str()) {
        FolderCategory::Archive
    } else if BINARY_EXTS.contains(&ext.as_str()) {
        FolderCategory::Binary
    } else {
        FolderCategory::Other
    }
}

fn is_text_extension(ext: &str) -> bool {
    let ext = ext.to_ascii_lowercase();
    CODE_EXTS.contains(&ext.as_str()) || DOC_TEXT_EXTS.contains(&ext.as_str())
}

/// 文本解码：BOM → 严格 UTF-8 → GBK → 有损兜底（对齐 qraft 口径）。
fn decode_text_best_effort(bytes: &[u8]) -> (String, &'static str) {
    if let Some((encoding, bom_len)) = encoding_rs::Encoding::for_bom(bytes) {
        let label = match encoding.name() {
            "UTF-16LE" => "UTF-16LE",
            "UTF-16BE" => "UTF-16BE",
            _ => "UTF-8",
        };
        let (text, _, _) = encoding.decode(&bytes[bom_len..]);
        return (text.into_owned(), label);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => (text.to_owned(), "UTF-8"),
        Err(_) => {
            let (text, _, had_errors) = encoding_rs::GBK.decode(bytes);
            if had_errors {
                (String::from_utf8_lossy(bytes).into_owned(), "unknown")
            } else {
                (text.into_owned(), "GBK")
            }
        }
    }
}

fn is_cjk(ch: char) -> bool {
    ('\u{3400}'..='\u{4DBF}').contains(&ch)
        || ('\u{4E00}'..='\u{9FFF}').contains(&ch)
        || ('\u{F900}'..='\u{FAFF}').contains(&ch)
}

/// 统计行数 / 词数 / 字符数（CJK 逐字计词、连续非空白计 1 词；字符数不含换行）。
fn text_metrics(text: &str) -> (u64, u64, u64) {
    if text.is_empty() {
        return (0, 0, 0);
    }
    let mut lines = text.matches('\n').count() as u64;
    if !text.ends_with('\n') {
        lines += 1;
    }
    let body = text.strip_suffix('\n').unwrap_or(text);
    let mut chars = 0u64;
    let mut words = 0u64;
    for raw in body.split('\n') {
        let mut in_word = false;
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        chars += line.chars().count() as u64;
        for ch in line.chars() {
            if is_cjk(ch) {
                words += 1;
                in_word = false;
            } else if ch.is_whitespace() {
                in_word = false;
            } else if !in_word {
                in_word = true;
                words += 1;
            }
        }
    }
    (lines, words, chars)
}

/// 文件夹扫描累计器。
struct FolderScanAcc {
    files: u64,
    dirs: u64,
    bytes: u64,
    symlinks: u64,
    truncated: bool,
    cancelled: bool,
    by_ext: std::collections::HashMap<String, (u64, u64)>,
    by_category: [(u64, u64); 8],
    largest: std::collections::BinaryHeap<(std::cmp::Reverse<u64>, String)>,
    text_files: u64,
    text_skipped_large: u64,
    text_skipped_binary: u64,
    text_lines: u64,
    text_words: u64,
    text_chars: u64,
    text_by_ext: std::collections::HashMap<String, (u64, u64, u64, u64)>,
}

const FOLDER_MAX_TEXT_FILE_BYTES: u64 = 8 * 1024 * 1024;
const FOLDER_TOP_EXTENSIONS: usize = 100;
const FOLDER_TOP_LARGEST: usize = 20;
/// 扫描默认最多访问 20 万个目录项，与 qraft `ScanOptions::default().max_entries` 一致。
pub const FOLDER_DEFAULT_MAX_ENTRIES: u64 = 200_000;

impl FolderScanAcc {
    fn new() -> Self {
        Self {
            files: 0,
            dirs: 0,
            bytes: 0,
            symlinks: 0,
            truncated: false,
            cancelled: false,
            by_ext: std::collections::HashMap::new(),
            by_category: [(0, 0); 8],
            largest: std::collections::BinaryHeap::new(),
            text_files: 0,
            text_skipped_large: 0,
            text_skipped_binary: 0,
            text_lines: 0,
            text_words: 0,
            text_chars: 0,
            text_by_ext: std::collections::HashMap::new(),
        }
    }

    fn visit_file(&mut self, path: &Path, size: u64) {
        self.files += 1;
        self.bytes += size;
        let ext = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let category = folder_category(&ext);
        let slot = &mut self.by_category[category.index()];
        slot.0 += 1;
        slot.1 += size;
        let ext_entry = self.by_ext.entry(ext.clone()).or_insert((0, 0));
        ext_entry.0 += 1;
        ext_entry.1 += size;
        let top = (std::cmp::Reverse(size), path.display().to_string());
        if self.largest.len() < FOLDER_TOP_LARGEST {
            self.largest.push(top);
        } else if let Some(mut inner) = self.largest.peek_mut()
            && top.0 < inner.0
        {
            *inner = top;
        }
        if is_text_extension(&ext) {
            if size > FOLDER_MAX_TEXT_FILE_BYTES {
                self.text_skipped_large += 1;
            } else if let Ok(bytes) = std::fs::read(path) {
                if bytes.contains(&0) {
                    self.text_skipped_binary += 1;
                } else {
                    let (text, _) = decode_text_best_effort(&bytes);
                    let (lines, words, chars) = text_metrics(&text);
                    self.text_files += 1;
                    self.text_lines += lines;
                    self.text_words += words;
                    self.text_chars += chars;
                    let entry = self.text_by_ext.entry(ext).or_insert((0, 0, 0, 0));
                    entry.0 += 1;
                    entry.1 += lines;
                    entry.2 += words;
                    entry.3 += chars;
                }
            } else {
                self.text_skipped_binary += 1;
            }
        }
    }
}

fn folder_scan_tree(
    root: &Path,
    include_hidden: bool,
    max_entries: u64,
    acc: &mut FolderScanAcc,
    cancel: Option<&std::sync::atomic::AtomicBool>,
    progress: Option<&dyn Fn(u64, u64)>,
) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    let mut stack = vec![root.to_path_buf()];
    let mut visited = 0_u64;
    let mut since_progress = 0_u64;
    'outer: while let Some(dir) = stack.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if dir == root => {
                return Err(format!("read {}: {error}", dir.display()));
            }
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            visited += 1;
            if max_entries > 0 && visited > max_entries {
                acc.truncated = true;
                break 'outer;
            }
            if visited.is_multiple_of(512)
                && cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
            {
                acc.cancelled = true;
                break 'outer;
            }
            if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                acc.cancelled = true;
                if let Some(progress) = progress {
                    progress(acc.files, acc.dirs);
                }
                return Ok(());
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if !include_hidden && is_hidden_name(&name) {
                continue;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                acc.symlinks += 1;
                continue;
            }
            let path = entry.path();
            if file_type.is_dir() {
                acc.dirs += 1;
                stack.push(path);
                continue;
            }
            if !file_type.is_file() {
                continue;
            }
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            acc.visit_file(&path, metadata.len());
            since_progress += 1;
            if since_progress.is_multiple_of(64)
                && let Some(progress) = progress
            {
                progress(acc.files, acc.dirs);
            }
        }
    }
    if let Some(progress) = progress {
        progress(acc.files, acc.dirs);
    }
    Ok(())
}

/// 只读分析文件夹：文件/目录/字节、扩展名、分类、文本指标与最大文件（对齐 qraft）。
///
/// # Errors
///
/// 根目录无法读取或不是目录时返回错误。
pub fn folder_analyze_with(
    root: &str,
    include_hidden: bool,
    max_entries: usize,
) -> Result<String, String> {
    folder_analyze_controlled(root, include_hidden, max_entries, None, None)
}

/// 可取消 / 可上报进度的文件夹扫描（进度参数为已处理文件数、目录数）。
///
/// # Errors
///
/// 根目录无法读取或不是目录时返回错误。
pub fn folder_analyze_cancellable(
    root: &str,
    include_hidden: bool,
    max_entries: usize,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &dyn Fn(u64, u64),
) -> Result<String, String> {
    folder_analyze_controlled(
        root,
        include_hidden,
        max_entries,
        Some(cancel),
        Some(progress),
    )
}

fn folder_analyze_controlled(
    root: &str,
    include_hidden: bool,
    max_entries: usize,
    cancel: Option<&std::sync::atomic::AtomicBool>,
    progress: Option<&dyn Fn(u64, u64)>,
) -> Result<String, String> {
    let start = std::time::Instant::now();
    let root = Path::new(root.trim());
    if !root.is_dir() {
        return Err(format!("not a directory: {}", root.display()));
    }
    let max_entries = if max_entries == 0 {
        FOLDER_DEFAULT_MAX_ENTRIES
    } else {
        u64::try_from(max_entries).unwrap_or(u64::MAX)
    };
    let mut acc = FolderScanAcc::new();
    folder_scan_tree(
        root,
        include_hidden,
        max_entries,
        &mut acc,
        cancel,
        progress,
    )?;
    let elapsed_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut out = format!(
        "Root: {}\nFiles: {}\nDirectories: {}\nBytes: {}\nElapsed: {elapsed_ms} ms",
        root.display(),
        acc.files,
        acc.dirs,
        acc.bytes
    );
    if acc.truncated {
        out.push_str("\nTruncated: true (entry limit reached)");
    }
    if acc.cancelled {
        out.push_str("\nCancelled: true (partial results)");
    }
    if acc.symlinks > 0 {
        use std::fmt::Write as _;
        let _ = write!(out, "\nSymlinks skipped: {}", acc.symlinks);
    }
    out.push_str("\nExtensions:\n");
    let mut extensions: Vec<(String, (u64, u64))> = acc.by_ext.into_iter().collect();
    extensions.sort_by(|a, b| b.1.0.cmp(&a.1.0).then_with(|| a.0.cmp(&b.0)));
    extensions.truncate(FOLDER_TOP_EXTENSIONS);
    for (ext, (count, ext_bytes)) in extensions {
        use std::fmt::Write as _;
        let label = if ext.is_empty() { "(none)" } else { &ext };
        let _ = writeln!(out, "  .{label}: {count} ({ext_bytes} bytes)");
    }
    out.push_str("Categories:\n");
    for (index, (count, cat_bytes)) in acc.by_category.iter().enumerate() {
        if *count == 0 {
            continue;
        }
        use std::fmt::Write as _;
        let _ = writeln!(
            out,
            "  {}: {count} ({cat_bytes} bytes)",
            FolderCategory::ALL[index].label()
        );
    }
    use std::fmt::Write as _;
    let _ = writeln!(
        out,
        "Text metrics:\n  Files analyzed: {} (skipped large: {}, binary: {})\n  Lines: {}  Words: {}  Chars: {}",
        acc.text_files,
        acc.text_skipped_large,
        acc.text_skipped_binary,
        acc.text_lines,
        acc.text_words,
        acc.text_chars
    );
    let mut text_exts: Vec<(String, (u64, u64, u64, u64))> = acc.text_by_ext.into_iter().collect();
    text_exts.sort_by(|a, b| b.1.0.cmp(&a.1.0).then_with(|| a.0.cmp(&b.0)));
    for (ext, (count, lines, words, chars)) in text_exts {
        let _ = writeln!(
            out,
            "  .{ext}: {count} files, {lines} lines, {words} words, {chars} chars"
        );
    }
    let mut largest: Vec<(u64, String)> = acc
        .largest
        .into_iter()
        .map(|(std::cmp::Reverse(size), path)| (size, path))
        .collect();
    largest.sort_by_key(|item| std::cmp::Reverse(item.0));
    if !largest.is_empty() {
        out.push_str("Largest files:\n");
        for (size, path) in largest {
            let _ = writeln!(out, "  {size} bytes  {path}");
        }
    }
    Ok(out)
}

/// 只读分析文件夹（兼容旧入口）。
///
/// # Errors
///
/// 根目录无法读取或不是目录时返回错误。
pub fn folder_analyze(root: &str) -> Result<String, String> {
    folder_analyze_with(root, true, 0)
}

const FOLDER_SEARCH_MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
const FOLDER_SEARCH_MAX_MATCHES_PER_FILE: usize = 200;
const FOLDER_SEARCH_DEFAULT_LIMIT: usize = 5_000;
const FOLDER_SEARCH_PREVIEW_CHARS: usize = 240;
const FOLDER_MAX_ENTRIES: u64 = 200_000;

/// 含 NUL 字节视为二进制（qraft `bytes_look_binary` 同口径）。
fn bytes_look_binary(bytes: &[u8]) -> bool {
    bytes.contains(&0)
}

/// 魔数嗅探（qraft `sniff_magic` 同口径）。
fn sniff_magic(bytes: &[u8]) -> Option<&'static str> {
    const SIGNS: &[(&[u8], &str)] = &[
        (b"\x89PNG\r\n\x1a\n", "png"),
        (b"\xff\xd8\xff", "jpeg"),
        (b"GIF87a", "gif"),
        (b"GIF89a", "gif"),
        (b"%PDF-", "pdf"),
        (b"PK\x03\x04", "zip"),
        (b"\x1f\x8b", "gzip"),
        (b"\x7fELF", "elf"),
        (b"MZ", "pe"),
        (b"\xca\xfe\xba\xbe", "java-class"),
        (b"OggS", "ogg"),
        (b"RIFF", "riff"),
        (b"SQLite format 3\x00", "sqlite"),
    ];
    SIGNS
        .iter()
        .find(|(sign, _)| bytes.starts_with(sign))
        .map(|(_, name)| *name)
}

fn search_ext_selected(ext: &str, filters: &[String]) -> bool {
    if !is_text_extension(ext) {
        return false;
    }
    filters.is_empty() || filters.iter().any(|wanted| wanted == ext)
}

fn search_preview(line: &str) -> String {
    if line.chars().count() <= FOLDER_SEARCH_PREVIEW_CHARS {
        return line.to_owned();
    }
    let mut preview: String = line.chars().take(FOLDER_SEARCH_PREVIEW_CHARS - 1).collect();
    preview.push('…');
    preview
}

fn collect_search_candidates(
    root: &Path,
    include_hidden: bool,
    max_entries: u64,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> (Vec<std::path::PathBuf>, bool, bool) {
    use std::sync::atomic::Ordering;
    let mut out = Vec::new();
    let mut truncated = false;
    let mut cancelled = false;
    let mut visited = 0_u64;
    let mut stack = vec![root.to_path_buf()];
    'outer: while let Some(dir) = stack.pop() {
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            cancelled = true;
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if max_entries > 0 && visited > max_entries {
                truncated = true;
                break 'outer;
            }
            if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                cancelled = true;
                break 'outer;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let visible = include_hidden || !is_hidden_name(&name);
            if file_type.is_dir() {
                if visible {
                    stack.push(entry.path());
                }
                continue;
            }
            if file_type.is_file() && visible {
                out.push(entry.path());
            }
        }
    }
    (out, truncated, cancelled)
}

struct SearchMatch {
    line_number: u64,
    column: u32,
    preview: String,
}

struct SearchFileResult {
    path: String,
    match_count: u64,
    matches: Vec<SearchMatch>,
}

/// 文件夹内容搜索（对齐 qraft：普通/正则、大小写、扩展名过滤、隐藏文件、数量上限）。
///
/// # Errors
///
/// 目录非法、模式为空或正则非法时返回错误。
pub fn folder_search(
    root: &str,
    pattern: &str,
    regex_mode: bool,
    case_insensitive: bool,
    extensions: &str,
    include_hidden: bool,
    limit: usize,
) -> Result<String, String> {
    folder_search_controlled(
        root,
        pattern,
        regex_mode,
        case_insensitive,
        extensions,
        include_hidden,
        limit,
        None,
        None,
    )
}

/// 可取消 / 可上报进度的文件夹搜索（进度参数为已扫描文件数、已匹配数）。
///
/// # Errors
///
/// 目录非法、模式为空或正则非法时返回错误。
#[allow(clippy::too_many_arguments)]
pub fn folder_search_cancellable(
    root: &str,
    pattern: &str,
    regex_mode: bool,
    case_insensitive: bool,
    extensions: &str,
    include_hidden: bool,
    limit: usize,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &dyn Fn(u64, u64),
) -> Result<String, String> {
    folder_search_controlled(
        root,
        pattern,
        regex_mode,
        case_insensitive,
        extensions,
        include_hidden,
        limit,
        Some(cancel),
        Some(progress),
    )
}

#[allow(clippy::too_many_arguments)]
fn folder_search_controlled(
    root: &str,
    pattern: &str,
    regex_mode: bool,
    case_insensitive: bool,
    extensions: &str,
    include_hidden: bool,
    limit: usize,
    cancel: Option<&std::sync::atomic::AtomicBool>,
    progress: Option<&dyn Fn(u64, u64)>,
) -> Result<String, String> {
    let root = Path::new(root.trim());
    if !root.is_dir() {
        return Err(format!("not a directory: {}", root.display()));
    }
    if pattern.trim().is_empty() {
        return Err("search pattern is empty".into());
    }
    let source = if regex_mode {
        pattern.to_owned()
    } else {
        regex::escape(pattern)
    };
    let matcher = regex::RegexBuilder::new(&source)
        .case_insensitive(case_insensitive)
        .build()
        .map_err(|e| format!("invalid regex: {e}"))?;
    let extensions: Vec<String> = extensions
        .split(',')
        .map(|ext| ext.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|ext| !ext.is_empty())
        .collect();
    let limit = if limit == 0 {
        FOLDER_SEARCH_DEFAULT_LIMIT
    } else {
        limit.max(1)
    };
    let (candidates, walk_truncated, walk_cancelled) =
        collect_search_candidates(root, include_hidden, FOLDER_MAX_ENTRIES, cancel);
    let mut results = Vec::new();
    let mut total_matches = 0_u64;
    let mut files_with_matches = 0_u64;
    let mut scanned = 0_u64;
    let mut skipped_large = 0_u64;
    let mut truncated = walk_truncated;
    let mut cancelled = walk_cancelled;
    for path in candidates {
        if total_matches >= limit as u64 {
            truncated = true;
            break;
        }
        if cancel.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
            cancelled = true;
            break;
        }
        let ext = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !search_ext_selected(&ext, &extensions) {
            continue;
        }
        let Ok(metadata) = std::fs::metadata(&path) else {
            continue;
        };
        if metadata.len() > FOLDER_SEARCH_MAX_FILE_BYTES {
            skipped_large += 1;
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if bytes_look_binary(&bytes[..bytes.len().min(8192)]) {
            continue;
        }
        let (text, _) = decode_text_best_effort(&bytes);
        scanned += 1;
        if let Some(progress) = progress {
            progress(scanned, total_matches);
        }
        let mut file_matches = Vec::new();
        let mut file_count = 0_u64;
        for (line_index, raw_line) in text.split('\n').enumerate() {
            if file_count >= FOLDER_SEARCH_MAX_MATCHES_PER_FILE as u64 {
                break;
            }
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            let mut counted_end = 0_usize;
            let mut counted_chars = 0_usize;
            for matched in matcher.find_iter(line) {
                let column_chars =
                    counted_chars + line[counted_end..matched.start()].chars().count();
                counted_chars = column_chars + line[matched.start()..matched.end()].chars().count();
                counted_end = matched.end();
                let column = u32::try_from(column_chars).unwrap_or(u32::MAX);
                file_matches.push(SearchMatch {
                    line_number: u64::try_from(line_index + 1).unwrap_or(u64::MAX),
                    column,
                    preview: search_preview(line),
                });
                file_count += 1;
                total_matches += 1;
                if total_matches >= limit as u64 {
                    truncated = true;
                    break;
                }
            }
            if truncated || file_count >= FOLDER_SEARCH_MAX_MATCHES_PER_FILE as u64 {
                break;
            }
        }
        if !file_matches.is_empty() {
            files_with_matches += 1;
            results.push(SearchFileResult {
                path: path.to_string_lossy().into_owned(),
                match_count: file_count,
                matches: file_matches,
            });
        }
        if truncated {
            break;
        }
    }
    if cancel.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
        cancelled = true;
    }
    if let Some(progress) = progress {
        progress(scanned, total_matches);
    }
    let markers = format!(
        "{}{}",
        if truncated { " (limit reached)" } else { "" },
        if cancelled { " (cancelled)" } else { "" }
    );
    let mut out = format!(
        "Root: {}\nPattern: {pattern}\nMatches: {total_matches}{markers}\nFiles with matches: {files_with_matches}\nFiles scanned: {scanned}\nFiles skipped large: {skipped_large}\n",
        root.display(),
    );
    if truncated {
        out.push_str("Truncated: true\n");
    }
    if cancelled {
        out.push_str("Cancelled: true\n");
    }
    if !results.is_empty() {
        use std::fmt::Write as _;
        out.push_str("Results:\n");
        for file in results {
            let _ = writeln!(out, "{} ({} matches):", file.path, file.match_count);
            for matched in file.matches {
                let _ = writeln!(
                    out,
                    "  {}:{}: {}",
                    matched.line_number, matched.column, matched.preview
                );
            }
        }
    }
    Ok(out)
}

/// 单文件检查（扩展名分类、魔数、编码、行/词/字符、SHA-256、预览）。
///
/// 上限 64 MiB；仅文本/代码文件统计行词字符并给出前 30 行预览，二进制文件不统计文本指标。
///
/// # Errors
///
/// 文件无法读取或超过 64 MiB 时返回错误。
#[allow(
    clippy::disallowed_methods,
    reason = "只访问本机：文件路径来自本机文件对话框/拖放"
)]
pub fn file_inspect(path: &str) -> Result<String, String> {
    const MAX_INSPECT_BYTES: u64 = 64 * 1024 * 1024;
    const PREVIEW_LINES: usize = 30;

    let start = std::time::Instant::now();
    let path = Path::new(path.trim());
    let metadata = std::fs::metadata(path).map_err(|e| format!("stat file: {e}"))?;
    let size = metadata.len();
    if size > MAX_INSPECT_BYTES {
        return Err(format!(
            "file too large: {size} bytes (max {MAX_INSPECT_BYTES} bytes)"
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("read file: {e}"))?;
    let magic = sniff_magic(&bytes);
    let is_text = magic.is_none() && !bytes_look_binary(&bytes);
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let category = folder_category(&ext);
    let file_name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    use sha2::Digest as _;
    let sha256: String = sha2::Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    use std::fmt::Write as _;
    let mut out = format!(
        "Path: {}\nFile name: {file_name}\nExtension: {ext}\nCategory: {}\nMagic: {}\nSize: {size} bytes\nIs text: {is_text}\nSHA-256: {sha256}\n",
        path.display(),
        category.label(),
        magic.unwrap_or("none"),
    );
    if is_text {
        let (text, encoding) = decode_text_best_effort(&bytes);
        let (lines, words, chars) = text_metrics(&text);
        let _ = writeln!(
            out,
            "Encoding: {encoding}\nLines: {lines}\nWords: {words}\nChars: {chars}"
        );
        let preview: Vec<&str> = text.lines().take(PREVIEW_LINES).collect();
        if !preview.is_empty() {
            out.push_str("Preview:\n");
            for line in preview {
                let _ = writeln!(out, "{line}");
            }
        }
    }
    let elapsed_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
    let _ = write!(out, "Duration: {elapsed_ms} ms");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("winc-toolkit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn folder_analyze_counts_files_and_text() {
        let dir = test_dir("folder");
        std::fs::write(dir.join("a.txt"), "hello world\nsecond line").expect("write");
        std::fs::write(dir.join("b.bin"), [1_u8, 2, 3]).expect("write");
        let report = folder_analyze(dir.to_str().expect("path")).expect("analyze");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(report.contains("Files: 2"));
        assert!(report.contains(".txt: 1"));
        assert!(report.contains(".bin: 1"));
        assert!(folder_analyze("not a path").is_err());
    }

    #[test]
    fn image_metadata_parses_gif_bmp_and_png_headers() {
        let dir = test_dir("image");
        let gif = dir.join("a.gif");
        let gif_bytes = b"GIF89a\x20\x00\x10\x00\x80\x00\x00\xff\x00\x00\x00\x00\x00\x3b";
        std::fs::write(&gif, gif_bytes).expect("write");
        let report = image_metadata(gif.to_str().expect("path")).expect("gif");
        assert!(report.contains("Format: GIF"));
        assert!(report.contains("Size: 32x16"));
        assert!(report.contains("Background: #ff0000"), "{report}");

        // JPEG SOF5（0xC5）也携带帧尺寸，与 qraft 的 SOF 集合一致。
        let jpeg = dir.join("a.jpg");
        std::fs::write(
            &jpeg,
            [
                0xFF, 0xD8, 0xFF, 0xC5, 0x00, 0x09, 0x00, 0x00, 0x10, 0x00, 0x20, 0x03, 0x00,
            ],
        )
        .expect("write");
        let report = image_metadata(jpeg.to_str().expect("path")).expect("jpeg");
        assert!(report.contains("Size: 32x16"), "{report}");
        assert!(report.contains("Components: 3"), "{report}");

        let bmp = dir.join("a.bmp");
        let mut bytes = vec![0_u8; 30];
        bytes[..2].copy_from_slice(b"BM");
        bytes[18..22].copy_from_slice(&10_i32.to_le_bytes());
        bytes[22..26].copy_from_slice(&(-20_i32).to_le_bytes());
        bytes[28..30].copy_from_slice(&24_u16.to_le_bytes());
        std::fs::write(&bmp, bytes).expect("write");
        let report = image_metadata(bmp.to_str().expect("path")).expect("bmp");
        assert!(report.contains("Size: 10x20"));

        let png = dir.join("a.png");
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.extend_from_slice(&13_u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&4_u32.to_be_bytes());
        bytes.extend_from_slice(&3_u32.to_be_bytes());
        bytes.extend_from_slice(&[0; 5]);
        bytes.extend_from_slice(&0_u32.to_be_bytes());
        bytes.extend_from_slice(b"IEND");
        std::fs::write(&png, bytes).expect("write");
        let report = image_metadata(png.to_str().expect("path")).expect("png");
        assert!(report.contains("Format: PNG"));
        assert!(report.contains("Size: 4x3"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&[0; 4]);
        out
    }

    fn exif_subifd_fixture() -> Vec<u8> {
        let text = b"2024:01:02 03:04:05\0";
        let sub_ifd = 38_usize;
        let text_at = 56_usize;
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II");
        tiff.extend_from_slice(&42_u16.to_le_bytes());
        tiff.extend_from_slice(&8_u32.to_le_bytes());
        tiff.extend_from_slice(&2_u16.to_le_bytes());
        // Orientation = 6
        tiff.extend_from_slice(&0x0112_u16.to_le_bytes());
        tiff.extend_from_slice(&3_u16.to_le_bytes());
        tiff.extend_from_slice(&1_u32.to_le_bytes());
        tiff.extend_from_slice(&6_u16.to_le_bytes());
        tiff.extend_from_slice(&[0; 2]);
        // ExifSubIFD pointer
        tiff.extend_from_slice(&0x8769_u16.to_le_bytes());
        tiff.extend_from_slice(&4_u16.to_le_bytes());
        tiff.extend_from_slice(&1_u32.to_le_bytes());
        tiff.extend_from_slice(&(sub_ifd as u32).to_le_bytes());
        tiff.extend_from_slice(&0_u32.to_le_bytes());
        // SubIFD: DateTimeOriginal
        tiff.extend_from_slice(&1_u16.to_le_bytes());
        tiff.extend_from_slice(&0x9003_u16.to_le_bytes());
        tiff.extend_from_slice(&2_u16.to_le_bytes());
        tiff.extend_from_slice(&(text.len() as u32).to_le_bytes());
        tiff.extend_from_slice(&(text_at as u32).to_le_bytes());
        tiff.extend_from_slice(&0_u32.to_le_bytes());
        tiff.extend_from_slice(text);
        tiff
    }

    #[test]
    fn image_metadata_decodes_compressed_text_and_exif_subifd() {
        use std::io::Write as _;
        let dir = test_dir("image-text");
        let png = dir.join("text.png");
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.extend(png_chunk(b"IHDR", &{
            let mut data = Vec::new();
            data.extend_from_slice(&2_u32.to_be_bytes());
            data.extend_from_slice(&2_u32.to_be_bytes());
            data.extend_from_slice(&[8, 2, 0, 0, 0]);
            data
        }));
        bytes.extend(png_chunk(b"tEXt", b"Author\0Alice"));
        let mut ztxt = b"Comment\0\0".to_vec();
        let mut encoder =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(b"compressed value").expect("compress");
        ztxt.extend(encoder.finish().expect("finish"));
        bytes.extend(png_chunk(b"zTXt", &ztxt));
        let mut itxt = b"Title\0\0\0en\0\0".to_vec();
        itxt.extend_from_slice("中文标题".as_bytes());
        bytes.extend(png_chunk(b"iTXt", &itxt));
        bytes.extend(png_chunk(b"IEND", &[]));
        std::fs::write(&png, bytes).expect("write");
        let report = image_metadata(png.to_str().expect("path")).expect("png");
        assert!(report.contains("File: text.png"));
        assert!(report.contains("Author=Alice"));
        assert!(report.contains("Comment=compressed value"));
        assert!(report.contains("Title=中文标题"));

        let mut tiff = exif_subifd_fixture();
        let fields = exif_parse(&tiff);
        assert!(
            fields
                .iter()
                .any(|field| field == "Orientation=6 (Rotate 90 CW)")
        );
        assert!(
            fields
                .iter()
                .any(|field| field == "DateTimeOriginal=2024:01:02 03:04:05")
        );
        tiff.clear();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_analyze_reports_categories_and_text_metrics() {
        let dir = test_dir("folder-metrics");
        std::fs::create_dir_all(dir.join("src")).expect("dir");
        std::fs::write(dir.join("src").join("lib.rs"), "fn main() {}\n").expect("write");
        std::fs::write(dir.join("note.md"), "你好世界 hello\n").expect("write");
        std::fs::write(dir.join("pic.png"), b"\x89PNG\r\n\x1a\n").expect("write");
        std::fs::write(dir.join("data.bin"), [0_u8, 1, 2]).expect("write");
        let report = folder_analyze_with(dir.to_str().expect("path"), false, 10).expect("analyze");
        assert!(report.contains("Files: 4"), "{report}");
        assert!(report.contains("Directories: 1"), "{report}");
        assert!(report.contains("Code: 1"), "{report}");
        assert!(report.contains("Document: 1"), "{report}");
        assert!(report.contains("Image: 1"), "{report}");
        assert!(report.contains("Binary: 1"), "{report}");
        assert!(report.contains("Files analyzed: 2"), "{report}");
        assert!(
            report.contains(".rs: 1 files, 1 lines, 3 words"),
            "{report}"
        );
        assert!(
            report.contains(".md: 1 files, 1 lines, 5 words, 10 chars"),
            "{report}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_search_and_file_inspect_work() {
        let dir = test_dir("search");
        std::fs::write(dir.join("a.txt"), "Hello World\nsecond hello\n").expect("write");
        std::fs::write(dir.join("b.rs"), "fn hello() {}\n").expect("write");
        std::fs::create_dir_all(dir.join(".hidden")).expect("dir");
        std::fs::write(dir.join(".hidden").join("h.txt"), "hello hidden").expect("write");
        let report = folder_search(
            dir.to_str().expect("path"),
            "hello",
            false,
            true,
            "txt",
            false,
            100,
        )
        .expect("search");
        assert!(report.contains("a.txt (2 matches):"), "{report}");
        assert!(report.contains("1:0: Hello World"), "{report}");
        assert!(report.contains("2:7: second hello"), "{report}");
        assert!(!report.contains("b.rs"));
        assert!(!report.contains("h.txt"));
        let hidden = folder_search(
            dir.to_str().expect("path"),
            r"hel+o",
            true,
            true,
            "",
            true,
            100,
        )
        .expect("regex");
        assert!(hidden.contains("h.txt"));
        assert!(hidden.contains("b.rs"));
        let inspect = file_inspect(dir.join("a.txt").to_str().expect("path")).expect("inspect");
        assert!(inspect.contains("Category: Document"), "{inspect}");
        assert!(inspect.contains("Magic: none"), "{inspect}");
        assert!(inspect.contains("SHA-256:"), "{inspect}");
        assert!(inspect.contains("Lines: 2"), "{inspect}");
        assert!(inspect.contains("Duration:"), "{inspect}");
        let analysis =
            folder_analyze_with(dir.to_str().expect("path"), false, 10).expect("analyze");
        assert!(analysis.contains("Files: 2"));
        assert!(analysis.contains("Elapsed:"));
        assert!(analysis.contains("Largest files:"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_scan_truncates_at_entry_limit_and_reports_elapsed() {
        let dir = test_dir("folder-truncate");
        for index in 0..6 {
            std::fs::write(dir.join(format!("f{index}.txt")), "hello\n").expect("write");
        }
        let report = folder_analyze_with(dir.to_str().expect("path"), false, 3).expect("analyze");
        assert!(report.contains("Truncated: true"), "{report}");
        assert!(report.contains("Elapsed:"), "{report}");
        assert!(report.contains("Files: 3"), "{report}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_search_finds_every_match_decodes_gbk_and_skips_binary() {
        let dir = test_dir("search-multi");
        std::fs::write(dir.join("multi.txt"), "foo foo foo\n").expect("write");
        // GBK 编码的「你好 hello」
        let mut gbk = vec![0xC4, 0xE3, 0xBA, 0xC3, b' '];
        gbk.extend_from_slice(b"hello\n");
        std::fs::write(dir.join("gbk.txt"), gbk).expect("write");
        std::fs::write(dir.join("bin.txt"), b"foo\0hello").expect("write");
        let report = folder_search(
            dir.to_str().expect("path"),
            "foo",
            false,
            false,
            "",
            false,
            100,
        )
        .expect("search");
        assert!(report.contains("multi.txt (3 matches):"), "{report}");
        assert!(report.contains("1:0: foo foo foo"), "{report}");
        assert!(report.contains("1:4: foo foo foo"), "{report}");
        assert!(report.contains("1:8: foo foo foo"), "{report}");
        assert!(!report.contains("bin.txt"), "{report}");
        let gbk_report = folder_search(
            dir.to_str().expect("path"),
            "hello",
            false,
            false,
            "txt",
            false,
            100,
        )
        .expect("search gbk");
        assert!(gbk_report.contains("gbk.txt (1 matches):"), "{gbk_report}");
        assert!(gbk_report.contains("1:3: 你好 hello"), "{gbk_report}");
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn folder_analyze_can_cancel_and_report_progress() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let dir = test_dir("folder-cancel");
        std::fs::write(dir.join("a.txt"), "hello").expect("write");
        let cancel = AtomicBool::new(true);
        let seen = std::cell::Cell::new(0_u64);
        let progress = |files: u64, _dirs: u64| seen.set(files);
        let report =
            folder_analyze_cancellable(dir.to_str().expect("path"), false, 10, &cancel, &progress)
                .expect("cancelled report");
        assert!(report.contains("Cancelled: true"), "{report}");
        assert_eq!(seen.get(), 0);
        cancel.store(false, Ordering::Relaxed);
        let full =
            folder_analyze_cancellable(dir.to_str().expect("path"), false, 10, &cancel, &progress)
                .expect("full report");
        assert!(!full.contains("Cancelled"), "{full}");
        assert!(full.contains("Files: 1"));
        assert_eq!(seen.get(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn folder_search_can_cancel_and_report_progress() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let dir = test_dir("search-cancel");
        std::fs::write(dir.join("a.txt"), "hello").expect("write");
        let cancel = AtomicBool::new(true);
        let seen = std::cell::Cell::new(0_u64);
        let progress = |scanned: u64, _matches: u64| seen.set(scanned);
        let report = folder_search_cancellable(
            dir.to_str().expect("path"),
            "hello",
            false,
            false,
            "",
            false,
            10,
            &cancel,
            &progress,
        )
        .expect("cancelled search");
        assert!(report.contains("(cancelled)"), "{report}");
        cancel.store(false, Ordering::Relaxed);
        let report = folder_search_cancellable(
            dir.to_str().expect("path"),
            "hello",
            false,
            false,
            "",
            false,
            10,
            &cancel,
            &progress,
        )
        .expect("search");
        assert!(report.contains("a.txt (1 matches):"), "{report}");
        assert!(report.contains("1:0: hello"), "{report}");
        assert_eq!(seen.get(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
