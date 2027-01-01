//! X.509/PEM 解码、AES-256-GCM 与 TOTP/HOTP。

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine as _;
use hmac::digest::KeyInit as HmacKeyInit;
use hmac::{Hmac, Mac};
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};
use std::time::{SystemTime, UNIX_EPOCH};
use x509_parser::error::X509Error;
use x509_parser::extensions::{GeneralName, ParsedExtension};
use x509_parser::prelude::*;
use x509_parser::public_key::PublicKey;
use x509_parser::x509::X509Version;

fn fingerprint(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

fn fingerprint_sha1(bytes: &[u8]) -> String {
    use sha1::Digest as _;
    let digest = Sha1::digest(bytes);
    digest
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

fn plain_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn fingerprint_plain(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn extension_name(oid: &str) -> &str {
    match oid {
        "2.5.29.14" => "subjectKeyIdentifier",
        "2.5.29.15" => "keyUsage",
        "2.5.29.16" => "privateKeyUsagePeriod",
        "2.5.29.17" => "subjectAltName",
        "2.5.29.18" => "issuerAltName",
        "2.5.29.19" => "basicConstraints",
        "2.5.29.30" => "nameConstraints",
        "2.5.29.31" => "crlDistributionPoints",
        "2.5.29.32" => "certificatePolicies",
        "2.5.29.33" => "policyMappings",
        "2.5.29.35" => "authorityKeyIdentifier",
        "2.5.29.36" => "policyConstraints",
        "2.5.29.37" => "extendedKeyUsage",
        "2.5.29.46" => "freshestCRL",
        "2.5.29.54" => "inhibitAnyPolicy",
        "1.3.6.1.5.5.7.1.1" => "authorityInfoAccess",
        "1.3.6.1.5.5.7.1.11" => "subjectInfoAccess",
        "1.3.6.1.5.5.7.1.24" => "tlsFeature",
        "1.3.6.1.4.1.11129.2.4.2" => "ctPrecertificateSCTs",
        _ => oid,
    }
}

/// 返回完整 TLV 的标签、值与总长度。
fn der_tlv(input: &[u8]) -> Option<(u8, &[u8], usize)> {
    let tag = *input.first()?;
    let first = *input.get(1)?;
    let (length, header) = if first & 0x80 == 0 {
        (usize::from(first), 2)
    } else {
        let count = usize::from(first & 0x7f);
        if count == 0 || count > std::mem::size_of::<usize>() || input.len() < 2 + count {
            return None;
        }
        let mut length = 0_usize;
        for byte in &input[2..2 + count] {
            length = (length << 8) | usize::from(*byte);
        }
        (length, 2 + count)
    };
    let end = header.checked_add(length)?;
    let value = input.get(header..end)?;
    Some((tag, value, end))
}

fn der_oid_text(bytes: &[u8]) -> String {
    let Some(&first) = bytes.first() else {
        return String::new();
    };
    let mut arcs = Vec::new();
    if first < 80 {
        arcs.push(u64::from(first / 40));
        arcs.push(u64::from(first % 40));
    } else {
        arcs.push(2);
        arcs.push(u64::from(first) - 80);
    }
    let mut value = 0_u64;
    for &byte in bytes.iter().skip(1) {
        value = (value << 7) | u64::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            arcs.push(value);
            value = 0;
        }
    }
    arcs.iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

fn der_hex_preview(bytes: &[u8]) -> String {
    let shown = bytes.len().min(32);
    let mut out = plain_hex(&bytes[..shown]);
    if bytes.len() > shown {
        out.push_str("...");
    }
    out
}

fn der_text_preview(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut out: String = text
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .take(80)
        .collect();
    if text.chars().count() > 80 {
        out.push_str("...");
    }
    out
}

const DER_DUMP_LIMIT: usize = 400;

/// 把 DER 结构递归转成缩进文本（近似 openssl `-text` 的 ASN.1 结构视图）。
fn der_dump_into(input: &[u8], depth: usize, lines: &mut Vec<String>) {
    if depth > 24 || lines.len() >= DER_DUMP_LIMIT {
        return;
    }
    let Some((tag, value, _)) = der_tlv(input) else {
        return;
    };
    let indent = "  ".repeat(depth);
    let class = tag >> 6;
    let constructed = tag & 0x20 != 0;
    let number = tag & 0x1f;
    if class == 0 && constructed && matches!(number, 0x10 | 0x11) {
        lines.push(format!(
            "{indent}{}",
            if number == 0x10 { "SEQUENCE" } else { "SET" }
        ));
        let mut rest = value;
        while !rest.is_empty() && lines.len() < DER_DUMP_LIMIT {
            let Some((_, _, total)) = der_tlv(rest) else {
                break;
            };
            der_dump_into(&rest[..total], depth + 1, lines);
            rest = &rest[total..];
        }
        return;
    }
    if class == 2 {
        if constructed {
            lines.push(format!("{indent}[{number}]"));
            let mut rest = value;
            while !rest.is_empty() && lines.len() < DER_DUMP_LIMIT {
                let Some((_, _, total)) = der_tlv(rest) else {
                    break;
                };
                der_dump_into(&rest[..total], depth + 1, lines);
                rest = &rest[total..];
            }
        } else {
            lines.push(format!("{indent}[{number}] {}", der_hex_preview(value)));
        }
        return;
    }
    let line = match (class, number) {
        (0, 0x01) => format!(
            "{indent}BOOLEAN {}",
            value.first().is_some_and(|byte| *byte != 0)
        ),
        (0, 0x02) | (0, 0x0a) => {
            let name = if number == 0x02 {
                "INTEGER"
            } else {
                "ENUMERATED"
            };
            if value.len() <= 8 {
                format!("{indent}{name} {}", der_uint_decimal(der_uint_bytes(value)))
            } else {
                format!("{indent}{name} {}", der_hex_preview(value))
            }
        }
        (0, 0x03) => {
            let bits = value.get(1..).unwrap_or_default();
            format!("{indent}BIT STRING {}", der_hex_preview(bits))
        }
        (0, 0x04) => format!("{indent}OCTET STRING {}", der_hex_preview(value)),
        (0, 0x05) => format!("{indent}NULL"),
        (0, 0x06) => {
            let oid = der_oid_text(value);
            format!("{indent}OBJECT IDENTIFIER {oid} ({})", friendly_oid(&oid))
        }
        (0, 0x0c) => format!("{indent}UTF8String \"{}\"", der_text_preview(value)),
        (0, 0x13) => format!("{indent}PrintableString \"{}\"", der_text_preview(value)),
        (0, 0x14) => format!("{indent}T61String \"{}\"", der_text_preview(value)),
        (0, 0x16) => format!("{indent}IA5String \"{}\"", der_text_preview(value)),
        (0, 0x1e) => format!("{indent}BMPString {}", der_hex_preview(value)),
        (0, 0x17) => format!("{indent}UTCTime \"{}\"", der_text_preview(value)),
        (0, 0x18) => {
            format!("{indent}GeneralizedTime \"{}\"", der_text_preview(value))
        }
        (_, _) if constructed => format!("{indent}CONSTRUCTED {tag:#04x}"),
        _ => format!("{indent}TAG {tag:#04x} {}", der_hex_preview(value)),
    };
    lines.push(line);
}

fn der_dump(der: &[u8]) -> String {
    let mut lines = Vec::new();
    der_dump_into(der, 0, &mut lines);
    lines.join("\n")
}

fn friendly_oid(oid: &str) -> String {
    match oid {
        "1.2.840.113549.1.1.1" => "RSA",
        "1.2.840.113549.1.1.5" => "SHA1withRSA",
        "1.2.840.113549.1.1.10" => "RSASSA-PSS",
        "1.2.840.113549.1.1.11" => "SHA256withRSA",
        "1.2.840.113549.1.1.12" => "SHA384withRSA",
        "1.2.840.113549.1.1.13" => "SHA512withRSA",
        "1.2.840.10045.2.1" => "EC",
        "1.2.840.10045.4.3.2" => "ecdsa-with-SHA256",
        "1.2.840.10045.4.3.3" => "ecdsa-with-SHA384",
        "1.2.840.10045.4.3.4" => "ecdsa-with-SHA512",
        "1.3.101.112" => "Ed25519",
        "1.3.101.111" => "Ed448",
        "1.2.840.10045.3.1.7" => "P-256",
        "1.3.132.0.34" => "P-384",
        "1.3.132.0.35" => "P-521",
        _ => oid,
    }
    .to_owned()
}

fn normalize_pem_input(raw: &str) -> String {
    raw.trim()
        .trim_matches(|ch| matches!(ch, '"' | '\'' | '`'))
        .trim()
        .to_owned()
}

fn decode_der_input(input: &str) -> Result<(Option<String>, Vec<u8>), String> {
    let normalized = normalize_pem_input(input);
    if let Ok(block) = ::pem::parse(&normalized) {
        return Ok((Some(block.tag().to_owned()), block.contents().to_vec()));
    }
    let compact: String = normalized
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect();
    let looks_like_hex = compact.len().is_multiple_of(2)
        && compact.len() >= 2
        && compact.chars().all(|ch| ch.is_ascii_hexdigit());
    if looks_like_hex
        && let Ok(bytes) = (0..compact.len() / 2)
            .map(|index| u8::from_str_radix(&compact[index * 2..index * 2 + 2], 16))
            .collect::<Result<Vec<u8>, _>>()
        && bytes.first() == Some(&0x30)
    {
        return Ok((None, bytes));
    }
    let bytes = crate::codec_tools::base64_decode_loose(&compact)
        .map_err(|_| "invalid certificate/key encoding".to_owned())?;
    if bytes.is_empty() {
        return Err("input is empty".into());
    }
    Ok((None, bytes))
}

fn format_general_name(name: &GeneralName<'_>) -> String {
    match name {
        GeneralName::DNSName(value) => format!("DNS: {value}"),
        GeneralName::RFC822Name(value) => format!("email: {value}"),
        GeneralName::URI(value) => format!("URI: {value}"),
        GeneralName::IPAddress(bytes) => {
            let ip = match bytes.len() {
                4 => std::net::Ipv4Addr::new(bytes[0], bytes[1], bytes[2], bytes[3]).to_string(),
                16 => {
                    let mut octets = [0_u8; 16];
                    octets.copy_from_slice(bytes);
                    std::net::Ipv6Addr::from(octets).to_string()
                }
                _ => plain_hex(bytes),
            };
            format!("IP: {ip}")
        }
        GeneralName::DirectoryName(value) => format!("DirName: {value}"),
        GeneralName::RegisteredID(oid) => format!("RID: {oid}"),
        other => format!("{other:?}"),
    }
}

fn key_usage_names(usage: &x509_parser::extensions::KeyUsage) -> Vec<&'static str> {
    let mut names = Vec::new();
    if usage.digital_signature() {
        names.push("digitalSignature");
    }
    if usage.non_repudiation() {
        names.push("nonRepudiation");
    }
    if usage.key_encipherment() {
        names.push("keyEncipherment");
    }
    if usage.data_encipherment() {
        names.push("dataEncipherment");
    }
    if usage.key_agreement() {
        names.push("keyAgreement");
    }
    if usage.key_cert_sign() {
        names.push("keyCertSign");
    }
    if usage.crl_sign() {
        names.push("cRLSign");
    }
    if usage.encipher_only() {
        names.push("encipherOnly");
    }
    if usage.decipher_only() {
        names.push("decipherOnly");
    }
    names
}

fn eku_name(oid: &str) -> String {
    match oid {
        "1.3.6.1.5.5.7.3.1" => "serverAuth",
        "1.3.6.1.5.5.7.3.2" => "clientAuth",
        "1.3.6.1.5.5.7.3.3" => "codeSigning",
        "1.3.6.1.5.5.7.3.4" => "emailProtection",
        "1.3.6.1.5.5.7.3.8" => "timeStamping",
        "1.3.6.1.5.5.7.3.9" => "OCSPSigning",
        "2.5.29.37.0" => "anyExtendedKeyUsage",
        _ => oid,
    }
    .to_owned()
}

/// 解析证书（对齐 qraft：PEM / 裸 Base64 DER / HEX 输入；SHA-1 + SHA-256 指纹、
/// 有效期状态与剩余天数、自签名、扩展 SAN/KeyUsage/EKU/BasicConstraints/isCA）。
///
/// # Errors
///
/// 输入不是证书、ASN.1 损坏或缺少证书块时返回错误。
pub fn decode_certificate(input: &str) -> Result<String, String> {
    let (tag, der) = decode_der_input(input)?;
    if let Some(tag) = tag
        && tag != "CERTIFICATE"
        && tag != "X509 CERTIFICATE"
    {
        return Err(format!("expected CERTIFICATE, got {tag}"));
    }
    let (_, cert) = parse_x509_certificate(&der).map_err(|e| format!("invalid X.509: {e}"))?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs() as i64);
    let validity = cert.validity();
    let not_before = validity.not_before.timestamp();
    let not_after = validity.not_after.timestamp();
    let status = if now < not_before {
        "not_yet_valid"
    } else if now > not_after {
        "expired"
    } else {
        "valid"
    };
    let days_left = certificate_days_left(not_after, now);
    let version = match cert.version() {
        X509Version::V1 => "v1",
        X509Version::V2 => "v2",
        _ => "v3",
    };
    let self_signed = if cert.subject() != cert.issuer() {
        Some(false)
    } else {
        match cert.verify_signature(None) {
            Ok(()) => Some(true),
            Err(X509Error::SignatureUnsupportedAlgorithm) => None,
            Err(_) => Some(false),
        }
    };
    let mut extensions = Vec::new();
    let mut sans = Vec::new();
    let mut key_usages = Vec::new();
    let mut extended_usages = Vec::new();
    let mut is_ca = None;
    for ext in cert.extensions() {
        let oid = ext.oid.to_id_string();
        let critical = if ext.critical { " (critical)" } else { "" };
        let summary = match ext.parsed_extension() {
            ParsedExtension::SubjectAlternativeName(san) => {
                let names: Vec<String> =
                    san.general_names.iter().map(format_general_name).collect();
                sans.extend(names.clone());
                names.join(", ")
            }
            ParsedExtension::KeyUsage(usage) => {
                let names = key_usage_names(usage);
                key_usages = names.iter().map(|name| (*name).to_owned()).collect();
                names.join(", ")
            }
            ParsedExtension::ExtendedKeyUsage(eku) => {
                let mut names = Vec::new();
                for (enabled, name) in [
                    (eku.any, "anyExtendedKeyUsage"),
                    (eku.server_auth, "serverAuth"),
                    (eku.client_auth, "clientAuth"),
                    (eku.code_signing, "codeSigning"),
                    (eku.email_protection, "emailProtection"),
                    (eku.time_stamping, "timeStamping"),
                    (eku.ocsp_signing, "OCSPSigning"),
                ] {
                    if enabled {
                        names.push(name.to_owned());
                    }
                }
                names.extend(eku.other.iter().map(|oid| eku_name(&oid.to_id_string())));
                extended_usages = names.clone();
                names.join(", ")
            }
            ParsedExtension::BasicConstraints(bc) => {
                is_ca = Some(bc.ca);
                if bc.ca {
                    bc.path_len_constraint.map_or_else(
                        || "CA:TRUE".to_owned(),
                        |path| format!("CA:TRUE, pathlen:{path}"),
                    )
                } else {
                    "CA:FALSE".to_owned()
                }
            }
            _ => oid.clone(),
        };
        extensions.push(format!("{}{critical}: {summary}", extension_name(&oid)));
    }
    let mut out = String::new();
    out.push_str("Basic:\n");
    out.push_str(&format!("Subject: {}\n", cert.subject()));
    out.push_str(&format!("Issuer: {}\n", cert.issuer()));
    out.push_str(&format!(
        "Serial Number: {}\n",
        cert.raw_serial()
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect::<String>()
    ));
    out.push_str(&format!("Version: {version}\n"));
    let self_signed_text = match self_signed {
        Some(value) => value.to_string(),
        None => "unknown".to_owned(),
    };
    out.push_str(&format!("Self-Signed: {self_signed_text}\n"));
    out.push('\n');
    out.push_str("Validity:\n");
    out.push_str(&format!("Not Before: {}\n", validity.not_before));
    out.push_str(&format!("Not After: {}\n", validity.not_after));
    out.push_str(&format!("Status: {status}\n"));
    out.push_str(&format!("Days left: {days_left}\n"));
    out.push('\n');
    out.push_str("Signature:\n");
    out.push_str(&format!(
        "Signature Algorithm: {}\n",
        friendly_oid(&cert.signature_algorithm.algorithm.to_id_string())
    ));
    out.push_str(&format!(
        "Public Key Algorithm: {}\n",
        friendly_oid(&cert.public_key().algorithm.algorithm.to_id_string())
    ));
    out.push('\n');
    out.push_str("Fingerprints:\n");
    out.push_str(&format!("SHA-1 Fingerprint: {}\n", fingerprint_sha1(&der)));
    out.push_str(&format!("SHA-256 Fingerprint: {}\n", fingerprint(&der)));
    if !extensions.is_empty() {
        out.push('\n');
        out.push_str("Extensions:\n");
        for extension in extensions {
            out.push_str(&format!("{extension}\n"));
        }
    }
    if !sans.is_empty() {
        out.push('\n');
        out.push_str("SANs:\n");
        for san in sans {
            out.push_str(&format!("- {san}\n"));
        }
    }
    if !key_usages.is_empty() {
        out.push_str(&format!("\nKey Usages: {}\n", key_usages.join(", ")));
    }
    if !extended_usages.is_empty() {
        out.push_str(&format!(
            "Extended Key Usages: {}\n",
            extended_usages.join(", ")
        ));
    }
    if let Some(is_ca) = is_ca {
        out.push_str(&format!("Is CA: {is_ca}\n"));
    }
    out.push_str(&format!("ASN.1 DER (Base64): {}\n", {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.encode(&der)
    }));
    out.push_str("ASN.1:\n");
    out.push_str(&der_dump(&der));
    out.push('\n');
    Ok(out.trim_end().to_owned())
}

/// 证书剩余天数：已过期或有效期已结束时显示 0，不再出现负数。
fn certificate_days_left(not_after: i64, now: i64) -> i64 {
    let seconds = not_after - now;
    if seconds <= 0 {
        0
    } else {
        (seconds + 86_399).div_euclid(86_400)
    }
}

/// 读取一个 DER TLV 的标签、值与剩余字节；长度不足或非法时返回 `None`。
fn der_next(input: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let tag = *input.first()?;
    let first = *input.get(1)?;
    let (len, header) = if first & 0x80 == 0 {
        (usize::from(first), 2)
    } else {
        let count = usize::from(first & 0x7f);
        if count == 0 || count > std::mem::size_of::<usize>() || input.len() < 2 + count {
            return None;
        }
        let mut len = 0_usize;
        for byte in &input[2..2 + count] {
            len = (len << 8) | usize::from(*byte);
        }
        (len, 2 + count)
    };
    let end = header.checked_add(len)?;
    let value = input.get(header..end)?;
    let rest = input.get(end..)?;
    Some((tag, value, rest))
}

/// 读取一个 DER TLV 的标签与值。
fn der_uint_bytes(value: &[u8]) -> &[u8] {
    let trimmed = value.strip_prefix(&[0]).unwrap_or(value);
    if trimmed.is_empty() { value } else { trimmed }
}

/// 解析 PKCS#1 `RSAPrivateKey` 的模数与公钥指数。
fn rsa_private_parts(der: &[u8]) -> Option<(&[u8], &[u8])> {
    let (tag, sequence, _) = der_next(der)?;
    if tag != 0x30 {
        return None;
    }
    let (version_tag, _, rest) = der_next(sequence)?;
    if version_tag != 0x02 {
        return None;
    }
    let (modulus_tag, modulus, rest) = der_next(rest)?;
    if modulus_tag != 0x02 {
        return None;
    }
    let (exponent_tag, exponent, _) = der_next(rest)?;
    if exponent_tag != 0x02 {
        return None;
    }
    Some((der_uint_bytes(modulus), der_uint_bytes(exponent)))
}

/// 把无符号大端字节转为十进制文本（超出 u128 时回退十六进制）。
fn der_uint_decimal(bytes: &[u8]) -> String {
    let mut value = 0_u128;
    for byte in bytes {
        let Some(next) = value
            .checked_mul(256)
            .and_then(|value| value.checked_add(u128::from(*byte)))
        else {
            return plain_hex(bytes);
        };
        value = next;
    }
    value.to_string()
}

/// 解析 SEC1 `ECPrivateKey`：私钥标量、可选公钥点与曲线参数 TLV。
type EcPrivateParts<'a> = (&'a [u8], Option<&'a [u8]>, Option<&'a [u8]>);

