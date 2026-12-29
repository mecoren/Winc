//! 工具箱侧栏搜索的模糊匹配：与 qraft 的 `fuzzy-match.ts` 同口径。
//!
//! 子串包含得分最高（起始越早、目标越短越高）；不命中时按顺序做子序列匹配，
//! 连续命中、词首与目标起始命中加分，长跳距轻微扣分。

/// 当前字符是 ASCII 词字符、且前一个字符不是时视为词首。
fn is_boundary(prev: Option<char>, cur: char) -> bool {
    match prev {
        None => true,
        Some(prev) => cur.is_ascii_alphanumeric() && !prev.is_ascii_alphanumeric(),
    }
}

/// 计算已归一为小写的查询 `query` 对已归一为小写的目标 `target` 的模糊得分。
///
/// 查询为空时返回 `Some(0)`，不匹配返回 `None`。
#[must_use]
pub fn fuzzy_score(query: &str, target: &str) -> Option<i32> {
    if query.is_empty() {
        return Some(0);
    }
    let q: Vec<char> = query.chars().collect();
    let t: Vec<char> = target.chars().collect();
    if q.len() > t.len() {
        return None;
    }

    // 子串包含：最高档（基础 100 分），起始越早、目标越短越相关。
    if let Some(byte_idx) = target.find(query) {
        let char_idx = target[..byte_idx].chars().count() as i32;
        let len = t.len() as i32;
        let start_bonus = (40 - char_idx * 4).max(0);
        let length_bonus = (20 - len / 5).max(0);
        return Some(100 + start_bonus + length_bonus);
    }

    // 子序列：按序贪心扫描，逐字符打分。
    let mut score = 0i32;
    let mut ti = 0usize;
    let mut last_matched: Option<usize> = None;
    let mut run = 0i32;
    for (qi, &qc) in q.iter().enumerate() {
        let found = (ti..t.len()).find(|&tj| t[tj] == qc)?;
        if last_matched.is_some_and(|last| found == last + 1) {
            run += 1;
            score += 4 * run;
        } else {
            run = 0;
            score += 1;
        }
        if is_boundary(found.checked_sub(1).map(|idx| t[idx]), qc) {
            score += 6;
        }
        if found == 0 {
            score += 4;
        }
        if let Some(last) = last_matched
            && found > last + 9
        {
            score -= 2;
        }
        last_matched = Some(found);
        ti = found + 1;
        let _ = qi;
    }
    score += (12 - t.len() as i32 / 12).max(0);
    Some(score)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_query_matches_with_zero() {
        assert_eq!(fuzzy_score("", "json formatter"), Some(0));
    }

    #[test]
    fn substring_scores_higher_than_subsequence() {
        let substring = fuzzy_score("json", "json formatter").unwrap();
        let subsequence = fuzzy_score("jsf", "json formatter").unwrap();
        assert!(substring > subsequence);
    }

    #[test]
    fn shorter_target_wins_for_same_substring() {
        let short = fuzzy_score("json", "json").unwrap();
        let long = fuzzy_score("json", "a much longer json document formatter").unwrap();
        assert!(short > long);
    }

    #[test]
    fn missing_character_does_not_match() {
        assert_eq!(fuzzy_score("xyz", "json formatter"), None);
        assert_eq!(fuzzy_score("longer", "short"), None);
    }

    #[test]
    fn word_boundary_detection_matches_ascii_word_chars() {
        assert!(is_boundary(None, 'f'));
        assert!(is_boundary(Some(' '), 'f'));
        assert!(!is_boundary(Some('a'), 'f'));
        assert!(!is_boundary(Some(' '), '中'));
    }
}
