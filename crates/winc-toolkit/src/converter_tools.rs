//! 颜色、IP/子网、JSON/CSV 表格与重复行工具。

use std::net::IpAddr;
use std::str::FromStr;

/// 颜色格式互转：委托 qraft 兼容的颜色模块（输出 HEX/RGB/HSL/HSV/CMYK 与色名）。
///
/// # Errors
///
/// 输入格式无法识别时返回错误。
pub fn color_convert(input: &str) -> Result<String, String> {
    crate::color::color_convert(input)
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

/// JSON ↔ CSV 转换（对齐 qraft 选项：分隔符、表头、类型推断、深层展平、默认 infer=false）。
///
/// # Errors
///
/// JSON/CSV 格式非法时返回错误。
pub fn json_csv_with(
    input: &str,
    to_csv: bool,
    delimiter: &str,
    header: bool,
    infer: bool,
    deep: bool,
) -> Result<String, String> {
    use crate::json_csv::{Delimiter, convert_csv_to_json, convert_json_to_csv};
    let delimiter = if delimiter == "\t" {
        Delimiter::Tab
    } else {
        match delimiter.trim().to_ascii_lowercase().as_str() {
            "" | "," | "comma" => Delimiter::Comma,
            ";" | "semicolon" => Delimiter::Semicolon,
            "\\t" | "tab" => Delimiter::Tab,
            "|" | "pipe" => Delimiter::Pipe,
            other => return Err(format!("unsupported delimiter: {other}")),
        }
    };
    if to_csv {
        convert_json_to_csv(input, delimiter, deep)
    } else {
        convert_csv_to_json(input, delimiter, header, infer)
    }
}

fn duplicate_line_key(line: &str, substring: Option<(usize, usize)>) -> String {
    match substring {
        Some((offset, length)) => line.chars().skip(offset).take(length).collect(),
        None => line.to_owned(),
    }
}

/// 按首次出现顺序统计重复行分组：`(键, 展示文本, 出现次数)`。
fn duplicate_groups(
    input: &str,
    substring: Option<(usize, usize)>,
) -> Vec<(String, String, usize)> {
    if input.is_empty() {
        return Vec::new();
    }
    let mut rows: Vec<(String, String, usize)> = Vec::new();
    for line in input.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let key = duplicate_line_key(line, substring);
        if substring.is_some() && key.is_empty() {
            continue;
        }
        if let Some(row) = rows.iter_mut().find(|(existing, _, _)| *existing == key) {
            row.2 += 1;
        } else {
            let display = if substring.is_some() {
                line.to_owned()
            } else {
                key.clone()
            };
            rows.push((key, display, 1));
        }
    }
    rows
}

/// 重复统计的结构化结果（`值 / 数量`，首次出现顺序，可按需含唯一行）。
#[must_use]
pub fn duplicate_rows(
    input: &str,
    substring: Option<(usize, usize)>,
    include_unique: bool,
) -> Vec<(String, usize)> {
    duplicate_groups(input, substring)
        .into_iter()
        .filter(|(_, _, count)| include_unique || *count > 1)
        .map(|(_, value, count)| (value, count))
        .collect()
}

/// 重复统计汇总：`(总行数, 不重复项数, 重复项计入行数)`，与 qraft 的汇总口径一致。
#[must_use]
pub fn duplicate_stats(input: &str, substring: Option<(usize, usize)>) -> (usize, usize, usize) {
    if input.is_empty() {
        return (0, 0, 0);
    }
    let total = input.split('\n').count();
    let (mut unique, mut duplicates) = (0_usize, 0_usize);
    for (_, _, count) in duplicate_groups(input, substring) {
        if count == 1 {
            unique += 1;
        } else {
            duplicates += count;
        }
    }
    (total, unique, duplicates)
}

