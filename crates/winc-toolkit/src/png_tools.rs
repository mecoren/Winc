//! PNG 压缩：OxiPNG 无损优化与中位切分调色板量化（对齐 qraft 双引擎）。
//!
//! - 无损模式：`OxiPNG` 重压缩/去冗余 chunk，像素不变；
//! - 有损模式：median-cut 生成调色板，可选 Floyd–Steinberg 抖动，输出 Indexed PNG。

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "像素运算的取值范围固定在 0..=255，收窄是有意为之"
)]

use std::collections::HashMap;
use std::path::Path;

/// PNG 输入上限（64 MB），与 qraft 一致。
const MAX_INPUT_BYTES: u64 = 64 * 1024 * 1024;

/// 解码后的 RGBA8 缓冲。
struct RgbaImage {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

fn decode_png_rgba(bytes: &[u8]) -> Result<RgbaImage, String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("PNG 解析失败: {e}"))?;
    let (color_type, _depth) = reader.output_color_type();
    let info = reader.info();
    let (width, height) = (info.width, info.height);
    let channels: usize = match color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => {
            return Err("不支持的 PNG 色彩类型: Indexed".into());
        }
    };
    let capacity = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(channels))
        .ok_or_else(|| "PNG 尺寸溢出".to_owned())?;
    let mut raw = vec![0u8; capacity];
    reader
        .next_frame(&mut raw)
        .map_err(|e| format!("PNG 解码失败: {e}"))?;
    let px_count = (width as usize) * (height as usize);
    let mut pixels = Vec::with_capacity(px_count * 4);
    for i in 0..px_count {
        match channels {
            1 => {
                let g = raw[i];
                pixels.extend_from_slice(&[g, g, g, 255]);
            }
            2 => {
                let g = raw[i * 2];
                let a = raw[i * 2 + 1];
                pixels.extend_from_slice(&[g, g, g, a]);
            }
            3 => pixels.extend_from_slice(&[raw[i * 3], raw[i * 3 + 1], raw[i * 3 + 2], 255]),
            _ => pixels.extend_from_slice(&raw[i * 4..i * 4 + 4]),
        }
    }
    Ok(RgbaImage {
        width,
        height,
        pixels,
    })
}

/// 把 PNG 字节按优化等级交给 `OxiPNG` 无损优化。
fn optimize_lossless(bytes: &[u8], level: usize) -> Result<Vec<u8>, String> {
    let level = u8::try_from(level.clamp(1, 6)).unwrap_or(2);
    oxipng::optimize_from_memory(bytes, &oxipng::Options::from_preset(level))
        .map_err(|e| format!("OxiPNG 优化失败: {e}"))
}

/// 中位切分量化上下文。
struct Quantized {
    palette_rgb: Vec<[u8; 3]>,
    /// 透明保留槽固定为索引 0（`palette_rgb[0]` 为占位）。
    indices: Vec<u8>,
    colors_used: usize,
    has_transparency: bool,
}

