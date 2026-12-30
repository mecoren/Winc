//! 通用纯文本工具页：选项由目录声明，输入/输出复用编辑文档，执行函数按工具标识分派。

use super::*;
use winc_toolkit::catalog::Localized;

/// 一个分段选择选项。
pub(crate) struct SimpleOption {
    /// 各选项的本地化名称。
    pub labels: &'static [Localized],
    /// 默认选中的下标。
    pub default: usize,
}

/// 一个单行文本输入选项。
pub(crate) struct SimpleField {
    /// 占位文字。
    pub label: Localized,
    /// 默认值。
    pub default: &'static str,
}

/// 一个通用工具的配置。
pub(crate) struct SimpleSpec {
    /// 顶部的分段选择选项。
    pub options: &'static [SimpleOption],
    /// 顶部的单行文本输入。
    pub fields: &'static [SimpleField],
}

/// 一个开关选项。
pub(crate) struct SimpleToggle {
    /// 开关文字。
    pub label: Localized,
    /// 默认是否开启。
    pub default: bool,
}

/// 一个原生文件选择按钮的配置。
#[derive(Debug, Clone, Copy)]
pub(crate) struct SimplePick {
    /// 是否选择文件夹（否则选择文件）。
    pub folder: bool,
    /// 选中路径写入的字段下标。
    pub field: usize,
    /// 允许的扩展名；空时不筛选。
    pub extensions: &'static [&'static str],
    /// 选中后是否立即执行。
    pub auto_run: bool,
}

/// 通用工具页的附加配置：开关、文件选择与导出。
#[derive(Clone, Copy)]
pub(crate) struct SimpleExtras {
    /// 顶部的开关选项。
    pub toggles: &'static [SimpleToggle],
    /// 原生文件 / 文件夹选择按钮。
    pub pick: Option<SimplePick>,
    /// 输出结果的默认保存文件名；为 `None` 时不显示导出按钮。
    pub save: Option<&'static str>,
}

/// 空的附加配置。
const NO_EXTRAS: SimpleExtras = SimpleExtras {
    toggles: &[],
    pick: None,
    save: None,
};

/// 通用工具配置面板的一行高度（逻辑像素）。
pub(crate) const SIMPLE_ROW_H: f32 = 30.0;
/// 通用工具配置面板的上下留白（逻辑像素）。
pub(crate) const SIMPLE_PAD_Y: f32 = 8.0;
/// 每个配置行的开关数量上限。
pub(crate) const TOGGLES_PER_ROW: usize = 3;
/// 每个配置行的单行输入数量上限。
pub(crate) const FIELDS_PER_ROW: usize = 2;

/// 分段选项的最大数量。
pub(crate) const MAX_CHOICES: usize = 6;
/// 单行文本输入的最大数量。
pub(crate) const MAX_FIELDS: usize = 6;
/// 开关选项的最大数量。
pub(crate) const MAX_TOGGLES: usize = 8;

/// 返回工具配置面板的行数：每个分段选项一行，开关按三个一行，文件选择一行，输入框按两个一行。
pub(crate) fn config_rows(tool_id: &str) -> usize {
    let Some(spec) = spec(tool_id) else {
        return 0;
    };
    let extras = extras(tool_id);
    spec.options.len()
        + extras.toggles.len().div_ceil(TOGGLES_PER_ROW)
        + usize::from(extras.pick.is_some())
        + spec.fields.len().div_ceil(FIELDS_PER_ROW)
}

/// 工具是否在输入或配置变化后自动执行（与 qraft 的实时预览一致）。
pub(crate) fn auto_run(tool_id: &str) -> bool {
    matches!(
        tool_id,
        "gzip_codec"
            | "html_codec"
            | "jwt_parser"
            | "basic_auth_generator"
            | "hmac_generator"
            | "json_minifier"
            | "sql_formatter"
            | "xml_formatter"
            | "yaml_formatter"
            | "toml_formatter"
            | "regex_tester"
            | "lorem_ipsum"
            | "otp_generator"
            | "number_base_converter"
            | "timestamp_converter"
            | "color_converter"
            | "ip_parser"
            | "ipv4_subnet_calculator"
            | "json_csv_converter"
            | "json_array_table"
            | "duplicate_detector"
            | "list_comparer"
            | "cron_parser"
            | "markdown_editor"
    )
}

/// 工具是否不需要输入文本（只根据配置生成结果）。
pub(crate) fn config_only(tool_id: &str) -> bool {
    matches!(
        tool_id,
        "lorem_ipsum"
            | "basic_auth_generator"
            | "otp_generator"
            | "password_generator"
            | "uuid_generator"
            | "ulid_generator"
            | "nanoid_generator"
    )
}

/// 返回工具配置面板的高度（逻辑像素）；没有配置控件时为 `0`。
pub(crate) fn config_h(tool_id: &str) -> f32 {
    let rows = config_rows(tool_id);
    if rows == 0 {
        0.0
    } else {
        rows as f32 * SIMPLE_ROW_H + SIMPLE_PAD_Y * 2.0
    }
}

