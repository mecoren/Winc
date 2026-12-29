//! `json_ops` 的单元测试。

#![allow(clippy::assert_is_empty)] // 断言集合为空比 len()==0 更直观

use super::parse::parse_json5;
use super::*;
use serde_json::Value;
#[test]
fn escape_wraps_and_quotes() {
    assert_eq!(escape_json_string("a\"b\n"), "\"a\\\"b\\n\"");
    assert_eq!(escape_json_string("纯文本"), "\"纯文本\"");
}

#[test]
fn unescape_accepts_quoted_and_bare() {
    assert_eq!(
        unescape_json_string("\"a\\\"b\\n\""),
        Ok(String::from("a\"b\n"))
    );
    assert_eq!(unescape_json_string("a\\\"b"), Ok(String::from("a\"b")));
    assert!(unescape_json_string("\\x").is_err());
}

#[test]
fn escaped_hint_detects_stringified_json() {
    let escaped = escape_json_string("{\n  \"a\": 1\n}");
    assert!(looks_like_escaped_json(&escaped));
    assert!(!looks_like_escaped_json("{\"a\": 1}"));
    assert!(!looks_like_escaped_json("\"plain\""));
}

#[test]
fn expand_nested_unwraps_string_leaves() {
    let value = serde_json::json!({
        "payload": "{\"a\": [1, {\"b\": \"[2,3]\"}]}",
        "plain": "text",
        "n": 1
    });
    let (expanded, count) = expand_nested_json(&value);
    assert_eq!(count, 2);
    assert_eq!(expanded["payload"]["a"][0], 1);
    assert_eq!(expanded["payload"]["a"][1]["b"][1], 3);
    assert_eq!(expanded["plain"], "text");
}

#[test]
fn expand_nested_counts_only_objects_and_arrays() {
    let value = serde_json::json!({"a": "{\"k\": 1}", "b": "\"quoted\"", "c": "42"});
    let (_, count) = expand_nested_json(&value);
    assert_eq!(count, 1);
}

#[test]
fn parse_smart_handles_escaped_payload() {
    let escaped = escape_json_string("{\"a\": 1}");
    // 首轮 JSON.parse 成功时保持原样（与 Tauri parseSmart 一致），
    // 故转义串解析为字符串值而非对象。
    let value = parse_smart(&escaped).expect("escaped json parses");
    assert_eq!(value.as_str(), Some("{\"a\": 1}"));
    // 非 JSON 轮廓按 YAML 回退，纯文本成为 YAML 标量（与 Tauri 一致）。
    assert_eq!(
        parse_smart("not json").expect("yaml scalar"),
        serde_json::json!("not json")
    );
    assert!(parse_smart("{bad json}").is_err());
    assert!(parse_smart("").is_err());
}

#[test]
fn parse_smart_sniffs_yaml_toml_json5_properties_url() {
    assert_eq!(
        parse_smart("a: 1\nb:\n  - x\n  - y").expect("yaml"),
        serde_json::json!({"a": 1, "b": ["x", "y"]})
    );
    assert_eq!(
        parse_smart("title = \"demo\"\n[owner]\nname = \"qraft\"").expect("toml"),
        serde_json::json!({"title": "demo", "owner": {"name": "qraft"}})
    );
    assert_eq!(
        parse_smart("{ a: 1, b: [1, 2,] }").expect("json5"),
        serde_json::json!({"a": 1, "b": [1, 2]})
    );
    assert_eq!(
        parse_smart("db.host=localhost\ndb.port=5432").expect("properties"),
        serde_json::json!({"db": {"host": "localhost", "port": "5432"}})
    );
    assert_eq!(
        parse_smart("page=1&q=hello").expect("url"),
        serde_json::json!({"page": "1", "q": "hello"})
    );
}