/// RGB 中位切分：按计数加权，反复在跨度最长的通道上切分到目标色数。
fn median_cut_palette(hist: &HashMap<[u8; 3], u32>, target_colors: usize) -> Vec<[u8; 3]> {
    struct Bucket {
        colors: Vec<[u8; 3]>,
        counts: Vec<u32>,
    }

    impl Bucket {
        fn channel_range(&self, channel: usize) -> u32 {
            let (mut min, mut max) = (u8::MAX, u8::MIN);
            for color in &self.colors {
                min = min.min(color[channel]);
                max = max.max(color[channel]);
            }
            u32::from(max) - u32::from(min)
        }

        fn average(&self) -> [u8; 3] {
            let (mut r, mut g, mut b, mut total) = (0_u64, 0_u64, 0_u64, 0_u64);
            for (color, count) in self.colors.iter().zip(&self.counts) {
                let count = u64::from(*count);
                r += u64::from(color[0]) * count;
                g += u64::from(color[1]) * count;
                b += u64::from(color[2]) * count;
                total += count;
            }
            if total == 0 {
                return [0, 0, 0];
            }
            [(r / total) as u8, (g / total) as u8, (b / total) as u8]
        }

        fn split(&self) -> Option<(Self, Self)> {
            if self.colors.len() < 2 {
                return None;
            }
            let channel = (0..3)
                .max_by_key(|&channel| self.channel_range(channel))
                .unwrap_or(0);
            let mut order: Vec<usize> = (0..self.colors.len()).collect();
            order.sort_by_key(|&index| self.colors[index][channel]);
            let total: u32 = self.counts.iter().sum();
            let mut acc = 0_u32;
            let mut split_at = order.len() / 2;
            for (position, &index) in order.iter().enumerate() {
                acc += self.counts[index];
                if acc * 2 >= total {
                    split_at = position + 1;
                    break;
                }
            }
            if split_at >= order.len() || split_at == 0 {
                split_at = order.len() / 2;
            }
            let (lo, hi) = order.split_at(split_at);
            let make = |indices: &[usize]| Self {
                colors: indices.iter().map(|&index| self.colors[index]).collect(),
                counts: indices.iter().map(|&index| self.counts[index]).collect(),
            };
            Some((make(lo), make(hi)))
        }
    }

    if hist.is_empty() {
        return Vec::new();
    }
    let initial = Bucket {
        colors: hist.keys().copied().collect(),
        counts: hist.values().copied().collect(),
    };
    let mut buckets = vec![initial];
    while buckets.len() < target_colors {
        let best = buckets
            .iter()
            .enumerate()
            .filter(|(_, bucket)| bucket.colors.len() >= 2)
            .max_by_key(|(_, bucket)| {
                let spread = (0..3)
                    .map(|channel| bucket.channel_range(channel))
                    .max()
                    .unwrap_or(0);
                let count: u32 = bucket.counts.iter().sum();
                u64::from(spread) * u64::from(count)
            });
        let Some((index, _)) = best else { break };
        let bucket = buckets.swap_remove(index);
        if let Some((left, right)) = bucket.split() {
            buckets.push(left);
            buckets.push(right);
        } else {
            buckets.push(bucket);
            break;
        }
    }
    buckets.iter().map(Bucket::average).collect()
}