fn ec_private_parts(der: &[u8]) -> Option<EcPrivateParts<'_>> {
    let (tag, sequence, _) = der_next(der)?;
    if tag != 0x30 {
        return None;
    }
    let (version_tag, _, rest) = der_next(sequence)?;
    if version_tag != 0x02 {
        return None;
    }
    let (key_tag, scalar, mut rest) = der_next(rest)?;
    if key_tag != 0x04 {
        return None;
    }
    let mut point = None;
    let mut curve = None;
    while let Some((tag, value, next)) = der_next(rest) {
        match tag {
            0xa0 => {
                if let Some((0x06, _, _)) = der_next(value) {
                    curve = Some(value);
                }
            }
            0xa1 => {
                if let Some((0x03, bits, _)) = der_next(value)
                    && bits.len() > 1
                {
                    point = Some(&bits[1..]);
                }
            }
            _ => {}
        }
        rest = next;
    }
    Some((scalar, point, curve))
}

fn unwrap_der_octet_string(der: &[u8]) -> &[u8] {
    match der_next(der) {
        Some((0x04, value, _)) => value,
        _ => der,
    }
}

/// 在 DER 中查找已知曲线 OID，返回对应的私钥位数。
fn ec_curve_bits(der: &[u8]) -> Option<usize> {
    const CURVES: [(&[u8], usize); 4] = [
        (
            &[0x06, 0x08, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x03, 0x01, 0x07],
            256,
        ),
        (&[0x06, 0x05, 0x2B, 0x81, 0x04, 0x00, 0x22], 384),
        (&[0x06, 0x05, 0x2B, 0x81, 0x04, 0x00, 0x23], 521),
        (&[0x06, 0x03, 0x2B, 0x65, 0x70], 253),
    ];
    CURVES
        .iter()
        .find(|(oid, _)| der.windows(oid.len()).any(|window| window == *oid))
        .map(|(_, bits)| *bits)
}

