//! 工具箱目录：全部工具的展示元数据、分类与弹窗信息。
//!
//! 目录与 qraft 的 `tool-catalog.ts` 对齐，是侧栏、搜索、收藏、最近使用和弹窗
//! 尺寸的唯一元数据来源。`implemented` 标记用于迁移期间隐藏尚未接入页面的工具，
//! 全部工具完成后移除该限制。

/// 一组本地化文本（中文源文案与英文文案）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Localized {
    /// 简体中文文案。
    pub zh: &'static str,
    /// 英文文案。
    pub en: &'static str,
}

impl Localized {
    /// 按是否为英文返回对应文案。
    #[must_use]
    pub const fn text(self, english: bool) -> &'static str {
        if english { self.en } else { self.zh }
    }
}

/// 工具分类，顺序与 qraft 侧栏一致。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    /// 编解码器。
    Encoder,
    /// 测试工具。
    Tester,
    /// 格式化工具。
    Formatter,
    /// 生成器。
    Generator,
    /// 图像处理。
    Graphic,
    /// 编辑器。
    Editor,
    /// 文本处理。
    Text,
    /// 转换器。
    Converter,
}

impl Category {
    /// 全部分类，按侧栏显示顺序排列。
    pub const ALL: [Category; 8] = [
        Category::Encoder,
        Category::Tester,
        Category::Formatter,
        Category::Generator,
        Category::Graphic,
        Category::Editor,
        Category::Text,
        Category::Converter,
    ];

    /// 返回分类的稳定标识。
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Category::Encoder => "encoder",
            Category::Tester => "tester",
            Category::Formatter => "formatter",
            Category::Generator => "generator",
            Category::Graphic => "graphic",
            Category::Editor => "editor",
            Category::Text => "text",
            Category::Converter => "converter",
        }
    }

    /// 返回分类在侧栏显示的名称。
    #[must_use]
    pub const fn label(self) -> Localized {
        match self {
            Category::Encoder => Localized {
                zh: "编解码器",
                en: "Encoders / Decoders",
            },
            Category::Tester => Localized {
                zh: "测试工具",
                en: "Testers",
            },
            Category::Formatter => Localized {
                zh: "格式化工具",
                en: "Formatters",
            },
            Category::Generator => Localized {
                zh: "生成器",
                en: "Generators",
            },
            Category::Graphic => Localized {
                zh: "图像处理",
                en: "Graphics",
            },
            Category::Editor => Localized {
                zh: "编辑器",
                en: "Editor",
            },
            Category::Text => Localized {
                zh: "文本处理",
                en: "Text",
            },
            Category::Converter => Localized {
                zh: "转换器",
                en: "Converters",
            },
        }
    }
}

/// 一个工具的展示元数据。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogEntry {
    /// 工具的稳定标识，与 qraft 的 `toolId` 一致。
    pub id: &'static str,
    /// 工具名称。
    pub name: Localized,
    /// 工具描述。
    pub description: Localized,
    /// 所属分类。
    pub category: Category,
    /// 图标名称（与 qraft 目录的图标语义一致，由界面层映射到本项目的图标）。
    pub icon: &'static str,
    /// 搜索关键词。
    pub keywords: &'static [&'static str],
    /// 是否内嵌重型编辑器，常驻时按两个名额计。
    pub heavy: bool,
    /// 弹出窗口的首选尺寸（逻辑像素）。
    pub popout: Option<(u32, u32)>,
    /// 是否已经接入可用页面；迁移期间用来隐藏尚未实现的工具。
    pub implemented: bool,
}

