//! Regex Lab 的快速参考与常用模板数据（对齐 qraft 的 `quick-reference.ts` 与
//! `regex-templates.json`）。数据只含纯文本，界面层负责绘制、过滤与插入。

/// 一个快速参考条目。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReferenceToken {
    /// 语法（显示并插入到 pattern）。
    pub syntax: &'static str,
    /// 中文说明。
    pub zh: &'static str,
    /// 英文说明。
    pub en: &'static str,
    /// 插入后光标相对 token 起点的字符偏移；`None` 放在末尾。
    pub cursor_offset: Option<usize>,
}

/// 一组快速参考条目。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReferenceCategory {
    /// 稳定标识。
    pub id: &'static str,
    /// 中文分类名。
    pub zh: &'static str,
    /// 英文分类名。
    pub en: &'static str,
    /// 条目列表。
    pub tokens: &'static [ReferenceToken],
}

const fn token(
    syntax: &'static str,
    zh: &'static str,
    en: &'static str,
    cursor_offset: Option<usize>,
) -> ReferenceToken {
    ReferenceToken {
        syntax,
        zh,
        en,
        cursor_offset,
    }
}

/// 快速参考分类与条目，顺序与 qraft 一致。
pub const QUICK_REFERENCE: &[ReferenceCategory] = &[
    ReferenceCategory {
        id: "common",
        zh: "常用 Token",
        en: "Common tokens",
        tokens: &[
            token(
                "^",
                "任何字符串开头(m 标志下为行首)",
                "Start of string (per line with m flag)",
                None,
            ),
            token(
                "$",
                "任何字符串结尾(m 标志下为行尾)",
                "End of string (per line with m flag)",
                None,
            ),
            token(
                ".",
                "任意字符(不含换行,除非 s 标志)",
                "Any character except newline (unless s flag)",
                Some(0),
            ),
            token("a", "字符 a", "The character a", None),
            token("ab", "字符串 ab", "The string ab", None),
            token("a|b", "a 或 b", "a or b", None),
            token("a*", "0 或多个 a(贪婪)", "0 or more a (greedy)", None),
            token("a+", "1 或多个 a(贪婪)", "1 or more a (greedy)", None),
            token("a?", "0 或 1 个 a(贪婪)", "0 or 1 a (greedy)", None),
            token(
                "[abc]",
                "a、b 或 c 任一字符",
                "Any of characters a, b, or c",
                None,
            ),
            token(
                "[^abc]",
                "除 a、b、c 以外的字符",
                "Any character except a, b, c",
                None,
            ),
            token(
                "[a-z]",
                "a 到 z 之间的字符",
                "Characters between a and z",
                None,
            ),
            token(
                "\\d",
                "数字 [0-9](Unicode 模式下含全角数字)",
                "Digits [0-9]",
                None,
            ),
            token(
                "\\w",
                "单词字符 [A-Za-z0-9_]",
                "Word characters [A-Za-z0-9_]",
                None,
            ),
            token(
                "\\s",
                "空白 [\\t\\n\\u{000b}\\f\\r ]",
                "Whitespace [\\t\\n\\u{000b}\\f\\r ]",
                None,
            ),
        ],
    },
    ReferenceCategory {
        id: "general",
        zh: "通用 Token",
        en: "General tokens",
        tokens: &[
            token(
                "(?:foo)",
                "非捕获组:分组但不捕获",
                "Non-capturing group: groups without capture",
                None,
            ),
            token(
                "(foo)",
                "捕获组:捕获匹配文本",
                "Capturing group: captures the match",
                None,
            ),
            token("\\b", "ASCII 单词边界", "ASCII word boundary", None),
            token(
                "\\A",
                "输入开头(不受 m 影响)",
                "Start of input (unaffected by m)",
                None,
            ),
            token(
                "\\z",
                "输入结尾(不受 m 影响)",
                "End of input (unaffected by m)",
                None,
            ),
        ],
    },
    ReferenceCategory {
        id: "anchors",
        zh: "锚点",
        en: "Anchors",
        tokens: &[
            token(
                "^",
                "任何字符串开头(m 标志下为行首)",
                "Start of string (per line with m flag)",
                None,
            ),
            token(
                "$",
                "任何字符串结尾(m 标志下为行尾)",
                "End of string (per line with m flag)",
                None,
            ),
            token(
                "\\A",
                "输入开头(不受 m 影响)",
                "Start of input (unaffected by m)",
                None,
            ),
            token(
                "\\z",
                "输入结尾(不受 m 影响)",
                "End of input (unaffected by m)",
                None,
            ),
            token("\\b", "ASCII 单词边界", "ASCII word boundary", None),
            token(
                "\\B",
                "非 ASCII 单词边界",
                "Not an ASCII word boundary",
                None,
            ),
            token(
                "\\b{start}",
                "Unicode 起始单词边界(Rust 扩展)",
                "Unicode start word boundary (Rust ext.)",
                None,
            ),
            token(
                "\\b{end}",
                "Unicode 结束单词边界(Rust 扩展)",
                "Unicode end word boundary (Rust ext.)",
                None,
            ),
            token(
                "\\b{start-half}",
                "Unicode 起始半边单词边界(Rust 扩展)",
                "Unicode start-half word boundary (Rust ext.)",
                None,
            ),
            token(
                "\\b{end-half}",
                "Unicode 结束半边单词边界(Rust 扩展)",
                "Unicode end-half word boundary (Rust ext.)",
                None,
            ),
        ],
    },
    ReferenceCategory {
        id: "meta",
        zh: "元字符序列",
        en: "Meta sequences",
        tokens: &[
            token(
                "\\d",
                "数字 [0-9](Unicode 模式下含全角数字)",
                "Digits [0-9]",
                None,
            ),
            token("\\D", "非数字", "Non-digits", None),
            token(
                "\\w",
                "单词字符 [A-Za-z0-9_]",
                "Word characters [A-Za-z0-9_]",
                None,
            ),
            token("\\W", "非单词字符", "Non-word characters", None),
            token(
                "\\s",
                "空白 [\\t\\n\\u{000b}\\f\\r ]",
                "Whitespace [\\t\\n\\u{000b}\\f\\r ]",
                None,
            ),
            token("\\S", "非空白", "Non-whitespace", None),
            token(
                "\\pN",
                "Unicode 单字母属性(如数字)",
                "Unicode one-letter property",
                None,
            ),
            token(
                "\\p{Greek}",
                "Unicode 命名属性(希腊字母)",
                "Unicode named property (Greek)",
                None,
            ),
            token(
                "[[:alpha:]]",
                "ASCII 字母类 [A-Za-z]",
                "ASCII letters [A-Za-z]",
                None,
            ),
            token(
                "[[:digit:]]",
                "ASCII 数字类 [0-9]",
                "ASCII digits [0-9]",
                None,
            ),
            token(
                "[[:alnum:]]",
                "ASCII 字母 + 数字",
                "ASCII letters + digits",
                None,
            ),
            token("[[:space:]]", "ASCII 空白", "ASCII whitespace", None),
            token("[[:punct:]]", "ASCII 标点", "ASCII punctuation", None),
        ],
    },
    ReferenceCategory {
        id: "quantifiers",
        zh: "量词",
        en: "Quantifiers",
        tokens: &[
            token("a*", "0 或多个 a(贪婪)", "0 or more a (greedy)", None),
            token("a+", "1 或多个 a(贪婪)", "1 or more a (greedy)", None),
            token("a?", "0 或 1 个 a(贪婪)", "0 or 1 a (greedy)", None),
            token("a{3}", "恰好 3 个 a", "Exactly 3 a", None),
            token("a{3,}", "至少 3 个 a", "At least 3 a", None),
            token("a{3,6}", "3 到 6 个 a", "3 to 6 a", None),
            token("a*?", "0 或多个 a(惰性)", "0 or more a (lazy)", None),
            token("a+?", "1 或多个 a(惰性)", "1 or more a (lazy)", None),
            token("a??", "0 或 1 个 a(惰性)", "0 or 1 a (lazy)", None),
            token("a{3,6}?", "3 到 6 个 a(惰性)", "3 to 6 a (lazy)", None),
        ],
    },
    ReferenceCategory {
        id: "groups",
        zh: "分组构造",
        en: "Group constructs",
        tokens: &[
            token(
                "(…)",
                "捕获组:捕获匹配文本",
                "Capturing group: captures the match",
                Some(1),
            ),
            token(
                "(?:…)",
                "非捕获组:分组但不捕获",
                "Non-capturing group: groups without capture",
                Some(3),
            ),
            token(
                "(?<name>…)",
                "命名捕获组(Rust/JS/PCRE2 风格)",
                "Named capturing group (Rust/JS/PCRE2 style)",
                Some(7),
            ),
            token(
                "(?P<name>…)",
                "命名捕获组(Python 风格)",
                "Named capturing group (Python style)",
                Some(8),
            ),
            token(
                "(?i)",
                "内联标志:作用于其后的模式",
                "Inline flags: apply to the rest of the pattern",
                None,
            ),
            token(
                "(?i:…)",
                "带 i 标志的非捕获组",
                "Non-capturing group with i flag",
                Some(4),
            ),
            token(
                "(?s:…)",
                "带 s 标志(点号匹配换行)的非捕获组",
                "Non-capturing group with s flag (dot matches newline)",
                Some(4),
            ),
            token(
                "(?-i:…)",
                "关闭标志的非捕获组",
                "Non-capturing group that turns flags off",
                Some(5),
            ),
        ],
    },
    ReferenceCategory {
        id: "classes",
        zh: "字符类",
        en: "Character classes",
        tokens: &[
            token(
                "[abc]",
                "a、b 或 c 任一字符",
                "Any of characters a, b, or c",
                None,
            ),
            token(
                "[^abc]",
                "除 a、b、c 以外的字符",
                "Any character except a, b, c",
                None,
            ),
            token(
                "[a-z]",
                "a 到 z 之间的字符",
                "Characters between a and z",
                None,
            ),
            token("[a-zA-Z]", "英文字母 a-z / A-Z", "Letters a-z / A-Z", None),
            token(
                "[\\d\\w]",
                "类内简写:数字或单词字符",
                "Shorthands inside class: digits or word chars",
                None,
            ),
            token(
                "[[:alpha:][:digit:]]",
                "类内 ASCII 类组合",
                "ASCII classes nested inside class",
                None,
            ),
            token(
                "[\\p{Greek}]",
                "类内 Unicode 属性",
                "Unicode property nested inside class",
                None,
            ),
            token(
                "[a-y&&xyz]",
                "交集:a-y 与 xyz 的公共字符(Rust 扩展)",
                "Intersection of a-y and xyz (Rust ext.)",
                None,
            ),
            token(
                "[a-z--aeiou]",
                "差集:a-z 去掉元音(Rust 扩展)",
                "a-z minus vowels (Rust ext.)",
                None,
            ),
            token(
                "[a-f~~d-c]",
                "对称差:仅在其中一个集合的字符(Rust 扩展)",
                "In exactly one of the sets (Rust ext.)",
                None,
            ),
        ],
    },
    ReferenceCategory {
        id: "flags",
        zh: "标志位",
        en: "Flags/modifiers",
        tokens: &[
            token(
                "g",
                "全局搜索(JS 概念;本引擎恒为全局,忽略)",
                "Global search (JS-only; engine is always global)",
                None,
            ),
            token("i", "忽略大小写", "Case insensitive", None),
            token("m", "^ 与 $ 按行匹配", "^ and $ match per line", None),
            token("s", ". 匹配换行符", ". matches newline", None),
            token(
                "x",
                "忽略模式空白与 # 注释",
                "Ignore whitespace and # comments",
                None,
            ),
            token(
                "U",
                "交换贪婪语义(x* 等价 x*?)",
                "Swap greed (x* behaves like x*?)",
                None,
            ),
            token(
                "u",
                "Unicode(JS 概念;本引擎恒开,忽略)",
                "Unicode (JS-only; always on)",
                None,
            ),
            token(
                "y",
                "粘性匹配(JS 特有,忽略)",
                "Sticky, JS-only (ignored)",
                None,
            ),
            token("R", "CRLF 模式(Rust 扩展)", "CRLF mode (Rust ext.)", None),
        ],
    },
    ReferenceCategory {
        id: "substitution",
        zh: "替换",
        en: "Substitution",
        tokens: &[
            token("$1", "第 1 个捕获组", "1st capture group", None),
            token("$<name>", "命名捕获组", "Named capture group", None),
            token(
                "${name}",
                "命名捕获组(花括号形式)",
                "Named capture group (brace form)",
                None,
            ),
            token("$0", "整体匹配", "Whole match", None),
            token("$$", "字面量 $", "Literal dollar", None),
        ],
    },
];