/// 重复检测表格（`value\tcount`，首次出现顺序，可选 substring 模式）。
/// 子串模式下 value 为首个匹配行的原始整行文本（对齐 qraft），行模式即整行本身。
#[must_use]
pub fn duplicate_table(
    input: &str,
    substring: Option<(usize, usize)>,
    include_unique: bool,
) -> String {
    duplicate_rows(input, substring, include_unique)
        .into_iter()
        .map(|(value, count)| format!("{value}\t{count}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// 重复行去重（`strategy` 0=keepFirst、1=keepLast、2=removeAll）。
#[must_use]
pub fn duplicate_dedupe(input: &str, substring: Option<(usize, usize)>, strategy: usize) -> String {
    let mut lines: Vec<&str> = input.split('\n').collect();
    let ends_with_newline = input.ends_with('\n');
    if ends_with_newline {
        lines.pop();
    }
    let keys: Vec<String> = lines
        .iter()
        .map(|line| {
            let line = line.strip_suffix('\r').unwrap_or(line);
            duplicate_line_key(line, substring)
        })
        .collect();
    let mut kept: Vec<&str> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let key = &keys[index];
        if substring.is_some() && key.is_empty() {
            kept.push(line);
            continue;
        }
        let positions: Vec<usize> = keys
            .iter()
            .enumerate()
            .filter(|(_, candidate)| *candidate == key)
            .map(|(position, _)| position)
            .collect();
        if positions.len() <= 1 {
            kept.push(line);
            continue;
        }
        let keep = match strategy {
            0 => positions.first() == Some(&index),
            1 => positions.last() == Some(&index),
            _ => false,
        };
        if keep {
            kept.push(line);
        }
    }
    let mut out = kept.join("\n");
    if ends_with_newline {
        out.push('\n');
    }
    out
}

fn json_cell_text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Object(_) | serde_json::Value::Array(_) => {
            serde_json::to_string(value).unwrap_or_default()
        }
        other => other.to_string(),
    }
}

fn escape_markdown_cell(text: &str) -> String {
    text.replace('|', "\\|").replace(['\n', '\r'], " ")
}

fn escape_csv_cell(text: &str, delimiter: char) -> String {
    if text.contains(delimiter) || text.contains('"') || text.contains('\n') || text.contains('\r')
    {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

/// JSON 数组 → 表格结构化数据 `(表头, 数据行)`（对象/混合数组、矩阵、标量数组、深层展平、
/// 首行表头），供文本导出与原生表格预览共用。
///
/// # Errors
///
/// 输入不是合法 JSON 数组或数组中没有可用内容时返回错误。
/// 输入是否为非空二维数组（用于决定「首行作表头」开关是否显示）。
#[must_use]
pub fn json_array_table_is_matrix(input: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(input)
        .ok()
        .and_then(|value| value.as_array().cloned())
        .is_some_and(|array| !array.is_empty() && array.iter().all(serde_json::Value::is_array))
}

/// 用调用方提供的列名生成器构建表格数据（用于本地化默认列名）。
///
/// # Errors
///
/// 输入不是合法 JSON 数组或无法形成表格列时返回错误。
pub fn json_array_table_data_with_label(
    input: &str,
    deep: bool,
    first_row_header: bool,
    column_label: &dyn Fn(usize) -> String,
) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    let value: serde_json::Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
    let array = value
        .as_array()
        .ok_or_else(|| "root must be a JSON array".to_owned())?;
    if array.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let all_arrays = array.iter().all(serde_json::Value::is_array);
    if all_arrays {
        let width = array
            .iter()
            .filter_map(serde_json::Value::as_array)
            .map(Vec::len)
            .max()
            .unwrap_or(0);
        let matrix: Vec<Vec<String>> = array
            .iter()
            .filter_map(serde_json::Value::as_array)
            .map(|row| {
                (0..width)
                    .map(|index| row.get(index).map_or_else(String::new, json_cell_text))
                    .collect()
            })
            .collect();
        if first_row_header && matrix.len() > 1 {
            let headers = matrix[0]
                .iter()
                .enumerate()
                .map(|(index, cell)| {
                    if cell.is_empty() {
                        column_label(index)
                    } else {
                        cell.clone()
                    }
                })
                .collect();
            Ok((headers, matrix[1..].to_vec()))
        } else {
            let headers = (0..width).map(column_label).collect();
            Ok((headers, matrix))
        }
    } else {
        // 对象数组与混合数组：汇总对象键为列；非对象元素归入 value 列。
        let flattened: Vec<Option<serde_json::Value>> = array
            .iter()
            .map(|item| {
                item.is_object()
                    .then(|| crate::json_csv::flatten(item, deep))
            })
            .collect();
        let mut columns: Vec<String> = Vec::new();
        let mut has_scalar = false;
        for flat in &flattened {
            if let Some(object) = flat.as_ref().and_then(serde_json::Value::as_object) {
                for key in object.keys() {
                    if !columns.contains(key) {
                        columns.push(key.clone());
                    }
                }
            } else {
                has_scalar = true;
            }
        }
        if columns.is_empty() && !has_scalar {
            return Err("array must contain non-empty objects".into());
        }
        if has_scalar && !columns.contains(&"value".to_owned()) {
            columns.push("value".to_owned());
        }
        let rows: Vec<Vec<String>> = array
            .iter()
            .zip(&flattened)
            .map(|(item, flat)| {
                columns
                    .iter()
                    .map(|column| match flat {
                        Some(object) => object.get(column).map_or_else(String::new, json_cell_text),
                        None if column == "value" => json_cell_text(item),
                        None => String::new(),
                    })
                    .collect()
            })
            .collect();
        Ok((columns, rows))
    }
}

/// 构建 JSON 数组表格数据（默认列名 `Column N`）。
///
/// # Errors
///
/// 输入不是合法 JSON 数组或无法形成表格列时返回错误。
pub fn json_array_table_data(
    input: &str,
    deep: bool,
    first_row_header: bool,
) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    json_array_table_data_with_label(input, deep, first_row_header, &|index| {
        format!("Column {}", index + 1)
    })
}