/// 解析公钥/私钥（对齐 qraft：PEM 或裸 Base64 DER；SPKI、PKCS#8、RSA/EC/Ed25519 结构）。
///
/// # Errors
///
/// 输入编码非法或密钥结构无法解析时返回错误。
pub fn decode_public_key(input: &str) -> Result<String, String> {
    use pkcs8::der::Decode as _;
    let (tag, der) = decode_der_input(input)?;
    let tag = tag.unwrap_or_else(|| {
        if SubjectPublicKeyInfo::from_der(&der).is_ok() {
            "PUBLIC KEY"
        } else if pkcs8::PrivateKeyInfo::from_der(&der).is_ok() || der.len() > 32 {
            "PRIVATE KEY"
        } else {
            "PUBLIC KEY"
        }
        .to_owned()
    });
    if !tag.contains("KEY") {
        return Err(format!("expected a public/private key PEM, got {tag}"));
    }
    let mut out = String::new();
    let mut has_public = false;
    if tag == "PUBLIC KEY" {
        let (_, spki) =
            SubjectPublicKeyInfo::from_der(&der).map_err(|e| format!("invalid SPKI: {e}"))?;
        let oid = spki.algorithm.algorithm.to_id_string();
        let friendly = friendly_oid(&oid);
        let mut key_size = spki.parsed().map_or(0, |key| key.key_size());
        if key_size == 0 {
            key_size = match oid.as_str() {
                "1.3.101.112" => 253,
                "1.3.101.111" => 456,
                _ => spki.subject_public_key.data.len() * 8,
            };
        }
        out.push_str("Type: PUBLIC KEY\n");
        out.push_str(&format!("Algorithm: {friendly}\n"));
        out.push_str(&format!("Algorithm OID: {oid}\n"));
        out.push_str(&format!("Key Size: {key_size} bits\n"));
        out.push_str(&format!(
            "Key Bytes: {}\n",
            spki.subject_public_key.data.len()
        ));
        has_public = true;
        match spki.parsed() {
            Ok(PublicKey::RSA(rsa)) => {
                out.push_str(&format!("Modulus: {}\n", plain_hex(rsa.modulus)));
                if let Ok(exponent) = rsa.try_exponent() {
                    out.push_str(&format!("Exponent: {exponent}\n"));
                }
            }
            Ok(PublicKey::EC(point)) => {
                if let Some(curve_oid) = spki
                    .algorithm
                    .parameters
                    .as_ref()
                    .and_then(|params| params.as_oid().ok())
                    .map(|oid| oid.to_id_string())
                {
                    out.push_str(&format!(
                        "Curve: {} ({curve_oid})
",
                        friendly_oid(&curve_oid)
                    ));
                }
                out.push_str(&format!("Point: {}\n", plain_hex(point.data())));
            }
            _ => {
                out.push_str(&format!(
                    "Raw: {}\n",
                    plain_hex(spki.subject_public_key.data.as_ref())
                ));
            }
        }
    } else {
        out.push_str("Type: PRIVATE KEY\n");
        let oid: String;
        let mut rsa_inner: Option<&[u8]> = None;
        let mut ec_inner: Option<&[u8]> = None;
        let mut ed_inner: Option<&[u8]> = None;
        let mut curve_oid: Option<String> = None;
        if tag == "RSA PRIVATE KEY" {
            oid = "1.2.840.113549.1.1.1".to_owned();
            rsa_inner = Some(&der);
        } else if tag == "EC PRIVATE KEY" {
            oid = "1.2.840.10045.2.1".to_owned();
            ec_inner = Some(&der);
        } else if let Ok(info) = pkcs8::PrivateKeyInfo::from_der(&der) {
            oid = info.algorithm.oid.to_string();
            let inner = info.private_key;
            if oid == "1.2.840.113549.1.1.1" {
                rsa_inner = Some(inner);
            } else if oid == "1.2.840.10045.2.1" {
                ec_inner = Some(inner);
                curve_oid = info
                    .algorithm
                    .parameters
                    .as_ref()
                    .and_then(|params| {
                        (*params)
                            .decode_as::<pkcs8::der::asn1::ObjectIdentifier>()
                            .ok()
                    })
                    .map(|oid| oid.to_string());
            } else if oid == "1.3.101.112" {
                ed_inner = Some(unwrap_der_octet_string(inner));
            }
        } else if rsa_private_parts(&der).is_some() {
            // 无 PEM 头的裸 PKCS#1 DER。
            oid = "1.2.840.113549.1.1.1".to_owned();
            rsa_inner = Some(&der);
        } else {
            return Err("invalid PKCS#8 PKCS#1 private key".into());
        }
        let friendly = friendly_oid(&oid);
        let mut detail = Vec::new();
        let key_size = if let Some(inner) = rsa_inner {
            let (modulus, exponent) =
                rsa_private_parts(inner).ok_or_else(|| "invalid RSA private key".to_owned())?;
            let first_byte = *modulus
                .first()
                .ok_or_else(|| "empty RSA modulus".to_owned())?;
            has_public = true;
            detail.push(format!("Modulus: {}", plain_hex(modulus)));
            detail.push(format!("Exponent: {}", der_uint_decimal(exponent)));
            (modulus.len() - 1) * 8 + (8 - first_byte.leading_zeros() as usize)
        } else if let Some(inner) = ec_inner {
            let (scalar, point, curve_tlv) =
                ec_private_parts(inner).ok_or_else(|| "invalid EC private key".to_owned())?;
            if curve_oid.is_none()
                && let Some(tlv) = curve_tlv
                && let Ok(oid) = pkcs8::der::asn1::ObjectIdentifier::from_der(tlv)
            {
                curve_oid = Some(oid.to_string());
            }
            if let Some(curve) = curve_oid {
                detail.push(format!("Curve: {} ({curve})", friendly_oid(&curve)));
            }
            if let Some(point) = point {
                has_public = true;
                detail.push(format!("Point: {}", plain_hex(point)));
            }
            scalar.len() * 8
        } else if let Some(inner) = ed_inner {
            detail.push(format!("Raw: {}", plain_hex(inner)));
            253
        } else {
            detail.push(format!("Raw: {}", plain_hex(&der)));
            ec_curve_bits(&der).unwrap_or(der.len() * 8 / 2)
        };
        out.push_str(&format!("Algorithm: {friendly}\n"));
        out.push_str(&format!("Algorithm OID: {oid}\n"));
        out.push_str(&format!("Key Size: {key_size} bits\n"));
        for line in detail {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out.push_str(&format!("Bytes: {}\n", der.len()));
    out.push_str(&format!("Has Public Key Material: {has_public}\n"));
    out.push_str(&format!(
        "SHA-256 Fingerprint: {}\n",
        fingerprint_plain(&der)
    ));
    Ok(out.trim_end().to_owned())
}

const AES_ITERATIONS: u32 = 100_000;
const AES_LEGACY_ITERATIONS: u32 = 210_000;

fn derive_key_with(password: &str, salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut key = [0_u8; 32];
    pbkdf2_hmac::<Sha256>(password.as_bytes(), salt, iterations, &mut key);
    key
}

fn parse_raw_key(input: &str) -> Result<[u8; 32], String> {
    let trimmed = input.trim();
    if !trimmed.is_empty()
        && trimmed.len().is_multiple_of(2)
        && trimmed.chars().all(|ch| ch.is_ascii_hexdigit())
    {
        let mut out = [0_u8; 32];
        if trimmed.len() != 64 {
            return Err("hex key must be 256-bit (64 hex chars)".into());
        }
        for (index, byte) in out.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&trimmed[index * 2..index * 2 + 2], 16)
                .map_err(|_| "invalid hex key".to_owned())?;
        }
        return Ok(out);
    }
    let bytes = crate::codec_tools::base64_decode_loose(trimmed)
        .map_err(|_| "key must be 256-bit (64 hex chars or 44 base64 chars)".to_owned())?;
    bytes
        .try_into()
        .map_err(|_| "key must be 256-bit (64 hex chars or 44 base64 chars)".to_owned())
}

