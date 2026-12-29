//! JSON 格式化器的纯函数辅助：智能解析、转义 / 去除转义、嵌套展开、排序、时间戳、历史与精度扫描。

mod history;
mod parse;
mod precision;
mod transform;

#[cfg(test)]
mod tests;

pub use history::*;
pub use parse::{detected_format_label, is_json_like, parse_smart};
pub use precision::*;
pub use transform::*;
