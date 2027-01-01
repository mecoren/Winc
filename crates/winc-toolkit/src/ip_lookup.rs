//! IP 归属地查询（仅 `ip-api.com` HTTP 白名单，需用户显式触发）。
//!
//! 校验口径与 qraft 一致：只允许 IP 字符集、长度不超过 45，输入中的 CIDR 前缀会先剥离；
//! 空输入查询本机公网 IP。网络失败或超时返回可展示错误，不影响离线 IP 解析。

use std::io::{Read as _, Write as _};
use std::net::{TcpStream, ToSocketAddrs as _};
use std::time::Duration;

/// 固定查询端点，只允许 `ip-api.com`，避免任意 URL 注入。
const API_BASE_URL: &str = "http://ip-api.com/json/";
const API_FIELDS: &str = "status,message,country,countryCode,region,regionName,city,zip,lat,lon,timezone,offset,isp,org,as,mobile,proxy,hosting,query";
const MAX_IP_LENGTH: usize = 45;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const IO_TIMEOUT: Duration = Duration::from_secs(5);

/// 校验并归一化查询目标；空输入返回 `None`（查询本机公网 IP）。
///
/// # Errors
///
/// IP 超长或包含允许字符集之外的字符时返回错误。
pub fn validate_lookup_ip(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    // 与 qraft 的 extractLookupIp 一致：剥离 CIDR 前缀。
    let ip = trimmed.split('/').next().unwrap_or("").trim();
    if ip.is_empty() {
        return Ok(None);
    }
    if ip.len() > MAX_IP_LENGTH
        || !ip
            .chars()
            .all(|ch| ch.is_ascii_hexdigit() || ch == '.' || ch == ':')
    {
        return Err("invalid IP for lookup".into());
    }
    Ok(Some(ip.to_owned()))
}

/// 构造查询 URL（供测试与请求复用）。
#[must_use]
pub fn lookup_url(ip: Option<&str>) -> String {
    format!(
        "{API_BASE_URL}{}?fields={API_FIELDS}",
        ip.unwrap_or_default()
    )
}

fn json_text(value: &serde_json::Value, key: &str) -> String {
    match value.get(key) {
        Some(serde_json::Value::String(text)) => text.clone(),
        Some(serde_json::Value::Number(number)) => number.to_string(),
        Some(serde_json::Value::Bool(flag)) => flag.to_string(),
        _ => "-".to_owned(),
    }
}

fn json_opt(value: &serde_json::Value, key: &str) -> Option<String> {
    match value.get(key) {
        Some(serde_json::Value::String(text)) if !text.is_empty() => Some(text.clone()),
        Some(serde_json::Value::Number(number)) => Some(number.to_string()),
        _ => None,
    }
}

/// 解析 `as` 字段（如 `"AS15169 Google LLC"`）为 (ASN 数字, 组织名)。
#[must_use]
pub fn parse_asn(raw: &str) -> (Option<u32>, Option<String>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (None, None);
    }
    let body = trimmed.strip_prefix("AS").unwrap_or(trimmed);
    let split = body.find(' ');
    let num_part = split.map_or(body, |idx| &body[..idx]);
    let number = num_part.parse::<u32>().ok();
    let org = match (split, number) {
        (Some(idx), Some(_)) => {
            let rest = body[idx..].trim();
            (!rest.is_empty()).then(|| rest.to_owned())
        }
        _ => None,
    };
    (
        number,
        org.or_else(|| number.is_none().then(|| trimmed.to_owned())),
    )
}

#[must_use]
/// 把偏移秒数格式化为 `+08:00` / `-05:00`。
pub fn format_utc_offset(seconds: i32) -> String {
    let total = i32::abs(seconds);
    let sign = if seconds < 0 { '-' } else { '+' };
    format!("{sign}{:02}:{:02}", total / 3600, (total % 3600) / 60)
}

fn tz_abbreviation(tz: &str) -> Option<String> {
    let parsed: chrono_tz::Tz = tz.parse().ok()?;
    let abbr = chrono::Utc::now()
        .with_timezone(&parsed)
        .format("%Z")
        .to_string();
    (!abbr.is_empty() && !abbr.starts_with('+') && !abbr.starts_with('-')).then_some(abbr)
}

fn zone_offset_seconds(zone: chrono_tz::Tz) -> i32 {
    use chrono::Offset as _;
    chrono::Utc::now()
        .with_timezone(&zone)
        .offset()
        .fix()
        .local_minus_utc()
}

/// 由 `mobile`/`proxy`/`hosting` 标记推导网络类型（qraft 同口径）。
#[must_use]
pub fn derive_network_type(mobile: bool, proxy: bool, hosting: bool) -> &'static str {
    if mobile {
        "(MOB) - Mobile ISP"
    } else if hosting {
        "(DCH) - Data Center/Web Hosting/Transit"
    } else if proxy {
        "(PROXY) - Proxy/VPN Exit Node"
    } else {
        "(ISP) - Fixed Line ISP"
    }
}