#[test]
fn parse_smart_keeps_json_arrays_and_json_strings() {
    assert_eq!(
        parse_smart("[1, 2, 3]").expect("json array"),
        serde_json::json!([1, 2, 3])
    );
    assert_eq!(
        parse_smart("[1, 2,]").expect("json5 array"),
        serde_json::json!([1, 2])
    );
    assert_eq!(
        parse_smart("\"a=1&b=2\"").expect("json string"),
        serde_json::json!("a=1&b=2")
    );
}

#[test]
fn parse_smart_sniffs_xml_attributes_and_repeated_children() {
    assert_eq!(
        parse_smart("<root id=\"1\"><item>a</item><item>b</item></root>").expect("xml"),
        serde_json::json!({"root": {"@id": "1", "item": ["a", "b"]}})
    );
    assert_eq!(
        parse_smart("<root>a&amp;b&#65;<![CDATA[<raw>]]></root>").expect("xml entities"),
        serde_json::json!({"root": "a&bA<raw>"})
    );
}

#[test]
fn parse_json5_accepts_leading_and_trailing_decimal_points() {
    assert_eq!(
        parse_smart("{ a: .5, b: 5., c: +5, d: 1e3 }").expect("json5 numbers"),
        serde_json::json!({"a": 0.5, "b": 5.0, "c": 5, "d": 1000.0})
    );
}

#[test]
fn parse_smart_handles_json5_literals_and_comments() {
    assert_eq!(
        parse_smart("// leading\n{ key: 'v', neg: -0x10, trailing: [1,], }")
            .expect("json5 extended"),
        serde_json::json!({"key": "v", "neg": -16, "trailing": [1]})
    );
}

#[test]
fn sort_alpha_and_descending() {
    let value = serde_json::json!({"b": 1, "a": 2, "c": {"d": 1, "c": 2}});
    let sorted = sort_json_keys_by(&value, SortMode::Alpha, false);
    let keys: Vec<&String> = sorted.as_object().expect("object").keys().collect();
    assert_eq!(keys, ["a", "b", "c"]);
    let descending = sort_json_keys_by(&value, SortMode::Alpha, true);
    let keys: Vec<&String> = descending.as_object().expect("object").keys().collect();
    assert_eq!(keys, ["c", "b", "a"]);
    assert_eq!(sorted["c"]["c"], 2);
}

#[test]
fn sort_natural_orders_numbers() {
    let value = serde_json::json!({"item10": 1, "item2": 2, "item1": 3});
    let sorted = sort_json_keys_by(&value, SortMode::Natural, false);
    let keys: Vec<&String> = sorted.as_object().expect("object").keys().collect();
    assert_eq!(keys, ["item1", "item2", "item10"]);
}

#[test]
fn sort_length_and_hex() {
    let value = serde_json::json!({"bbb": 1, "a": 2, "cc": 3});
    let sorted = sort_json_keys_by(&value, SortMode::Length, false);
    let keys: Vec<&String> = sorted.as_object().expect("object").keys().collect();
    assert_eq!(keys, ["a", "cc", "bbb"]);

    let value = serde_json::json!({"ff": 1, "0x10": 2, "name": 3, "0a": 4});
    let sorted = sort_json_keys_by(&value, SortMode::Hex, false);
    let keys: Vec<&String> = sorted.as_object().expect("object").keys().collect();
    assert_eq!(keys, ["0a", "0x10", "ff", "name"]);
}

#[test]
fn sort_reverse_keeps_arrays() {
    let value = serde_json::json!({"a": [{"y": 1, "x": 2}], "b": 3});
    let sorted = sort_json_keys_by(&value, SortMode::Reverse, false);
    let keys: Vec<&String> = sorted.as_object().expect("object").keys().collect();
    assert_eq!(keys, ["b", "a"]);
    let item = sorted["a"][0].as_object().expect("object");
    let item_keys: Vec<&String> = item.keys().collect();
    assert_eq!(item_keys, ["x", "y"]);
}