/// 一个常用正则模板。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegexTemplate {
    /// 正则表达式。
    pub pattern: &'static str,
    /// 标志位（如 `gi`）。
    pub flags: &'static str,
    /// 中文说明。
    pub zh: &'static str,
    /// 英文说明。
    pub en: &'static str,
    /// 应用模板时写入测试文本的样例。
    pub sample: &'static str,
}

/// 一组常用模板。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TemplateCategory {
    /// 稳定标识。
    pub id: &'static str,
    /// 中文分类名。
    pub zh: &'static str,
    /// 英文分类名。
    pub en: &'static str,
    /// 模板列表。
    pub templates: &'static [RegexTemplate],
}

/// 常用正则模板，顺序与 qraft 的 `regex-templates.json` 一致。
pub const TEMPLATES: &[TemplateCategory] = &[
    TemplateCategory {
        id: "web",
        zh: "网址与邮箱",
        en: "Web & Email",
        templates: &[
            RegexTemplate {
                pattern: r#"https?://[^\s<>"')]+"#,
                flags: "gi",
                zh: "HTTP/HTTPS 网址",
                en: "HTTP/HTTPS URL",
                sample: "官网 https://example.com/docs 与镜像 http://mirror.example.org 均可访问",
            },
            RegexTemplate {
                pattern: r"[\w.+-]+@[\w-]+\.[\w.]+",
                flags: "gi",
                zh: "电子邮箱地址",
                en: "Email address",
                sample: "联系人:alice@example.com,备用 bob.smith+tag@sub.example.co.uk",
            },
            RegexTemplate {
                pattern: r"^https?://([^/:]+)",
                flags: "gm",
                zh: "提取网址域名",
                en: "Extract domain from URL",
                sample: "https://api.example.com/v1\nhttp://mirror.example.org:8080/list\nhttps://127.0.0.1/debug",
            },
            RegexTemplate {
                pattern: r"^(?:\d{1,3}\.){3}\d{1,3}$",
                flags: "gm",
                zh: "IPv4 地址(按行校验)",
                en: "IPv4 address (per-line validation)",
                sample: "192.168.1.1\n10.0.0.256\n255.255.255.255\nnot-an-ip",
            },
            RegexTemplate {
                pattern: r"<([a-z][\w-]*)(?:\s[^>]*)?>((?s:.*?))</([a-z][\w-]*)>",
                flags: "gi",
                zh: "成对 HTML 标签(含中间内容)",
                en: "Paired HTML tags with content",
                sample: "<div class=\"box\">内容</div><p>段落</p><img src=\"a.png\"><br/>",
            },
        ],
    },
    TemplateCategory {
        id: "datetime",
        zh: "日期与时间",
        en: "Date & Time",
        templates: &[
            RegexTemplate {
                pattern: r"\d{4}-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])",
                flags: "g",
                zh: "ISO 日期(YYYY-MM-DD,校验月日范围)",
                en: "ISO date (YYYY-MM-DD, validates ranges)",
                sample: "发布于 2026-09-13,草稿日期 2026-9-3,截止 2026-12-31",
            },
            RegexTemplate {
                pattern: r"\d{4}-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])[T ](0\d|1\d|2[0-3]):[0-5]\d(?::[0-5]\d)?",
                flags: "g",
                zh: "ISO 日期时间(校验时分范围)",
                en: "ISO date-time (validates hour/minute)",
                sample: "创建 2026-09-13T09:30:00,更新 2026-09-12 23:59,错误示例 2026-09-13 24:00",
            },
            RegexTemplate {
                pattern: r"([01]\d|2[0-3]):[0-5]\d(:[0-5]\d)?",
                flags: "g",
                zh: "24 小时制时间(HH:mm[:ss])",
                en: "24-hour time (HH:mm[:ss])",
                sample: "上班 09:00,午休 12:30:45,加班到 23:59,非法 24:00",
            },
            RegexTemplate {
                pattern: r"([A-Z][a-z]+\s+\d{1,2},?\s+\d{4})",
                flags: "g",
                zh: "英文长格式日期(March 3, 2025)",
                en: "English long date (March 3, 2025)",
                sample: "Meeting on Monday, March 3, 2025 was moved to Friday, December 19, 2026.",
            },
        ],
    },
    TemplateCategory {
        id: "number",
        zh: "数字",
        en: "Numbers",
        templates: &[
            RegexTemplate {
                pattern: r"[+-]?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?",
                flags: "g",
                zh: "整数 / 浮点 / 科学计数法",
                en: "Integer / float / scientific notation",
                sample: "整数 42,负数 -7,浮点 3.14,科学计数 6.02e23,-0.5E-3",
            },
            RegexTemplate {
                pattern: r"[+-]?\d{1,3}(?:,\d{3})*(?:\.\d+)?",
                flags: "g",
                zh: "千分位分隔数字(1,234.50)",
                en: "Thousands-separated number (1,234.50)",
                sample: "单价 1,234.50,总量 12,345,678,不带分隔符 1234567",
            },
            RegexTemplate {
                pattern: r"\b\d+(?:\.\d{1,2})?\b",
                flags: "g",
                zh: "金额数字(至多两位小数)",
                en: "Monetary amount (up to 2 decimals)",
                sample: "合计 ¥1299.50 与 $99.99,以及 49.999 这类需警惕的写法",
            },
            RegexTemplate {
                pattern: r"\b0x[0-9a-fA-F]+\b",
                flags: "g",
                zh: "十六进制字面量(0xFF)",
                en: "Hexadecimal literal (0xFF)",
                sample: "颜色 #FFFFFF(非 0x),掩码 0xFF,字节 0xC0A8,变量 0x1G 无效",
            },
            RegexTemplate {
                pattern: r"^(?:-?\d+|-?\d+\.\d+|-?\d+\.?\d*([eE][+-]?\d+)?)$",
                flags: "gm",
                zh: "整行是否为数字",
                en: "Line is a valid number",
                sample: "3.14\n-42\n1e10\n.\nabc",
            },
        ],
    },
    TemplateCategory {
        id: "text",
        zh: "文本处理",
        en: "Text Processing",
        templates: &[
            RegexTemplate {
                pattern: r"[\u{4e00}-\u{9fff}]+",
                flags: "g",
                zh: "连续中文文本",
                en: "Consecutive CJK text",
                sample: "Hello 世界,RegEx 工具箱第 2 版上线。",
            },
            RegexTemplate {
                pattern: r"\b[\w-]+\b",
                flags: "g",
                zh: "英文单词(连字符词)",
                en: "English word (hyphenated)",
                sample: "The quick-brown fox jumps over the lazy dog.",
            },
            RegexTemplate {
                pattern: r",[ \t]+|(?:[ \t])+,|;[ \t]*",
                flags: "gm",
                zh: "标点周边空白(逗号后/分号前后)",
                en: "Whitespace around punctuation (after comma / around semicolon)",
                sample: "a , b , c ;  d\n,开头,  结尾  ;",
            },
            RegexTemplate {
                pattern: r"[ \t]+$",
                flags: "gm",
                zh: "行尾空白(清理用)",
                en: "Trailing whitespace (for cleanup)",
                sample: "first line   \nsecond line\t\nno-trailing  ",
            },
        ],
    },
    TemplateCategory {
        id: "code",
        zh: "代码",
        en: "Code",
        templates: &[
            RegexTemplate {
                pattern: r#""(?:[^"\\]|\\.)*""#,
                flags: "g",
                zh: "双引号字符串(含转义)",
                en: "Double-quoted string (with escapes)",
                sample: "name = \"John \\\"Ace\\\" Smith\"; path = \"C:\\\\tools\"; broken = \"abc",
            },
            RegexTemplate {
                pattern: r"//.*$",
                flags: "gm",
                zh: "行注释(// 开头)",
                en: "Line comment (// prefix)",
                sample: "int x = 1; // 初始化\n// 整行注释\nint y = 2; /* 块注释不算 */",
            },
            RegexTemplate {
                pattern: r"/\*[\s\S]*?\*/",
                flags: "g",
                zh: "块注释(/* ... */)",
                en: "Block comment (/* ... */)",
                sample: "前文 /* 多行\n注释 */ 后文 /* 单行 */ 结束",
            },
            RegexTemplate {
                pattern: r"^(?:export\s+)?(?:async\s+)?function\s+([A-Za-z_$][\w$]*)",
                flags: "gm",
                zh: "JavaScript 函数声明",
                en: "JavaScript function declaration",
                sample: "function add(a, b) {}\nasync function fetchData() {}\nexport function util() {}\nconst arrow = () => {}",
            },
            RegexTemplate {
                pattern: r"fn\s+([A-Za-z_][\w]*)",
                flags: "g",
                zh: "Rust 函数定义",
                en: "Rust function definition",
                sample: "fn main() {}\npub fn run() {}\nlet closure = |x| x;",
            },
            RegexTemplate {
                pattern: r"^(\s*)(?:#|//)\s*(.*)$",
                flags: "gm",
                zh: "注释行(# 或 //,提取内容)",
                en: "Comment line (# or //, extracts content)",
                sample: "# 注释行\n代码行\n  // 缩进注释\n正文",
            },
        ],
    },
];