/// AES-256-GCM 加密（qraft 兼容的密钥来源）：`use_passphrase` 为真时用
/// PBKDF2-SHA256 100k 迭代派生密钥并生成随机盐，否则使用 256-bit 原始密钥
/// （hex 64 字符或 base64 32 字节）。输出为 Base64 信封 `iv(12) + [salt(16)] + ciphertext`。
///
/// # Errors
///
/// 密钥为空、格式非法或加密失败时返回错误。
pub fn aes_encrypt_with(
    plaintext: &str,
    key_source: &str,
    use_passphrase: bool,
) -> Result<String, String> {
    if key_source.is_empty() {
        return Err("empty key".into());
    }
    let mut iv = [0_u8; 12];
    rand::thread_rng().fill_bytes(&mut iv);
    let (key, salt): ([u8; 32], Vec<u8>) = if use_passphrase {
        let mut salt = vec![0_u8; 16];
        rand::thread_rng().fill_bytes(&mut salt);
        (derive_key_with(key_source, &salt, AES_ITERATIONS), salt)
    } else {
        (parse_raw_key(key_source)?, Vec::new())
    };
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| format!("aes key: {e}"))?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&iv), plaintext.as_bytes())
        .map_err(|e| format!("aes encrypt: {e}"))?;
    let mut envelope = Vec::with_capacity(iv.len() + salt.len() + ciphertext.len());
    envelope.extend_from_slice(&iv);
    envelope.extend_from_slice(&salt);
    envelope.extend_from_slice(&ciphertext);
    Ok(base64::engine::general_purpose::STANDARD.encode(envelope))
}