/// 返回工具的附加配置；没有时返回空配置。
pub(crate) fn extras(tool_id: &str) -> SimpleExtras {
    match tool_id {
        "folder_analyzer" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: true,
                field: 0,
                extensions: &[],
                auto_run: true,
            }),
            save: None,
        },
        "hash_calculator" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &[],
                auto_run: true,
            }),
            save: None,
        },
        "image_metadata" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &["png", "jpg", "jpeg", "gif", "bmp", "webp"],
                auto_run: true,
            }),
            save: None,
        },
        "image_converter" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &["png", "jpg", "jpeg", "webp", "bmp", "gif"],
                auto_run: true,
            }),
            save: None,
        },
        "png_compressor" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &["png"],
                auto_run: true,
            }),
            save: None,
        },
        "color_blindness_simulator" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &["png", "jpg", "jpeg", "webp", "bmp", "gif"],
                auto_run: true,
            }),
            save: None,
        },
        "pdf_editor" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &["pdf"],
                auto_run: true,
            }),
            save: None,
        },
        "office_editor" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &[
                    "docx", "docm", "dotx", "xlsx", "xlsm", "pptx", "pptm", "doc", "xls", "ppt",
                ],
                auto_run: true,
            }),
            save: None,
        },
        "video_to_gif" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &["mp4", "webm", "mov", "mkv", "avi", "gif"],
                auto_run: true,
            }),
            save: None,
        },
        "xml_xsd_tester" => SimpleExtras {
            toggles: &[],
            pick: Some(SimplePick {
                folder: false,
                field: 0,
                extensions: &["xsd"],
                auto_run: true,
            }),
            save: None,
        },
        "password_generator" => SimpleExtras {
            toggles: PASSWORD_TOGGLES,
            pick: None,
            save: None,
        },
        "uuid_generator" => SimpleExtras {
            toggles: UUID_TOGGLES,
            pick: None,
            save: None,
        },
        "lorem_ipsum" => SimpleExtras {
            toggles: LOREM_TOGGLES,
            pick: None,
            save: None,
        },
        "otp_generator" => SimpleExtras {
            toggles: OTP_TOGGLES,
            pick: None,
            save: None,
        },
        "number_base_converter" => SimpleExtras {
            toggles: NUMBER_BASE_TOGGLES,
            pick: None,
            save: None,
        },
        "qrcode_tool" => SimpleExtras {
            toggles: &[],
            pick: None,
            save: Some("qrcode.svg"),
        },
        "markdown_editor" => SimpleExtras {
            toggles: &[],
            pick: None,
            save: Some("output.html"),
        },
        "xml_formatter" => SimpleExtras {
            toggles: &[],
            pick: None,
            save: Some("output.xml"),
        },
        "yaml_formatter" => SimpleExtras {
            toggles: &[],
            pick: None,
            save: Some("output.yaml"),
        },
        "toml_formatter" => SimpleExtras {
            toggles: &[],
            pick: None,
            save: Some("output.toml"),
        },
        _ => NO_EXTRAS,
    }
}

/// 通用工具页的当前状态。
#[derive(Debug, Clone, Default)]
pub(crate) struct SimpleToolState {
    /// 当前显示的工具标识。
    pub tool: Option<&'static str>,
    /// 分段选项的选中下标。
    pub choices: [usize; MAX_CHOICES],
    /// 单行文本输入。
    pub fields: [TextField; MAX_FIELDS],
    /// 开关状态。
    pub toggles: [bool; MAX_TOGGLES],
}

impl SimpleToolState {
    /// 重置指定工具的选项为默认值。
    fn reset(&mut self, tool: &'static str) {
        self.tool = Some(tool);
        self.choices = [0; MAX_CHOICES];
        self.fields = std::array::from_fn(|_| TextField::default());
        self.toggles = [false; MAX_TOGGLES];
        if let Some(spec) = spec(tool) {
            for (index, option) in spec.options.iter().take(MAX_CHOICES).enumerate() {
                self.choices[index] = option.default;
            }
            for (index, field) in spec.fields.iter().take(MAX_FIELDS).enumerate() {
                self.fields[index].set_text(field.default);
            }
        }
        for (index, toggle) in extras(tool).toggles.iter().take(MAX_TOGGLES).enumerate() {
            self.toggles[index] = toggle.default;
        }
    }
}

