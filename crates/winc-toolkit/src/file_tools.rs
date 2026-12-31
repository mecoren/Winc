//! 文件夹分析（只读）与图片容器元数据解析。

use std::collections::BTreeMap;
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
    Some(format!(
        "Format: GIF\nVersion: {}\nSize: {width}x{height}\nFrames: {frames}\nAnimated: {}\nTransparency: {transparent}\nGlobal colors: {}",
        std::str::from_utf8(&bytes[3..6]).ok()?,
        frames > 1,
        if gct_size > 0 {
            gct_size.to_string()
        } else {
            "-".into()
        }
    ))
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
        if matches!(marker, 0xC0..=0xC3) && len >= 9 && at + 10 <= bytes.len() {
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

fn folder_scan_walk(
    dir: &Path,
    include_hidden: bool,
    files: &mut u64,
    dirs: &mut u64,
    bytes: &mut u64,
    by_ext: &mut BTreeMap<String, (u64, u64)>,
    largest: &mut Vec<(u64, String)>,
) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("read {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if !include_hidden && is_hidden_name(&name) {
            continue;
        }
        let metadata = entry.metadata().map_err(|e| e.to_string())?;
        if metadata.is_dir() {
            *dirs += 1;
            let _ = folder_scan_walk(&path, include_hidden, files, dirs, bytes, by_ext, largest);
            continue;
        }
        *files += 1;
        *bytes += metadata.len();
        let ext = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("(none)")
            .to_ascii_lowercase();
        let entry = by_ext.entry(ext).or_insert((0, 0));
        entry.0 += 1;
        entry.1 += metadata.len();
        largest.push((metadata.len(), path.display().to_string()));
    }
    Ok(())
}