/// AES-256-GCM 解密，兼容 qraft Base64 信封与旧版 `v1:<salt>:<nonce>:<ciphertext>`。
///
/// # Errors
///
/// 密钥为空、格式非法、密钥错误或明文不是 UTF-8 时返回错误。
pub fn aes_decrypt_with(
    encoded: &str,
    key_source: &str,
    use_passphrase: bool,
) -> Result<String, String> {
    if key_source.is_empty() {
        return Err("empty key".into());
    }
    let trimmed = encoded.trim();
    if let Some(legacy) = trimmed.strip_prefix("v1:") {
        return aes_decrypt_legacy(key_source, legacy);
    }
    let envelope = crate::codec_tools::base64_decode_loose(trimmed)?;
    let minimum = if use_passphrase {
        12 + 16 + 16
    } else {
        12 + 16
    };
    if envelope.len() < minimum {
        return Err("ciphertext too short".into());
    }
    let iv = &envelope[..12];
    let (key, ciphertext) = if use_passphrase {
        let salt = &envelope[12..28];
        (
            derive_key_with(key_source, salt, AES_ITERATIONS),
            &envelope[28..],
        )
    } else {
        (parse_raw_key(key_source)?, &envelope[12..])
    };
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| format!("aes key: {e}"))?;
    let plaintext = cipher
        .decrypt(Nonce::from_slice(iv), ciphertext)
        .map_err(|_| "decryption failed (wrong key or corrupted data)".to_owned())?;
    String::from_utf8(plaintext).map_err(|_| "decrypted data is not UTF-8".to_owned())
}

