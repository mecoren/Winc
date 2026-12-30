//! 二维码 SVG 生成与 Cron 表达式解析。

use chrono::{Datelike, Timelike, Utc};

/// 把文本编码为 SVG 二维码。
///
/// # Errors
///
/// 文本过长或二维码生成失败时返回错误。
pub fn qrcode_svg(input: &str) -> Result<String, String> {
    if input.is_empty() {
        return Err("input is empty".into());
    }
    let code = qrcode::QrCode::new(input.as_bytes()).map_err(|e| format!("qr encode: {e}"))?;
    Ok(code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(200, 200)
        .quiet_zone(true)
        .build())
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