/// 返回工具的配置；未接入通用页或不需要选项时返回 `None`。
pub(crate) fn spec(tool_id: &str) -> Option<&'static SimpleSpec> {
    match tool_id {
        "gzip_codec" => Some(&GZIP),
        "html_codec" => Some(&HTML),
        "jwt_parser" => Some(&JWT),
        "basic_auth_generator" => Some(&BASIC_AUTH),
        "hash_calculator" => Some(&HASH),
        "hmac_generator" => Some(&HMAC),
        "certificate_decoder" => Some(&PLAIN),
        "public_key_decoder" => Some(&PLAIN),
        "aes_crypto" => Some(&AES),
        "otp_generator" => Some(&OTP),
        "json_minifier" => Some(&TEXT),
        "sql_formatter" => Some(&SQL),
        "xml_formatter" => Some(&XML),
        "yaml_formatter" => Some(&YAML),
        "toml_formatter" => Some(&PLAIN),
        "regex_tester" => Some(&REGEX),
        "lorem_ipsum" => Some(&LOREM),
        "password_generator" => Some(&PASSWORD),
        "uuid_generator" => Some(&UUID),
        "ulid_generator" => Some(&ULID),
        "nanoid_generator" => Some(&NANOID),
        "number_base_converter" => Some(&NUMBER_BASE),
        "timestamp_converter" => Some(&TIMESTAMP),
        "color_converter" => Some(&PLAIN),
        "ip_parser" => Some(&PLAIN),
        "ipv4_subnet_calculator" => Some(&PLAIN),
        "json_csv_converter" => Some(&JSON_CSV),
        "json_array_table" => Some(&PLAIN),
        "duplicate_detector" => Some(&DUPLICATE),
        "qrcode_tool" => Some(&PLAIN),
        "cron_parser" => Some(&PLAIN),
        "folder_analyzer" => Some(&PATH),
        "image_metadata" => Some(&PATH),
        "markdown_editor" => Some(&PLAIN),
        "list_comparer" => Some(&PLAIN),
        "image_converter" => Some(&IMAGE),
        "png_compressor" => Some(&PATH),
        "color_blindness_simulator" => Some(&COLOR_BLIND),
        "pdf_editor" => Some(&PATH),
        "office_editor" => Some(&PATH),
        "xml_xsd_tester" => Some(&XSD),
        "video_to_gif" => Some(&VIDEO),
        _ => None,
    }
}

const PLAIN: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[],
};

const VIDEO: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "GIF 路径",
                en: "GIF path",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "输出宽度",
                en: "Output width",
            },
            default: "",
        },
    ],
};

const XSD: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[SimpleField {
        label: Localized {
            zh: "XSD 文件路径",
            en: "XSD file path",
        },
        default: "",
    }],
};

const PATH: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[SimpleField {
        label: Localized {
            zh: "文件或文件夹路径",
            en: "File or folder path",
        },
        default: "",
    }],
};

const GZIP: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "压缩",
                en: "Compress",
            },
            Localized {
                zh: "解压",
                en: "Decompress",
            },
        ],
        default: 0,
    }],
    fields: &[],
};

const HTML: SimpleSpec = SimpleSpec {
    options: &[
        SimpleOption {
            labels: &[
                Localized {
                    zh: "编码",
                    en: "Encode",
                },
                Localized {
                    zh: "解码",
                    en: "Decode",
                },
            ],
            default: 0,
        },
        SimpleOption {
            labels: &[
                Localized {
                    zh: "最小转义",
                    en: "Minimal",
                },
                Localized {
                    zh: "非 ASCII",
                    en: "Non-ASCII",
                },
                Localized {
                    zh: "全部",
                    en: "All",
                },
            ],
            default: 0,
        },
    ],
    fields: &[],
};

const JWT: SimpleSpec = SimpleSpec {
    options: &[
        SimpleOption {
            labels: &[
                Localized {
                    zh: "解码",
                    en: "Decode",
                },
                Localized {
                    zh: "编码",
                    en: "Encode",
                },
            ],
            default: 0,
        },
        SimpleOption {
            labels: &[
                Localized {
                    zh: "HS256",
                    en: "HS256",
                },
                Localized {
                    zh: "HS384",
                    en: "HS384",
                },
                Localized {
                    zh: "HS512",
                    en: "HS512",
                },
            ],
            default: 0,
        },
    ],
    fields: &[SimpleField {
        label: Localized {
            zh: "密钥",
            en: "Secret",
        },
        default: "",
    }],
};

const BASIC_AUTH: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "编码",
                en: "Encode",
            },
            Localized {
                zh: "解码",
                en: "Decode",
            },
        ],
        default: 0,
    }],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "用户名",
                en: "Username",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "密码",
                en: "Password",
            },
            default: "",
        },
    ],
};

const HASH: SimpleSpec = SimpleSpec {
    options: &[
        SimpleOption {
            labels: &[
                Localized {
                    zh: "MD5",
                    en: "MD5",
                },
                Localized {
                    zh: "SHA-1",
                    en: "SHA-1",
                },
                Localized {
                    zh: "SHA-256",
                    en: "SHA-256",
                },
                Localized {
                    zh: "SHA-512",
                    en: "SHA-512",
                },
                Localized {
                    zh: "BLAKE3",
                    en: "BLAKE3",
                },
            ],
            default: 2,
        },
        SimpleOption {
            labels: &[
                Localized {
                    zh: "文本",
                    en: "Text",
                },
                Localized {
                    zh: "文件",
                    en: "File",
                },
            ],
            default: 0,
        },
    ],
    fields: &[SimpleField {
        label: Localized {
            zh: "文件路径",
            en: "File path",
        },
        default: "",
    }],
};