fn aes_decrypt_legacy(password: &str, encoded: &str) -> Result<String, String> {
    let parts: Vec<&str> = encoded.split(':').collect();
    if parts.len() != 3 {
        return Err("expected v1:<salt>:<nonce>:<ciphertext>".into());
    }
    let engine = base64::engine::general_purpose::STANDARD;
    let salt = engine.decode(parts[0]).map_err(|e| format!("salt: {e}"))?;
    let nonce = engine.decode(parts[1]).map_err(|e| format!("nonce: {e}"))?;
    let ciphertext = engine
        .decode(parts[2])
        .map_err(|e| format!("ciphertext: {e}"))?;
    if salt.len() != 16 || nonce.len() != 12 {
        return Err("invalid salt or nonce length".into());
    }
    let key = derive_key_with(password, &salt, AES_LEGACY_ITERATIONS);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| format!("aes key: {e}"))?;
    let plaintext = cipher
        .decrypt(Nonce::from_slice(&nonce), ciphertext.as_slice())
        .map_err(|_| "decryption failed (wrong password or corrupted data)".to_owned())?;
    String::from_utf8(plaintext).map_err(|_| "decrypted data is not UTF-8".to_owned())
}

/// AES-256-GCM 口令加密（qraft 兼容信封）。
///
/// # Errors
///
/// 口令为空或加密失败时返回错误。
pub fn aes_encrypt(password: &str, plaintext: &str) -> Result<String, String> {
    aes_encrypt_with(plaintext, password, true)
}

/// AES-256-GCM 口令解密。
///
/// # Errors
///
/// 口令错误或格式非法时返回错误。
pub fn aes_decrypt(password: &str, encoded: &str) -> Result<String, String> {
    aes_decrypt_with(encoded, password, true)
}

fn base32_decode(secret: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut buffer = 0_u32;
    let mut bits = 0_u32;
    for ch in secret
        .chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '=' && *ch != '-')
    {
        let value = match ch.to_ascii_uppercase() {
            'A'..='Z' => ch.to_ascii_uppercase() as u32 - 'A' as u32,
            '2'..='7' => ch.to_ascii_uppercase() as u32 - '2' as u32 + 26,
            _ => return Err(format!("invalid base32 character: {ch}")),
        };
        buffer = (buffer << 5) | value;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    if out.is_empty() {
        return Err("empty base32 secret".into());
    }
    Ok(out)
}

