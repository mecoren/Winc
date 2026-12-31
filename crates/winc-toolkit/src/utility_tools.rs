//! 二维码 SVG 生成与 Cron 表达式解析。

use chrono::{Datelike, FixedOffset, Local, Timelike, Utc};

/// 二维码纠错等级，与 qraft 的 L/M/Q/H 选项一致。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QrEcLevel {
    /// 7% 容错。
    L,
    /// 15% 容错。
    M,
    /// 25% 容错。
    Q,
    /// 30% 容错。
    H,
}

impl QrEcLevel {
    /// 按下拉下标（0..=3）取纠错等级，越界回退到 M。
    #[must_use]
    pub const fn from_index(index: usize) -> Self {
        match index {
            0 => Self::L,
            2 => Self::Q,
            3 => Self::H,
            _ => Self::M,
        }
    }

    const fn to_qrcode(self) -> qrcode::EcLevel {
        match self {
            Self::L => qrcode::EcLevel::L,
            Self::M => qrcode::EcLevel::M,
            Self::Q => qrcode::EcLevel::Q,
            Self::H => qrcode::EcLevel::H,
        }
    }
}

/// 把文本编码为 SVG 二维码（默认 M 级、模块尺寸 8）。
///
/// # Errors
///
/// 文本过长或二维码生成失败时返回错误。
pub fn qrcode_svg(input: &str) -> Result<String, String> {
    qrcode_svg_with(input, QrEcLevel::M, 8)
}

/// 把文本编码为 SVG 二维码，支持纠错等级与模块尺寸（4..=16）。
///
/// # Errors
///
/// 文本过长或二维码生成失败时返回错误。
pub fn qrcode_svg_with(input: &str, ec: QrEcLevel, scale: u32) -> Result<String, String> {
    if input.is_empty() {
        return Err("input is empty".into());
    }
    let scale = scale.clamp(4, 16);
    let code = qrcode::QrCode::with_error_correction_level(input.as_bytes(), ec.to_qrcode())
        .map_err(|e| format!("qr encode: {e}"))?;
    Ok(code
        .render::<qrcode::render::svg::Color>()
        .module_dimensions(scale, scale)
        .quiet_zone(true)
        .build())
}

/// 把文本编码为 PNG 二维码（`size` 最小边长，默认 1024；默认 M 级）。
///
/// # Errors
///
/// 文本过长、尺寸非法或 PNG 编码失败时返回错误。
pub fn qrcode_png(input: &str, size: u32) -> Result<Vec<u8>, String> {
    qrcode_png_with(input, QrEcLevel::M, size)
}

/// 把文本编码为 PNG 二维码，支持纠错等级与目标边长。
///
/// # Errors
///
/// 文本过长、尺寸非法或 PNG 编码失败时返回错误。
pub fn qrcode_png_with(input: &str, ec: QrEcLevel, size: u32) -> Result<Vec<u8>, String> {
    if input.is_empty() {
        return Err("input is empty".into());
    }
    let size = if size == 0 {
        1024
    } else {
        size.clamp(64, 4096)
    };
    let code = qrcode::QrCode::with_error_correction_level(input.as_bytes(), ec.to_qrcode())
        .map_err(|e| format!("qr encode: {e}"))?;
    let image = code
        .render::<image::Luma<u8>>()
        .min_dimensions(size, size)
        .quiet_zone(true)
        .build();
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageLuma8(image)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .map_err(|e| format!("png encode: {e}"))?;
    Ok(bytes.into_inner())
}

/// 从图片文件扫描并解码二维码内容（支持多码换行返回）。
///
/// # Errors
///
/// 图片读取失败或未发现二维码时返回错误。
#[allow(
    clippy::disallowed_methods,
    reason = "只访问本机：图片路径来自本机文件对话框/拖放"
)]
pub fn qrcode_scan(path: &str) -> Result<String, String> {
    let image = image::open(path.trim()).map_err(|e| format!("open image: {e}"))?;
    let luma = image.to_luma8();
    let mut prepared = rqrr::PreparedImage::prepare(luma);
    let grids = prepared.detect_grids();
    let mut texts = Vec::new();
    for grid in grids {
        if let Ok((_meta, content)) = grid.decode() {
            texts.push(content);
        }
    }
    if texts.is_empty() {
        return Err("no QR code found in image".into());
    }
    Ok(texts.join("\n"))
}