/// 执行有损量化：完全透明像素映射到透明槽，其余映射到最近调色板色。
fn quantize(image: &RgbaImage, target_colors: usize, dither: bool) -> Quantized {
    let mut hist: HashMap<[u8; 3], u32> = HashMap::new();
    let pixel_count = (image.width as usize) * (image.height as usize);
    let mut has_transparency = false;
    for index in 0..pixel_count {
        let pixel = &image.pixels[index * 4..index * 4 + 4];
        if pixel[3] == 0 {
            has_transparency = true;
            continue;
        }
        *hist.entry([pixel[0], pixel[1], pixel[2]]).or_insert(0) += 1;
    }

    let budget = target_colors
        .saturating_sub(usize::from(has_transparency))
        .max(1);
    let quant_palette = median_cut_palette(&hist, budget);
    let palette_rgb: Vec<[u8; 3]> = if has_transparency {
        std::iter::once([0, 0, 0])
            .chain(quant_palette.iter().copied())
            .collect()
    } else {
        quant_palette
    };

    let nearest = |rgb: [u8; 3]| -> usize {
        let start = usize::from(has_transparency);
        let mut best_index = start.min(palette_rgb.len().saturating_sub(1));
        let mut best_distance = u32::MAX;
        for (index, color) in palette_rgb.iter().enumerate().skip(start) {
            let dr = i32::from(rgb[0]) - i32::from(color[0]);
            let dg = i32::from(rgb[1]) - i32::from(color[1]);
            let db = i32::from(rgb[2]) - i32::from(color[2]);
            let distance = u32::try_from(dr * dr + dg * dg + db * db).unwrap_or(u32::MAX);
            if distance < best_distance {
                best_distance = distance;
                best_index = index;
            }
        }
        best_index
    };

    let mut indices = vec![0u8; pixel_count];
    if dither {
        let (width, height) = (image.width as usize, image.height as usize);
        let mut errors = vec![0_i16; pixel_count.saturating_mul(3)];
        let at = |x: usize, y: usize| y * width + x;
        for y in 0..height {
            for x in 0..width {
                let index = at(x, y);
                let pixel = &image.pixels[index * 4..index * 4 + 4];
                if pixel[3] == 0 {
                    continue;
                }
                let mut wanted = [0_i32; 3];
                for channel in 0..3 {
                    wanted[channel] = (i32::from(pixel[channel])
                        + i32::from(errors[index * 3 + channel]))
                    .clamp(0, 255);
                }
                let chosen = nearest([wanted[0] as u8, wanted[1] as u8, wanted[2] as u8]);
                indices[index] = chosen as u8;
                let palette_color = palette_rgb[chosen];
                let error = [
                    wanted[0] - i32::from(palette_color[0]),
                    wanted[1] - i32::from(palette_color[1]),
                    wanted[2] - i32::from(palette_color[2]),
                ];
                let mut spread = |ex: usize, ey: usize, weight: i32| {
                    if ex < width && ey < height {
                        let base = at(ex, ey) * 3;
                        for (channel, value) in error.iter().enumerate() {
                            errors[base + channel] += ((value * weight) / 16) as i16;
                        }
                    }
                };
                spread(x + 1, y, 7);
                if x > 0 {
                    spread(x - 1, y + 1, 3);
                }
                spread(x, y + 1, 5);
                spread(x + 1, y + 1, 1);
            }
        }
    } else {
        for (index, pixel) in image.pixels.as_chunks::<4>().0.iter().enumerate() {
            if pixel[3] == 0 {
                continue;
            }
            indices[index] = nearest([pixel[0], pixel[1], pixel[2]]) as u8;
        }
    }

    Quantized {
        colors_used: palette_rgb.len(),
        palette_rgb,
        indices,
        has_transparency,
    }
}

/// 把量化结果编码为 Indexed 调色板 PNG（PLTE + 可选 tRNS）。
fn encode_indexed_png(image: &RgbaImage, quantized: &Quantized) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, image.width, image.height);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(png::BitDepth::Eight);
        let palette: Vec<u8> = quantized
            .palette_rgb
            .iter()
            .flat_map(|color| [color[0], color[1], color[2]])
            .collect();
        encoder.set_palette(palette);
        if quantized.has_transparency {
            let trns: Vec<u8> = std::iter::once(0_u8)
                .chain(std::iter::repeat_n(
                    255_u8,
                    quantized.palette_rgb.len().saturating_sub(1),
                ))
                .collect();
            encoder.set_trns(trns);
        }
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("PNG 编码头失败: {e}"))?;
        writer
            .write_image_data(&quantized.indices)
            .map_err(|e| format!("PNG 编码失败: {e}"))?;
        writer.finish().map_err(|e| format!("PNG 收尾失败: {e}"))?;
    }
    Ok(out)
}

/// 压缩 PNG 字节；返回压缩后的字节与实际使用的调色板颜色数（无损模式为 `None`）。
fn compress_bytes(
    bytes: &[u8],
    lossy: bool,
    level: usize,
    colors: usize,
    dither: bool,
) -> Result<(Vec<u8>, Option<usize>), String> {
    if bytes.is_empty() {
        return Err("PNG 输入为空".into());
    }
    if lossy {
        let colors = colors.clamp(2, 255);
        let image = decode_png_rgba(bytes)?;
        let quantized = quantize(&image, colors, dither);
        let encoded = encode_indexed_png(&image, &quantized)?;
        Ok((encoded, Some(quantized.colors_used)))
    } else {
        Ok((optimize_lossless(bytes, level)?, None))
    }
}

/// 返回源文件旁的输出路径：有损 `.q.png`、无损 `.min.png`。
fn output_for(source: &Path, suffix: &str) -> std::path::PathBuf {
    let stem = source
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("image");
    let directory = source.parent().unwrap_or_else(|| Path::new("."));
    directory.join(format!("{stem}{suffix}.png"))
}

