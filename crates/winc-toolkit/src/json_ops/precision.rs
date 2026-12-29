//! 大数字精度扫描：检出解析后可能被双精度改写的数字字面量。
// ============================================================
// 大数字精度扫描（json-precision.ts 的 Rust 移植）
// ============================================================

/// 报告条数上限：警示用，枚举全量无意义。
pub(super) const MAX_PRECISION_ISSUES: usize = 20;

/// f64 十进制有效数字精度上限（15~17 位，17 保守判定）。
const F64_SIGNIFICANT_DIGITS: usize = 17;

/// `Number.MAX_SAFE_INTEGER`（2^53 - 1）。
const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

/// 精度问题分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrecisionKind {
    /// 超出安全整数 / 溢出指数。
    BigInt,
    /// 有效数字超出 f64 十进制精度。
    Decimal,
}

/// 一处可能被解析器改写的大数字。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrecisionIssue {
    /// 原始数字字面量。
    pub raw: String,
    /// 问题类别。
    pub kind: PrecisionKind,
    /// 1 基行号。
    pub line: usize,
    /// 1 基列号。
    pub column: usize,
}

/// 扫描 JSON 源文本，检出会丢精度的大数字。
///
/// 字符串字面量之外的数字 token 才识别；不依赖解析后的值（解析时精度已丢，
/// 源文本才是唯一真相）。非数字文本 / 空文本返回空数组。
#[must_use]
pub fn find_json_precision_issues(text: &str) -> Vec<PrecisionIssue> {
    let mut issues = Vec::new();
    let mut index = 0;
    let mut line = 1;
    let mut column = 1;

    while index < text.len() {
        let Some(ch) = text.get(index..).and_then(|rest| rest.chars().next()) else {
            break;
        };

        // 字符串字面量整体跳过：内容里的数字不算
        if ch == '"' {
            index += ch.len_utf8();
            advance_position('"', &mut line, &mut column);
            while index < text.len() {
                let Some(inner) = text.get(index..).and_then(|rest| rest.chars().next()) else {
                    break;
                };
                if inner == '\\' {
                    index += inner.len_utf8();
                    advance_position('\\', &mut line, &mut column);
                    if let Some(escaped) = text.get(index..).and_then(|rest| rest.chars().next()) {
                        index += escaped.len_utf8();
                        advance_position(escaped, &mut line, &mut column);
                    }
                    continue;
                }
                if inner == '"' {
                    index += inner.len_utf8();
                    advance_position('"', &mut line, &mut column);
                    break;
                }
                index += inner.len_utf8();
                advance_position(inner, &mut line, &mut column);
            }
            continue;
        }

        // 数字 token 起点：JSON 数字必以 - 或 0-9 开头（不存在前导 +）
        if ch == '-' || ch.is_ascii_digit() {
            let start_line = line;
            let start_column = column;
            let mut end = index;
            if next_char(text, end) == Some('-') {
                end += 1;
            }
            while next_char(text, end).is_some_and(|c| c.is_ascii_digit()) {
                end += 1;
            }
            if next_char(text, end) == Some('.') {
                end += 1;
                while next_char(text, end).is_some_and(|c| c.is_ascii_digit()) {
                    end += 1;
                }
            }
            if matches!(next_char(text, end), Some('e' | 'E')) {
                end += 1;
                if matches!(next_char(text, end), Some('+' | '-')) {
                    end += 1;
                }
                while next_char(text, end).is_some_and(|c| c.is_ascii_digit()) {
                    end += 1;
                }
            }
            let raw = &text[index..end];
            if issues.len() < MAX_PRECISION_ISSUES
                && let Some(issue) = classify_number(raw, start_line, start_column)
            {
                issues.push(issue);
            }
            for token_char in raw.chars() {
                advance_position(token_char, &mut line, &mut column);
            }
            index = end;
            continue;
        }

        index += ch.len_utf8();
        advance_position(ch, &mut line, &mut column);
    }

    issues
}

fn next_char(text: &str, index: usize) -> Option<char> {
    text.get(index..).and_then(|rest| rest.chars().next())
}

#[allow(clippy::missing_const_for_fn)] // 与 const 调用方无收益，保持普通辅助函数
fn advance_position(ch: char, line: &mut usize, column: &mut usize) {
    if ch == '\n' {
        *line += 1;
        *column = 1;
    } else {
        *column += 1;
    }
}

/// 判定单个数字字面量的精度风险；安全数字返回 `None`。
fn classify_number(raw: &str, line: usize, column: usize) -> Option<PrecisionIssue> {
    let body = raw.strip_prefix('-').unwrap_or(raw);
    let (mantissa, exponent) = body
        .find('e')
        .or_else(|| body.find('E'))
        .map_or((body, None), |position| {
            (&body[..position], Some(&body[position + 1..]))
        });

    let bigint = |kind| {
        Some(PrecisionIssue {
            raw: raw.to_string(),
            kind,
            line,
            column,
        })
    };

    // 指数值（解析后的数量级）：超出 f64 最大值约 1.8e308 即溢出
    if let Some(exponent) = exponent {
        let digits = exponent.strip_prefix('+').unwrap_or(exponent);
        let overflow = digits.parse::<i64>().map_or_else(
            // 指数位数已经多到无法解析，必然溢出
            |_| digits.trim_start_matches('-').len() > 3,
            |value| value.abs() > 308,
        );
        if overflow {
            return bigint(PrecisionKind::BigInt);
        }
    }

    // 整数：超出 MAX_SAFE_INTEGER 判丢精度（负号不影响量级）
    let is_integer = !mantissa.contains('.') && exponent.is_none();
    if is_integer {
        return mantissa
            .parse::<f64>()
            .ok()
            .filter(|number| number.abs() > MAX_SAFE_INTEGER)
            .map(|_| PrecisionIssue {
                raw: raw.to_string(),
                kind: PrecisionKind::BigInt,
                line,
                column,
            });
    }

    // 小数：有效数字位数（去小数点与小数前导零）超 f64 精度即存在舍入
    let digits: String = mantissa.chars().filter(|ch| *ch != '.').collect();
    let significant = digits.trim_start_matches('0');
    let significant_len = significant.chars().count().max(1);
    if significant_len > F64_SIGNIFICANT_DIGITS {
        return bigint(PrecisionKind::Decimal);
    }
    None
}

/// 本构建是否提供 `JMESPath` 引擎。
///
/// `jmespath` 已加入 `qraft-gpui` 依赖（Cargo.lock 同步），查询视图可启用
/// 双引擎；保留函数而不是散落 `true` 常量，方便未来 capability 降级时
/// 只改这一处。
#[must_use]
pub const fn jmespath_available() -> bool {
    true
}
