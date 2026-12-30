//! 颜色、IP/子网、JSON/CSV 表格与重复行工具。

use std::net::IpAddr;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rgb {
    r: u8,
    g: u8,
    b: u8,
}

fn hex_byte(text: &str) -> Option<u8> {
    u8::from_str_radix(text, 16).ok()
}

fn parse_color(input: &str) -> Result<Rgb, String> {
    let text = input.trim();
    if let Some(hex) = text.strip_prefix('#') {
        return match hex.len() {
            3 => {
                let digits: Vec<u8> = hex
                    .chars()
                    .map(|ch| ch.to_digit(16).map(|v| (v * 17) as u8))
                    .collect::<Option<_>>()
                    .ok_or_else(|| "invalid hex color".to_owned())?;
                Ok(Rgb {
                    r: digits[0],
                    g: digits[1],
                    b: digits[2],
                })
            }
            6 => {
                let r = hex_byte(&hex[0..2]).ok_or_else(|| "invalid hex color".to_owned())?;
                let g = hex_byte(&hex[2..4]).ok_or_else(|| "invalid hex color".to_owned())?;
                let b = hex_byte(&hex[4..6]).ok_or_else(|| "invalid hex color".to_owned())?;
                Ok(Rgb { r, g, b })
            }
            _ => Err("hex color must have 3 or 6 digits".into()),
        };
    }
    if let Some(inner) = text.strip_prefix("rgb(").and_then(|t| t.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() != 3 {
            return Err("rgb() expects three components".into());
        }
        let parse = |value: &str| {
            value
                .parse::<u8>()
                .map_err(|_| format!("invalid rgb component: {value}"))
        };
        return Ok(Rgb {
            r: parse(parts[0])?,
            g: parse(parts[1])?,
            b: parse(parts[2])?,
        });
    }
    if let Some(inner) = text.strip_prefix("hsl(").and_then(|t| t.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() != 3 {
            return Err("hsl() expects three components".into());
        }
        let h = parts[0]
            .trim_end_matches('°')
            .parse::<f32>()
            .map_err(|_| "invalid hue".to_owned())?
            .rem_euclid(360.0)
            / 360.0;
        let s = parts[1]
            .trim_end_matches('%')
            .parse::<f32>()
            .map_err(|_| "invalid saturation".to_owned())?
            / 100.0;
        let l = parts[2]
            .trim_end_matches('%')
            .parse::<f32>()
            .map_err(|_| "invalid lightness".to_owned())?
            / 100.0;
        let hue = |p: f32, q: f32, mut t: f32| {
            if t < 0.0 {
                t += 1.0;
            }
            if t > 1.0 {
                t -= 1.0;
            }
            if t < 1.0 / 6.0 {
                p + (q - p) * 6.0 * t
            } else if t < 0.5 {
                q
            } else if t < 2.0 / 3.0 {
                p + (q - p) * (2.0 / 3.0 - t) * 6.0
            } else {
                p
            }
        };
        let (r, g, b) = if s == 0.0 {
            (l, l, l)
        } else {
            let q = if l < 0.5 {
                l * (1.0 + s)
            } else {
                l + s - l * s
            };
            let p = 2.0 * l - q;
            (
                hue(p, q, h + 1.0 / 3.0),
                hue(p, q, h),
                hue(p, q, h - 1.0 / 3.0),
            )
        };
        let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        return Ok(Rgb {
            r: to_u8(r),
            g: to_u8(g),
            b: to_u8(b),
        });
    }
    Err("expected #RGB, #RRGGBB, rgb(r,g,b) or hsl(h,s%,l%)".into())
}

