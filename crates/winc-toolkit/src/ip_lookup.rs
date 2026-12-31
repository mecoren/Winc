//! IP 归属地查询（仅 `ip-api.com` HTTP 白名单，需用户显式触发）。
//!
//! 校验口径与 qraft 一致：只允许 IP 字符集、长度不超过 45，输入中的 CIDR 前缀会先剥离；
//! 空输入查询本机公网 IP。网络失败或超时返回可展示错误，不影响离线 IP 解析。

use std::io::{Read as _, Write as _};
use std::net::{TcpStream, ToSocketAddrs as _};
use std::time::Duration;

/// 固定查询端点，只允许 `ip-api.com`，避免任意 URL 注入。
const API_BASE_URL: &str = "http://ip-api.com/json/";
const API_FIELDS: &str = "status,message,country,countryCode,regionName,city,zip,lat,lon,timezone,isp,org,as,mobile,proxy,hosting,query";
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

/// 把 `ip-api.com` JSON 响应映射为可读文本。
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
    let timezone = json_text(&value, "timezone");
    let isp = json_text(&value, "isp");
    let org = json_text(&value, "org");
    let asn = json_text(&value, "as");
    let mobile = json_text(&value, "mobile");
    let proxy = json_text(&value, "proxy");
    let hosting = json_text(&value, "hosting");
    let query = json_text(&value, "query");
    Ok(format!(
        "Query: {query}\nCountry: {country} ({country_code})\nRegion: {region}\nCity: {city}\nZIP: {zip}\nCoordinates: {latitude}, {longitude}\nTimezone: {timezone}\nISP: {isp}\nOrganization: {org}\nASN: {asn}\nMobile: {mobile}\nProxy: {proxy}\nHosting: {hosting}"
    ))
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
    Ok(body.to_owned())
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
        let success = r#"{"status":"success","country":"United States","countryCode":"US","regionName":"Virginia","city":"Ashburn","zip":"20149","lat":39.03,"lon":-77.5,"timezone":"America/New_York","isp":"Google LLC","org":"Google Public DNS","as":"AS15169 Google LLC","mobile":false,"proxy":false,"hosting":true,"query":"8.8.8.8"}"#;
        let parsed = parse_lookup_response(success).expect("success");
        assert!(parsed.contains("Query: 8.8.8.8"));
        assert!(parsed.contains("Country: United States (US)"));
        assert!(parsed.contains("Region: Virginia"));
        assert!(parsed.contains("ISP: Google LLC"));
        assert!(parsed.contains("ASN: AS15169 Google LLC"));
        assert!(parsed.contains("Hosting: true"));
        let failure = r#"{"status":"fail","message":"private range"}"#;
        let error = parse_lookup_response(failure).expect_err("failure");
        assert!(error.contains("private range"), "{error}");
        assert!(parse_lookup_response("not json").is_err());
    }
}