#[test]
fn timestamps_to_dates_converts_seconds_and_millis() {
    let value = serde_json::json!({
        "a": 1_700_000_000_i64,
        "b": "1700000000000",
        "c": 42,
        "d": "text"
    });
    let (converted, count) = timestamps_to_dates(&value);
    assert_eq!(count, 2);
    assert!(converted["a"].as_str().expect("date").starts_with("2023-"));
    assert!(converted["b"].as_str().expect("date").starts_with("2023-"));
    assert_eq!(converted["c"], 42);
    assert_eq!(converted["d"], "text");
}

#[test]
fn derive_title_uses_first_non_empty_line() {
    assert_eq!(
        derive_title_from_content("\n\n  {\"name\": \"Alice\"}\n"),
        Some(String::from("{\"name\": \"Alice\"}"))
    );
    assert_eq!(derive_title_from_content("   \n\t"), None);
    // 首行未超过 3 个字符不派生
    assert_eq!(derive_title_from_content("{"), None);
    assert_eq!(derive_title_from_content("abc"), None);
    assert_eq!(
        derive_title_from_content("[1, 2]"),
        Some(String::from("[1, 2]"))
    );
}

#[test]
fn derive_title_truncates_long_lines() {
    let line = "x".repeat(40);
    let title = derive_title_from_content(&line).expect("title");
    assert_eq!(title.chars().count(), 33);
    assert!(title.ends_with('…'));
}

fn history_entry(id: &str, content: &str, saved_at_ms: i64, pinned: bool) -> JsonHistoryEntry {
    JsonHistoryEntry {
        id: id.to_string(),
        title: derive_title_from_content(content).unwrap_or_else(|| String::from("json")),
        content: content.to_string(),
        saved_at_ms,
        pinned,
    }
}

#[test]
fn record_history_dedupes_identical_content() {
    let mut history = vec![
        history_entry("b", "{\"b\": 1}", 1_000, false),
        history_entry("a", "{\"a\": 1}", 2_000, false),
    ];
    assert!(record_history(
        &mut history,
        "{\"b\": 1}",
        3_000,
        "c".into()
    ));
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].id, "b");
    assert_eq!(history[0].saved_at_ms, 3_000);
    assert_eq!(history[1].id, "a");
}

#[test]
fn record_history_coalesces_within_window() {
    let mut history = vec![history_entry("a", "{\"a\": 1}", 1_000, false)];
    assert!(record_history(
        &mut history,
        "{\"a\": 2}",
        1_000 + HISTORY_COALESCE_WINDOW_MS,
        "b".into()
    ));
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].id, "a");
    assert_eq!(history[0].content, "{\"a\": 2}");
}

#[test]
fn record_history_adds_after_window() {
    let mut history = vec![history_entry("a", "{\"a\": 1}", 1_000, false)];
    assert!(record_history(
        &mut history,
        "{\"a\": 2}",
        1_000 + HISTORY_COALESCE_WINDOW_MS + 1,
        "b".into()
    ));
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].id, "b");
    assert_eq!(history[1].id, "a");
}

#[test]
fn record_history_never_overwrites_pinned_newest() {
    let mut history = vec![history_entry("a", "{\"a\": 1}", 1_000, true)];
    assert!(record_history(
        &mut history,
        "{\"a\": 2}",
        2_000,
        "b".into()
    ));
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].id, "b");
    assert_eq!(history[1].content, "{\"a\": 1}");
}

#[test]
fn record_history_caps_unpinned_entries() {
    // 列表按「最新在前」存储：index 0 是 id-49，末尾 id-0 是最旧条目。
    let mut history: Vec<JsonHistoryEntry> = (0..MAX_HISTORY_ITEMS)
        .rev()
        .map(|index| {
            history_entry(
                &format!("id-{index}"),
                &format!("{{\"index\": {index}}}"),
                i64::try_from(index).unwrap_or(0),
                false,
            )
        })
        .collect();
    assert!(record_history(
        &mut history,
        "{\"new\": true}",
        10_000,
        "new".into()
    ));
    assert_eq!(history.len(), MAX_HISTORY_ITEMS);
    assert_eq!(history[0].id, "new");
    // 最旧的未固定条目（末尾）被淘汰
    assert!(!history.iter().any(|entry| entry.id == "id-0"));
}