/// 颜色格式互转：输出 HEX / RGB / HSL 与亮度。
///
/// # Errors
///
/// 输入格式无法识别时返回错误。
pub fn color_convert(input: &str) -> Result<String, String> {
    let Rgb { r, g, b } = parse_color(input)?;
    let (rf, gf, bf) = (
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
    );
    let max = rf.max(gf.max(bf));
    let min = rf.min(gf.min(bf));
    let l = (max + min) / 2.0;
    let d = max - min;
    let s = if d == 0.0 {
        0.0
    } else {
        d / (1.0 - (2.0 * l - 1.0).abs())
    };
    let h = if d == 0.0 {
        0.0
    } else if max == rf {
        60.0 * ((gf - bf) / d).rem_euclid(6.0)
    } else if max == gf {
        60.0 * ((bf - rf) / d + 2.0)
    } else {
        60.0 * ((rf - gf) / d + 4.0)
    };
    Ok(format!(
        "HEX: #{r:02X}{g:02X}{b:02X}\nRGB: rgb({r}, {g}, {b})\nHSL: hsl({h:.0}, {:.0}%, {:.0}%)",
        s * 100.0,
        l * 100.0
    ))
}

fn parse_v4_cidr(input: &str) -> Result<(u32, u8), String> {
    let text = input.trim();
    let (ip, prefix) = match text.split_once('/') {
        Some((ip, prefix)) => (
            ip,
            prefix
                .parse::<u8>()
                .map_err(|_| "invalid CIDR prefix".to_owned())?,
        ),
        None => (text, 32),
    };
    if prefix > 32 {
        return Err("IPv4 prefix must be 0..=32".into());
    }
    let addr: std::net::Ipv4Addr = ip.parse().map_err(|_| "invalid IPv4 address".to_owned())?;
    Ok((u32::from(addr), prefix))
}

/// IPv4 子网计算：网络地址、掩码、广播地址、可用主机范围。
///
/// # Errors
///
/// 地址或前缀非法时返回错误。
pub fn ipv4_subnet(input: &str) -> Result<String, String> {
    let (addr, prefix) = parse_v4_cidr(input)?;
    let mask = if prefix == 0 {
        0
    } else {
        u32::MAX << (32 - prefix)
    };
    let network = addr & mask;
    let broadcast = network | !mask;
    let total = 1_u64 << (32 - prefix);
    let usable = total.saturating_sub(2);
    let first = if prefix < 31 { network + 1 } else { network };
    let last = if prefix < 31 {
        broadcast - 1
    } else {
        broadcast
    };
    Ok(format!(
        "Network: {}/{} ({})\nNetmask: {}\nBroadcast: {}\nHost range: {} - {}\nUsable hosts: {}",
        std::net::Ipv4Addr::from(network),
        prefix,
        std::net::Ipv4Addr::from(network),
        std::net::Ipv4Addr::from(mask),
        std::net::Ipv4Addr::from(broadcast),
        std::net::Ipv4Addr::from(first),
        std::net::Ipv4Addr::from(last),
        usable
    ))
}

/// IP 地址解析（离线）：类型、私有/回环/多播属性、整数与二进制表示；IPv4/CIDR 附带子网信息。
///
/// # Errors
///
/// 地址语法非法时返回错误。
pub fn ip_parse(input: &str) -> Result<String, String> {
    let text = input.trim();
    if let Ok(ip) = IpAddr::from_str(text) {
        let mut out = format!(
            "Address: {ip}\nVersion: {}\n",
            if ip.is_ipv4() { 4 } else { 6 }
        );
        match ip {
            IpAddr::V4(v4) => {
                let value = u32::from(v4);
                out.push_str(&format!(
                    "Private: {}\nLoopback: {}\nMulticast: {}\nInteger: {value}\nBinary: {:032b}",
                    v4.is_private(),
                    v4.is_loopback(),
                    v4.is_multicast(),
                    value
                ));
            }
            IpAddr::V6(v6) => out.push_str(&format!(
                "Loopback: {}\nMulticast: {}\nSegments: {:?}",
                v6.is_loopback(),
                v6.is_multicast(),
                v6.segments()
            )),
        }
        return Ok(out);
    }
    let (ip, _) = text
        .split_once('/')
        .ok_or_else(|| "invalid IP address".to_owned())?;
    let ip: IpAddr = ip.parse().map_err(|_| "invalid IP address".to_owned())?;
    if ip.is_ipv4() {
        let mut out = ip_parse(&ip.to_string())?;
        out.push('\n');
        out.push_str(&ipv4_subnet(text)?);
        Ok(out)
    } else {
        Err("IPv6 CIDR decomposition is not implemented".into())
    }
}