/// JSON 数组 → 表格（对齐 qraft：对象/混合数组、矩阵、标量数组、深层展平、首行表头、
/// Markdown/TSV/CSV 输出与转义；不截断导出行）。
///
/// # Errors
///
/// 输入不是合法 JSON 数组时返回错误。
pub fn json_array_table_with_label(
    input: &str,
    format: usize,
    deep: bool,
    first_row_header: bool,
    column_label: &dyn Fn(usize) -> String,
) -> Result<String, String> {
    let (headers, rows) =
        json_array_table_data_with_label(input, deep, first_row_header, column_label)?;
    if headers.is_empty() && rows.is_empty() {
        return Ok(String::new());
    }
    let mut out = String::new();
    match format {
        1 => {
            use std::fmt::Write as _;
            let _ = writeln!(out, "{}", headers.join("\t"));
            for row in &rows {
                let cells: Vec<String> = row
                    .iter()
                    .map(|cell| cell.replace(['\t', '\n', '\r'], " "))
                    .collect();
                let _ = writeln!(out, "{}", cells.join("\t"));
            }
        }
        2 => {
            use std::fmt::Write as _;
            let delimiter = ',';
            let header: Vec<String> = headers
                .iter()
                .map(|header| escape_csv_cell(header, delimiter))
                .collect();
            let _ = writeln!(out, "{}", header.join(&delimiter.to_string()));
            for row in &rows {
                let cells: Vec<String> = row
                    .iter()
                    .map(|cell| escape_csv_cell(cell, delimiter))
                    .collect();
                let _ = writeln!(out, "{}", cells.join(&delimiter.to_string()));
            }
        }
        _ => {
            use std::fmt::Write as _;
            let header: Vec<String> = headers
                .iter()
                .map(|header| escape_markdown_cell(header))
                .collect();
            let _ = writeln!(out, "| {} |", header.join(" | "));
            let _ = writeln!(out, "| {} |", vec!["---"; headers.len()].join(" | "));
            for row in &rows {
                let cells: Vec<String> =
                    row.iter().map(|cell| escape_markdown_cell(cell)).collect();
                let _ = writeln!(out, "| {} |", cells.join(" | "));
            }
        }
    }
    Ok(out.trim_end().to_owned())
}

/// JSON 数组 → 表格（默认列名 `Column N`）。
///
/// # Errors
///
/// 输入不是合法 JSON 数组时返回错误。
pub fn json_array_table_with(
    input: &str,
    format: usize,
    deep: bool,
    first_row_header: bool,
) -> Result<String, String> {
    json_array_table_with_label(input, format, deep, first_row_header, &|index| {
        format!("Column {}", index + 1)
    })
}

fn parse_ipv4_strict(text: &str) -> Option<u32> {
    let parts: Vec<&str> = text.trim().split('.').collect();
    if parts.len() != 4 {
        return None;
    }
    let mut value = 0_u32;
    for part in parts {
        if part.is_empty() || part.len() > 3 || !part.chars().all(|ch| ch.is_ascii_digit()) {
            return None;
        }
        if part.len() > 1 && part.starts_with('0') {
            return None;
        }
        let octet: u32 = part.parse().ok()?;
        if octet > 255 {
            return None;
        }
        value = (value << 8) | octet;
    }
    Some(value)
}

fn format_ipv4(value: u32) -> String {
    format!(
        "{}.{}.{}.{}",
        (value >> 24) & 255,
        (value >> 16) & 255,
        (value >> 8) & 255,
        value & 255
    )
}

fn ipv4_binary(value: u32) -> String {
    format!(
        "{:08b}.{:08b}.{:08b}.{:08b}",
        (value >> 24) & 255,
        (value >> 16) & 255,
        (value >> 8) & 255,
        value & 255
    )
}