#[test]
fn record_history_cap_keeps_pinned_entries() {
    let mut history: Vec<JsonHistoryEntry> = (0..MAX_HISTORY_ITEMS)
        .rev()
        .map(|index| {
            // 最旧条目固定：裁剪应跳过它，淘汰 id-1
            history_entry(
                &format!("id-{index}"),
                &format!("{{\"index\": {index}}}"),
                i64::try_from(index).unwrap_or(0),
                index == 0,
            )
        })
        .collect();
    assert!(record_history(
        &mut history,
        "{\"new\": true}",
        10_000,
        "new".into()
    ));
    assert_eq!(history.len(), MAX_HISTORY_ITEMS);
    assert!(history.iter().any(|entry| entry.id == "id-0"));
    assert!(!history.iter().any(|entry| entry.id == "id-1"));
}

#[test]
fn record_history_skips_empty_and_oversized_content() {
    let mut history = Vec::new();
    assert!(!record_history(&mut history, "   \n", 1, "a".into()));
    let oversized = format!("\"{}\"", "x".repeat(MAX_HISTORY_ITEM_CHARS));
    assert!(!record_history(&mut history, &oversized, 1, "a".into()));
    assert!(history.is_empty());
}

#[test]
fn normalize_history_filters_invalid_items() {
    let raw = serde_json::json!([
        {"id": "a", "content": "{\"a\": 1}", "savedAtMs": 42, "pinned": true},
        {"id": "b", "content": "{\"b\": 2}", "timestamp": 7},
        {"id": "", "content": "x"},
        {"id": "c"},
        "not-an-object",
    ]);
    let history = normalize_history(Some(&raw));
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].id, "a");
    assert_eq!(history[0].saved_at_ms, 42);
    assert!(history[0].pinned);
    assert_eq!(history[1].id, "b");
    assert_eq!(history[1].saved_at_ms, 7);
    assert!(!history[1].pinned);
    // 缺标题时由内容派生
    assert_eq!(history[1].title, "{\"b\": 2}");
    assert!(normalize_history(Some(&serde_json::json!({"id": "a"}))).is_empty());
    assert!(normalize_history(None).is_empty());
}

#[test]
fn relative_time_labels_switch_units() {
    assert_eq!(relative_time_label(1_000, 13_000), "12s");
    assert_eq!(relative_time_label(1_000, 181_000), "3m");
    assert_eq!(relative_time_label(1_000, 7_201_000), "2h");
    assert_eq!(relative_time_label(1_000, 259_201_000), "3d");
    assert_eq!(relative_time_label(5_000, 1_000), "0s");
}

#[test]
fn indent_choice_reads_number_and_object_shapes() {
    let numeric = serde_json::json!({"values": {"indent": 4}});
    assert_eq!(
        indent_choice_from_prefs(Some(&numeric)),
        IndentChoice {
            size: 4,
            use_tabs: false
        }
    );

    let object = serde_json::json!({
        "values": {"indent": {"useTabs": true, "size": 8}}
    });
    assert_eq!(
        indent_choice_from_prefs(Some(&object)),
        IndentChoice {
            size: 8,
            use_tabs: true
        }
    );

    let invalid = serde_json::json!({"values": {"indent": {"useTabs": "yes", "size": 99}}});
    assert_eq!(
        indent_choice_from_prefs(Some(&invalid)),
        IndentChoice::default()
    );
    assert_eq!(indent_choice_from_prefs(None), IndentChoice::default());
}

#[test]
fn indent_option_round_trips_through_index() {
    for option in ["2", "4", "8", "Tab"] {
        let choice = parse_indent_option(Some(option));
        let index = indent_option_index(choice);
        let labels = ["2", "4", "8", "Tab"];
        assert_eq!(labels[index], option);
    }
    assert_eq!(parse_indent_option(Some("7")), IndentChoice::default());
    assert_eq!(parse_indent_option(None), IndentChoice::default());
}

