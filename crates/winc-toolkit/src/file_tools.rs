//! 文件夹分析（只读）与图片容器元数据解析。

use std::collections::BTreeMap;
use std::path::Path;

fn is_text_extension(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "txt"
            | "md"
            | "json"
            | "toml"
            | "yaml"
            | "yml"
            | "rs"
            | "ts"
            | "tsx"
            | "js"
            | "jsx"
            | "py"
            | "go"
            | "java"
            | "c"
            | "h"
            | "cpp"
            | "css"
            | "html"
            | "xml"
            | "csv"
    )
}

fn scan_dir(
    dir: &Path,
    files: &mut u64,
    dirs: &mut u64,
    bytes: &mut u64,
    lines: &mut u64,
    words: &mut u64,
    by_ext: &mut BTreeMap<String, u64>,
) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("read {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let metadata = entry.metadata().map_err(|e| e.to_string())?;
        if metadata.is_dir() {
            *dirs += 1;
            if scan_dir(&path, files, dirs, bytes, lines, words, by_ext).is_err() {
                // 无权限的子目录跳过，继续统计其余内容。
            }
            continue;
        }
        *files += 1;
        *bytes += metadata.len();
        let ext = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("(none)")
            .to_ascii_lowercase();
        *by_ext.entry(ext.clone()).or_insert(0) += 1;
        if is_text_extension(&ext)
            && metadata.len() <= 2 * 1024 * 1024
            && let Ok(text) = std::fs::read_to_string(&path)
        {
            *lines += text.lines().count() as u64;
            *words += text.split_whitespace().count() as u64;
        }
    }
    Ok(())
}

/// 只读分析文件夹：文件/目录数、总大小、扩展名分布与文本行数/词数。
///
/// # Errors
///
/// 根目录无法读取或不是目录时返回错误。
pub fn folder_analyze(path: &str) -> Result<String, String> {
    let root = Path::new(path.trim());
    if !root.is_dir() {
        return Err(format!("not a directory: {}", root.display()));
    }
    let (mut files, mut dirs, mut bytes, mut lines, mut words) = (0, 0, 0, 0, 0);
    let mut by_ext = BTreeMap::new();
    scan_dir(
        root,
        &mut files,
        &mut dirs,
        &mut bytes,
        &mut lines,
        &mut words,
        &mut by_ext,
    )?;
    let mut out = format!(
        "Root: {}\nFiles: {files}\nDirectories: {dirs}\nBytes: {bytes}\nText lines: {lines}\nText words: {words}\nExtensions:\n",
        root.display()
    );
    for (ext, count) in by_ext {
        use std::fmt::Write as _;
        let _ = writeln!(out, "  .{ext}: {count}");
    }
    Ok(out)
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

fn png_info(bytes: &[u8]) -> Option<String> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let mut at = 8;
    let mut chunks = Vec::new();
    let mut width = 0;
    let mut height = 0;
    while at + 8 <= bytes.len() {
        let len = be_u32(bytes, at)? as usize;
        let kind = std::str::from_utf8(bytes.get(at + 4..at + 8)?).ok()?;
        if kind == "IHDR" && at + 16 <= bytes.len() {
            width = be_u32(bytes, at + 8)?;
            height = be_u32(bytes, at + 12)?;
        }
        chunks.push(format!("{kind}({len})"));
        at = at.checked_add(12 + len)?;
        if kind == "IEND" {
            break;
        }
    }
    Some(format!(
        "Format: PNG\nSize: {width}x{height}\nChunks: {}",
        chunks.join(", ")
    ))
}

fn gif_info(bytes: &[u8]) -> Option<String> {
    if !bytes.starts_with(b"GIF87a") && !bytes.starts_with(b"GIF89a") {
        return None;
    }
    let width = le_u16(bytes, 6)?;
    let height = le_u16(bytes, 8)?;
    Some(format!(
        "Format: GIF\nVersion: {}\nSize: {width}x{height}",
        std::str::from_utf8(&bytes[3..6]).ok()?
    ))
}

fn bmp_info(bytes: &[u8]) -> Option<String> {
    if !bytes.starts_with(b"BM") {
        return None;
    }
    let width = le_i32(bytes, 18)?;
    let height = le_i32(bytes, 22)?.abs();
    let bits = le_u16(bytes, 28)?;
    Some(format!(
        "Format: BMP\nSize: {width}x{height}\nBits per pixel: {bits}"
    ))
}

fn jpeg_info(bytes: &[u8]) -> Option<String> {
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut at = 2;
    let mut width = 0;
    let mut height = 0;
    let mut segments = Vec::new();
    let mut exif = false;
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
        if marker == 0xE1 && bytes[at + 4..].starts_with(b"Exif\0\0") {
            exif = true;
        }
        if matches!(marker, 0xC0..=0xC3) && len >= 7 {
            height = u32::from(u16::from_be_bytes([bytes[at + 5], bytes[at + 6]]));
            width = u32::from(u16::from_be_bytes([bytes[at + 7], bytes[at + 8]]));
        }
        at += 2 + len;
    }
    Some(format!(
        "Format: JPEG\nSize: {width}x{height}\nExif: {exif}\nSegments: {}",
        segments.join(", ")
    ))
}

fn webp_info(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 12 || !bytes.starts_with(b"RIFF") || &bytes[8..12] != b"WEBP" {
        return None;
    }
    let kind = std::str::from_utf8(bytes.get(12..16).unwrap_or_default()).unwrap_or("?");
    let mut out = format!("Format: WebP\nChunk: {kind}");
    if kind == "VP8X" && bytes.len() >= 30 {
        let width = 1 + u32::from_le_bytes([bytes[24], bytes[25], bytes[26], 0]);
        let height = 1 + u32::from_le_bytes([bytes[27], bytes[28], bytes[29], 0]);
        out.push_str(&format!("\nSize: {width}x{height}"));
    }
    Some(out)
}

/// 解析图片容器元数据（PNG chunk / GIF / BMP / JPEG 段 / WebP 头）。
///
/// # Errors
///
/// 文件无法读取或格式无法识别时返回错误。
pub fn image_metadata(path: &str) -> Result<String, String> {
    let bytes = std::fs::read(path.trim()).map_err(|e| format!("read image: {e}"))?;
    png_info(&bytes)
        .or_else(|| gif_info(&bytes))
        .or_else(|| bmp_info(&bytes))
        .or_else(|| jpeg_info(&bytes))
        .or_else(|| webp_info(&bytes))
        .ok_or_else(|| "unsupported image format".to_owned())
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
        assert!(report.contains("Text lines: 2"));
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
}
