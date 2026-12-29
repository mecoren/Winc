//! `JSONPath` / `JMESPath` 查询：对 JSON 值执行表达式，返回结果条数与格式化文本。
//!
//! 语义与 qraft 的查询视图一致：`JSONPath` 始终返回数组（与 Tauri `JSONPath({ wrap: true })`
//! 对齐），`JMESPath` 返回表达式求值结果；两者都以 pretty-printed JSON 展示。

use serde_json::Value;

/// 查询引擎。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum QueryEngine {
    /// `JSONPath`（`jsonpath-rust`）。
    #[default]
    JsonPath,
    /// `JMESPath`（`jmespath`）。
    JmesPath,
}

/// 查询成功的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryOutcome {
    /// 结果条数：JSONPath 为匹配个数；JMESPath 为结果数组长度，非数组算 1 条。
    pub count: usize,
    /// 结果的 pretty-printed JSON 文本。
    pub text: String,
}

/// 查询失败原因：表达式无法解析或求值失败，消息由引擎给出。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryError {
    /// 引擎返回的错误文本。
    pub message: String,
}

impl std::fmt::Display for QueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for QueryError {}

/// 用 `engine` 在 `value` 上执行 `expression`。
///
/// # Errors
///
/// 表达式语法错误或求值失败时返回 [`QueryError`]。
pub fn run(
    value: &Value,
    expression: &str,
    engine: QueryEngine,
) -> Result<QueryOutcome, QueryError> {
    match engine {
        QueryEngine::JmesPath => run_jmespath(value, expression),
        QueryEngine::JsonPath => run_jsonpath(value, expression),
    }
}

/// 执行 `JMESPath` 查询。
fn run_jmespath(value: &Value, expression: &str) -> Result<QueryOutcome, QueryError> {
    let compiled = jmespath::compile(expression).map_err(|error| QueryError {
        message: error.to_string(),
    })?;
    let found = compiled.search(value).map_err(|error| QueryError {
        message: error.to_string(),
    })?;
    let variable: &jmespath::Variable = &found;
    let result = serde_json::to_value(variable).unwrap_or(Value::Null);
    let count = result.as_array().map_or(1, Vec::len);
    let text = serde_json::to_string_pretty(&result).unwrap_or_else(|_| result.to_string());
    Ok(QueryOutcome { count, text })
}

/// 执行 `JSONPath` 查询；结果统一包装为数组。
fn run_jsonpath(value: &Value, expression: &str) -> Result<QueryOutcome, QueryError> {
    use jsonpath_rust::JsonPath as _;

    let found = value.query(expression).map_err(|error| QueryError {
        message: error.to_string(),
    })?;
    let count = found.len();
    let result = Value::Array(found.into_iter().cloned().collect());
    let text = serde_json::to_string_pretty(&result).unwrap_or_else(|_| result.to_string());
    Ok(QueryOutcome { count, text })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn store() -> Value {
        json!({
            "store": {
                "book": [
                    {"title": "A", "price": 10},
                    {"title": "B", "price": 20}
                ],
                "bicycle": {"color": "red", "price": 100}
            }
        })
    }

    #[test]
    fn jsonpath_returns_wrapped_array_with_count() {
        let outcome =
            run(&store(), "$.store.book[*].title", QueryEngine::JsonPath).expect("jsonpath query");
        assert_eq!(outcome.count, 2);
        assert_eq!(outcome.text, "[\n  \"A\",\n  \"B\"\n]");
    }

    #[test]
    fn jsonpath_recursive_descent_finds_all_prices() {
        let outcome = run(&store(), "$..price", QueryEngine::JsonPath).expect("recursive query");
        assert_eq!(outcome.count, 3);
        assert_eq!(outcome.text, "[\n  10,\n  20,\n  100\n]");
    }

    #[test]
    fn jsonpath_invalid_expression_is_an_error() {
        assert!(run(&store(), "$[", QueryEngine::JsonPath).is_err());
    }

    #[test]
    fn jmespath_returns_pretty_value_and_count() {
        let outcome =
            run(&store(), "store.book[0].title", QueryEngine::JmesPath).expect("jmespath query");
        assert_eq!(outcome.count, 1);
        assert_eq!(outcome.text, "\"A\"");
    }

    #[test]
    fn jmespath_array_result_counts_elements() {
        let outcome = run(&store(), "store.book[*].title", QueryEngine::JmesPath)
            .expect("jmespath array query");
        assert_eq!(outcome.count, 2);
        assert_eq!(outcome.text, "[\n  \"A\",\n  \"B\"\n]");
    }

    #[test]
    fn jmespath_invalid_expression_is_an_error() {
        assert!(run(&store(), "store.book[", QueryEngine::JmesPath).is_err());
    }

    #[test]
    fn no_matches_returns_empty_array() {
        let outcome = run(&store(), "$.missing", QueryEngine::JsonPath).expect("empty query");
        assert_eq!(outcome.count, 0);
        assert_eq!(outcome.text, "[]");
    }
}