#[test]
fn precision_scan_flags_large_integers() {
    let issues = find_json_precision_issues("{\"a\": 9007199254740993}");
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].raw, "9007199254740993");
    assert_eq!(issues[0].kind, PrecisionKind::BigInt);
    assert_eq!((issues[0].line, issues[0].column), (1, 7));

    // 2^53 - 1 是安全整数，不告警
    assert!(find_json_precision_issues("{\"a\": 9007199254740991}").is_empty());
}

#[test]
fn precision_scan_flags_long_decimals_and_exponents() {
    let decimals = find_json_precision_issues("[0.123456789012345678]");
    assert_eq!(decimals.len(), 1);
    assert_eq!(decimals[0].kind, PrecisionKind::Decimal);

    // 17 位有效数字仍在 f64 精度内
    assert!(find_json_precision_issues("[1.2345678901234567]").is_empty());

    let exponent = find_json_precision_issues("[1e400, 1E-400]");
    assert_eq!(exponent.len(), 2);
    assert!(
        exponent
            .iter()
            .all(|issue| issue.kind == PrecisionKind::BigInt)
    );
    assert!(find_json_precision_issues("[1e308]").is_empty());
}

#[test]
fn precision_scan_skips_string_contents_and_tracks_positions() {
    let issues = find_json_precision_issues(
        "{\n  \"text\": \"9007199254740993\",\n  \"n\": 9007199254740993\n}",
    );
    assert_eq!(issues.len(), 1);
    assert_eq!((issues[0].line, issues[0].column), (3, 8));
}

#[test]
fn precision_scan_caps_reported_issues() {
    let content = serde_json::Value::Array(
        (0..25)
            .map(|_| serde_json::json!(9_007_199_254_740_993_i64))
            .collect(),
    );
    let issues = find_json_precision_issues(&content.to_string());
    assert_eq!(issues.len(), MAX_PRECISION_ISSUES);
}

#[test]
fn jmespath_engine_is_available_in_this_build() {
    // jmespath 已在 Cargo.toml / Cargo.lock 中，查询视图启用双引擎。
    assert!(jmespath_available());

    let data = serde_json::json!({"store": {"book": [{"title": "A"}, {"title": "B"}]}});
    let expression = jmespath::compile("store.book[0].title").expect("compile jmespath");
    let found = expression.search(&data).expect("run jmespath");
    let value = serde_json::to_value(&*found).expect("serialize jmespath result");
    assert_eq!(value, serde_json::json!("A"));
}

#[test]
#[ignore = "perf probe: 手动运行记录前后耗时"]
fn json5_large_array_parse_probe() {
    let count = 20_000;
    let mut input = String::with_capacity(count * 6 + 2);
    input.push('[');
    for index in 0..count {
        if index > 0 {
            input.push(',');
        }
        input.push_str(&index.to_string());
    }
    input.push(']');
    let start = std::time::Instant::now();
    let value = parse_json5(&input).expect("json5 array");
    let elapsed = start.elapsed();
    assert_eq!(value.as_array().map(Vec::len), Some(count));
    eprintln!("json5_large_array_parse_probe: {count} elements in {elapsed:?}");
}

#[test]
fn dates_to_timestamps_ignores_plain_text() {
    let value = serde_json::json!({
        "a": "2023-11-14 22:13:20",
        "b": "2023-11-14",
        "c": 5,
        "d": "Mar 15 2020"
    });
    let (converted, count) = dates_to_timestamps(&value);
    assert_eq!(count, 1);
    let millis = converted["a"].as_i64().expect("timestamp");
    let (round_trip, _) = timestamps_to_dates(&Value::Number(millis.into()));
    assert_eq!(round_trip, "2023-11-14 22:13:20");
    assert_eq!(converted["b"], "2023-11-14");
    assert_eq!(converted["d"], "Mar 15 2020");
}