/// JSON 数组 ↔ CSV 双向转换。
///
/// # Errors
///
/// JSON/CSV 格式非法时返回错误。
pub fn json_csv(input: &str, to_csv: bool) -> Result<String, String> {
    use crate::json_csv::{Delimiter, convert_csv_to_json, convert_json_to_csv};
    if to_csv {
        convert_json_to_csv(input, Delimiter::Comma, false)
    } else {
        convert_csv_to_json(input, Delimiter::Comma, true, true)
    }
}

/// 把 JSON 数组转为 Markdown 表格。
///
/// # Errors
///
/// 输入不是对象数组或 JSON 非法时返回错误。
pub fn json_array_table(input: &str) -> Result<String, String> {
    let value: serde_json::Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
    let array = value
        .as_array()
        .ok_or_else(|| "root must be a JSON array".to_owned())?;
    let mut columns: Vec<String> = Vec::new();
    for item in array {
        if let Some(object) = item.as_object() {
            for key in object.keys() {
                if !columns.contains(key) {
                    columns.push(key.clone());
                }
            }
        }
    }
    if columns.is_empty() {
        return Err("array must contain objects".into());
    }
    let mut out = format!(
        "| {} |\n| {} |\n",
        columns.join(" | "),
        vec!["---"; columns.len()].join(" | ")
    );
    for item in array {
        let row: Vec<String> = columns
            .iter()
            .map(|column| {
                item.get(column)
                    .map_or_else(String::new, |value| match value {
                        serde_json::Value::String(text) => text.clone(),
                        other => other.to_string(),
                    })
            })
            .collect();
        out.push_str(&format!("| {} |\n", row.join(" | ")));
    }
    Ok(out)
}

/// 重复行处理：`dedupe` 为真时去重，否则列出重复行。
#[must_use]
pub fn duplicate_lines(input: &str, dedupe: bool) -> String {
    if dedupe {
        let mut seen = std::collections::HashSet::new();
        input
            .lines()
            .filter(|line| seen.insert(*line))
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        let mut counts = std::collections::BTreeMap::new();
        for line in input.lines() {
            *counts.entry(line).or_insert(0_usize) += 1;
        }
        let mut out = String::new();
        for (line, count) in counts {
            if count > 1 {
                use std::fmt::Write as _;
                let _ = writeln!(out, "{count}x {line}");
            }
        }
        if out.is_empty() {
            out.push_str("no duplicates");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_formats_convert() {
        assert_eq!(
            color_convert("#ff0000").expect("color"),
            "HEX: #FF0000\nRGB: rgb(255, 0, 0)\nHSL: hsl(0, 100%, 50%)"
        );
        assert!(
            color_convert("rgb(0, 128, 255)")
                .expect("rgb")
                .contains("#0080FF")
        );
        assert!(
            color_convert("hsl(240, 100%, 50%)")
                .expect("hsl")
                .contains("#0000FF")
        );
        assert!(color_convert("nope").is_err());
    }

    #[test]
    fn ipv4_subnet_and_ip_parse() {
        let subnet = ipv4_subnet("192.168.1.10/24").expect("subnet");
        assert!(subnet.contains("Network: 192.168.1.0/24"));
        assert!(subnet.contains("Broadcast: 192.168.1.255"));
        assert!(subnet.contains("Usable hosts: 254"));
        let parsed = ip_parse("10.0.0.1").expect("ip");
        assert!(parsed.contains("Private: true"));
        assert!(ip_parse("::1").expect("v6").contains("Loopback: true"));
        assert!(ipv4_subnet("192.168.1.1/33").is_err());
    }

    #[test]
    fn json_csv_and_table_and_duplicates() {
        let csv = json_csv(r#"[{"a":1,"b":"x"}]"#, true).expect("to csv");
        assert!(csv.contains("a,b"));
        let json = json_csv("a,b\n1,x", false).expect("to json");
        assert!(json.contains("\"a\""));
        let table = json_array_table(r#"[{"a":1,"b":"x"},{"a":2}]"#).expect("table");
        assert!(table.contains("| a | b |"));
        assert_eq!(duplicate_lines("a\nb\na", true), "a\nb");
        assert!(duplicate_lines("a\nb\na", false).contains("2x a"));
    }
}