fn parse_field(field: &str, min: u32, max: u32) -> Result<Vec<u32>, String> {
    let mut values = Vec::new();
    for part in field.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((range, step)) => (
                range,
                step.parse::<u32>()
                    .map_err(|_| "invalid cron step".to_owned())?,
            ),
            None => (part, 1),
        };
        if step == 0 {
            return Err("cron step must be positive".into());
        }
        let (start, end) = if range == "*" {
            (min, max)
        } else if let Some((start, end)) = range.split_once('-') {
            (
                start
                    .parse::<u32>()
                    .map_err(|_| "invalid cron range".to_owned())?,
                end.parse::<u32>()
                    .map_err(|_| "invalid cron range".to_owned())?,
            )
        } else {
            let value = range
                .parse::<u32>()
                .map_err(|_| format!("invalid cron value: {range}"))?;
            if part.contains('/') {
                (value, max)
            } else {
                (value, value)
            }
        };
        if start < min || end > max || start > end {
            return Err(format!("cron value out of range {min}..={max}"));
        }
        values.extend((start..=end).step_by(step as usize));
    }
    values.sort_unstable();
    values.dedup();
    Ok(values)
}

fn cron_matches(expr: &str, time: chrono::DateTime<Utc>) -> Result<bool, String> {
    let fields: Vec<&str> = expr.split_whitespace().collect();
    if fields.len() != 5 {
        return Err("cron expression must have 5 fields".into());
    }
    let minute = parse_field(fields[0], 0, 59)?;
    let hour = parse_field(fields[1], 0, 23)?;
    let day = parse_field(fields[2], 1, 31)?;
    let month = parse_field(fields[3], 1, 12)?;
    let weekday = parse_field(fields[4], 0, 6)?;
    Ok(minute.contains(&time.minute())
        && hour.contains(&time.hour())
        && day.contains(&time.day())
        && month.contains(&time.month())
        && weekday.contains(&time.weekday().num_days_from_sunday()))
}

/// 解析 Cron 表达式，返回从当前 UTC 时间起的下 `count` 次执行时间。
///
/// # Errors
///
/// 表达式不是合法的 5 段 Cron 时返回错误。
pub fn cron_next(expr: &str, count: usize) -> Result<String, String> {
    // 先做一次字段校验，避免非法表达式在循环中重复报错。
    let _ = cron_matches(expr, Utc::now());
    let mut time = Utc::now()
        .with_second(0)
        .and_then(|t| t.with_nanosecond(0))
        .unwrap_or_else(Utc::now)
        + chrono::Duration::minutes(1);
    let mut out = String::new();
    let mut found = 0;
    // 最多向后寻找两年，足够覆盖 2 月 29 日等稀疏规则。
    for _ in 0..(366 * 24 * 60 * 2) {
        if cron_matches(expr, time)? {
            use std::fmt::Write as _;
            let _ = writeln!(out, "{}", time.format("%Y-%m-%d %H:%M UTC"));
            found += 1;
            if found >= count {
                return Ok(out);
            }
        }
        time += chrono::Duration::minutes(1);
    }
    Err(format!("no matching run found for: {expr}"))
}