const HMAC: SimpleSpec = SimpleSpec {
    options: &[
        SimpleOption {
            labels: &[
                Localized {
                    zh: "SHA-1",
                    en: "SHA-1",
                },
                Localized {
                    zh: "SHA-224",
                    en: "SHA-224",
                },
                Localized {
                    zh: "SHA-256",
                    en: "SHA-256",
                },
                Localized {
                    zh: "SHA-384",
                    en: "SHA-384",
                },
                Localized {
                    zh: "SHA-512",
                    en: "SHA-512",
                },
            ],
            default: 2,
        },
        SimpleOption {
            labels: &[
                Localized {
                    zh: "hex",
                    en: "hex",
                },
                Localized {
                    zh: "base64",
                    en: "base64",
                },
                Localized {
                    zh: "base64url",
                    en: "base64url",
                },
            ],
            default: 0,
        },
    ],
    fields: &[SimpleField {
        label: Localized {
            zh: "Secret Key",
            en: "Secret Key",
        },
        default: "",
    }],
};

const AES: SimpleSpec = SimpleSpec {
    options: &[
        SimpleOption {
            labels: &[
                Localized {
                    zh: "加密",
                    en: "Encrypt",
                },
                Localized {
                    zh: "解密",
                    en: "Decrypt",
                },
            ],
            default: 0,
        },
        SimpleOption {
            labels: &[
                Localized {
                    zh: "口令",
                    en: "Passphrase",
                },
                Localized {
                    zh: "原始密钥",
                    en: "Raw Key",
                },
            ],
            default: 0,
        },
    ],
    fields: &[SimpleField {
        label: Localized {
            zh: "口令 / 密钥",
            en: "Passphrase / Key",
        },
        default: "",
    }],
};

const OTP: SimpleSpec = SimpleSpec {
    options: &[
        SimpleOption {
            labels: &[
                Localized {
                    zh: "TOTP",
                    en: "TOTP",
                },
                Localized {
                    zh: "HOTP",
                    en: "HOTP",
                },
            ],
            default: 0,
        },
        SimpleOption {
            labels: &[
                Localized {
                    zh: "6 位",
                    en: "6 digits",
                },
                Localized {
                    zh: "7 位",
                    en: "7 digits",
                },
                Localized {
                    zh: "8 位",
                    en: "8 digits",
                },
            ],
            default: 0,
        },
    ],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "Base32 密钥",
                en: "Base32 secret",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "HOTP 计数器",
                en: "HOTP counter",
            },
            default: "0",
        },
        SimpleField {
            label: Localized {
                zh: "校验口令",
                en: "Verify code",
            },
            default: "",
        },
    ],
};

const TEXT: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "转义",
                en: "Escape",
            },
            Localized {
                zh: "去转义",
                en: "Unescape",
            },
            Localized {
                zh: "去空白",
                en: "Trim",
            },
            Localized {
                zh: "URL 编码",
                en: "URL encode",
            },
            Localized {
                zh: "URL 解码",
                en: "URL decode",
            },
            Localized {
                zh: "大写",
                en: "UPPER",
            },
            Localized {
                zh: "小写",
                en: "lower",
            },
            Localized {
                zh: "排序去重",
                en: "Sort+unique",
            },
        ],
        default: 0,
    }],
    fields: &[],
};

const SQL: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "通用",
                en: "Generic",
            },
            Localized {
                zh: "PostgreSQL",
                en: "PostgreSQL",
            },
            Localized {
                zh: "SQL Server",
                en: "SQL Server",
            },
        ],
        default: 0,
    }],
    fields: &[],
};

const XML: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "格式化",
                en: "Format",
            },
            Localized {
                zh: "精简",
                en: "Minify",
            },
        ],
        default: 0,
    }],
    fields: &[],
};

const YAML: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "格式化",
                en: "Format",
            },
            Localized {
                zh: "精简",
                en: "Minify",
            },
        ],
        default: 0,
    }],
    fields: &[],
};

const REGEX: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "查找",
                en: "Find",
            },
            Localized {
                zh: "替换",
                en: "Replace",
            },
        ],
        default: 0,
    }],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "正则表达式",
                en: "Pattern",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "替换为",
                en: "Replacement",
            },
            default: "",
        },
    ],
};

const LOREM_TOGGLES: &[SimpleToggle] = &[SimpleToggle {
    label: Localized {
        zh: "以 Lorem ipsum 开头",
        en: "Start with Lorem ipsum",
    },
    default: true,
}];

const PASSWORD_TOGGLES: &[SimpleToggle] = &[
    SimpleToggle {
        label: Localized {
            zh: "小写字母",
            en: "Lowercase",
        },
        default: true,
    },
    SimpleToggle {
        label: Localized {
            zh: "大写字母",
            en: "Uppercase",
        },
        default: true,
    },
    SimpleToggle {
        label: Localized {
            zh: "数字",
            en: "Digits",
        },
        default: true,
    },
    SimpleToggle {
        label: Localized {
            zh: "特殊字符",
            en: "Symbols",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "排除易混淆字符",
            en: "Exclude ambiguous",
        },
        default: false,
    },
];