fn hmac_digest(algorithm: usize, key: &[u8], message: &[u8]) -> Result<Vec<u8>, String> {
    macro_rules! compute {
        ($digest:ty) => {{
            let mut mac = <Hmac<$digest> as HmacKeyInit>::new_from_slice(key)
                .map_err(|e| format!("hmac: {e}"))?;
            mac.update(message);
            mac.finalize().into_bytes().to_vec()
        }};
    }
    match algorithm {
        0 => Ok(compute!(Sha1)),
        1 => Ok(compute!(Sha256)),
        2 => Ok(compute!(Sha512)),
        _ => Err(format!("unknown otp algorithm: {algorithm}")),
    }
}

fn otp_code(secret: &str, algorithm: usize, counter: u64, digits: u32) -> Result<String, String> {
    let key = base32_decode(secret)?;
    let digest = hmac_digest(algorithm, &key, &counter.to_be_bytes())?;
    let offset = usize::from(digest[digest.len() - 1] & 0x0f);
    if offset + 4 > digest.len() {
        return Err("OTP digest too short".into());
    }
    let binary = u32::from_be_bytes([
        digest[offset] & 0x7f,
        digest[offset + 1],
        digest[offset + 2],
        digest[offset + 3],
    ]);
    let modulo = 10_u32.pow(digits.min(10));
    Ok(format!(
        "{:0width$}",
        binary % modulo,
        width = digits as usize
    ))
}

/// 生成指定位置数的 HOTP 动态口令（位数限制 6..=10）。
///
/// # Errors
///
/// 密钥不是合法 Base32 或算法未知时返回错误。
pub fn hotp_with(
    secret: &str,
    algorithm: usize,
    counter: u64,
    digits: u32,
) -> Result<String, String> {
    otp_code(secret, algorithm, counter, digits.clamp(6, 10))
}

/// 生成 HOTP 动态口令（6 位）。
///
/// # Errors
///
/// 密钥不是合法 Base32 或算法未知时返回错误。
pub fn hotp(secret: &str, algorithm: usize, counter: u64) -> Result<String, String> {
    hotp_with(secret, algorithm, counter, 6)
}

/// 生成指定位置数的 TOTP 动态口令（30 秒周期）。
///
/// # Errors
///
/// 密钥不是合法 Base32 或算法未知时返回错误。
pub fn totp_at_with(
    secret: &str,
    algorithm: usize,
    unix_secs: u64,
    digits: u32,
) -> Result<String, String> {
    otp_code(secret, algorithm, unix_secs / 30, digits.clamp(6, 10))
}

/// 生成 TOTP 动态口令（6 位）。
///
/// # Errors
///
/// 密钥不是合法 Base32 或算法未知时返回错误。
pub fn totp_at(secret: &str, algorithm: usize, unix_secs: u64) -> Result<String, String> {
    totp_at_with(secret, algorithm, unix_secs, 6)
}

/// 用当前系统时间生成指定位置数的 TOTP。
///
/// # Errors
///
/// 密钥不是合法 Base32 或算法未知时返回错误。
pub fn totp_now_with(secret: &str, algorithm: usize, digits: u32) -> Result<String, String> {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    totp_at_with(secret, algorithm, secs, digits)
}

/// 用当前系统时间生成 TOTP（6 位）。
///
/// # Errors
///
/// 密钥不是合法 Base32 或算法未知时返回错误。
pub fn totp_now(secret: &str, algorithm: usize) -> Result<String, String> {
    totp_now_with(secret, algorithm, 6)
}