fn parse_field_named(
    field: &str,
    min: u32,
    max: u32,
    names: Option<&[&str]>,
    wrap: Option<u32>,
) -> Result<Vec<u32>, String> {
    let field = if field == "?" { "*" } else { field };
    let replace_name = |token: &str| -> Result<u32, String> {
        let lower = token.to_ascii_lowercase();
        if let Some(names) = names
            && let Some(index) = names.iter().position(|name| *name == lower)
        {
            return Ok(min + index as u32);
        }
        token
            .parse::<u32>()
            .map_err(|_| format!("invalid cron value: {token}"))
    };
    let mut values = Vec::new();
    for part in field.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((range, step)) => (
                range,
                step.parse::<u32>()
                    .map_err(|_| "invalid cron step".to_owned())?,
            ),
            None => (part, 1),
        };
        if step == 0 {
            return Err("cron step must be positive".into());
        }
        let (start, end) = if range == "*" {
            (min, max)
        } else if let Some((start, end)) = range.split_once('-') {
            (replace_name(start)?, replace_name(end)?)
        } else {
            let value = replace_name(range)?;
            if part.contains('/') {
                (value, max)
            } else {
                (value, value)
            }
        };
        if start < min || end > max || start > end {
            return Err(format!("cron value out of range {min}..={max}"));
        }
        for value in (start..=end).step_by(step as usize) {
            values.push(match wrap {
                Some(_) => value % max,
                None => value,
            });
        }
    }
    values.sort_unstable();
    values.dedup();
    Ok(values)
}

struct CronSchedule {
    seconds: Vec<u32>,
    minutes: Vec<u32>,
    hours: Vec<u32>,
    days: Vec<u32>,
    months: Vec<u32>,
    weekdays: Vec<u32>,
}

const MONTH_NAMES: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
const DAY_NAMES: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

fn parse_cron_schedule(expr: &str) -> Result<CronSchedule, String> {
    let fields: Vec<&str> = expr.split_whitespace().collect();
    let (seconds, rest) = match fields.len() {
        5 => ("0", &fields[..]),
        6 => (fields[0], &fields[1..]),
        _ => return Err("cron expression must have 5 or 6 fields".into()),
    };
    Ok(CronSchedule {
        seconds: parse_field_named(seconds, 0, 59, None, None)?,
        minutes: parse_field_named(rest[0], 0, 59, None, None)?,
        hours: parse_field_named(rest[1], 0, 23, None, None)?,
        days: parse_field_named(rest[2], 1, 31, None, None)?,
        months: parse_field_named(rest[3], 1, 12, Some(&MONTH_NAMES), None)?,
        weekdays: parse_field_named(rest[4], 0, 7, Some(&DAY_NAMES), Some(7))?,
    })
}

impl CronSchedule {
    fn matches(&self, time: chrono::DateTime<FixedOffset>) -> bool {
        let weekday = time.weekday().num_days_from_sunday();
        self.seconds.contains(&time.second())
            && self.minutes.contains(&time.minute())
            && self.hours.contains(&time.hour())
            && self.days.contains(&time.day())
            && self.months.contains(&time.month())
            && self.weekdays.contains(&weekday)
    }
}

enum CronTz {
    Named(chrono_tz::Tz),
    Local,
}

impl CronTz {
    fn label(&self) -> String {
        match self {
            Self::Named(tz) => tz.name().to_owned(),
            Self::Local => "local".to_owned(),
        }
    }

    fn local_time(&self, utc: chrono::DateTime<Utc>) -> chrono::DateTime<FixedOffset> {
        match self {
            Self::Named(tz) => utc.with_timezone(tz).fixed_offset(),
            Self::Local => {
                let offset = *Local::now().offset();
                utc.with_timezone(&offset).fixed_offset()
            }
        }
    }
}

fn parse_cron_tz(timezone: &str) -> Result<CronTz, String> {
    let name = timezone.trim();
    if name.is_empty() || name.eq_ignore_ascii_case("local") {
        return Ok(CronTz::Local);
    }
    name.parse::<chrono_tz::Tz>()
        .map(CronTz::Named)
        .map_err(|_| format!("unknown timezone: {name}"))
}