/// PNG 压缩（对齐 qraft：OxiPNG 无损等级、median-cut 调色板量化、Floyd–Steinberg 抖动）。
///
/// # Errors
///
/// 文件超限、读取或解码失败、编码或写出失败时返回错误。
#[allow(
    clippy::disallowed_methods,
    reason = "只访问本机：PNG 路径来自工具页用户输入"
)]
pub fn png_compress_with(
    path: &str,
    lossy: bool,
    level: usize,
    colors: usize,
    dither: bool,
) -> Result<String, String> {
    let started = std::time::Instant::now();
    let source = Path::new(path.trim());
    let before = std::fs::metadata(source).map_or(0, |meta| meta.len());
    if before > MAX_INPUT_BYTES {
        return Err("PNG exceeds the 64 MB size limit".into());
    }
    let bytes = std::fs::read(source).map_err(|e| format!("read png: {e}"))?;
    let (output, colors_used) = compress_bytes(&bytes, lossy, level, colors, dither)?;
    let dest = output_for(source, if lossy { ".q" } else { ".min" });
    std::fs::write(&dest, &output).map_err(|e| format!("save png: {e}"))?;
    let after = output.len() as u64;
    let before = before.max(bytes.len() as u64);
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

/// PNG 压缩（兼容旧入口，默认无损等级 2）。
///
/// # Errors
///
/// 同 [`png_compress_with`]。
pub fn png_compress(path: &str) -> Result<String, String> {
    png_compress_with(path, false, 2, 192, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(rgba).unwrap();
            writer.finish().unwrap();
        }
        out
    }

    /// 4x2：左半红、右半半透明绿。
    fn tiny_png_bytes() -> Vec<u8> {
        let (width, height) = (4_u32, 2_u32);
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..height {
            for x in 0..width {
                if x % 2 == 0 {
                    rgba.extend_from_slice(&[200, 10, 10, 255]);
                } else {
                    rgba.extend_from_slice(&[10, 200, 10, 128]);
                }
            }
        }
        encode_rgba_png(width, height, &rgba)
    }

    #[test]
    fn quantize_respects_palette_budget_and_preserves_transparency() {
        let bytes = tiny_png_bytes();
        let image = decode_png_rgba(&bytes).unwrap();
        let quantized = quantize(&image, 2, false);
        assert_eq!(quantized.colors_used, 2);
        assert!(!quantized.has_transparency);

        let mut transparent = vec![0_u8; 4 * 2 * 4];
        for pixel in transparent.chunks_mut(4) {
            pixel.copy_from_slice(&[9, 9, 9, 0]);
        }
        let image = RgbaImage {
            width: 4,
            height: 2,
            pixels: transparent,
        };
        let quantized = quantize(&image, 16, false);
        assert!(quantized.has_transparency);
        assert!(quantized.indices.iter().all(|&index| index == 0));
    }

    #[test]
    fn lossy_output_is_indexed_png_with_limited_palette() {
        let bytes = tiny_png_bytes();
        let (encoded, colors) = compress_bytes(&bytes, true, 2, 16, false).unwrap();
        assert_eq!(colors, Some(2));
        let decoder = png::Decoder::new(std::io::Cursor::new(&encoded[..]));
        let reader = decoder.read_info().unwrap();
        assert_eq!(reader.info().color_type, png::ColorType::Indexed);
    }

    #[test]
    fn lossless_output_does_not_grow_and_keeps_pixels() {
        let bytes = tiny_png_bytes();
        let (optimized, colors) = compress_bytes(&bytes, false, 2, 192, false).unwrap();
        assert!(colors.is_none());
        assert!(optimized.len() <= bytes.len());
        let original = decode_png_rgba(&bytes).unwrap();
        let after = decode_png_rgba(&optimized).unwrap();
        assert_eq!(original.pixels, after.pixels);
    }

    #[test]
    fn rejects_empty_input() {
        assert!(compress_bytes(b"", false, 2, 192, false).is_err());
    }
}