const UUID_TOGGLES: &[SimpleToggle] = &[
    SimpleToggle {
        label: Localized {
            zh: "大写",
            en: "Uppercase",
        },
        default: false,
    },
    SimpleToggle {
        label: Localized {
            zh: "连字符",
            en: "Hyphens",
        },
        default: true,
    },
];

const OTP_TOGGLES: &[SimpleToggle] = &[SimpleToggle {
    label: Localized {
        zh: "校验口令",
        en: "Verify code",
    },
    default: false,
}];

const NUMBER_BASE_TOGGLES: &[SimpleToggle] = &[SimpleToggle {
    label: Localized {
        zh: "分组显示",
        en: "Group digits",
    },
    default: true,
}];

const LOREM: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "单词",
                en: "Words",
            },
            Localized {
                zh: "句子",
                en: "Sentences",
            },
            Localized {
                zh: "段落",
                en: "Paragraphs",
            },
        ],
        default: 2,
    }],
    fields: &[SimpleField {
        label: Localized {
            zh: "数量",
            en: "Count",
        },
        default: "3",
    }],
};

const PASSWORD: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "长度",
                en: "Length",
            },
            default: "16",
        },
        SimpleField {
            label: Localized {
                zh: "生成数量",
                en: "Count",
            },
            default: "5",
        },
    ],
};

const UUID: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized { zh: "v4", en: "v4" },
            Localized { zh: "v7", en: "v7" },
        ],
        default: 0,
    }],
    fields: &[SimpleField {
        label: Localized {
            zh: "数量",
            en: "Count",
        },
        default: "1",
    }],
};

const ULID: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[SimpleField {
        label: Localized {
            zh: "数量",
            en: "Count",
        },
        default: "5",
    }],
};

const NANOID: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "生成数量",
                en: "Count",
            },
            default: "5",
        },
        SimpleField {
            label: Localized {
                zh: "长度",
                en: "Size",
            },
            default: "21",
        },
        SimpleField {
            label: Localized {
                zh: "字母表",
                en: "Alphabet",
            },
            default: winc_toolkit::generator_tools::NANO_DEFAULT_ALPHABET,
        },
    ],
};

const NUMBER_BASE: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "输入进制 (2-36)",
                en: "Input base (2-36)",
            },
            default: "10",
        },
        SimpleField {
            label: Localized {
                zh: "位宽 (0/8/16/32/64)",
                en: "Bit width (0/8/16/32/64)",
            },
            default: "0",
        },
    ],
};

const TIMESTAMP: SimpleSpec = SimpleSpec {
    options: &[],
    fields: &[SimpleField {
        label: Localized {
            zh: "时区 (local/UTC/IANA)",
            en: "Timezone (local/UTC/IANA)",
        },
        default: "local",
    }],
};

const JSON_CSV: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "JSON→CSV",
                en: "JSON → CSV",
            },
            Localized {
                zh: "CSV→JSON",
                en: "CSV → JSON",
            },
        ],
        default: 0,
    }],
    fields: &[],
};

const DUPLICATE: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "检测重复",
                en: "Find duplicates",
            },
            Localized {
                zh: "去重",
                en: "Deduplicate",
            },
        ],
        default: 0,
    }],
    fields: &[],
};

const IMAGE: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "PNG",
                en: "PNG",
            },
            Localized {
                zh: "JPEG",
                en: "JPEG",
            },
            Localized {
                zh: "WebP",
                en: "WebP",
            },
            Localized {
                zh: "BMP",
                en: "BMP",
            },
        ],
        default: 0,
    }],
    fields: &[
        SimpleField {
            label: Localized {
                zh: "图片路径",
                en: "Image path",
            },
            default: "",
        },
        SimpleField {
            label: Localized {
                zh: "宽度",
                en: "Width",
            },
            default: "",
        },
    ],
};

const COLOR_BLIND: SimpleSpec = SimpleSpec {
    options: &[SimpleOption {
        labels: &[
            Localized {
                zh: "红色盲",
                en: "Protanopia",
            },
            Localized {
                zh: "绿色盲",
                en: "Deuteranopia",
            },
            Localized {
                zh: "蓝色盲",
                en: "Tritanopia",
            },
            Localized {
                zh: "全色盲",
                en: "Achromatopsia",
            },
        ],
        default: 0,
    }],
    fields: &[SimpleField {
        label: Localized {
            zh: "图片路径",
            en: "Image path",
        },
        default: "",
    }],
};