/// 常数时间比较用户输入与动态口令（与 qraft 一致）。
#[must_use]
pub fn constant_time_equal(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.bytes()
        .zip(b.bytes())
        .fold(0_u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

/// 剩余 TOTP 周期秒数。
#[must_use]
pub fn totp_remaining() -> u64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    30 - secs % 30
}

#[cfg(test)]
mod tests {
    use super::*;

    const CERT: &str = include_str!("../tests/fixtures/test_cert.pem");
    const PUB: &str = include_str!("../tests/fixtures/test_pub.pem");

    #[test]
    fn aes_roundtrip_and_wrong_password() {
        let encrypted = aes_encrypt("pw", "秘密").expect("encrypt");
        assert!(!encrypted.starts_with("v1:"), "新信封为 Base64");
        assert_eq!(aes_decrypt("pw", &encrypted).expect("decrypt"), "秘密");
        assert!(aes_decrypt("bad", &encrypted).is_err());

        let raw = [7_u8; 32];
        let hex_key: String = raw.iter().map(|byte| format!("{byte:02x}")).collect();
        let raw_encrypted = aes_encrypt_with("raw 明文", &hex_key, false).expect("raw encrypt");
        assert_eq!(
            aes_decrypt_with(&raw_encrypted, &hex_key, false).expect("raw decrypt"),
            "raw 明文"
        );
        let b64_key = base64::engine::general_purpose::STANDARD.encode(raw);
        assert!(
            aes_decrypt_with(&raw_encrypted, &b64_key, false)
                .expect("base64 key")
                .contains("明文")
        );
        assert!(aes_encrypt_with("x", &hex_key[..62], false).is_err());
        assert!(aes_decrypt_with(&raw_encrypted, "", false).is_err());
    }

    #[test]
    fn otp_rfc6238_vectors() {
        let secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        assert_eq!(totp_at(secret, 0, 59).expect("totp"), "287082");
        assert_eq!(hotp(secret, 0, 1).expect("hotp"), "287082");
        let sha256 = totp_at(secret, 1, 59).expect("sha256");
        let sha512 = totp_at(secret, 2, 59).expect("sha512");
        assert_eq!(sha256.len(), 6);
        assert_eq!(sha512.len(), 6);
        assert_ne!(sha256, "287082", "不同算法应产生不同口令");
        assert_eq!(hotp_with(secret, 0, 1, 8).expect("8 digits").len(), 8);
        assert!(constant_time_equal("123456", "123456"));
        assert!(!constant_time_equal("123456", "123457"));
    }

    #[test]
    fn certificate_decodes_fields_and_fingerprint() {
        let text = decode_certificate(CERT).expect("certificate");
        assert!(text.contains("Subject:"));
        assert!(text.contains("Issuer:"));
        assert!(text.contains("SHA-256 Fingerprint:"));
    }

    #[test]
    fn public_key_decodes_spki() {
        let text = decode_public_key(PUB).expect("public key");
        assert!(text.contains("Type: PUBLIC KEY"));
        assert!(text.contains("Algorithm:"));
        assert!(text.contains("SHA-256 Fingerprint:"));
        assert!(decode_public_key(CERT).is_err());
    }

    #[test]
    fn certificate_and_public_key_reports_cover_qraft_fields() {
        let report = decode_certificate(CERT).expect("certificate");
        assert!(report.contains("Subject:"));
        assert!(report.contains("Version: v3"));
        assert!(report.contains("Status: "));
        assert!(report.contains("Self-Signed: "));
        assert!(report.contains("SHA-1 Fingerprint:"));
        assert!(report.contains("SHA-256 Fingerprint:"));
        assert!(report.contains("Fingerprints:"));
        let pub_report = decode_public_key(PUB).expect("public key");
        assert!(pub_report.contains("Algorithm:"));
        assert!(pub_report.contains("Key Size:"));
        assert!(pub_report.contains("Has Public Key Material: true"));
        // 裸 Base64 DER 输入
        let base64_body = |pem: &str| -> String {
            pem.lines()
                .filter(|line| !line.starts_with("-----"))
                .collect::<String>()
        };
        assert!(decode_certificate(&base64_body(CERT)).is_ok());
        let bare_public = decode_public_key(&base64_body(PUB)).expect("bare public key");
        assert!(bare_public.contains("Type: PUBLIC KEY"));
        assert!(bare_public.contains("Has Public Key Material: true"));
        assert_eq!(certificate_days_left(100, 200), 0);
        assert_eq!(certificate_days_left(200 + 86_400 * 3, 200), 3);
        assert_eq!(
            certificate_days_left(200 + 86_400 * 3 + 10, 200),
            4,
            "不足一天按一天向上取整（qraft Math.ceil 口径）"
        );
    }

    #[test]
    fn certificate_self_signed_uses_signature_and_reports_friendly_details() {
        let report = decode_certificate(CERT).expect("certificate");
        assert!(report.contains("Self-Signed: true"), "{report}");
        assert!(report.contains("basicConstraints"), "{report}");
        assert!(report.contains("subjectKeyIdentifier"), "{report}");
        assert!(!report.contains("2.5.29.19: "), "{report}");
        assert!(report.contains("ASN.1:"), "{report}");
        assert!(report.contains("SEQUENCE"), "{report}");
        assert!(report.contains("OBJECT IDENTIFIER 2.5.29.19"), "{report}");

        // 篡改签名末尾字节：解析仍成功，但自签名验证必须失败。
        use base64::Engine as _;
        let body: String = CERT
            .lines()
            .filter(|line| !line.starts_with("-----"))
            .collect();
        let mut der = base64::engine::general_purpose::STANDARD
            .decode(body)
            .expect("decode pem body");
        *der.last_mut().expect("signature byte") ^= 0xFF;
        let tampered = base64::engine::general_purpose::STANDARD.encode(der);
        let tampered = decode_certificate(&tampered).expect("tampered certificate parses");
        assert!(tampered.contains("Self-Signed: false"), "{tampered}");
    }

    #[test]
    fn public_key_fingerprint_is_lowercase_plain_sha256() {
        let report = decode_public_key(PUB).expect("public key");
        let value = report
            .lines()
            .find_map(|line| line.strip_prefix("SHA-256 Fingerprint: "))
            .expect("fingerprint line");
        assert_eq!(value.len(), 64, "{value}");
        assert!(
            value
                .chars()
                .all(|ch| ch.is_ascii_digit() || ('a'..='f').contains(&ch)),
            "{value}"
        );
    }

    #[test]
    fn private_key_reports_include_rsa_and_ed25519_inner_material() {
        // PKCS#1 RSA 私钥：modulus = 0xC0FFEE, publicExponent = 65537
        let rsa_der = [
            0x30, 0x0e, 0x02, 0x01, 0x00, 0x02, 0x04, 0x00, 0xc0, 0xff, 0xee, 0x02, 0x03, 0x01,
            0x00, 0x01,
        ];
        let rsa_b64 = base64::engine::general_purpose::STANDARD.encode(rsa_der);
        let rsa_pem =
            format!("-----BEGIN RSA PRIVATE KEY-----\n{rsa_b64}\n-----END RSA PRIVATE KEY-----\n");
        let rsa = decode_public_key(&rsa_pem).expect("rsa private");
        assert!(rsa.contains("Type: PRIVATE KEY"));
        assert!(rsa.contains("Algorithm: RSA"));
        assert!(rsa.contains("Modulus: c0ffee"), "{rsa}");
        assert!(rsa.contains("Exponent: 65537"), "{rsa}");
        assert!(rsa.contains("Has Public Key Material: true"), "{rsa}");

        // PKCS#8 Ed25519：内层 OCTET STRING 含 32 字节原始私钥。
        let mut ed_der = Vec::from([
            0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22,
            0x04, 0x20,
        ]);
        ed_der.extend_from_slice(&[0x11; 32]);
        let ed_b64 = base64::engine::general_purpose::STANDARD.encode(ed_der);
        let ed = decode_public_key(&ed_b64).expect("ed25519 private");
        assert!(ed.contains("Algorithm: Ed25519"), "{ed}");
        assert!(ed.contains("Key Size: 253 bits"), "{ed}");
        assert!(ed.contains(&format!("Raw: {}", "11".repeat(32))), "{ed}");
        assert!(ed.contains("Has Public Key Material: false"), "{ed}");
    }
}