/// 全部非 special 工具，顺序与 qraft 目录一致。
pub const ALL: &[CatalogEntry] = &[
    CatalogEntry {
        id: "base64_codec",
        name: Localized {
            zh: "Base64 转换器",
            en: "Base64 Converter",
        },
        description: Localized {
            zh: "文本、文件、图片、音视频与 PDF 的 Base64 编解码，支持 Hex、ASCII、Basic Auth",
            en: "Encode and decode Base64 for text, files, images, audio, video and PDF with Hex, ASCII and Basic Auth",
        },
        category: Category::Encoder,
        icon: "Binary",
        keywords: &[
            "base64",
            "encode",
            "decode",
            "text",
            "文本",
            "image",
            "图片",
            "file",
            "文件",
            "pdf",
            "audio",
            "视频",
            "hex",
            "ascii",
            "basic auth",
            "url",
            "css",
            "html",
            "data url",
            "编码",
            "解码",
        ],
        heavy: false,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "certificate_decoder",
        name: Localized {
            zh: "证书解码",
            en: "Certificate Decoder",
        },
        description: Localized {
            zh: "解码一个证书",
            en: "Decode an X.509 certificate",
        },
        category: Category::Encoder,
        icon: "Award",
        keywords: &["certificate", "x509", "pem", "证书", "ssl"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "public_key_decoder",
        name: Localized {
            zh: "公钥解析器",
            en: "Public Key Decoder",
        },
        description: Localized {
            zh: "解析 PEM 公钥/私钥的结构信息与指纹",
            en: "Inspect PEM public/private keys with structure details and SHA-256 fingerprint",
        },
        category: Category::Encoder,
        icon: "FileKey",
        keywords: &[
            "public key",
            "private key",
            "rsa",
            "ec",
            "ed25519",
            "pem",
            "公钥",
            "私钥",
        ],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "gzip_codec",
        name: Localized {
            zh: "GZip压缩/解压缩",
            en: "GZip Compress / Decompress",
        },
        description: Localized {
            zh: "压缩或解压缩文本为GZip",
            en: "Compress or decompress text with GZip",
        },
        category: Category::Encoder,
        icon: "FileArchive",
        keywords: &["gzip", "zip", "压缩", "解压"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "html_codec",
        name: Localized {
            zh: "HTML文本编码器/解码器",
            en: "HTML Encoder / Decoder",
        },
        description: Localized {
            zh: "编码和解码HTML文本数据",
            en: "Encode and decode HTML text data",
        },
        category: Category::Encoder,
        icon: "FileCode2",
        keywords: &["html", "entity", "实体", "转义"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "jwt_parser",
        name: Localized {
            zh: "JWT编码器/解码器",
            en: "JWT Encoder / Decoder",
        },
        description: Localized {
            zh: "编码和解码Json网络令牌",
            en: "Encode and decode JSON Web Tokens",
        },
        category: Category::Encoder,
        icon: "Asterisk",
        keywords: &["jwt", "token", "令牌"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "basic_auth_generator",
        name: Localized {
            zh: "Basic Auth 生成器",
            en: "Basic Auth Generator",
        },
        description: Localized {
            zh: "由用户名密码生成 Authorization 请求头(UTF-8 安全)",
            en: "Build an Authorization header from a username and password (UTF-8 safe)",
        },
        category: Category::Encoder,
        icon: "KeyRound",
        keywords: &["basic auth", "authorization", "认证", "请求头"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "regex_tester",
        name: Localized {
            zh: "正则表达式测试工具",
            en: "Regex Tester",
        },
        description: Localized {
            zh: "验证和测试正则表达式",
            en: "Validate and test regular expressions",
        },
        category: Category::Tester,
        icon: "Regex",
        keywords: &["regex", "regexp", "正则"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "xml_xsd_tester",
        name: Localized {
            zh: "XML / XSD 测试器",
            en: "XML / XSD Tester",
        },
        description: Localized {
            zh: "通过 XSD 约束校验 XML 数据。",
            en: "Validate XML data against an XSD schema",
        },
        category: Category::Tester,
        icon: "FileCode2",
        keywords: &["xml", "xsd", "schema", "校验"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "json_formatter",
        name: Localized {
            zh: "JSON 格式化器",
            en: "JSON Formatter",
        },
        description: Localized {
            zh: "格式化、校验、压缩与转换 JSON，支持修复、排序、树形视图与查询",
            en: "Format, validate, minify and convert JSON with repair, sorting, tree view and queries",
        },
        category: Category::Formatter,
        icon: "Braces",
        keywords: &[
            "json",
            "format",
            "beautify",
            "minify",
            "排序",
            "实体类",
            "jsonpath",
            "查询",
            "xml",
            "yaml",
            "yml",
            "toml",
            "json5",
            "properties",
            "url 参数",
            "格式化",
            "压缩",
            "修复",
            "树形",
            "转换",
        ],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "json_minifier",
        name: Localized {
            zh: "文本处理工具",
            en: "Text Utilities",
        },
        description: Localized {
            zh: "常用文本处理:转义、去空格、URL 编码/解码、Unicode 与中文互转、中文标点转英文、大小写转换、行反转/去重/排序,并提供字符/单词/行/字节/句子/段落统计",
            en: "Common text utilities: escape, trim, URL encode/decode, Unicode & CJK conversion, punctuation normalization, case conversion, line reverse/dedupe/sort, plus character/word/line/byte/sentence/paragraph counts",
        },
        category: Category::Text,
        icon: "Type",
        keywords: &[
            "text",
            "文本",
            "转换",
            "escape",
            "url encode",
            "unicode",
            "中文",
            "分析",
            "统计",
            "字数",
            "大小写",
            "去重",
            "排序",
        ],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "sql_formatter",
        name: Localized {
            zh: "SQL 格式化器",
            en: "SQL Formatter",
        },
        description: Localized {
            zh: "格式化 SQL 数据",
            en: "Format SQL statements",
        },
        category: Category::Formatter,
        icon: "Database",
        keywords: &["sql", "format", "格式化"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "xml_formatter",
        name: Localized {
            zh: "XML 格式化器",
            en: "XML Formatter",
        },
        description: Localized {
            zh: "格式化或精简 XML 数据",
            en: "Format or minify XML data",
        },
        category: Category::Formatter,
        icon: "CodeXml",
        keywords: &["xml", "format", "minify", "格式化", "精简"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "yaml_formatter",
        name: Localized {
            zh: "YAML 格式化器",
            en: "YAML Formatter",
        },
        description: Localized {
            zh: "格式化或压缩 YAML,保留注释与多文档结构",
            en: "Format or minify YAML, preserving comments and multi-document structure",
        },
        category: Category::Formatter,
        icon: "FileSliders",
        keywords: &["yaml", "yml", "format", "格式化", "压缩"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "toml_formatter",
        name: Localized {
            zh: "TOML 格式化器",
            en: "TOML Formatter",
        },
        description: Localized {
            zh: "格式化 TOML,保留注释与结构(Taplo 引擎)",
            en: "Format TOML, preserving comments and structure (Taplo engine)",
        },
        category: Category::Formatter,
        icon: "FileCog",
        keywords: &["toml", "format", "格式化"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "hash_calculator",
        name: Localized {
            zh: "哈希 / 校验和生成器",
            en: "Hash / Checksum Calculator",
        },
        description: Localized {
            zh: "从文本或二进制数据计算哈希值",
            en: "Compute hashes from text or binary data",
        },
        category: Category::Generator,
        icon: "Hash",
        keywords: &["hash", "checksum", "md5", "sha", "哈希", "校验和"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "lorem_ipsum",
        name: Localized {
            zh: "乱数假文生成器",
            en: "Lorem Ipsum Generator",
        },
        description: Localized {
            zh: "生成乱数假文作为占位符文本",
            en: "Generate placeholder filler text",
        },
        category: Category::Generator,
        icon: "Type",
        keywords: &["lorem", "ipsum", "placeholder", "假文", "占位"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "password_generator",
        name: Localized {
            zh: "密码生成器",
            en: "Password Generator",
        },
        description: Localized {
            zh: "生成随机密码",
            en: "Generate random passwords",
        },
        category: Category::Generator,
        icon: "KeyRound",
        keywords: &["password", "random", "密码", "随机"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "qrcode_tool",
        name: Localized {
            zh: "二维码编解码工具",
            en: "QR Code Reader / Generator",
        },
        description: Localized {
            zh: "读取二维码或从文本产生二维码。可导出为 SVG 格式。",
            en: "Read QR codes or generate one from text. Exportable as SVG.",
        },
        category: Category::Generator,
        icon: "QrCode",
        keywords: &["qr", "qrcode", "二维码", "svg"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "uuid_generator",
        name: Localized {
            zh: "UUID 生成器",
            en: "UUID Generator",
        },
        description: Localized {
            zh: "生成版本为 1、4(GUID)和 7 的 UUID",
            en: "Generate UUID v1, v4 (GUID) and v7",
        },
        category: Category::Generator,
        icon: "Fingerprint",
        keywords: &["uuid", "guid", "v1", "v4", "v7"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "ulid_generator",
        name: Localized {
            zh: "ULID 生成器",
            en: "ULID Generator",
        },
        description: Localized {
            zh: "生成按时间排序的 26 位 ULID 标识符",
            en: "Generate time-sortable 26-character ULID identifiers",
        },
        category: Category::Generator,
        icon: "Fingerprint",
        keywords: &["ulid", "sortable", "标识符"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "nanoid_generator",
        name: Localized {
            zh: "NanoID 生成器",
            en: "NanoID Generator",
        },
        description: Localized {
            zh: "生成 URL 安全的 NanoID 标识符,可自定义字母表与长度",
            en: "Generate URL-safe NanoID identifiers with a custom alphabet and size",
        },
        category: Category::Generator,
        icon: "Fingerprint",
        keywords: &["nanoid", "id", "字母表", "长度"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "hmac_generator",
        name: Localized {
            zh: "HMAC 生成器",
            en: "HMAC Generator",
        },
        description: Localized {
            zh: "以 Secret Key 计算 HMAC 摘要(SHA-1/224/256/384/512)",
            en: "Compute an HMAC digest with a secret key (SHA-1 / 224 / 256 / 384 / 512)",
        },
        category: Category::Generator,
        icon: "KeyRound",
        keywords: &["hmac", "secret", "sha", "签名", "摘要"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "otp_generator",
        name: Localized {
            zh: "OTP 动态口令工具",
            en: "OTP Tool",
        },
        description: Localized {
            zh: "由 Base32 密钥生成 TOTP / HOTP 动态口令并校验",
            en: "Generate and verify TOTP / HOTP one-time passwords from a Base32 secret",
        },
        category: Category::Generator,
        icon: "Asterisk",
        keywords: &["otp", "totp", "hotp", "2fa", "动态口令", "两步验证"],
        heavy: false,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "aes_crypto",
        name: Localized {
            zh: "AES 加解密",
            en: "AES Encrypt / Decrypt",
        },
        description: Localized {
            zh: "AES-256-GCM 文本加解密,支持口令派生(PBKDF2)或原始密钥",
            en: "Encrypt and decrypt text with AES-256-GCM, using a passphrase (PBKDF2) or a raw key",
        },
        category: Category::Encoder,
        icon: "KeyRound",
        keywords: &[
            "aes",
            "gcm",
            "encrypt",
            "decrypt",
            "加密",
            "解密",
            "对称加密",
        ],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "color_blindness_simulator",
        name: Localized {
            zh: "色盲模拟器",
            en: "Color Blindness Simulator",
        },
        description: Localized {
            zh: "在图片或屏幕截图上模拟色盲效果",
            en: "Simulate color blindness on images or screenshots",
        },
        category: Category::Graphic,
        icon: "EyeOff",
        keywords: &["color", "blind", "色盲", "色弱", "无障碍"],
        heavy: false,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "image_converter",
        name: Localized {
            zh: "图片格式转换器",
            en: "Image Converter",
        },
        description: Localized {
            zh: "图片格式转换工具",
            en: "Lossless image format conversion",
        },
        category: Category::Graphic,
        icon: "Image",
        keywords: &["image", "png", "jpeg", "webp", "转换"],
        heavy: false,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "png_compressor",
        name: Localized {
            zh: "PNG 压缩器",
            en: "PNG Compressor",
        },
        description: Localized {
            zh: "压缩 PNG 图片:OxiPNG 无损优化与调色板量化有损压缩(参考 pngquant),展示前后体积对比",
            en: "Compress PNG images: OxiPNG lossless optimization and palette-based lossy quantization (pngquant-style), with before/after size comparison",
        },
        category: Category::Graphic,
        icon: "Image",
        keywords: &["png", "compress", "压缩", "图片优化", "oxipng", "pngquant"],
        heavy: false,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "image_metadata",
        name: Localized {
            zh: "图片元数据查看器",
            en: "Image Metadata Viewer",
        },
        description: Localized {
            zh: "查看图片容器元数据:PNG chunk / JPEG EXIF 相机字段 / WebP / GIF / BMP 头,纯本地解析",
            en: "Inspect image container metadata: PNG chunks, JPEG EXIF camera fields, WebP / GIF / BMP headers; fully local parsing",
        },
        category: Category::Graphic,
        icon: "Image",
        keywords: &[
            "image",
            "metadata",
            "exif",
            "元数据",
            "尺寸",
            "图片信息",
            "chunk",
            "信息",
        ],
        heavy: false,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "video_to_gif",
        name: Localized {
            zh: "视频转 GIF",
            en: "Video to GIF",
        },
        description: Localized {
            zh: "把视频片段转为 GIF:片段起止、帧率、宽度可调,本地编码不上传",
            en: "Convert a video clip to GIF with configurable range, FPS and width; fully local",
        },
        category: Category::Graphic,
        icon: "Video",
        keywords: &["video", "gif", "视频", "转换", "动图", "webm", "mp4"],
        heavy: false,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "text_compare",
        name: Localized {
            zh: "文本比较工具",
            en: "Text Comparer",
        },
        description: Localized {
            zh: "并排比较两段文本，忽略空白、大小写与换行差异，支持补丁导出",
            en: "Compare two pieces of text side by side, ignore whitespace, case and line endings, and export a patch",
        },
        category: Category::Text,
        icon: "Diff",
        keywords: &[
            "diff",
            "compare",
            "patch",
            "inline",
            "ignore whitespace",
            "case",
            "eol",
            "比较",
            "对比",
            "差异",
            "文本",
            "补丁",
            "忽略空白",
        ],
        heavy: false,
        popout: Some((1100, 720)),
        implemented: true,
    },
    CatalogEntry {
        id: "markdown_editor",
        name: Localized {
            zh: "Markdown 编辑器",
            en: "Markdown Editor",
        },
        description: Localized {
            zh: "Typora 式所见即所得:直接在排版中写作,公式图表代码大纲主题导出俱全",
            en: "Typora-style WYSIWYG: write directly in rendered typography with math, Mermaid, outline, themes and export",
        },
        category: Category::Text,
        icon: "FileText",
        keywords: &[
            "markdown",
            "md",
            "编辑",
            "所见即所得",
            "wysiwyg",
            "公式",
            "katex",
            "mermaid",
            "大纲",
            "导出 html",
        ],
        heavy: true,
        popout: Some((1000, 720)),
        implemented: true,
    },
    CatalogEntry {
        id: "list_comparer",
        name: Localized {
            zh: "列表比对器",
            en: "List Comparer",
        },
        description: Localized {
            zh: "比对两个列表",
            en: "Compare two lists",
        },
        category: Category::Text,
        icon: "ListChecks",
        keywords: &["list", "compare", "列表", "比对"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "duplicate_detector",
        name: Localized {
            zh: "重复行检测器",
            en: "Duplicate Line Detector",
        },
        description: Localized {
            zh: "检测文本中的重复行并按策略去重",
            en: "Find duplicate lines and deduplicate with strategies",
        },
        category: Category::Text,
        icon: "ListChecks",
        keywords: &["duplicate", "dedupe", "去重", "重复行", "unique", "重复"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "folder_analyzer",
        name: Localized {
            zh: "文件夹分析器",
            en: "Folder Analyzer",
        },
        description: Localized {
            zh: "统计文件夹类型分布、文本行数字数、内容搜索、单文件解析(只读)",
            en: "Analyze folder type distribution, text line/word counts, content search and single-file inspection (read-only)",
        },
        category: Category::Text,
        icon: "FolderOpen",
        keywords: &[
            "folder", "file", "stats", "lines", "words", "grep", "分析", "统计", "搜索",
        ],
        heavy: false,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "text_editor",
        name: Localized {
            zh: "文本编辑器",
            en: "Text Editor",
        },
        description: Localized {
            zh: "多标签文本编辑与工作区",
            en: "Multi-tab text editing workspace",
        },
        category: Category::Editor,
        icon: "FileCode2",
        keywords: &[
            "editor",
            "text",
            "vscode",
            "编辑器",
            "代码",
            "syntax highlight",
            "tab",
            "工作区",
            "打开文件",
            "本地文件",
        ],
        heavy: true,
        popout: Some((1100, 720)),
        implemented: true,
    },
    CatalogEntry {
        id: "pdf_editor",
        name: Localized {
            zh: "PDF 编辑器",
            en: "PDF Editor",
        },
        description: Localized {
            zh: "打开/拖入 PDF 自动进入:多 Tab 阅读、AcroForm 表单填写、文本/便签/高亮/删除线叠加编辑,支持覆盖保存与另存为",
            en: "Opens automatically for PDF files: multi-tab reading, AcroForm form filling, text/note/highlight/strike overlay editing, with overwrite save and save-as",
        },
        category: Category::Editor,
        icon: "FileText",
        keywords: &[
            "pdf", "表单", "acroform", "form", "填写", "annotate", "批注", "高亮", "签名", "文档",
            "编辑",
        ],
        heavy: false,
        popout: Some((1100, 760)),
        implemented: true,
    },
    CatalogEntry {
        id: "office_editor",
        name: Localized {
            zh: "Office 工具",
            en: "Office Viewer",
        },
        description: Localized {
            zh: "打开/拖入 Word / Excel / PowerPoint 文档自动进入:docx 分页渲染、xlsx 表格查看与编辑(导出新文件)、pptx 简易预览;doc/xls/ppt 旧格式(WPS 通用)展示转换指引",
            en: "Opens automatically for Word / Excel / PowerPoint files: paginated docx rendering, xlsx grid viewing & editing (export to a new file), light pptx preview; legacy doc/xls/ppt (WPS-compatible) shows a conversion guide",
        },
        category: Category::Editor,
        icon: "FileSpreadsheet",
        keywords: &[
            "office",
            "word",
            "excel",
            "powerpoint",
            "ppt",
            "docx",
            "xlsx",
            "pptx",
            "wps",
            "doc",
            "xls",
            "文档",
            "表格",
            "幻灯片",
            "编辑",
        ],
        heavy: false,
        popout: Some((1100, 720)),
        implemented: true,
    },
    CatalogEntry {
        id: "cron_parser",
        name: Localized {
            zh: "Cron 表达式解析器",
            en: "Cron Parser",
        },
        description: Localized {
            zh: "解析 Cron 表达式,获取下次计划执行时间",
            en: "Parse cron expressions and get upcoming scheduled runs",
        },
        category: Category::Converter,
        icon: "Clock",
        keywords: &["cron", "schedule", "定时", "计划"],
        heavy: false,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "ipv4_subnet_calculator",
        name: Localized {
            zh: "IPv4 子网计算器",
            en: "IPv4 Subnet Calculator",
        },
        description: Localized {
            zh: "由 IP/CIDR 计算网络地址、掩码、广播地址与可用主机范围(离线本地计算)",
            en: "Compute network address, netmask, broadcast address and usable host range from IP/CIDR (offline)",
        },
        category: Category::Converter,
        icon: "Network",
        keywords: &["subnet", "cidr", "netmask", "子网掩码", "广播地址"],
        heavy: false,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "json_csv_converter",
        name: Localized {
            zh: "JSON ↔ CSV 转换器",
            en: "JSON ↔ CSV Converter",
        },
        description: Localized {
            zh: "JSON 数组与 CSV 表格双向转换(RFC 4180,支持引号转义)",
            en: "Convert between JSON arrays and CSV tables (RFC 4180 with quote escaping)",
        },
        category: Category::Converter,
        icon: "Table",
        keywords: &["json", "csv", "tsv", "表格", "转换"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "ip_parser",
        name: Localized {
            zh: "IP 地址解析器",
            en: "IP Address Parser",
        },
        description: Localized {
            zh: "分析 IP 地址和子网以获取网络信息:子网掩码、CIDR 记法、网络/广播地址、可用主机范围,并可联网查询归属地、运营商/ISP、ASN 与时区,支持 IPv4 与 IPv6",
            en: "Analyze IP addresses and subnets: netmask, CIDR notation, network/broadcast address, usable host range, plus optional online geolocation (ISP/ASN/timezone) for IPv4 and IPv6",
        },
        category: Category::Converter,
        icon: "Network",
        keywords: &[
            "ip",
            "ipv4",
            "ipv6",
            "cidr",
            "subnet",
            "netmask",
            "子网",
            "掩码",
            "网络",
            "主机范围",
            "归属地",
            "isp",
            "asn",
            "geo",
        ],
        heavy: false,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "timestamp_converter",
        name: Localized {
            zh: "日期转换器",
            en: "Date Converter",
        },
        description: Localized {
            zh: "将时间戳转换为人类可读的日期,或相反",
            en: "Convert timestamps to human-readable dates and back",
        },
        category: Category::Converter,
        icon: "Calendar",
        keywords: &["timestamp", "date", "time", "时间戳", "日期", "时间"],
        heavy: false,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "number_base_converter",
        name: Localized {
            zh: "进制转换器",
            en: "Number Base Converter",
        },
        description: Localized {
            zh: "将数字从一个进制转换为另一个进制",
            en: "Convert numbers between different bases",
        },
        category: Category::Converter,
        icon: "Binary",
        keywords: &[
            "base",
            "binary",
            "hex",
            "octal",
            "进制",
            "二进制",
            "十六进制",
        ],
        heavy: false,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "json_array_table",
        name: Localized {
            zh: "JSON 数组到表格",
            en: "JSON Array to Table",
        },
        description: Localized {
            zh: "将 JSON 数组转换为表格,导出至 CSV 或 TSV 格式。",
            en: "Convert a JSON array into a table, exportable as CSV or TSV",
        },
        category: Category::Converter,
        icon: "Table",
        keywords: &["json", "array", "table", "csv", "tsv", "表格"],
        heavy: true,
        popout: None,
        implemented: true,
    },
    CatalogEntry {
        id: "color_converter",
        name: Localized {
            zh: "颜色转换器",
            en: "Color Converter",
        },
        description: Localized {
            zh: "在 HEX / RGB / HSL 等颜色格式之间转换",
            en: "Convert between HEX / RGB / HSL color formats",
        },
        category: Category::Converter,
        icon: "Paintbrush",
        keywords: &["color", "hex", "rgb", "hsl", "颜色"],
        heavy: true,
        popout: None,
        implemented: true,
    },
];

/// 按标识查找目录条目。
#[must_use]
pub fn find(id: &str) -> Option<&'static CatalogEntry> {
    ALL.iter().find(|entry| entry.id == id)
}

/// 返回已接入页面的工具条目，保持目录顺序。
pub fn implemented() -> impl Iterator<Item = &'static CatalogEntry> {
    ALL.iter().filter(|entry| entry.implemented)
}

/// 返回某个分类下已接入页面的工具条目，保持目录顺序。
pub fn implemented_in(category: Category) -> impl Iterator<Item = &'static CatalogEntry> {
    implemented().filter(move |entry| entry.category == category)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalog_matches_qraft_tool_count_and_unique_ids() {
        assert_eq!(ALL.len(), 46);
        let ids: HashSet<&str> = ALL.iter().map(|entry| entry.id).collect();
        assert_eq!(ids.len(), ALL.len(), "工具 id 必须唯一");
        for id in [
            "base64_codec",
            "certificate_decoder",
            "public_key_decoder",
            "gzip_codec",
            "html_codec",
            "jwt_parser",
            "basic_auth_generator",
            "regex_tester",
            "xml_xsd_tester",
            "json_formatter",
            "json_minifier",
            "sql_formatter",
            "xml_formatter",
            "yaml_formatter",
            "toml_formatter",
            "hash_calculator",
            "lorem_ipsum",
            "password_generator",
            "qrcode_tool",
            "uuid_generator",
            "ulid_generator",
            "nanoid_generator",
            "hmac_generator",
            "otp_generator",
            "aes_crypto",
            "color_blindness_simulator",
            "image_converter",
            "png_compressor",
            "image_metadata",
            "video_to_gif",
            "text_compare",
            "markdown_editor",
            "list_comparer",
            "duplicate_detector",
            "folder_analyzer",
            "text_editor",
            "pdf_editor",
            "office_editor",
            "cron_parser",
            "ipv4_subnet_calculator",
            "json_csv_converter",
            "ip_parser",
            "timestamp_converter",
            "number_base_converter",
            "json_array_table",
            "color_converter",
        ] {
            assert!(find(id).is_some(), "目录缺少 {id}");
        }
    }

    #[test]
    fn category_order_matches_qraft_and_all_categories_have_tools() {
        assert_eq!(
            Category::ALL.map(Category::id),
            [
                "encoder",
                "tester",
                "formatter",
                "generator",
                "graphic",
                "editor",
                "text",
                "converter"
            ]
        );
        for category in Category::ALL {
            assert!(
                ALL.iter().any(|entry| entry.category == category),
                "分类 {} 没有工具",
                category.id()
            );
        }
    }

    #[test]
    fn implemented_tools_are_hidden_until_migrated() {
        let ids: Vec<&str> = implemented().map(|entry| entry.id).collect();
        assert_eq!(
            ids,
            [
                "base64_codec",
                "certificate_decoder",
                "public_key_decoder",
                "gzip_codec",
                "html_codec",
                "jwt_parser",
                "basic_auth_generator",
                "regex_tester",
                "xml_xsd_tester",
                "json_formatter",
                "json_minifier",
                "sql_formatter",
                "xml_formatter",
                "yaml_formatter",
                "toml_formatter",
                "hash_calculator",
                "lorem_ipsum",
                "password_generator",
                "qrcode_tool",
                "uuid_generator",
                "ulid_generator",
                "nanoid_generator",
                "hmac_generator",
                "otp_generator",
                "aes_crypto",
                "color_blindness_simulator",
                "image_converter",
                "png_compressor",
                "image_metadata",
                "video_to_gif",
                "text_compare",
                "markdown_editor",
                "list_comparer",
                "duplicate_detector",
                "folder_analyzer",
                "text_editor",
                "pdf_editor",
                "office_editor",
                "cron_parser",
                "ipv4_subnet_calculator",
                "json_csv_converter",
                "ip_parser",
                "timestamp_converter",
                "number_base_converter",
                "json_array_table",
                "color_converter"
            ]
        );
        for category in Category::ALL {
            let expected = match category {
                Category::Encoder => 8,
                Category::Tester => 2,
                Category::Formatter => 5,
                Category::Generator => 9,
                Category::Graphic => 5,
                Category::Editor => 3,
                Category::Text => 6,
                Category::Converter => 8,
            };
            let count = implemented_in(category).count();
            assert_eq!(count, expected, "分类 {} 的实现数量", category.id());
        }
    }

    #[test]
    fn heavy_and_popout_metadata_match_reference() {
        let json = find("json_formatter").expect("json");
        assert!(json.heavy && json.popout.is_none());
        let compare = find("text_compare").expect("compare");
        assert_eq!(compare.popout, Some((1100, 720)));
        let markdown = find("markdown_editor").expect("markdown");
        assert_eq!(markdown.popout, Some((1000, 720)));
        assert!(markdown.heavy);
        assert_eq!(find("pdf_editor").expect("pdf").popout, Some((1100, 760)));
    }

    #[test]
    fn localized_text_falls_back_between_languages() {
        let compare = find("text_compare").expect("compare");
        assert_eq!(compare.name.text(false), "文本比较工具");
        assert_eq!(compare.name.text(true), "Text Comparer");
        assert_eq!(
            compare.description.text(false),
            "并排比较两段文本，忽略空白、大小写与换行差异，支持补丁导出"
        );
    }
}