fn netmask_to_prefix(mask: u32) -> Option<u8> {
    let wildcard = !mask;
    if wildcard & wildcard.wrapping_add(1) != 0 {
        return None;
    }
    Some(32 - wildcard.count_ones() as u8)
}

fn parse_cidr_input(input: &str) -> Result<(u32, u8), String> {
    let text = input.trim();
    let (ip_text, tail) = if let Some((ip, tail)) = text.split_once('/') {
        (ip, Some(tail))
    } else if let Some((ip, tail)) = text.split_once(' ') {
        (ip, Some(tail.trim()))
    } else {
        (text, None)
    };
    let ip = parse_ipv4_strict(ip_text).ok_or_else(|| "invalid IPv4 address".to_owned())?;
    let prefix = match tail {
        None => 32,
        Some(tail) if tail.contains('.') => {
            let mask = parse_ipv4_strict(tail).ok_or_else(|| "invalid netmask".to_owned())?;
            netmask_to_prefix(mask).ok_or_else(|| "non-contiguous netmask".to_owned())?
        }
        Some(tail) => {
            let prefix: u8 = tail.parse().map_err(|_| "invalid CIDR prefix".to_owned())?;
            if prefix > 32 {
                return Err("IPv4 prefix must be 0..=32".into());
            }
            prefix
        }
    };
    Ok((ip, prefix))
}

fn ipv4_class(value: u32) -> &'static str {
    match value >> 24 {
        0..=127 => "A",
        128..=191 => "B",
        192..=223 => "C",
        224..=239 => "D",
        _ => "E",
    }
}

fn ipv4_scope(value: u32) -> &'static str {
    match value {
        0x0000_0000..=0x00ff_ffff => "this-network",
        0x0a00_0000..=0x0aff_ffff => "private",
        0x6440_0000..=0x647f_ffff => "CGNAT",
        0x7f00_0000..=0x7fff_ffff => "loopback",
        0xa9fe_0000..=0xa9fe_ffff => "link-local",
        0xac10_0000..=0xac1f_ffff => "private",
        0xc000_0000..=0xc000_00ff => "IETF",
        0xc000_0200..=0xc000_02ff => "test-net-1",
        0xc058_6300..=0xc058_63ff => "6to4-relay-anycast",
        0xc0a8_0000..=0xc0a8_ffff => "private",
        0xc612_0000..=0xc613_ffff => "benchmark",
        0xc633_6400..=0xc633_64ff => "test-net-2",
        0xcb00_7100..=0xcb00_71ff => "test-net-3",
        0xe000_0000..=0xefff_ffff => "multicast",
        0xf000_0000..=0xffff_ffff => "reserved",
        _ => "public",
    }
}

/// IPv4 子网完整计算（对齐 qraft：点分掩码输入、/31 /32 语义、类别/范围/二进制、子网拆分预览）。
///
/// # Errors
///
/// 地址、前缀或掩码非法时返回错误。
pub fn ipv4_subnet_full(input: &str, split_prefix: Option<u8>) -> Result<String, String> {
    let (ip, prefix) = parse_cidr_input(input)?;
    let mask = if prefix == 0 {
        0
    } else {
        u32::MAX << (32 - prefix)
    };
    let network = ip & mask;
    let broadcast = network | !mask;
    let total = 1_u64 << (32 - prefix);
    let usable = if prefix >= 31 { total } else { total - 2 };
    let first_host = if prefix >= 31 { network } else { network + 1 };
    let last_host = if prefix >= 31 {
        broadcast
    } else {
        broadcast - 1
    };
    let mut out = format!(
        "IP: {}\nPrefix: /{prefix}\nNetwork: {}/{prefix}\nNetmask: {}\nWildcard: {}\nBroadcast: {}\nFirst host: {}\nLast host: {}\nTotal addresses: {total}\nUsable hosts: {usable}\nHost bits: {}\nClass: {}\nScope: {}\nBinary IP: {}\nBinary mask: {}\n",
        format_ipv4(ip),
        format_ipv4(network),
        format_ipv4(mask),
        format_ipv4(!mask),
        format_ipv4(broadcast),
        format_ipv4(first_host),
        format_ipv4(last_host),
        32 - prefix,
        ipv4_class(ip),
        ipv4_scope(ip),
        ipv4_binary(ip),
        ipv4_binary(mask)
    );
    let split = split_prefix.or_else(|| (prefix < 32).then_some(prefix + 1));
    if let Some(new_prefix) = split {
        if new_prefix <= prefix || new_prefix > 32 {
            return Err(format!(
                "split prefix must be > {prefix} and <= 32, got {new_prefix}"
            ));
        }
        let step = 1_u64 << (32 - new_prefix);
        let count = 1_u64 << (new_prefix - prefix);
        let usable_per = if new_prefix >= 31 { step } else { step - 2 };
        use std::fmt::Write as _;
        let _ = writeln!(
            out,
            "\nSplit /{new_prefix}: {count} subnet(s), {usable_per} usable host(s) each"
        );
        for index in 0..count.min(8) {
            let net = network as u64 + index * step;
            let bcast = net + step - 1;
            let first = if new_prefix >= 31 { net } else { net + 1 };
            let last = if new_prefix >= 31 { bcast } else { bcast - 1 };
            let _ = writeln!(
                out,
                "- {}/{new_prefix}  hosts {} - {}",
                format_ipv4(net as u32),
                format_ipv4(first as u32),
                format_ipv4(last as u32)
            );
        }
    }
    Ok(out.trim_end().to_owned())
}