fn cron_description(expr: &str) -> String {
    let normalized: Vec<&str> = expr.split_whitespace().collect();
    let fields: &[&str] = if normalized.len() == 6 {
        &normalized[1..]
    } else {
        &normalized[..]
    };
    if fields.len() != 5 {
        return "Invalid cron expression".into();
    }
    let [minute, hour, day, month, weekday] =
        [fields[0], fields[1], fields[2], fields[3], fields[4]];
    match (minute, hour, day, month, weekday) {
        ("*", "*", "*", "*", "*") => "Every minute".into(),
        (m, "*", "*", "*", "*") if m.starts_with("*/") => {
            format!("Every {} minutes", &m[2..])
        }
        ("0", "*", "*", "*", "*") => "Every hour".into(),
        ("0", "0", "*", "*", "*") => "Every day at 00:00".into(),
        ("0", h, "*", "*", "1-5" | "mon-fri") => {
            format!("At {h:0>2}:00, Monday through Friday")
        }
        ("0", "0", "*", "*", "0" | "7" | "sun") => "Every Sunday at 00:00".into(),
        ("0", "0", "1", "*", "*") => "First day of every month at 00:00".into(),
        ("0", "0", "1", "1", "*") => "Every year on January 1 at 00:00".into(),
        (m, h, d, mo, w) => {
            format!("At {h:0>2}:{m:0>2} on day {d} of month {mo}, weekday {w}")
        }
    }
}