/// 只读分析文件夹（可选包含隐藏文件；扩展名数量与字节统计）。
///
/// # Errors
///
/// 根目录无法读取或不是目录时返回错误。
pub fn folder_analyze_with(
    root: &str,
    include_hidden: bool,
    max_entries: usize,
) -> Result<String, String> {
    let root = Path::new(root.trim());
    if !root.is_dir() {
        return Err(format!("not a directory: {}", root.display()));
    }
    let (mut files, mut dirs, mut bytes) = (0_u64, 0_u64, 0_u64);
    let mut by_ext: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let mut largest: Vec<(u64, String)> = Vec::new();
    let entries = std::fs::read_dir(root).map_err(|e| format!("read {}: {e}", root.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if !include_hidden && is_hidden_name(&name) {
            continue;
        }
        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        if metadata.is_dir() {
            dirs += 1;
            let mut sub_files = 0;
            let mut sub_dirs = 0;
            let mut sub_bytes = 0;
            let _ = folder_scan_walk(
                &path,
                include_hidden,
                &mut sub_files,
                &mut sub_dirs,
                &mut sub_bytes,
                &mut by_ext,
                &mut largest,
            );
            files += sub_files;
            dirs += sub_dirs;
            bytes += sub_bytes;
        } else {
            files += 1;
            bytes += metadata.len();
            let ext = path
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or("(none)")
                .to_ascii_lowercase();
            let entry = by_ext.entry(ext).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += metadata.len();
            largest.push((metadata.len(), path.display().to_string()));
        }
    }
    // per-extension bytes 统计（轻量近似：按扩展名重新遍历已收集信息无法得到大小，改为汇总 largest 不足；
    // 这里仅给出数量与原文件统计，保持输出兼容）。
    let limit = if max_entries == 0 {
        usize::MAX
    } else {
        max_entries
    };
    largest.sort_by_key(|item| std::cmp::Reverse(item.0));
    largest.truncate(limit.min(10));
    let mut out = format!(
        "Root: {}\nFiles: {files}\nDirectories: {dirs}\nBytes: {bytes}\nExtensions:\n",
        root.display()
    );
    for (ext, (count, ext_bytes)) in by_ext {
        use std::fmt::Write as _;
        let _ = writeln!(out, "  .{ext}: {count} ({ext_bytes} bytes)");
    }
    if !largest.is_empty() {
        out.push_str("Largest files:\n");
        for (size, path) in largest {
            use std::fmt::Write as _;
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

#[allow(clippy::too_many_arguments)]
fn search_walk(
    dir: &Path,
    matcher: &regex::Regex,
    extensions: &[String],
    include_hidden: bool,
    limit: usize,
    matches: &mut Vec<String>,
    truncated: &mut bool,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if !include_hidden && is_hidden_name(&name) {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if metadata.is_dir() {
            if matches.len() < limit {
                search_walk(
                    &path,
                    matcher,
                    extensions,
                    include_hidden,
                    limit,
                    matches,
                    truncated,
                );
            }
            continue;
        }
        if !extensions.is_empty() {
            let ext = path
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !extensions.iter().any(|wanted| wanted == &ext) {
                continue;
            }
        }
        if metadata.len() > 2 * 1024 * 1024 {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        for (line_index, line) in text.lines().enumerate() {
            if let Some(found) = matcher.find(line) {
                if matches.len() >= limit {
                    *truncated = true;
                    return;
                }
                let column = line[..found.start()].chars().count() + 1;
                let preview: String = line.chars().take(200).collect();
                matches.push(format!(
                    "{}:{}:{}: {preview}",
                    path.display(),
                    line_index + 1,
                    column
                ));
                if matches.len() >= limit {
                    *truncated = true;
                    return;
                }
            }
        }
    }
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
        200
    } else {
        limit.clamp(1, 1000)
    };
    let mut matches = Vec::new();
    let mut truncated = false;
    search_walk(
        root,
        &matcher,
        &extensions,
        include_hidden,
        limit,
        &mut matches,
        &mut truncated,
    );
    let mut out = format!(
        "Root: {}\nPattern: {pattern}\nMatches: {}{}\n",
        root.display(),
        matches.len(),
        if truncated { " (limit reached)" } else { "" }
    );
    for entry in matches {
        use std::fmt::Write as _;
        let _ = writeln!(out, "{entry}");
    }
    Ok(out)
}

/// 单文件检查（魔数分类、编码、行/词/字符、SHA-256、预览）。
///
/// # Errors
///
/// 文件无法读取时返回错误。
#[allow(
    clippy::disallowed_methods,
    reason = "只访问本机：文件路径来自本机文件对话框/拖放"
)]
pub fn file_inspect(path: &str) -> Result<String, String> {
    let path = Path::new(path.trim());
    let metadata = std::fs::metadata(path).map_err(|e| format!("stat file: {e}"))?;
    let bytes = std::fs::read(path).map_err(|e| format!("read file: {e}"))?;
    let category = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "PNG image"
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        "JPEG image"
    } else if bytes.starts_with(b"GIF8") {
        "GIF image"
    } else if bytes.starts_with(b"%PDF-") {
        "PDF document"
    } else if bytes.starts_with(b"PK\x03\x04") {
        "ZIP archive / Office"
    } else if bytes.starts_with(b"\x7fELF") {
        "ELF binary"
    } else if bytes.starts_with(b"MZ") {
        "PE/Windows binary"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "WebP image"
    } else if bytes.iter().take(4096).all(|byte| {
        *byte == 0 || *byte >= 0x20 || *byte == b'\n' || *byte == b'\r' || *byte == b'\t'
    }) {
        "Text"
    } else {
        "Binary"
    };
    use sha2::Digest as _;
    let sha256: String = sha2::Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let mut out = format!(
        "Path: {}\nSize: {} bytes\nCategory: {category}\nSHA-256: {sha256}\n",
        path.display(),
        metadata.len()
    );
    if category == "Text" || category == "Binary" {
        let text = String::from_utf8_lossy(&bytes);
        let lines = text.lines().count();
        let words = text.split_whitespace().count();
        let chars = text.chars().count();
        use std::fmt::Write as _;
        let _ = writeln!(
            out,
            "Encoding: {}\nLines: {lines}\nWords: {words}\nChars: {chars}\nPreview:",
            if std::str::from_utf8(&bytes).is_ok() {
                "UTF-8"
            } else {
                "lossy UTF-8"
            }
        );
        if category == "Text" {
            for line in text.lines().take(40) {
                let _ = writeln!(out, "{line}");
            }
        } else {
            let hex: String = bytes
                .iter()
                .take(64)
                .map(|byte| format!("{byte:02x}"))
                .collect::<Vec<_>>()
                .join(" ");
            let _ = writeln!(out, "{hex}");
        }
    }
    Ok(out.trim_end().to_owned())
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
        std::fs::write(&gif, b"GIF89a\x20\x00\x10\x00").expect("write");
        let report = image_metadata(gif.to_str().expect("path")).expect("gif");
        assert!(report.contains("Format: GIF"));
        assert!(report.contains("Size: 32x16"));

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
        assert!(report.contains("a.txt:1:1: Hello World"));
        assert!(report.contains("a.txt:2:8: second hello"));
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
        assert!(inspect.contains("Category: Text"));
        assert!(inspect.contains("SHA-256:"));
        assert!(inspect.contains("Lines: 2"));
        let analysis =
            folder_analyze_with(dir.to_str().expect("path"), false, 10).expect("analyze");
        assert!(analysis.contains("Files: 2"));
        assert!(analysis.contains("Largest files:"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