/// 把 `ip-api.com` JSON 响应映射为可读文本（含 qraft 派生的 ASN、网络类型与时区展示）。
///
/// # Errors
///
/// 响应不是 JSON 对象或 `status != success` 时返回错误。
pub fn parse_lookup_response(body: &str) -> Result<String, String> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("invalid lookup response: {e}"))?;
    let status = value
        .get("status")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    if status != "success" {
        let message = value
            .get("message")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("lookup failed");
        return Err(format!("IP lookup failed: {message}"));
    }
    let country = json_text(&value, "country");
    let country_code = json_text(&value, "countryCode");
    let region = json_text(&value, "regionName");
    let city = json_text(&value, "city");
    let zip = json_text(&value, "zip");
    let latitude = json_text(&value, "lat");
    let longitude = json_text(&value, "lon");
    let isp = json_text(&value, "isp");
    let org = json_text(&value, "org");
    let asn = json_text(&value, "as");
    let mobile = value
        .get("mobile")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let proxy = value
        .get("proxy")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let hosting = value
        .get("hosting")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let query = json_text(&value, "query");
    let timezone_raw = json_opt(&value, "timezone");
    let offset = value
        .get("offset")
        .and_then(serde_json::Value::as_i64)
        .and_then(|value| i32::try_from(value).ok());
    let timezone_display = timezone_raw.as_deref().and_then(|tz| {
        let offset = offset.or_else(|| tz.parse::<chrono_tz::Tz>().ok().map(zone_offset_seconds));
        offset.map(|seconds| {
            tz_abbreviation(tz).map_or_else(
                || format_utc_offset(seconds),
                |abbr| format!("{} ({abbr})", format_utc_offset(seconds)),
            )
        })
    });
    let timezone = timezone_display
        .or(timezone_raw)
        .unwrap_or_else(|| "-".to_owned());
    let org_isp = json_opt(&value, "org").or_else(|| json_opt(&value, "isp"));
    let (asn_number, asn_org) = parse_asn(&asn);
    let network_type = derive_network_type(mobile, proxy, hosting);
    Ok(format!(
        "Query: {query}\nCountry: {country} ({country_code})\nRegion: {region}\nCity: {city}\nZIP: {zip}\nCoordinates: {latitude}, {longitude}\nTimezone: {timezone}\nISP: {isp}\nOrganization: {org}\nOrganization/ISP: {}\nASN: {asn}\nASN Number: {}\nASN Organization: {}\nNetwork type: {network_type}\nMobile: {mobile}\nProxy: {proxy}\nHosting: {hosting}",
        org_isp.as_deref().unwrap_or("-"),
        asn_number.map_or_else(|| "-".to_owned(), |number| number.to_string()),
        asn_org.as_deref().unwrap_or("-"),
    ))
}

fn decode_chunked(body: &str) -> Result<String, String> {
    let mut rest = body.as_bytes();
    let mut out = Vec::new();
    loop {
        let line_end = rest
            .windows(2)
            .position(|window| window == b"\r\n")
            .ok_or_else(|| "chunked response malformed".to_owned())?;
        let line = std::str::from_utf8(&rest[..line_end])
            .map_err(|_| "chunked response malformed".to_owned())?;
        let size_text = line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_text, 16)
            .map_err(|_| "chunked response malformed".to_owned())?;
        rest = &rest[line_end + 2..];
        if size == 0 {
            break;
        }
        if rest.len() < size + 2 {
            return Err("chunked response truncated".into());
        }
        out.extend_from_slice(&rest[..size]);
        rest = &rest[size + 2..];
    }
    String::from_utf8(out).map_err(|_| "chunked response is not UTF-8".into())
}

fn http_get(url: &str) -> Result<String, String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| "only http lookup endpoint is allowed".to_owned())?;
    let (host_port, path) = rest
        .split_once('/')
        .map_or((rest, "/".to_owned()), |(host, path)| {
            (host, format!("/{path}"))
        });
    let host = host_port.split(':').next().unwrap_or(host_port);
    let address = (host, 80_u16)
        .to_socket_addrs()
        .map_err(|e| format!("IP lookup DNS failed: {e}"))?
        .next()
        .ok_or_else(|| "IP lookup DNS returned no address".to_owned())?;
    let mut stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)
        .map_err(|e| format!("IP lookup request failed: {e}(请检查网络连接后重试)"))?;
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {host_port}\r\nUser-Agent: winc-toolkit\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    )
    .map_err(|e| format!("IP lookup request failed: {e}"))?;
    let mut response = String::new();
    stream
        .read_to_string(&mut response)
        .map_err(|e| format!("IP lookup response failed: {e}"))?;
    let (head, body) = response
        .split_once("\r\n\r\n")
        .ok_or_else(|| "IP lookup response malformed".to_owned())?;
    let status_line = head.lines().next().unwrap_or("");
    if !status_line.contains(" 200 ") {
        return Err(format!("IP lookup HTTP error: {status_line}"));
    }
    let chunked = head.lines().any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
    });
    if chunked {
        decode_chunked(body)
    } else {
        Ok(body.to_owned())
    }
}