/// Cron 解析（对齐 qraft：5/6 段、数量 1..=100、时区、下一次/上一次执行时间、描述）。
///
/// # Errors
///
/// 表达式或时区非法时返回错误。
pub fn cron_schedule(expr: &str, count: usize, timezone: &str) -> Result<String, String> {
    let schedule = parse_cron_schedule(expr)?;
    let tz = parse_cron_tz(timezone)?;
    let count = count.clamp(1, 100);
    let has_seconds = expr.split_whitespace().count() == 6;
    let now = Utc::now();
    let step_seconds: i64 = if has_seconds { 1 } else { 60 };
    let base = if has_seconds {
        now.with_nanosecond(0).unwrap_or(now)
    } else {
        now.with_second(0)
            .and_then(|time| time.with_nanosecond(0))
            .unwrap_or(now)
    };
    let mut next = Vec::new();
    let mut cursor = base + chrono::Duration::seconds(step_seconds);
    let max_steps = if has_seconds {
        366 * 24 * 3600
    } else {
        366 * 24 * 60 * 2
    };
    for _ in 0..max_steps {
        if schedule.matches(tz.local_time(cursor)) {
            next.push(tz.local_time(cursor));
            if next.len() >= count {
                break;
            }
        }
        cursor += chrono::Duration::seconds(step_seconds);
    }
    let mut previous = Vec::new();
    let mut cursor = base - chrono::Duration::seconds(step_seconds);
    for _ in 0..max_steps {
        if schedule.matches(tz.local_time(cursor)) {
            previous.push(tz.local_time(cursor));
            if previous.len() >= count {
                break;
            }
        }
        cursor -= chrono::Duration::seconds(step_seconds);
    }
    let format = if has_seconds {
        "%Y-%m-%d %H:%M:%S"
    } else {
        "%Y-%m-%d %H:%M"
    };
    let mut out = format!(
        "Expression: {}\nDescription: {}\nTimezone: {}",
        expr.trim(),
        cron_description(expr),
        tz.label()
    );
    out.push_str("\nNext:");
    for time in &next {
        use std::fmt::Write as _;
        let _ = write!(out, "\n- {}", time.format(format));
    }
    out.push_str("\nPrevious:");
    for time in &previous {
        use std::fmt::Write as _;
        let _ = write!(out, "\n- {}", time.format(format));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qrcode_supports_error_correction_levels_and_scale() {
        let width = |svg: &str| {
            svg.split("width=\"")
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .unwrap_or_default()
                .to_owned()
        };
        let small = qrcode_svg_with("hello", QrEcLevel::L, 4).expect("small");
        let large = qrcode_svg_with("hello", QrEcLevel::L, 12).expect("large");
        assert_ne!(width(&small), width(&large), "{small} vs {large}");

        // 高纠错级别容量更小：1500 字节在 L 级可编码，在 H 级超限。
        let long = "a".repeat(1500);
        assert!(qrcode_svg_with(&long, QrEcLevel::L, 4).is_ok());
        assert!(qrcode_svg_with(&long, QrEcLevel::H, 4).is_err());

        // PNG 导出沿用纠错等级且可被扫描还原。
        let png = qrcode_png_with("hello ec", QrEcLevel::H, 128).expect("png");
        let dir = std::env::temp_dir().join(format!("winc-qr-ec-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("qr.png");
        std::fs::write(&path, png).expect("write");
        assert_eq!(
            qrcode_scan(path.to_str().expect("path")).expect("scan"),
            "hello ec"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn qrcode_svg_contains_svg_root() {
        let svg = qrcode_svg("hello").expect("qr");
        assert!(svg.contains("<svg"));
        assert!(svg.contains("</svg>"));
        assert!(qrcode_svg("").is_err());
    }

    #[test]
    fn cron_next_returns_matching_minutes() {
        let out = cron_next("*/5 * * * *", 5).expect("cron");
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 5);
        for line in lines {
            let minute: u32 = line[14..16].parse().expect("minute");
            assert_eq!(minute % 5, 0, "{line}");
        }
        assert!(cron_next("bad cron", 1).is_err());
    }

    #[test]
    fn cron_schedule_supports_seconds_timezone_and_previous() {
        let out = cron_schedule("*/5 * * * *", 3, "UTC").expect("cron");
        assert!(out.contains("Description: Every 5 minutes"));
        assert!(out.contains("Timezone: UTC"));
        assert!(out.contains("Next:"));
        assert!(out.contains("Previous:"));
        assert!(out.matches("\n- 20").count() >= 3);
        let with_seconds = cron_schedule("*/10 * * * * *", 2, "Asia/Shanghai").expect("seconds");
        assert!(with_seconds.contains("Timezone: Asia/Shanghai"));
        assert!(
            with_seconds
                .lines()
                .any(|line| line.matches(':').count() >= 2 && line.starts_with("- "))
        );
        let named = cron_schedule("0 9 * * mon-fri", 2, "UTC").expect("named");
        assert!(named.contains("Monday through Friday"));
        let local = cron_schedule("0 0 * * *", 1, "local").expect("local");
        assert!(local.contains("Timezone: local"));
        assert!(cron_schedule("bad", 1, "UTC").is_err());
        assert!(cron_schedule("0 0 * * *", 1, "No/Such").is_err());
    }

    #[test]
    fn cron_seconds_are_strictly_after_and_before_now() {
        use chrono::Timelike as _;
        let now = chrono::Utc::now()
            .with_nanosecond(0)
            .expect("truncate to second");
        let out = cron_schedule("* * * * * *", 1, "UTC").expect("seconds cron");
        let next_line = out
            .lines()
            .skip_while(|line| *line != "Next:")
            .nth(1)
            .expect("next line");
        let next = chrono::NaiveDateTime::parse_from_str(
            next_line.trim_start_matches("- "),
            "%Y-%m-%d %H:%M:%S",
        )
        .expect("parse next");
        let next = chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(next, chrono::Utc);
        assert!(next > now, "next {next} must be > {now}");
        let previous_line = out
            .lines()
            .skip_while(|line| *line != "Previous:")
            .nth(1)
            .expect("previous line");
        let previous = chrono::NaiveDateTime::parse_from_str(
            previous_line.trim_start_matches("- "),
            "%Y-%m-%d %H:%M:%S",
        )
        .expect("parse previous");
        let previous =
            chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(previous, chrono::Utc);
        assert!(previous < now, "previous {previous} must be < {now}");
        assert!(
            cron_schedule("0 0 * * 0", 1, "UTC")
                .expect("sunday")
                .contains("Every Sunday at 00:00")
        );
    }

    #[test]
    fn qrcode_png_roundtrips_through_scan() {
        let png = qrcode_png("hello qr", 256).expect("png");
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        let dir = std::env::temp_dir().join(format!("winc-qr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("qr.png");
        std::fs::write(&path, &png).expect("write");
        let text = qrcode_scan(path.to_str().expect("path")).expect("scan");
        assert_eq!(text, "hello qr");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(qrcode_png("", 0).is_err());
    }
}