/// 模板标志位转为 6 个开关槽位（i/m/s/x/U/R），与界面顺序一致。
#[must_use]
pub fn template_toggles(flags: &str) -> [bool; 6] {
    let mut toggles = [false; 6];
    for (slot, flag) in ['i', 'm', 's', 'x', 'U', 'R'].iter().enumerate() {
        toggles[slot] = flags.contains(*flag);
    }
    toggles
}

/// 在 `current` 的选区 `(start, end)`（字节偏移）处插入 `syntax`，返回新文本与
/// 插入后光标所在字节偏移（光标偏移按 token 的字符位置计算）。
#[must_use]
pub fn insert_token(
    current: &str,
    selection: (usize, usize),
    syntax: &str,
    cursor_offset: usize,
) -> (String, usize) {
    let len = current.len();
    let mut start = selection.0.min(len);
    let mut end = selection.1.min(len);
    if start > end {
        std::mem::swap(&mut start, &mut end);
    }
    while !current.is_char_boundary(start) {
        start -= 1;
    }
    while !current.is_char_boundary(end) {
        end += 1;
    }
    let byte_offset = syntax
        .char_indices()
        .nth(cursor_offset)
        .map_or(syntax.len(), |(index, _)| index);
    let mut next = String::with_capacity(current.len() - (end - start) + syntax.len());
    next.push_str(&current[..start]);
    next.push_str(syntax);
    next.push_str(&current[end..]);
    (next, start + byte_offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_and_templates_match_qraft_counts() {
        assert_eq!(QUICK_REFERENCE.len(), 9);
        let tokens: usize = QUICK_REFERENCE.iter().map(|c| c.tokens.len()).sum();
        assert_eq!(tokens, 85);
        assert_eq!(TEMPLATES.len(), 5);
        let templates: usize = TEMPLATES.iter().map(|c| c.templates.len()).sum();
        assert_eq!(templates, 24);
        assert!(
            QUICK_REFERENCE
                .iter()
                .all(|c| !c.zh.is_empty() && !c.en.is_empty())
        );
        assert!(
            QUICK_REFERENCE
                .iter()
                .flat_map(|c| c.tokens)
                .all(|t| !t.syntax.is_empty() && !t.zh.is_empty() && !t.en.is_empty())
        );
    }

    #[test]
    fn all_templates_compile_with_rust_regex() {
        for category in TEMPLATES {
            for template in category.templates {
                let pattern = format!(
                    "(?{}:{})",
                    template.flags.replacen('g', "", 1),
                    template.pattern
                );
                regex::Regex::new(&pattern).unwrap_or_else(|error| {
                    panic!(
                        "template {} failed to compile: {error} ({pattern})",
                        template.en
                    )
                });
            }
        }
    }

    #[test]
    fn template_toggles_map_flags() {
        assert_eq!(
            template_toggles("gi"),
            [true, false, false, false, false, false]
        );
        assert_eq!(
            template_toggles("gm"),
            [false, true, false, false, false, false]
        );
        assert_eq!(
            template_toggles("gimsxUR"),
            [true, true, true, true, true, true]
        );
    }

    #[test]
    fn insert_token_replaces_selection_and_places_caret() {
        let (text, caret) = insert_token("abXYcd", (2, 4), "(?<name>…)", 7);
        assert_eq!(text, "ab(?<name>…)cd");
        assert_eq!(&text[caret..], ">…)cd");
        let (text, caret) = insert_token("abc", (3, 3), "(…)", 1);
        assert_eq!(text, "abc(…)");
        assert_eq!(&text[caret..], "…)");
    }
}