/// 执行通用工具；错误信息直接作为界面提示返回。
pub(crate) fn run(
    tool_id: &str,
    input: &str,
    choices: &[usize; MAX_CHOICES],
    fields: &[String; MAX_FIELDS],
    toggles: &[bool; MAX_TOGGLES],
) -> Result<String, String> {
    let _ = toggles;
    match tool_id {
        "gzip_codec" => match choices[0] {
            0 => winc_toolkit::codec_tools::gzip_encode_text(input),
            _ => winc_toolkit::codec_tools::gzip_decode_text(input),
        },
        "html_codec" => Ok(match choices[0] {
            0 => winc_toolkit::codec_tools::html_encode_mode(
                match choices[1] {
                    0 => winc_toolkit::codec_tools::HtmlEncodeMode::Minimal,
                    1 => winc_toolkit::codec_tools::HtmlEncodeMode::NonAscii,
                    _ => winc_toolkit::codec_tools::HtmlEncodeMode::All,
                },
                input,
            ),
            _ => winc_toolkit::codec_tools::html_decode(input),
        }),
        "jwt_parser" => match choices[0] {
            0 => winc_toolkit::security_tools::jwt_decode(input, &fields[0]),
            _ => winc_toolkit::security_tools::jwt_encode(choices[1], &fields[0], input),
        },
        "basic_auth_generator" => {
            if choices[0] == 0 {
                Ok(winc_toolkit::security_tools::basic_auth(
                    &fields[0], &fields[1],
                ))
            } else if input.trim().is_empty() {
                Ok(String::new())
            } else {
                let (user, password) = winc_toolkit::security_tools::basic_auth_decode(input)?;
                Ok(format!("Username: {user}\nPassword: {password}"))
            }
        }
        "hash_calculator" => {
            const HASH_ALGORITHMS: [usize; 5] = [0, 1, 3, 5, 6];
            let algorithm = HASH_ALGORITHMS[choices[0].min(HASH_ALGORITHMS.len() - 1)];
            if choices[1] == 1 {
                let path = fields[0].trim();
                if path.is_empty() {
                    return Err("choose a file first".into());
                }
                winc_toolkit::security_tools::hash_file(algorithm, std::path::Path::new(path))
            } else {
                winc_toolkit::security_tools::hash_text(algorithm, input)
            }
        }
        "hmac_generator" => {
            if fields[0].is_empty() || input.is_empty() {
                Ok(String::new())
            } else {
                winc_toolkit::security_tools::hmac_text_encoded(
                    choices[0], choices[1], &fields[0], input,
                )
            }
        }
        "certificate_decoder" => winc_toolkit::crypto_tools::decode_certificate(input),
        "public_key_decoder" => winc_toolkit::crypto_tools::decode_public_key(input),
        "aes_crypto" => {
            if fields[0].is_empty() || input.trim().is_empty() {
                Ok(String::new())
            } else if choices[0] == 0 {
                winc_toolkit::crypto_tools::aes_encrypt_with(input, &fields[0], choices[1] == 0)
            } else {
                winc_toolkit::crypto_tools::aes_decrypt_with(input, &fields[0], choices[1] == 0)
            }
        }
        "json_minifier" => winc_toolkit::formatter_tools::text_operation(choices[0], input),
        "sql_formatter" => Ok(winc_toolkit::formatter_tools::sql_format(choices[0], input)),
        "xml_formatter" => Ok(match choices[0] {
            0 => winc_toolkit::formatter_tools::xml_format(input),
            _ => winc_toolkit::formatter_tools::xml_minify(input),
        }),
        "yaml_formatter" => match choices[0] {
            0 => winc_toolkit::formatter_tools::yaml_format(input),
            _ => winc_toolkit::formatter_tools::yaml_minify(input),
        },
        "toml_formatter" => winc_toolkit::formatter_tools::toml_format(input),
        "regex_tester" => winc_toolkit::formatter_tools::regex_run(
            &fields[0],
            input,
            (choices[0] == 1).then_some(fields[1].as_str()),
        ),
        "lorem_ipsum" => {
            let count = fields[0].trim().parse::<usize>().unwrap_or(3);
            Ok(winc_toolkit::generator_tools::lorem_generate(
                choices[0], count, toggles[0],
            ))
        }
        "password_generator" => {
            let options = winc_toolkit::generator_tools::PasswordOptions {
                length: fields[0].trim().parse::<usize>().unwrap_or(16),
                lower: toggles[0],
                upper: toggles[1],
                digits: toggles[2],
                symbols: toggles[3],
                exclude_ambiguous: toggles[4],
            };
            let count = fields[1].trim().parse::<usize>().unwrap_or(5);
            winc_toolkit::generator_tools::passwords_generate(options, count)
        }
        "uuid_generator" => {
            let count = fields[0].trim().parse::<usize>().unwrap_or(1);
            Ok(winc_toolkit::generator_tools::uuid_generate_batch(
                choices[0], count, toggles[0], toggles[1],
            ))
        }
        "ulid_generator" => {
            let count = fields[0].trim().parse::<usize>().unwrap_or(5);
            Ok(winc_toolkit::generator_tools::ulid_batch(count))
        }
        "nanoid_generator" => {
            let count = fields[0].trim().parse::<usize>().unwrap_or(5);
            let size = fields[1].trim().parse::<usize>().unwrap_or(21);
            let alphabet = fields[2].trim();
            let chars: Vec<char> = alphabet.chars().collect();
            let valid = (2..=255).contains(&chars.len())
                && chars
                    .iter()
                    .enumerate()
                    .all(|(index, ch)| !chars[..index].contains(ch));
            if !valid {
                return Err("alphabet must contain 2-255 unique characters".into());
            }
            Ok(winc_toolkit::generator_tools::nanoid_batch(
                count, size, alphabet,
            ))
        }
        "number_base_converter" => {
            let base = fields[0]
                .trim()
                .parse::<u32>()
                .map_err(|_| "input base must be an integer between 2 and 36".to_owned())?;
            let width = if fields[1].trim().is_empty() {
                0
            } else {
                fields[1]
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| "bit width must be 0, 8, 16, 32 or 64".to_owned())?
            };
            winc_toolkit::generator_tools::number_base_results(input, base, toggles[0], width)
        }
        "timestamp_converter" => {
            let timezone = fields[0].trim();
            let timezone = if timezone.is_empty() {
                "local"
            } else {
                timezone
            };
            winc_toolkit::generator_tools::timestamp_convert_full(input, timezone)
        }
        "color_converter" => winc_toolkit::converter_tools::color_convert(input),
        "ip_parser" => winc_toolkit::converter_tools::ip_parse(input),
        "ipv4_subnet_calculator" => winc_toolkit::converter_tools::ipv4_subnet(input),
        "json_csv_converter" => winc_toolkit::converter_tools::json_csv(input, choices[0] == 0),
        "json_array_table" => winc_toolkit::converter_tools::json_array_table(input),
        "duplicate_detector" => Ok(winc_toolkit::converter_tools::duplicate_lines(
            input,
            choices[0] == 1,
        )),
        "qrcode_tool" => winc_toolkit::utility_tools::qrcode_svg(input),
        "cron_parser" => winc_toolkit::utility_tools::cron_next(input, 5),
        "folder_analyzer" => winc_toolkit::file_tools::folder_analyze(&fields[0]),
        "image_metadata" => winc_toolkit::file_tools::image_metadata(&fields[0]),
        "markdown_editor" => Ok(winc_toolkit::extra_tools::markdown_html(input)),
        "list_comparer" => Ok(winc_toolkit::extra_tools::list_compare(input)),
        "image_converter" => {
            let width = fields[1].trim().parse::<u32>().ok();
            winc_toolkit::extra_tools::image_convert(&fields[0], choices[0], width)
        }
        "png_compressor" => winc_toolkit::extra_tools::png_compress(&fields[0]),
        "color_blindness_simulator" => {
            winc_toolkit::extra_tools::color_blindness(&fields[0], choices[0])
        }
        "pdf_editor" => pdf_view(&fields[0]),
        "office_editor" => office_view(&fields[0]),
        "video_to_gif" => {
            let width = fields[1].trim().parse::<u32>().ok();
            winc_toolkit::extra_tools::video_to_gif(&fields[0], width)
        }
        "xml_xsd_tester" => {
            #[allow(
                clippy::disallowed_methods,
                reason = "只访问本机：XSD 来自用户输入的本机路径"
            )]
            let schema =
                std::fs::read_to_string(fields[0].trim()).map_err(|e| format!("read XSD: {e}"))?;
            winc_toolkit::extra_tools::xml_xsd_validate(input, &schema)
        }
        "otp_generator" => {
            if fields[0].trim().is_empty() {
                return Ok(String::new());
            }
            let digits = 6 + u32::try_from(choices[1]).unwrap_or(0);
            let secret = fields[0].trim();
            let code = if choices[0] == 0 {
                winc_toolkit::crypto_tools::totp_now_with(secret, 0, digits)?
            } else {
                let counter = fields[1]
                    .trim()
                    .parse::<u64>()
                    .map_err(|_| "HOTP counter must be a non-negative integer".to_owned())?;
                winc_toolkit::crypto_tools::hotp_with(secret, 0, counter, digits)?
            };
            if toggles[0] && !fields[2].trim().is_empty() {
                let matched =
                    winc_toolkit::crypto_tools::constant_time_equal(fields[2].trim(), &code);
                Ok(format!(
                    "{code}\n\nVerify: {}",
                    if matched { "passed" } else { "failed" }
                ))
            } else {
                Ok(code)
            }
        }
        _ => Err(format!("tool {tool_id} is not implemented")),
    }
}