fn parse_ipv6_strict(text: &str) -> Option<u128> {
    let mut value_text = text.trim();
    if !value_text.contains(':') {
        return None;
    }
    let mut embedded_v4: Option<u32> = None;
    let placeholder;
    if let Some((head, tail)) = value_text.rsplit_once(':')
        && tail.contains('.')
    {
        embedded_v4 = Some(parse_ipv4_strict(tail)?);
        placeholder = format!("{head}:ffff:ffff");
        value_text = &placeholder;
    }
    let double_count = value_text.matches("::").count();
    if double_count > 1 {
        return None;
    }
    let (head, tail) = if double_count == 1 {
        let (left, right) = value_text.split_once("::")?;
        let head: Vec<&str> = if left.is_empty() {
            Vec::new()
        } else {
            left.split(':').collect()
        };
        let tail: Vec<&str> = if right.is_empty() {
            Vec::new()
        } else {
            right.split(':').collect()
        };
        (head, tail)
    } else {
        (value_text.split(':').collect(), Vec::new())
    };
    if head.iter().chain(&tail).any(|group| {
        group.is_empty() || group.len() > 4 || !group.chars().all(|ch| ch.is_ascii_hexdigit())
    }) {
        return None;
    }
    if head.len() + tail.len() > 8 {
        return None;
    }
    if double_count == 0 && head.len() != 8 {
        return None;
    }
    let missing = 8 - head.len() - tail.len();
    let mut groups: Vec<u16> = Vec::with_capacity(8);
    for group in head {
        groups.push(u16::from_str_radix(group, 16).ok()?);
    }
    let target_len = groups.len() + missing;
    groups.resize(target_len, 0);
    for group in tail {
        groups.push(u16::from_str_radix(group, 16).ok()?);
    }
    let mut value = 0_u128;
    for group in groups {
        value = (value << 16) | u128::from(group);
    }
    if let Some(v4) = embedded_v4 {
        value = (value & !0xffff_ffff_u128) | u128::from(v4);
    }
    Some(value)
}

fn ipv6_groups(value: u128) -> [u16; 8] {
    let mut groups = [0_u16; 8];
    for (index, group) in groups.iter_mut().enumerate() {
        let shift = (7 - index) * 16;
        *group = ((value >> shift) & 0xffff) as u16;
    }
    groups
}

fn format_ipv6_compressed(value: u128) -> String {
    let strings: Vec<String> = ipv6_groups(value)
        .iter()
        .map(|group| format!("{group:x}"))
        .collect();
    let mut best_start = None;
    let mut best_len = 0_usize;
    let mut current_start = None;
    let mut current_len = 0_usize;
    for (index, group) in strings.iter().enumerate() {
        if group == "0" {
            if current_start.is_none() {
                current_start = Some(index);
            }
            current_len += 1;
            if current_len > best_len {
                best_len = current_len;
                best_start = current_start;
            }
        } else {
            current_start = None;
            current_len = 0;
        }
    }
    if best_len < 2 {
        return strings.join(":");
    }
    let start = best_start.unwrap_or(0);
    let head = strings[..start].join(":");
    let tail = strings[start + best_len..].join(":");
    format!("{head}::{tail}")
}

fn format_ipv6_full(value: u128) -> String {
    ipv6_groups(value)
        .iter()
        .map(|group| format!("{group:04x}"))
        .collect::<Vec<_>>()
        .join(":")
}