/// 查询 IP 归属地（阻塞网络调用，超时约 3s 连接 / 5s 读取）。
///
/// # Errors
///
/// IP 非法、网络失败、超时或响应解析失败时返回错误。
pub fn lookup(input: &str) -> Result<String, String> {
    let ip = validate_lookup_ip(input)?;
    let body = http_get(&lookup_url(ip.as_deref()))?;
    parse_lookup_response(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_and_builds_lookup_targets() {
        assert_eq!(validate_lookup_ip("").expect("empty"), None);
        assert_eq!(
            validate_lookup_ip("8.8.8.8/24").expect("cidr"),
            Some("8.8.8.8".to_owned())
        );
        assert_eq!(
            validate_lookup_ip("  2001:db8::1 ").expect("ipv6"),
            Some("2001:db8::1".to_owned())
        );
        assert!(validate_lookup_ip("8.8.8.8;drop").is_err());
        assert!(validate_lookup_ip("a b").is_err());
        assert!(validate_lookup_ip(&"1".repeat(46)).is_err());
        let url = lookup_url(Some("8.8.8.8"));
        assert!(url.starts_with("http://ip-api.com/json/8.8.8.8?fields="));
        assert!(lookup_url(None).starts_with("http://ip-api.com/json/?fields="));
    }

    #[test]
    fn parses_lookup_success_and_failure_responses() {
        let success = r#"{"status":"success","country":"United States","countryCode":"US","regionName":"Virginia","city":"Ashburn","zip":"20149","lat":39.03,"lon":-77.5,"timezone":"America/New_York","offset":-18000,"isp":"Google LLC","org":"Google Public DNS","as":"AS15169 Google LLC","mobile":false,"proxy":false,"hosting":true,"query":"8.8.8.8"}"#;
        let parsed = parse_lookup_response(success).expect("success");
        assert!(parsed.contains("Query: 8.8.8.8"));
        assert!(parsed.contains("Country: United States (US)"));
        assert!(parsed.contains("Region: Virginia"));
        assert!(parsed.contains("ISP: Google LLC"));
        assert!(parsed.contains("ASN: AS15169 Google LLC"));
        assert!(parsed.contains("ASN Number: 15169"));
        assert!(parsed.contains("ASN Organization: Google LLC"));
        assert!(parsed.contains("Organization/ISP: Google Public DNS"));
        assert!(parsed.contains("Network type: (DCH)"));
        assert!(parsed.contains("Timezone: -05:00"), "{parsed}");
        assert!(parsed.contains("Hosting: true"));
        let fallback = r#"{"status":"success","isp":"Only ISP","org":"","query":"1.1.1.1"}"#;
        assert!(
            parse_lookup_response(fallback)
                .expect("fallback")
                .contains("Organization/ISP: Only ISP")
        );
        let failure = r#"{"status":"fail","message":"private range"}"#;
        let error = parse_lookup_response(failure).expect_err("failure");
        assert!(error.contains("private range"), "{error}");
        assert!(parse_lookup_response("not json").is_err());
    }

    #[test]
    fn derives_asn_network_type_and_chunked_body() {
        assert_eq!(
            parse_asn("AS15169 Google LLC"),
            (Some(15169), Some("Google LLC".to_owned()))
        );
        assert_eq!(parse_asn("AS201217"), (Some(201217), None));
        assert_eq!(
            parse_asn("not-an-asn"),
            (None, Some("not-an-asn".to_owned()))
        );
        assert_eq!(format_utc_offset(28800), "+08:00");
        assert_eq!(format_utc_offset(-18000), "-05:00");
        assert!(derive_network_type(true, true, true).starts_with("(MOB)"));
        assert!(derive_network_type(false, false, true).starts_with("(DCH)"));
        assert!(derive_network_type(false, true, false).starts_with("(PROXY)"));
        assert!(derive_network_type(false, false, false).starts_with("(ISP)"));
        assert_eq!(
            decode_chunked("4\r\n{\"a\"\r\n3\r\n:1}\r\n0\r\n\r\n").expect("chunked"),
            "{\"a\":1}"
        );
    }
}