fn pdf_view(path: &str) -> Result<String, String> {
    let document = winc_preview::pdf::Document::open(std::path::Path::new(path.trim()))?;
    let mut out = format!(
        "Pages: {}
",
        document.pages().len()
    );
    for (index, page) in document.pages().iter().enumerate() {
        use std::fmt::Write as _;
        let _ = writeln!(
            out,
            "Page {}: {:.0} x {:.0} pt",
            index + 1,
            page.width,
            page.height
        );
    }
    Ok(out)
}

fn office_view(path: &str) -> Result<String, String> {
    let path = std::path::Path::new(path.trim());
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "docx" | "docm" | "dotx" | "dotm" => {
            let converted = winc_preview::docx::load(path)?;
            Ok(converted.markdown)
        }
        "xlsx" | "xlsm" => {
            let table = winc_preview::table::load_workbook(path)?;
            let mut out = String::new();
            for sheet in &table.sheets {
                use std::fmt::Write as _;
                let _ = writeln!(out, "## {}", sheet.name);
                for row in 0..sheet.row_count() {
                    let cells: Vec<&str> = sheet.row(row).collect();
                    let _ = writeln!(out, "{}", cells.join("	"));
                }
            }
            Ok(out)
        }
        "pptx" | "pptm" => Ok("PPTX preview is available through the editor preview pane".into()),
        "doc" | "xls" | "ppt" => {
            Ok("Legacy Office format: convert to docx/xlsx/pptx before opening".into())
        }
        _ => Err(format!("unsupported Office extension: {ext}")),
    }
}