fn ipv6_scope(value: u128) -> &'static str {
    if value == 0 {
        return "unspecified";
    }
    if value == 1 {
        return "loopback";
    }
    if value >> 120 == 0xff {
        return "multicast";
    }
    if value >> 32 == 0xffff {
        return "IPv4-mapped";
    }
    if value >> 118 == 0x3fa {
        return "link-local";
    }
    if value >> 121 == 0x7f {
        return "unique-local";
    }
    if value >> 96 == 0x2001_0db8 {
        return "documentation";
    }
    if value >> 96 == 0x2001_0000 {
        return "Teredo";
    }
    if value >> 112 == 0x2002 {
        return "6to4";
    }
    if value >> 96 == 0x0064_ff9b {
        return "NAT64";
    }
    "global"
}

fn ipv6_ptr(value: u128) -> String {
    let nibbles: Vec<String> = (0..32)
        .map(|index| format!("{:x}", (value >> (index * 4)) & 0xf))
        .collect();
    format!("{}.ip6.arpa", nibbles.join("."))
}

/// IP 解析完整分析（对齐 qraft：IPv4/IPv6 与 CIDR 的全字段、范围/类别/PTR/映射地址）。
///
/// # Errors
///
/// 地址或前缀非法时返回错误。
pub fn ip_parse_full(input: &str) -> Result<String, String> {
    let text = input.trim();
    if text.is_empty() {
        return Err("input is empty".into());
    }
    let (ip_text, prefix_text) = match text.rsplit_once('/') {
        Some((ip, prefix)) => (ip, Some(prefix)),
        None => (text, None),
    };
    let explicit_prefix = match prefix_text {
        None => None,
        Some(prefix) => {
            if prefix.is_empty()
                || prefix.len() > 3
                || !prefix.chars().all(|ch| ch.is_ascii_digit())
            {
                return Err(format!("invalid prefix length: {prefix}"));
            }
            Some(
                prefix
                    .parse::<u8>()
                    .map_err(|_| format!("invalid prefix length: {prefix}"))?,
            )
        }
    };
    if !ip_text.contains(':') {
        let ip =
            parse_ipv4_strict(ip_text).ok_or_else(|| format!("invalid IPv4 address: {ip_text}"))?;
        let prefix = explicit_prefix.unwrap_or(32);
        if prefix > 32 {
            return Err(format!("IPv4 prefix must be 0..=32, got {prefix}"));
        }
        let mask = if prefix == 0 {
            0
        } else {
            u32::MAX << (32 - prefix)
        };
        let network = ip & mask;
        let broadcast = network | !mask;
        let total = 1_u64 << (32 - prefix);
        let (usable, first, last, broadcast_text) = match prefix {
            32 => (1_u64, format_ipv4(ip), format_ipv4(ip), "-".to_owned()),
            31 => (
                2_u64,
                format_ipv4(network),
                format_ipv4(broadcast),
                "-".to_owned(),
            ),
            _ => (
                total - 2,
                format_ipv4(network + 1),
                format_ipv4(broadcast - 1),
                format_ipv4(broadcast),
            ),
        };
        return Ok(format!(
            "Version: 4\nIP: {}\nCIDR: {}/{prefix}\nPrefix: /{prefix}\nNetmask: {}\nWildcard: {}\nNetwork: {}\nBroadcast: {broadcast_text}\nFirst host: {first}\nLast host: {last}\nUsable hosts: {usable}\nTotal addresses: {total}\nInteger: {}\nHex: 0x{:08X}\nBinary: {}\nPTR: {}.{}.{}.{}.in-addr.arpa\nClass: {}\nScope: {}",
            format_ipv4(ip),
            format_ipv4(network),
            format_ipv4(mask),
            format_ipv4(!mask),
            format_ipv4(network),
            ip,
            ip,
            ipv4_binary(ip),
            ip & 255,
            (ip >> 8) & 255,
            (ip >> 16) & 255,
            (ip >> 24) & 255,
            ipv4_class(ip),
            ipv4_scope(ip)
        ));
    }
    let ip =
        parse_ipv6_strict(ip_text).ok_or_else(|| format!("invalid IPv6 address: {ip_text}"))?;
    let prefix = explicit_prefix.unwrap_or(128);
    if prefix > 128 {
        return Err(format!("IPv6 prefix must be 0..=128, got {prefix}"));
    }
    let mask = if prefix == 0 {
        0
    } else {
        u128::MAX << (128 - prefix)
    };
    let network = ip & mask;
    let last = network | !mask;
    let total = if prefix == 0 {
        "340282366920938463463374607431768211456".to_owned()
    } else {
        (1_u128 << (128 - prefix)).to_string()
    };
    let mapped = if ip >> 32 == 0xffff {
        format_ipv4((ip & 0xffff_ffff) as u32)
    } else {
        "-".to_owned()
    };
    Ok(format!(
        "Version: 6\nIP: {}\nFull: {}\nCIDR: {}/{prefix}\nPrefix: /{prefix}\nNetwork: {}\nLast address: {}\nTotal addresses: {total}\nPTR: {}\nMapped IPv4: {mapped}\nScope: {}",
        format_ipv6_compressed(ip),
        format_ipv6_full(ip),
        format_ipv6_compressed(network),
        format_ipv6_compressed(network),
        format_ipv6_compressed(last),
        ipv6_ptr(ip),
        ipv6_scope(ip)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_formats_convert() {
        let red = color_convert("#ff0000").expect("color");
        assert!(red.contains("HEX: #ff0000"));
        assert!(red.contains("RGB: rgb(255, 0, 0)"));
        assert!(red.contains("HSL: hsl(0, 100%, 50%)"));
        assert!(red.contains("HSV: hsv(0, 100%, 100%)"));
        assert!(red.contains("CMYK: cmyk(0%, 100%, 100%, 0%)"));
        assert!(red.contains("Nearest name: red"));
        assert!(red.contains("Exact name: red"));
        assert!(
            color_convert("rgb(0, 128, 255)")
                .expect("rgb")
                .contains("HEX: #0080ff")
        );
        assert!(
            color_convert("hsl(240, 100%, 50%)")
                .expect("hsl")
                .contains("HEX: #0000ff")
        );
        assert!(
            color_convert("rgba(255, 0, 0, 0.5)")
                .expect("rgba")
                .contains("Alpha: 0.5")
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

    #[test]
    fn json_csv_options_and_tables_match_qraft() {
        let csv = json_csv_with(r#"[{"a":{"b":1},"c":"x;y"}]"#, true, ";", true, false, true)
            .expect("csv");
        assert!(csv.contains("a.b;c"));
        assert!(csv.contains("\"x;y\""));
        let json = json_csv_with("a,b\n1,2", false, ",", true, true, false).expect("json");
        assert!(json.contains("\"a\": 1"));
        let json_no_header = json_csv_with("1,2", false, ",", false, false, false).expect("array");
        assert!(json_no_header.contains("\"1\""));
        assert!(
            json_csv_with(r#"[{"a":1,"b":2}]"#, true, "\t", true, false, false)
                .expect("tab")
                .contains('\t')
        );
        assert!(json_csv_with("a,b\n1,2", false, "?", true, false, false).is_err());
        let matrix = json_array_table_with(r#"[["a","b"],[1,2]]"#, 1, false, true).expect("matrix");
        assert!(matrix.contains("a\tb"));
        assert!(matrix.contains("1\t2"));
        let scalar = json_array_table_with(r#"[1,2]"#, 2, false, false).expect("scalar");
        assert!(scalar.contains("value"));
        let objects =
            json_array_table_with(r#"[{"a.b":1,"c":2}]"#, 0, true, false).expect("objects");
        assert!(objects.contains("a.b"));
        assert!(json_array_table_with("{}", 0, false, false).is_err());
        let table = duplicate_table("a\nb\na\nc", None, true);
        assert_eq!(table, "a\t2\nb\t1\nc\t1");
        assert_eq!(duplicate_table("a\nb\na\nc", None, false), "a\t2");
        assert_eq!(duplicate_dedupe("a\nb\na", None, 0), "a\nb");
        assert_eq!(duplicate_dedupe("a\nb\na", None, 1), "b\na");
        assert_eq!(duplicate_dedupe("a\nb\na", None, 2), "b");
        assert_eq!(
            duplicate_table("xa1\nxb1\nxc2", Some((2, 1)), true),
            "xa1\t2\nxc2\t1"
        );
        assert_eq!(duplicate_table("", None, true), "");
        assert_eq!(duplicate_table("", None, false), "");
    }

    #[test]
    fn ip_analysis_matches_qraft_fields() {
        let subnet = ipv4_subnet_full("192.168.1.130/255.255.255.192", Some(28)).expect("subnet");
        assert!(subnet.contains("Network: 192.168.1.128/26"));
        assert!(subnet.contains("Wildcard: 0.0.0.63"));
        assert!(subnet.contains("Class: C"));
        assert!(subnet.contains("Scope: private"));
        assert!(subnet.contains("Split /28: 4 subnet(s)"));
        assert!(subnet.contains("192.168.1.128/28"));
        let p31 = ipv4_subnet_full("10.0.0.0/31", None).expect("31");
        assert!(p31.contains("Usable hosts: 2"));
        let p32 = ipv4_subnet_full("10.0.0.1", None).expect("32");
        assert!(p32.contains("Usable hosts: 1"));
        assert!(ipv4_subnet_full("192.168.1.01", None).is_err());
        let v4 = ip_parse_full("192.168.1.130/26").expect("v4");
        assert!(v4.contains("CIDR: 192.168.1.128/26"));
        assert!(v4.contains("Hex: 0xC0A80182"));
        assert!(v4.contains("PTR: 130.1.168.192.in-addr.arpa"));
        assert!(v4.contains("Scope: private"));
        assert!(v4.contains("Class: C"));
        let v6 = ip_parse_full("2001:db8::/48").expect("v6");
        assert!(v6.contains("IP: 2001:db8::"));
        assert!(v6.contains("Full: 2001:0db8:0000:0000:0000:0000:0000:0000"));
        assert!(v6.contains("CIDR: 2001:db8::/48"));
        assert!(v6.contains("Scope: documentation"));
        let mapped = ip_parse_full("::ffff:192.168.0.1").expect("mapped");
        assert!(mapped.contains("Mapped IPv4: 192.168.0.1"));
        assert!(mapped.contains("IPv4-mapped"));
        assert!(ip_parse_full("192.168.01.1").is_err());
    }

    #[test]
    fn json_array_table_and_ipv4_split_match_qraft_details() {
        let mixed = json_array_table_with(r#"[{"a":1},"x",2]"#, 1, false, false).expect("mixed");
        assert_eq!(mixed.lines().next(), Some("a\tvalue"));
        assert!(mixed.contains("1\t"), "mixed output: {mixed:?}");
        assert!(mixed.contains("\t2"), "mixed output: {mixed:?}");

        let single = json_array_table_with(r#"[["a","b"]]"#, 1, false, true).expect("single row");
        assert_eq!(single.lines().next(), Some("Column 1\tColumn 2"));
        assert!(single.contains("a\tb"), "single row stays data: {single:?}");

        let mut large = String::from("[");
        for index in 0..2005 {
            if index > 0 {
                large.push(',');
            }
            large.push_str(&format!("{{\"i\":{index}}}"));
        }
        large.push(']');
        let table = json_array_table_with(&large, 1, false, false).expect("large");
        assert_eq!(table.lines().count(), 2006, "全部数据行都应导出");
        assert!(
            table
                .lines()
                .last()
                .is_some_and(|line| line.contains("2004"))
        );

        let split = ipv4_subnet_full("192.168.1.0/24", None).expect("default split");
        assert!(
            split.contains("Split /25: 2 subnet(s)"),
            "默认按前缀 +1 展示拆分子网: {split}"
        );
        assert_eq!(duplicate_table("a\nb\na", Some((0, 0)), true), "");
        assert_eq!(
            duplicate_dedupe("a\nb\na", Some((0, 0)), 0),
            "a\nb\na",
            "子串长度为 0 时不存在重复，不改写输入"
        );
    }

    #[test]
    fn table_data_and_duplicate_stats_are_structured() {
        let (headers, rows) =
            json_array_table_data(r#"[{"name":"A","age":2},{"name":"B"}]"#, false, false)
                .expect("data");
        assert_eq!(headers, vec!["name".to_owned(), "age".to_owned()]);
        assert_eq!(
            rows,
            vec![
                vec!["A".to_owned(), "2".to_owned()],
                vec!["B".to_owned(), String::new()]
            ]
        );
        let (headers, rows) = json_array_table_data("[]", false, false).expect("empty");
        assert!(headers.is_empty() && rows.is_empty());

        let rows = duplicate_rows("a\nb\na\nc\nb", None, true);
        assert_eq!(
            rows,
            vec![
                ("a".to_owned(), 2),
                ("b".to_owned(), 2),
                ("c".to_owned(), 1)
            ]
        );
        let (total, unique, duplicates) = duplicate_stats("a\nb\na\nc\nb", None);
        assert_eq!((total, unique, duplicates), (5, 1, 4));
        let rows = duplicate_rows("xa12\nxb12\nxc34", Some((2, 2)), true);
        assert_eq!(rows, vec![("xa12".to_owned(), 2), ("xc34".to_owned(), 1)]);
    }
}