impl App {
    /// 打开一个通用纯文本工具。
    pub(super) fn simple_open(&mut self, tool: ToolId) {
        let id = tool.id();
        self.toolkit.simple.reset(id);
        self.toolkit.simple_auto_due = None;
        self.toolkit.simple_seen_revision = None;
        self.toolkit_open_pair(tool, t!("tools-input"), t!("tools-output"), None);
        if auto_run(id) && config_only(id) {
            self.simple_run_impl(false);
        }
    }

    /// 执行当前通用工具并写入输出文档。
    pub(super) fn simple_run(&mut self) {
        self.simple_run_impl(true);
    }

    /// 执行通用工具；`record` 为 `false` 时不写入执行历史（用于实时自动执行）。
    fn simple_run_impl(&mut self, record: bool) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let id = tool.id();
        let Some(input) = self.toolkit_docs_text(tool) else {
            if record {
                self.toolkit.message = Some(toolkit_error(t!("tools-error-no-input").to_owned()));
            }
            return;
        };
        let started = Instant::now();
        let choices = self.toolkit.simple.choices;
        let fields =
            std::array::from_fn(|index| self.toolkit.simple.fields[index].text().to_owned());
        let toggles = self.toolkit.simple.toggles;
        match run(id, &input, &choices, &fields, &toggles) {
            Ok(output) => {
                self.toolkit.message = None;
                self.toolkit_write_output(tool, t!("tools-output"), &output, None);
                if record {
                    self.toolkit_record_execution_history(tool, &input, &output, started.elapsed());
                }
                prefs::schedule_save(self);
            }
            Err(_error) if !record && input.trim().is_empty() => {
                self.toolkit.message = None;
            }
            Err(error) => {
                self.toolkit.message = Some(toolkit_error(error.clone()));
                self.toolkit_write_output(tool, t!("tools-output"), &error, None);
            }
        }
    }

    /// 自动执行当前通用工具：输入为空且工具依赖输入时跳过，避免空输入时的错误提示。
    pub(super) fn simple_auto_run(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        let id = tool.id();
        if !auto_run(id) {
            return;
        }
        if !config_only(id) {
            let input = self.toolkit_docs_text(tool).unwrap_or_default();
            if input.trim().is_empty() {
                return;
            }
        }
        self.simple_run_impl(false);
    }

    /// 输入框内容变化后触发自动执行（由字段编辑逻辑调用）。
    pub(crate) fn simple_field_edited(&mut self) {
        self.simple_auto_run();
    }

    /// 清空通用工具的输入与输出。
    pub(super) fn simple_clear_input(&mut self) {
        let Some(tool) = self.toolkit.active else {
            return;
        };
        if let Some(input) = self.toolkit.generic.input {
            self.doc_replace(input, "");
        }
        self.toolkit.message = None;
        self.toolkit_write_output(tool, t!("tools-output"), "", None);
    }

    /// 选择通用工具的分段选项。
    pub(super) fn simple_choose_option(&mut self, option: usize, value: usize) {
        if option < MAX_CHOICES {
            self.toolkit.simple.choices[option] = value;
            self.simple_auto_run();
        }
    }

    /// 切换通用工具的开关。
    pub(super) fn simple_toggle(&mut self, index: usize) {
        if index < MAX_TOGGLES {
            self.toolkit.simple.toggles[index] = !self.toolkit.simple.toggles[index];
            self.simple_auto_run();
        }
    }

    /// 弹出原生文件 / 文件夹对话框，把选中的路径写入配置字段。
    pub(super) fn simple_pick_file(&mut self) {
        let Some(ToolId::Generic(id)) = self.toolkit.active else {
            return;
        };
        let Some(pick) = extras(id).pick else {
            return;
        };
        if pick.folder {
            self.pick(crate::app::Pick::ToolkitOpenFolder);
        } else {
            let extensions: Vec<String> = pick
                .extensions
                .iter()
                .map(|extension| (*extension).to_owned())
                .collect();
            self.pick(crate::app::Pick::ToolkitOpen {
                extensions: extensions.into_boxed_slice(),
            });
        }
    }

    /// 弹出另存为对话框，导出通用工具当前输出文档的文本。
    pub(super) fn simple_save_file(&mut self) {
        let Some(ToolId::Generic(id)) = self.toolkit.active else {
            return;
        };
        let Some(name) = extras(id).save else {
            return;
        };
        self.pick(crate::app::Pick::ToolkitSave { name: name.into() });
    }
}
